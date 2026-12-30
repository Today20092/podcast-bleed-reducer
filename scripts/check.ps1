# No mode: hosted checks. -Local: the same checks through the guard and shared cache.
# -Local -Fast: edit-loop checks. -Local -Test <filter>: matching tests, building only targets that can match.
param(
    [switch]$Local,
    [switch]$Fast,
    [string]$Test
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$filtered = $PSBoundParameters.ContainsKey('Test')
if (($Fast -or $filtered) -and -not $Local) { throw '-Fast and -Test need -Local.' }
if ($Fast -and $filtered) { throw 'Choose -Fast or -Test, not both.' }
if ($filtered -and $Test -notmatch '^[\w:]+$') { throw "-Test needs one test name or module path, not '$Test'." }

function Invoke-CheckCargo([string[]]$Arguments) {
    if ($Local) {
        & "$PSScriptRoot/resource-guard.ps1" -FilePath cargo -ArgumentList $Arguments -WaitSeconds 1800
    } else {
        & cargo @Arguments
        if ($LASTEXITCODE -ne 0) { throw "Cargo check failed: $($Arguments[0])" }
    }
}
function Get-MatchingTargets([string]$Filter) {
    # Linking every test binary takes minutes, so skip targets whose source lacks the filter's last segment.
    # shortcut: a macro-generated test name is not in the source; add those targets here if any appear.
    $name = ($Filter -split ':')[-1]
    '--lib'
    foreach ($file in (Get-ChildItem -Path 'tests/*.rs', 'src/bin/*.rs', 'src/main.rs')) {
        if (-not [IO.File]::ReadAllText($file.FullName).Contains($name)) { continue }
        if ($file.Directory.Name -eq 'tests') { '--test' } else { '--bin' }
        if ($file.Name -eq 'main.rs') { 'rust-app' } else { $file.BaseName }
    }
}
function Invoke-FilteredTests([string[]]$Arguments, [string]$Filter) {
    # The guard prints only the log's tail, so count from the log its receipt line names.
    # A nested guard has no receipt and streams the whole output instead.
    $lines = [Collections.Generic.List[string]]::new()
    Invoke-CheckCargo $Arguments 6>&1 | ForEach-Object { $lines.Add("$_"); Write-Host "$_" }
    $receipt = $lines | Select-String -Pattern '^Resource receipt: (.+)$' | Select-Object -First 1
    $output = if ($receipt) {
        Get-Content -LiteralPath ([IO.Path]::ChangeExtension($receipt.Matches[0].Groups[1].Value, '.log'))
    } else { $lines }
    $passed = 0
    $ignored = 0
    foreach ($match in ($output | Select-String -Pattern '^test result: ok\. (\d+) passed; \d+ failed; (\d+) ignored').Matches) {
        $passed += [int]$match.Groups[1].Value
        $ignored += [int]$match.Groups[2].Value
    }
    if ($passed -eq 0) { throw "No tests ran for filter '$Filter' ($ignored ignored). Check the spelling." }
    Write-Output "Filter '$Filter': $passed passed, $ignored ignored."
}
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $cargoArguments = @('--locked')
    if ($Local) {
        & "$PSScriptRoot/test-local-build.ps1"
        $settings = & "$PSScriptRoot/local-build-settings.ps1"
        $cargoArguments = $settings.CargoArguments
    }
    # Linking one test binary takes over 1 GB. All of them at the PC's full job count used 21 GB.
    $manyLinks = if ($Local) { @('-j', '4') } else { @() }
    # The root package is the only default member, so name the ownership model explicitly.
    $packages = @('-p', 'rust-app', '-p', 'cleanslate-ownership-model')
    if ($filtered) {
        $targets = @(Get-MatchingTargets $Test)
        if ($targets.Count -le 8) { $manyLinks = @() } # --lib and at most three others
        Invoke-FilteredTests (@('test') + $targets + $manyLinks + $packages + $cargoArguments + @('--', $Test)) $Test
        return
    }
    if ($Fast) {
        Invoke-CheckCargo (@('fmt', '--all', '--', '--check'))
        Invoke-CheckCargo (@('clippy', '--all-targets', '--all-features') + $cargoArguments + @('--', '-D', 'warnings'))
        Invoke-CheckCargo (@('test', '--lib') + $packages + $cargoArguments)
        Write-Output 'Fast checks passed. Integration tests, the headless build and script checks need -Local.'
        return
    }
    & "$PSScriptRoot/test-ci.ps1"
    & "$PSScriptRoot/test-check.ps1"
    & "$PSScriptRoot/test-packaging.ps1"
    & "$PSScriptRoot/test-release-status.ps1"
    & "$PSScriptRoot/test-action-contract.ps1"
    & "$PSScriptRoot/test-shared-cache-worktree.ps1"
    Invoke-CheckCargo (@('fmt', '--all', '--', '--check'))
    Invoke-CheckCargo (@('clippy', '--all-targets', '--all-features') + $cargoArguments + @('--', '-D', 'warnings'))
    # Without desktop-ui the app and GUI modules do not exist, so headless code cannot name them.
    Invoke-CheckCargo (@('check', '--lib', '--no-default-features') + $cargoArguments)
    Invoke-CheckCargo (@('test', '--all-targets') + $manyLinks + $cargoArguments + @('--', '--nocapture'))
    Invoke-CheckCargo (@('test', '-p', 'cleanslate-ownership-model') + $cargoArguments)
} finally {
    Pop-Location
}
