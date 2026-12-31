# Puts the pinned Blood compiler on the PATH of a GitHub Windows runner.
$ErrorActionPreference = 'Stop'
$version = '0.0.25'
$name = "blood-$version-windows-x86_64.zip"
$folder = Join-Path $env:RUNNER_TEMP 'blood'
$archive = Join-Path $env:RUNNER_TEMP $name
Invoke-WebRequest -Uri "https://github.com/anomalyco/blood/releases/download/v$version/$name" -OutFile $archive -MaximumRetryCount 3 -RetryIntervalSec 5
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne '5a1b0c39c73243f5371d05e60f9f9880255f1d8e3b5069a86c4c77f4bf81b914') { throw 'Blood download does not match its pinned hash' }
Expand-Archive -LiteralPath $archive -DestinationPath $folder
& "$folder/bin/blood.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'Blood does not start' }
"$folder/bin" | Out-File -FilePath $env:GITHUB_PATH -Append -Encoding utf8
