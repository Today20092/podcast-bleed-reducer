$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$guard = Join-Path $PSScriptRoot 'resource-guard.ps1'
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('cleanslate-guard-completion-' + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $temporary | Out-Null
$shell = (Get-Process -Id $PID).Path
$marker = Join-Path $temporary 'descendant-completed.txt'
$receipt = Join-Path $temporary 'completion.json'
$diagnostic = [IO.Path]::ChangeExtension($receipt, '.diagnostics.log')
$childCommand = "`$timer=[Diagnostics.Stopwatch]::StartNew(); while (-not (Test-Path -LiteralPath '$diagnostic')) { if (`$timer.Elapsed.TotalSeconds -ge 6) { exit 23 }; Start-Sleep -Milliseconds 50 }; Set-Content -LiteralPath '$marker' -Value completed"
$encodedChild = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($childCommand))
$rootCommand = "Start-Process -FilePath '$shell' -ArgumentList @('-NoProfile','-EncodedCommand','$encodedChild') -WindowStyle Hidden; exit 17"
try {
    & $guard -FilePath $shell -ArgumentList @('-NoProfile','-Command',$rootCommand) -ReceiptPath $receipt -TimeoutSeconds 10
    throw 'Nonzero root exit was accepted.'
} catch { if (-not (Test-Path -LiteralPath $receipt)) { throw } }
$result = Get-Content -LiteralPath $receipt -Raw | ConvertFrom-Json
if ($result.reason -ne 'command-failed' -or $result.exit_code -ne 17 -or -not $result.cleanup_verified) { throw 'Root exit or cleanup was lost.' }
if (-not (Test-Path -LiteralPath $marker)) { throw 'Guard stopped before the real descendant completed.' }
if ($result.root_exit_code -ne 17 -or $result.remaining_process_ids.Count -ne 0) { throw 'Final root/job diagnostics are missing or incorrect.' }
$log = Get-Content -LiteralPath $result.diagnostic_path -Raw
if ($log -notmatch 'Owned root exited: 17; active job processes: [1-9]') { throw 'The root-exit diagnostic did not capture the surviving job members.' }
Write-Output "Resource guard delayed-descendant completion passed; evidence: $temporary"

# Ticket 109: the MSIX-packaged PowerShell root launches non-packaged children outside its job.
# The guard must detect that descendant, fail closed and stop it rather than report a contained run.
$desktopShell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
# Only the MSIX-packaged shell reproduces the escape; another install would wrongly report a missed escape.
if ($shell -notlike '*\WindowsApps\*') {
    Write-Warning "Skipped the escaped-descendant case: $shell is not the MSIX-packaged PowerShell."
} else {
    $escapedIdPath = Join-Path $temporary 'escaped-child.txt'
    $escapeReceipt = Join-Path $temporary 'escape.json'
    $escapeRoot = "& '$desktopShell' -NoProfile -Command '`$PID | Set-Content -LiteralPath ''$escapedIdPath''; Start-Sleep -Seconds 30'; exit 0"
    try {
        & $guard -FilePath $shell -ArgumentList @('-NoProfile','-Command',$escapeRoot) -ReceiptPath $escapeReceipt -TimeoutSeconds 20
        throw 'A descendant outside the job was accepted.'
    } catch { if (-not (Test-Path -LiteralPath $escapeReceipt)) { throw } }
    $escape = Get-Content -LiteralPath $escapeReceipt -Raw | ConvertFrom-Json
    $escapedId = [int](Get-Content -LiteralPath $escapedIdPath -Raw)
    if ($escape.reason -ne 'containment-escape' -or $escape.status -ne 'failed') { throw "Escape was not reported: $($escape.reason)." }
    if ($escapedId -notin @($escape.escaped_process_ids)) { throw 'The escaped descendant PID is missing from the receipt.' }
    if (-not $escape.cleanup_verified -or (Get-Process -Id $escapedId -ErrorAction SilentlyContinue)) { throw 'The escaped descendant was not stopped.' }
    Write-Output "Resource guard escaped-descendant detection passed; evidence: $temporary"
}

# Ticket 109: MSVC's VCTIP.EXE helper outlives the linker for many minutes. After the root exits,
# it alone must not hold the run (and the global lock); cleanup stops it. PING.EXE stands in for it.
$helper = Join-Path $temporary 'VCTIP.EXE'
Copy-Item -LiteralPath "$env:SystemRoot\System32\PING.EXE" -Destination $helper
$helperIdPath = Join-Path $temporary 'helper-id.txt'
$helperReceipt = Join-Path $temporary 'helper.json'
$helperRoot = "(Start-Process -FilePath '$helper' -ArgumentList '-n','60','127.0.0.1' -NoNewWindow -RedirectStandardOutput '$temporary\helper-ping.txt' -PassThru).Id | Set-Content -LiteralPath '$helperIdPath'; exit 0"
# A non-packaged root, so the helper stays in the job (see the escape case above).
& $guard -FilePath $desktopShell -ArgumentList @('-NoProfile','-Command',$helperRoot) -ReceiptPath $helperReceipt -TimeoutSeconds 30
$helperResult = Get-Content -LiteralPath $helperReceipt -Raw | ConvertFrom-Json
$helperId = [int](Get-Content -LiteralPath $helperIdPath -Raw)
if ($helperResult.status -ne 'done' -or $helperResult.exit_code -ne 0 -or $helperResult.elapsed_seconds -ge 20) { throw "The lingering helper held the run: $($helperResult.reason) after $($helperResult.elapsed_seconds) s." }
if ($helperId -notin @($helperResult.stopped_helper_process_ids)) { throw 'The stopped helper PID is missing from the receipt.' }
if (-not $helperResult.cleanup_verified -or (Get-Process -Id $helperId -ErrorAction SilentlyContinue)) { throw 'The helper was not stopped.' }
Write-Output "Resource guard lingering-helper completion passed; evidence: $temporary"
