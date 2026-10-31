#requires -Version 7.0
param(
    [Parameter(Mandatory)][string]$CandidateDirectory,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [string]$Wav,
    [switch]$Run
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
$candidate = (Resolve-Path -LiteralPath $CandidateDirectory).Path
$output = [IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $output) { throw 'Choose a new preview directory; existing candidates and running previews are preserved.' }
if ($Wav) { $Wav = (Resolve-Path -LiteralPath $Wav).Path }
$receipt = Get-Content -LiteralPath (Join-Path $candidate 'build-receipt.json') -Raw | ConvertFrom-Json
$plugin = Join-Path $candidate 'CleanSlate Smart Gate.clap'
$settings = & (Join-Path $PSScriptRoot 'local-build-settings.ps1')
# Host-only rebuild: reuse the explicitly selected, previously packaged plugin.
& (Join-Path $PSScriptRoot 'resource-guard.ps1') -FilePath cargo -WorkingDirectory $root -ArgumentList (@('build','--manifest-path',(Join-Path $root 'plugins/smart-gate/Cargo.toml'),'--example','smart_gate_vst3_check') + $settings.CargoArguments)
New-Item -ItemType Directory -Path $output | Out-Null
$staged = & (Join-Path $PSScriptRoot 'package-smart-gate.ps1') -PluginBinary $plugin -PluginSourceCommit $receipt.plugin_source_commit -ExpectedPluginSha256 $receipt.plugin_sha256 -RuntimeDirectory $candidate -RuntimeReceipt (Join-Path $candidate 'runtime-receipt.json') -MsvcRuntimeDirectory $candidate -OutputParent (Join-Path $output 'packages')
Copy-Item -LiteralPath $staged -Destination (Join-Path $output 'candidate') -Recurse
$hostBinary = Join-Path $output 'smart_gate_vst3_check.exe'
Copy-Item -LiteralPath (Join-Path $settings.TargetDir 'debug/examples/smart_gate_vst3_check.exe') -Destination $hostBinary
[ordered]@{
    host_source_commit = (& git -C $root rev-parse HEAD)
    host_source_dirty = [bool](& git -C $root status --porcelain -- plugins/smart-gate scripts)
    host_sha256 = (Get-FileHash -LiteralPath $hostBinary -Algorithm SHA256).Hash.ToLowerInvariant()
    plugin_source_commit = $receipt.plugin_source_commit
    plugin_sha256 = $receipt.plugin_sha256
    wav = $Wav
    audio_output = $false
    initial_transport = 'paused'
} | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $output 'preview-receipt.json') -Encoding utf8
Write-Host "Matching host/plugin preview preserved: $output"
if ($Run) {
    if ($Wav) { & (Join-Path $PSScriptRoot 'preview-smart-gate.ps1') -PreviewDirectory $output -Wav $Wav }
    else { & (Join-Path $PSScriptRoot 'preview-smart-gate.ps1') -PreviewDirectory $output }
}
