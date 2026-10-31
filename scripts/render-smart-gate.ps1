#requires -Version 7.0
param([Parameter(Mandatory)][string]$OutputDirectory, [switch]$FullMatrix)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new output directory; retained evidence is never overwritten.' }
$root = Split-Path -Parent $PSScriptRoot
$settings = & (Join-Path $PSScriptRoot 'local-build-settings.ps1')
$previousCaptures = $env:CLEANSLATE_PLUGIN_CAPTURES
$previousQuick = $env:CLEANSLATE_PLUGIN_CAPTURE_QUICK
try {
    $env:CLEANSLATE_PLUGIN_CAPTURES = [IO.Path]::GetFullPath($OutputDirectory)
    if ($FullMatrix) { Remove-Item Env:CLEANSLATE_PLUGIN_CAPTURE_QUICK -ErrorAction SilentlyContinue }
    else { $env:CLEANSLATE_PLUGIN_CAPTURE_QUICK = '1' }
    & (Join-Path $PSScriptRoot 'resource-guard.ps1') -FilePath cargo -WorkingDirectory $root -ArgumentList (@('test','--manifest-path',(Join-Path $root 'plugins/smart-gate/Cargo.toml'),'--lib','actual_gate_editor_states_remain_visible_at_declared_size') + $settings.CargoArguments)
    if (Get-Command magick -ErrorAction SilentlyContinue) {
        Get-ChildItem -LiteralPath $OutputDirectory -Filter '*.ppm' | ForEach-Object {
            & magick $_.FullName ([IO.Path]::ChangeExtension($_.FullName, '.png'))
            if ($LASTEXITCODE -ne 0) { throw 'Image conversion failed.' }
        }
    }
    Write-Host "Actual UI meshes rendered to $OutputDirectory. CPU fixture, not a native capture or presentation measurement."
} finally {
    if ($null -eq $previousCaptures) { Remove-Item Env:CLEANSLATE_PLUGIN_CAPTURES -ErrorAction SilentlyContinue } else { $env:CLEANSLATE_PLUGIN_CAPTURES = $previousCaptures }
    if ($null -eq $previousQuick) { Remove-Item Env:CLEANSLATE_PLUGIN_CAPTURE_QUICK -ErrorAction SilentlyContinue } else { $env:CLEANSLATE_PLUGIN_CAPTURE_QUICK = $previousQuick }
}
