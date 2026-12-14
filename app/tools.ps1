# Use in a separate PowerShell session or dot-source before development commands.
$base = Join-Path (Split-Path -Parent $PSScriptRoot) '.tools'
if (Test-Path "$base\node-v26.15.0-win-x64\node.exe") {
    $env:Path="$base\node-v26.15.0-win-x64;$env:Path"
}
if (Test-Path "$base\cargo\bin\cargo.exe") {
    $env:CARGO_HOME="$base\cargo"
    $env:RUSTUP_HOME="$base\rustup"
    $env:Path="$env:CARGO_HOME\bin;$env:Path"
}
New-Item -ItemType Directory "$base\tmp" -Force | Out-Null
$env:npm_config_cache="$base\npm-cache"
$env:TEMP=$env:TMP="$base\tmp"
$env:CARGO_PROFILE_DEV_DEBUG="0"
