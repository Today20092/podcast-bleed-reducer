# Runs the real check.ps1 beside stub helpers, so no Cargo build or lock is needed.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Join-Path ([IO.Path]::GetTempPath()) ('cleanslate-check-' + [Guid]::NewGuid().ToString('N'))
$scripts = Join-Path $root 'scripts'
New-Item -ItemType Directory -Path $scripts | Out-Null
$log = Join-Path $root 'guard.log'
$calls = [Collections.Generic.List[string]]::new()
$guard = @{ Output = @(); Fail = ''; Nested = $false }

function Invoke-Check([hashtable]$Parameters) {
    $calls.Clear()
    $script:failure = ''
    try { & (Join-Path $scripts 'check.ps1') @Parameters 6>$null | Out-Null } catch { $script:failure = $_.Exception.Message }
}
function Assert-Calls([string]$Case, [string[]]$Expected) {
    if ($failure) { throw "$Case failed: $failure" }
    if (($calls -join "`n") -ne ($Expected -join "`n")) { throw "$Case ran:`n$($calls -join "`n")" }
}
function Assert-Failure([string]$Case, [string]$Pattern) {
    if ($failure -notmatch $Pattern) { throw "$Case must fail with '$Pattern', not '$failure'." }
}
# Child scripts see these through PowerShell's dynamic scope.
function cargo { $calls.Add("hosted $($args -join ' ')"); $global:LASTEXITCODE = 0 }
function Invoke-StubGuard([string[]]$Arguments) {
    $calls.Add($Arguments -join ' ')
    if ($guard.Nested) { $guard.Output } else {
        Set-Content -LiteralPath $log -Value $guard.Output
        Write-Host "Resource receipt: $([IO.Path]::ChangeExtension($log, '.json'))"
    }
    if ($guard.Fail -and $Arguments[0] -eq $guard.Fail) { throw 'Guarded task stopped: command-failed.' }
}

try {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'check.ps1') -Destination $scripts
    foreach ($name in @('test-local-build', 'test-ci', 'test-check', 'test-packaging', 'test-release-status', 'test-action-contract', 'test-shared-cache-worktree')) {
        Set-Content -LiteralPath (Join-Path $scripts "$name.ps1") -Value "`$calls.Add('$name')"
    }
    Set-Content -LiteralPath (Join-Path $scripts 'local-build-settings.ps1') -Value "[pscustomobject]@{ CargoArguments = @('--shared') }"
    Set-Content -LiteralPath (Join-Path $scripts 'resource-guard.ps1') -Value 'param([string]$FilePath, [string[]]$ArgumentList, [int]$WaitSeconds) Invoke-StubGuard $ArgumentList'

    New-Item -ItemType Directory -Path (Join-Path $root 'tests'), (Join-Path $root 'src/bin') | Out-Null
    Set-Content -LiteralPath (Join-Path $root 'tests/editing.rs') -Value 'fn session_edit() {}'
    Set-Content -LiteralPath (Join-Path $root 'tests/unrelated.rs') -Value 'fn other() {}'
    Set-Content -LiteralPath (Join-Path $root 'src/bin/tool.rs') -Value 'fn session_tool() {}'
    Set-Content -LiteralPath (Join-Path $root 'src/main.rs') -Value 'fn main() {}'

    $static = @('test-ci', 'test-check', 'test-packaging', 'test-release-status', 'test-action-contract', 'test-shared-cache-worktree')
    $full = @(
        'fmt --all -- --check'
        'clippy --all-targets --all-features {0} -- -D warnings'
        'check --lib --no-default-features {0}'
        'test --all-targets {0} -- --nocapture'
        'test -p cleanslate-ownership-model {0}'
    )
    Invoke-Check @{}
    Assert-Calls 'Hosted mode' ($static + ($full | ForEach-Object { "hosted $_" -f '--locked' }))
    Invoke-Check @{ Local = $true }
    Assert-Calls 'Local mode' (@('test-local-build') + $static + ($full | ForEach-Object { ($_ -f '--shared') -replace '^test --all-targets', 'test --all-targets -j 4' }))

    Invoke-Check @{ Local = $true; Fast = $true }
    Assert-Calls 'Fast mode' @('test-local-build', 'fmt --all -- --check',
        'clippy --all-targets --all-features --shared -- -D warnings',
        'test --lib -p rust-app -p cleanslate-ownership-model --shared')
    $guard.Fail = 'clippy'
    Invoke-Check @{ Local = $true; Fast = $true }
    Assert-Failure 'A Clippy failure' 'command-failed'
    if ($calls[-1] -notlike 'clippy*') { throw 'Fast mode continued after a failure.' }
    $guard.Fail = ''

    $filteredCalls = @('test-local-build', 'test --lib --test editing --bin tool -p rust-app -p cleanslate-ownership-model --shared -- session')
    foreach ($nested in @($false, $true)) {
        $guard.Nested = $nested
        # Matches may sit far above the 60 lines the guard prints.
        $guard.Output = @('test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 9 filtered out') +
            @('test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out') * 80
        Invoke-Check @{ Local = $true; Test = 'session' }
        Assert-Calls 'A matching filter' $filteredCalls
        $guard.Output = @('test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 9 filtered out')
        Invoke-Check @{ Local = $true; Test = 'sesion' }
        Assert-Failure 'A filter that runs nothing' "No tests ran for filter 'sesion' \(1 ignored"
    }
    $guard.Nested = $false
    $guard.Output = @('test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out')
    Invoke-Check @{ Local = $true; Test = 'other' }
    Assert-Calls 'One integration target' @('test-local-build', 'test --lib --test unrelated -p rust-app -p cleanslate-ownership-model --shared -- other')
    Invoke-Check @{ Local = $true; Test = 'tests::' }
    Assert-Calls 'A module filter' @('test-local-build', 'test --lib --test editing --test unrelated --bin tool --bin rust-app -j 4 -p rust-app -p cleanslate-ownership-model --shared -- tests::')
    $guard.Fail = 'test'
    Invoke-Check @{ Local = $true; Test = 'session' }
    Assert-Failure 'A failing test' 'command-failed'

    foreach ($case in @(
        @{ Parameters = @{ Fast = $true }; Pattern = 'need -Local' }
        @{ Parameters = @{ Test = 'session' }; Pattern = 'need -Local' }
        @{ Parameters = @{ Local = $true; Fast = $true; Test = 'session' }; Pattern = 'not both' }
        @{ Parameters = @{ Local = $true; Test = '' }; Pattern = 'needs one test name' }
        @{ Parameters = @{ Local = $true; Test = '--list' }; Pattern = 'needs one test name' }
    )) {
        Invoke-Check $case.Parameters
        Assert-Failure 'Invalid parameters' $case.Pattern
        if ($calls.Count) { throw 'Invalid parameters must stop before any check runs.' }
    }
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
Write-Output 'Check mode regression tests: pass'
