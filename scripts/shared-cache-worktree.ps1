# Ensures a shared Cargo --target-dir never reuses another worktree's workspace artifacts.
# External dependency artifacts stay shared; only workspace packages are cleaned on worktree switch.
param(
    [Parameter(Mandatory)][string]$CargoExecutable,
    [string[]]$ArgumentList = @(),
    [Parameter(Mandatory)][string]$WorkingDirectory
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Get-NormalizedPath([string]$Path, [string]$BaseDirectory) {
    $combined = if ([IO.Path]::IsPathRooted($Path)) { $Path } else { Join-Path $BaseDirectory $Path }
    $full = [IO.Path]::GetFullPath($combined)
    if ($full.Length -gt 3) { $full = $full.TrimEnd('\', '/') }
    return $full
}

function Ensure-CacheDirTag([string]$Directory) {
    $tagPath = Join-Path $Directory 'CACHEDIR.TAG'
    $signature = 'Signature: 8a477f597d28d172789f06886806bc55'
    $needsTag = $true
    if (Test-Path -LiteralPath $tagPath -PathType Leaf) {
        $bytes = [IO.File]::ReadAllBytes($tagPath)
        if ($bytes.Length -ge $signature.Length -and [Text.Encoding]::ASCII.GetString($bytes, 0, $signature.Length) -ceq $signature) {
            $needsTag = $false
        }
    }
    if ($needsTag) {
        $content = "$signature`n# This file is a cache directory tag created by cargo.`n# For information about cache directory tags see https://bford.info/cachedir/`n"
        [IO.File]::WriteAllText($tagPath, $content, [Text.UTF8Encoding]::new($false))
    }
}

$subcommand = $null
$rawTargetDir = $null
$manifestPath = $null
$profileName = $null
$hasRelease = $false
$flagsWithValueBeforeSubcommand = @('--color', '--config', '--manifest-path', '--target-dir', '-Z', '-C')

for ($i = 0; $i -lt $ArgumentList.Count; $i++) {
    $arg = $ArgumentList[$i]
    if ($arg -eq '--') { break }
    if ($arg -eq '--target-dir') {
        if ($i + 1 -lt $ArgumentList.Count) { $rawTargetDir = $ArgumentList[++$i] }
        continue
    }
    if ($arg -like '--target-dir=*') {
        $rawTargetDir = $arg.Substring('--target-dir='.Length)
        continue
    }
    if ($arg -eq '--manifest-path') {
        if ($i + 1 -lt $ArgumentList.Count) { $manifestPath = $ArgumentList[++$i] }
        continue
    }
    if ($arg -like '--manifest-path=*') {
        $manifestPath = $arg.Substring('--manifest-path='.Length)
        continue
    }
    if ($arg -eq '--profile') {
        if ($i + 1 -lt $ArgumentList.Count) { $profileName = $ArgumentList[++$i] }
        continue
    }
    if ($arg -like '--profile=*') {
        $profileName = $arg.Substring('--profile='.Length)
        continue
    }
    if ($arg -eq '--release' -or $arg -eq '-r') {
        $hasRelease = $true
        continue
    }
    if (-not $subcommand) {
        if ($arg -in $flagsWithValueBeforeSubcommand) {
            if ($i + 1 -lt $ArgumentList.Count) { $i++ }
            continue
        }
        if ($arg.StartsWith('-') -or $arg.StartsWith('+')) { continue }
        $subcommand = $arg.ToLowerInvariant()
    }
}

if ($subcommand -notin @('build', 'check', 'clippy', 'test', 'run', 'bench')) { return }
if (-not $rawTargetDir) { return }

$currentWorktree = Get-NormalizedPath $WorkingDirectory (Get-Location).Path
$targetDir = Get-NormalizedPath $rawTargetDir $currentWorktree
$markerPath = Join-Path $targetDir '.cleanslate-worktree.json'

$cacheIndicators = @(
    'debug/.fingerprint'
    'debug/build'
    'debug/deps'
    'release/.fingerprint'
    'release/build'
    'release/deps'
    '.rustc_info.json'
)
$hasExistingCache = $false
if (Test-Path -LiteralPath $targetDir -PathType Container) {
    foreach ($relative in $cacheIndicators) {
        if (Test-Path -LiteralPath (Join-Path $targetDir $relative)) {
            $hasExistingCache = $true
            break
        }
    }
}

$recordedWorktree = $null
if (Test-Path -LiteralPath $markerPath -PathType Leaf) {
    try {
        $marker = Get-Content -LiteralPath $markerPath -Raw | ConvertFrom-Json
        if ($null -ne $marker -and $marker.PSObject.Properties.Name -contains 'worktree' -and $marker.worktree) {
            $recordedWorktree = Get-NormalizedPath ([string]$marker.worktree) $currentWorktree
        }
    } catch {
        $recordedWorktree = $null
    }
}

$sameWorktree = $false
if ($recordedWorktree) {
    $comparison = if ([Environment]::OSVersion.Platform -eq 'Win32NT') { [StringComparison]::OrdinalIgnoreCase } else { [StringComparison]::Ordinal }
    $sameWorktree = [string]::Equals($recordedWorktree, $currentWorktree, $comparison)
}
if ($sameWorktree) { return }

if ($hasExistingCache) {
    Ensure-CacheDirTag $targetDir
    $metaArgs = @('metadata', '--no-deps', '--format-version', '1', '--offline')
    if ($manifestPath) { $metaArgs += @('--manifest-path', $manifestPath) }
    Push-Location -LiteralPath $currentWorktree
    try {
        $metaJson = & $CargoExecutable @metaArgs
        if ($LASTEXITCODE -ne 0) {
            throw "Failed to read workspace metadata before switching shared build cache worktree (exit $LASTEXITCODE)."
        }
        $metadata = ($metaJson -join "`n") | ConvertFrom-Json
        $packages = @($metadata.packages | ForEach-Object { [string]$_.name } | Where-Object { $_ } | Sort-Object -Unique)
        if ($packages.Count -gt 0) {
            $cleanProfiles = [Collections.Generic.List[string]]::new()
            $cleanProfiles.Add('')
            if ($hasRelease -or (Test-Path -LiteralPath (Join-Path $targetDir 'release') -PathType Container)) {
                $cleanProfiles.Add('--release')
            }
            if ($profileName -and $profileName -notin @('dev', 'test', 'release')) {
                $cleanProfiles.Add("--profile=$profileName")
            }
            foreach ($profileFlag in $cleanProfiles) {
                $cleanArgs = [Collections.Generic.List[string]]::new()
                $cleanArgs.Add('clean')
                $cleanArgs.Add('--offline')
                $cleanArgs.Add('--target-dir')
                $cleanArgs.Add($targetDir)
                if ($manifestPath) { $cleanArgs.Add('--manifest-path'); $cleanArgs.Add($manifestPath) }
                if ($profileFlag) { $cleanArgs.Add($profileFlag) }
                foreach ($pkg in $packages) {
                    $cleanArgs.Add('-p')
                    $cleanArgs.Add($pkg)
                }
                $prevPreference = $ErrorActionPreference
                $ErrorActionPreference = 'Continue'
                try {
                    $cleanOut = (& $CargoExecutable @($cleanArgs) 2>&1 | ForEach-Object { "$_" })
                } finally {
                    $ErrorActionPreference = $prevPreference
                }
                if ($LASTEXITCODE -ne 0) {
                    throw "Failed to clean workspace packages ($($packages -join ', ')) in shared cache '$targetDir': $($cleanOut -join ' ')"
                }
            }
        }
    } finally {
        Pop-Location
    }
} else {
    New-Item -ItemType Directory -Path $targetDir -Force | Out-Null
    Ensure-CacheDirTag $targetDir
}

$markerPayload = ([ordered]@{
    schema_version = 1
    worktree = $currentWorktree
    updated_utc = [DateTime]::UtcNow.ToString('o')
} | ConvertTo-Json) + "`n"
$tempMarker = "$markerPath.$([Guid]::NewGuid().ToString('N')).tmp"
try {
    [IO.File]::WriteAllText($tempMarker, $markerPayload, [Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $tempMarker -Destination $markerPath -Force
} finally {
    if (Test-Path -LiteralPath $tempMarker) {
        Remove-Item -LiteralPath $tempMarker -Force -ErrorAction SilentlyContinue
    }
}
