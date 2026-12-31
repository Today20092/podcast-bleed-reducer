#requires -Version 7.0
<#
.SYNOPSIS
Builds the Blood interface and opens it. With -Watch, every saved .blood file rebuilds and reopens it.
.EXAMPLE
blood-ui/dev.ps1 -Screen listen -Watch    # one screen with made-up data, opens at once
blood-ui/dev.ps1 -Project session.cleanslate -Watch
blood-ui/dev.ps1 -Open                    # the real app with nothing open
blood-ui/dev.ps1 -Engine    # after a change in the Rust engine
#>
param(
    [ValidateSet('import', 'clean', 'listen', 'fix', 'check', 'keys', 'many', 'help', 'export', 'saving', 'saved', 'problem')][string]$Screen,
    [string]$Project, [switch]$Open, [switch]$Engine, [switch]$Watch
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
# On an exFAT drive Blood cannot write its program ("native link failed, errno 1").
$out = Join-Path $env:LOCALAPPDATA 'CleanSlate/LocalBuilds/blood-ui'
$exe = Join-Path $out 'cleanslate.exe'
$library = Join-Path $PSScriptRoot 'engine'
New-Item -ItemType Directory -Force $out, $library | Out-Null
if (-not (Get-Command clang -ErrorAction SilentlyContinue)) { $env:PATH += ';C:\Program Files\LLVM\bin' }

function Close-App {
    Get-Process cleanslate -ErrorAction SilentlyContinue | Where-Object Path -EQ $exe |
        ForEach-Object { Stop-Process $_; $_.WaitForExit(5000) | Out-Null }
}

function Build-App {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    Close-App
    Push-Location $PSScriptRoot
    try { & blood build cleanslate.main --dev -o $exe } finally { Pop-Location }
    if ($LASTEXITCODE) { return $false }
    Write-Host ('Built in {0:N1} s' -f $timer.Elapsed.TotalSeconds)
    if ($Screen) { Start-Process $exe -ArgumentList '--screen', $Screen -WorkingDirectory $out }
    elseif ($Project) { Start-Process $exe -ArgumentList "`"$Project`"" -WorkingDirectory $out }
    elseif ($Open) { Start-Process $exe -WorkingDirectory $out }
    return $true
}

if ($Project) { $Project = (Resolve-Path -LiteralPath $Project).Path }
if ($Engine -or -not (Test-Path "$library/cleanslate_engine.lib")) {
    $settings = & "$root/scripts/local-build-settings.ps1"
    & "$root/scripts/resource-guard.ps1" -FilePath cargo -WorkingDirectory $root -WaitSeconds 1800 `
        -ArgumentList (@('build', '-p', 'cleanslate-engine') + $settings.CargoArguments)
    Copy-Item "$($settings.TargetDir)/debug/cleanslate_engine.dll.lib" "$library/cleanslate_engine.lib"
    Copy-Item "$($settings.TargetDir)/debug/cleanslate_engine.dll" $library
}
# Blood takes the icon only from inside its own package.
Copy-Item "$root/assets/cleanslate.ico" $library
Close-App
Copy-Item "$library/cleanslate_engine.dll" $out
$built = Build-App
if (-not $Watch) { exit [int](-not $built) }
$seen = $null
while ($true) {
    $now = (Get-ChildItem $PSScriptRoot -Filter *.blood | ForEach-Object LastWriteTimeUtc | Measure-Object -Maximum).Maximum
    if ($seen -and $now -ne $seen) { Build-App | Out-Null }
    $seen = $now
    Start-Sleep -Milliseconds 300
}
