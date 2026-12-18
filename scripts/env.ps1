# Optional project-local toolchain and cache for machines without a default toolchain.
$root = Split-Path -Parent $PSScriptRoot
$env:RUSTUP_HOME = Join-Path $root '.build\rustup'
$env:CARGO_HOME = Join-Path $root '.build\cargo'
$env:CARGO_TARGET_DIR = Join-Path $root '.build\target'
$env:RUSTUP_TOOLCHAIN = 'stable'
$env:TEMP = Join-Path $root '.build\tmp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Path $env:TEMP -Force | Out-Null
