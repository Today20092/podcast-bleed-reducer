# Verifies shared-cache-worktree.ps1 stops a shared Cargo target dir from running another worktree's test binary
# while keeping external dependencies compiled and same-worktree runs incremental.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$helper = Join-Path $PSScriptRoot 'shared-cache-worktree.ps1'
$cargo = (Get-Command cargo -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$root = Join-Path ([IO.Path]::GetTempPath()) ('cleanslate-shared-cache-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null

function Get-SharedDepSnapshot([string]$TargetDir) {
    $candidates = @()
    $buildDir = Join-Path $TargetDir 'debug/build/shared-dep'
    if (Test-Path -LiteralPath $buildDir -PathType Container) {
        $candidates += Get-ChildItem -LiteralPath $buildDir -Recurse -File
    }
    $fpDir = Join-Path $TargetDir 'debug/.fingerprint'
    if (Test-Path -LiteralPath $fpDir -PathType Container) {
        $candidates += Get-ChildItem -LiteralPath $fpDir -Filter 'shared-dep*' -Recurse -File
    }
    if ($candidates.Count -eq 0) { throw "Expected compiled shared-dep artifacts under '$TargetDir'." }
    return @($candidates | Sort-Object FullName | ForEach-Object { "$($_.FullName)|$($_.LastWriteTimeUtc.Ticks)" }) -join "`n"
}

function Invoke-GuardedCargoTest([string]$Worktree, [string[]]$CargoArgs) {
    & $helper -CargoExecutable $cargo -ArgumentList $CargoArgs -WorkingDirectory $Worktree
    Push-Location -LiteralPath $Worktree
    try {
        $prevPreference = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        try {
            $output = & $cargo @CargoArgs 2>&1 | ForEach-Object { "$_" }
        } finally {
            $ErrorActionPreference = $prevPreference
        }
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed in '$Worktree':`n$($output -join "`n")" }
        return ($output -join "`n")
    } finally {
        Pop-Location
    }
}

try {
    $targetDir = Join-Path $root 'shared-target'
    $depDir = Join-Path $root 'shared-dep'
    $wtA = Join-Path $root 'worktree-a'
    $wtB = Join-Path $root 'worktree-b'

    New-Item -ItemType Directory -Path (Join-Path $depDir 'src'), (Join-Path $wtA 'src'), (Join-Path $wtB 'src') | Out-Null

    Set-Content -LiteralPath (Join-Path $depDir 'Cargo.toml') -Value @"
[workspace]

[package]
name = "shared-dep"
version = "0.1.0"
edition = "2021"
"@
    Set-Content -LiteralPath (Join-Path $depDir 'src/lib.rs') -Value 'pub fn value() -> u32 { 42 }'

    $depPath = $depDir.Replace('\', '/')
    $appToml = @"
[workspace]

[package]
name = "demo-app"
version = "0.1.0"
edition = "2021"

[dependencies]
shared-dep = { path = "$depPath" }
"@
    Set-Content -LiteralPath (Join-Path $wtA 'Cargo.toml') -Value $appToml
    Set-Content -LiteralPath (Join-Path $wtB 'Cargo.toml') -Value $appToml

    Set-Content -LiteralPath (Join-Path $wtA 'src/lib.rs') -Value @"
pub fn answer() -> u32 { shared_dep::value() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_test() { assert_eq!(answer(), 42); }
}
"@
    Set-Content -LiteralPath (Join-Path $wtB 'src/lib.rs') -Value @"
pub fn answer() -> u32 { shared_dep::value() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_test() { assert_eq!(answer(), 42); }
    #[test]
    fn worktree_b_new_test() { assert_eq!(answer(), 42); }
}
"@

    # Make worktree B's sources older than worktree A's build, reproducing ticket 131.
    $older = (Get-Date).AddSeconds(-60)
    foreach ($file in @((Join-Path $wtB 'src/lib.rs'), (Join-Path $wtB 'Cargo.toml'))) {
        (Get-Item -LiteralPath $file).LastWriteTime = $older
    }

    # 1. Build and test worktree A into the shared target dir.
    $outA = Invoke-GuardedCargoTest $wtA @('test', '--offline', '--target-dir', $targetDir, '--', '--list')
    if ($outA -notmatch 'tests::existing_test: test' -or $outA -match 'tests::worktree_b_new_test') {
        throw "Worktree A ran unexpected tests:`n$outA"
    }
    $depSnapshot = Get-SharedDepSnapshot $targetDir

    # 2. Switch to worktree B (using --target-dir=<dir>) despite B's older mtime.
    $outB = Invoke-GuardedCargoTest $wtB @('test', '--offline', "--target-dir=$targetDir", '--', '--list')
    if ($outB -notmatch 'tests::worktree_b_new_test: test') {
        throw "Worktree B ran stale test binary instead of its own source:`n$outB"
    }
    if ($outB -match 'Compiling shared-dep') {
        throw "Switching worktrees recompiled external dependency shared-dep:`n$outB"
    }
    if ((Get-SharedDepSnapshot $targetDir) -ne $depSnapshot) {
        throw 'Switching worktrees modified compiled shared-dep artifacts.'
    }

    # 3. Repeat in worktree B: must stay incremental (no clean / no recompile).
    $outBRepeat = Invoke-GuardedCargoTest $wtB @('test', '--offline', '--target-dir', $targetDir, '--', '--list')
    if ($outBRepeat -match 'Compiling demo-app' -or $outBRepeat -match 'Compiling shared-dep') {
        throw "Repeated run in same worktree was not incremental:`n$outBRepeat"
    }

    # 4. Missing marker AND missing CACHEDIR.TAG on an existing cache (legacy shared cache state).
    Remove-Item -LiteralPath (Join-Path $targetDir '.cleanslate-worktree.json') -Force
    Remove-Item -LiteralPath (Join-Path $targetDir 'CACHEDIR.TAG') -Force
    foreach ($file in @((Join-Path $wtA 'src/lib.rs'), (Join-Path $wtA 'Cargo.toml'))) {
        (Get-Item -LiteralPath $file).LastWriteTime = $older
    }
    $outARecovered = Invoke-GuardedCargoTest $wtA @('test', '--offline', '--target-dir', $targetDir, '--', '--list')
    if ($outARecovered -notmatch 'tests::existing_test: test' -or $outARecovered -match 'tests::worktree_b_new_test') {
        throw "Missing-marker / missing-CACHEDIR.TAG switch ran stale tests:`n$outARecovered"
    }
    if ($outARecovered -match 'Compiling shared-dep' -or (Get-SharedDepSnapshot $targetDir) -ne $depSnapshot) {
        throw 'Missing-marker / missing-CACHEDIR.TAG switch disturbed shared-dep artifacts.'
    }
    $tagBytes = [IO.File]::ReadAllBytes((Join-Path $targetDir 'CACHEDIR.TAG'))
    $signature = 'Signature: 8a477f597d28d172789f06886806bc55'
    if ([Text.Encoding]::ASCII.GetString($tagBytes, 0, $signature.Length) -cne $signature) {
        throw 'CACHEDIR.TAG was not restored with a valid Cargo signature.'
    }

    # 5. Non-build subcommands (e.g. fmt) must not disturb the worktree marker.
    & $helper -CargoExecutable $cargo -ArgumentList @('fmt', '--all', '--', '--check') -WorkingDirectory $wtB
    $markerAfterFmt = Get-Content -LiteralPath (Join-Path $targetDir '.cleanslate-worktree.json') -Raw | ConvertFrom-Json
    if ($markerAfterFmt.worktree -ine [IO.Path]::GetFullPath($wtA).TrimEnd('\', '/')) {
        throw "Non-build subcommand changed the worktree marker to '$($markerAfterFmt.worktree)'."
    }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Output 'Shared cache worktree isolation tests: pass'
