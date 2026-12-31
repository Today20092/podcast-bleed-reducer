#requires -Version 7.0
<#
.SYNOPSIS
Builds the optimised window for a release from an engine that is already built.
#>
param([Parameter(Mandatory)][string]$Version, [Parameter(Mandatory)][string]$EngineFolder, [Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
$library = Join-Path $PSScriptRoot 'engine'
if (-not (Select-String -LiteralPath "$PSScriptRoot/package.blood" -SimpleMatch "version: `"$Version`"")) { throw "blood-ui/package.blood does not have version $Version" }
if (-not (Get-Command clang -ErrorAction SilentlyContinue)) { $env:PATH += ';C:\Program Files\LLVM\bin' }
New-Item -ItemType Directory -Force $library | Out-Null
Copy-Item (Join-Path $EngineFolder 'cleanslate_engine.dll.lib') "$library/cleanslate_engine.lib"
# Blood takes the icon only from inside its own package.
Copy-Item (Join-Path $PSScriptRoot '../assets/cleanslate.ico') $library
# On an exFAT drive Blood cannot write its program ("native link failed, errno 1").
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('cleanslate-window-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $temporary | Out-Null
try {
    Push-Location $PSScriptRoot
    try { & blood build cleanslate.main --release -o "$temporary/CleanSlate.exe" } finally { Pop-Location }
    if ($LASTEXITCODE) { throw 'The window could not be built' }
    Copy-Item "$temporary/CleanSlate.exe" $Output
} finally { Remove-Item -LiteralPath $temporary -Recurse -Force }
