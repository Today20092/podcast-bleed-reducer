#requires -Version 7.0
# The hosted checks of the window. Its tests link the engine, so build that first.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
cargo build --manifest-path "$root/Cargo.toml" --locked --package cleanslate-engine
if ($LASTEXITCODE) { throw 'The engine library could not be built' }
$library = Join-Path $PSScriptRoot 'engine'
New-Item -ItemType Directory -Force $library | Out-Null
Copy-Item "$root/target/debug/cleanslate_engine.dll" $library
Copy-Item "$root/target/debug/cleanslate_engine.dll.lib" "$library/cleanslate_engine.lib"
Copy-Item "$root/assets/cleanslate.ico" $library
$env:PATH += ";$library"
Push-Location $PSScriptRoot
try {
    foreach ($verb in 'check', 'test') {
        & blood $verb
        if ($LASTEXITCODE) { throw "blood $verb failed" }
    }
} finally { Pop-Location }
