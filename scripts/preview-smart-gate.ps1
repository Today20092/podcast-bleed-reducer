#requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$PreviewDirectory,
    [switch]$Live,
    [switch]$Compact,
    [switch]$ReopenCheck,
    [string]$ObservationPrefix
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$directory = (Resolve-Path -LiteralPath $PreviewDirectory).Path
$hostBinary = Join-Path $directory 'smart_gate_vst3_check.exe'
$plugin = Join-Path $directory 'candidate/CleanSlate Smart Gate.vst3/Contents/x86_64-win/CleanSlate Smart Gate.vst3'
if (-not (Test-Path -LiteralPath $hostBinary -PathType Leaf) -or -not (Test-Path -LiteralPath $plugin -PathType Leaf)) {
    throw 'PreviewDirectory must contain the preserved matching host and candidate bundle.'
}
if (@($Live, $Compact, $ReopenCheck).Where({ $_ }).Count -gt 1) { throw 'Choose one mode. Compact opens stopped; use its Start/Stop test-signal button.' }
$mode = if ($ReopenCheck) { '--gui-preview-reopen-check' } elseif ($Compact) { '--gui-preview-compact' } elseif ($Live) { '--gui-preview-live' } else { '--gui-preview' }
$previous = $env:CLEANSLATE_GATE_UI_OBSERVATION
try {
    if ($ObservationPrefix) { $env:CLEANSLATE_GATE_UI_OBSERVATION = [IO.Path]::GetFullPath($ObservationPrefix) }
    else { Remove-Item Env:CLEANSLATE_GATE_UI_OBSERVATION -ErrorAction SilentlyContinue }
    Write-Host 'Local UI test signal only. No audio device; default Bypass and temporary consent remain independent.'
    & $hostBinary $mode $plugin
    if ($LASTEXITCODE -ne 0) { throw "Preview failed ($LASTEXITCODE)." }
} finally {
    if ($null -eq $previous) { Remove-Item Env:CLEANSLATE_GATE_UI_OBSERVATION -ErrorAction SilentlyContinue }
    else { $env:CLEANSLATE_GATE_UI_OBSERVATION = $previous }
}
