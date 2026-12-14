#Requires -Version 7.3
# Only the disposable CI VM may change its HKCU installation state.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:REDTICK_RUNNER -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Installer smoke test requires a fresh GitHub-hosted Windows runner.'
}
$repo = Split-Path -Parent $PSScriptRoot
$version = (Get-Content -LiteralPath "$repo/app/package.json" -Raw | ConvertFrom-Json).version
$release = "$repo/.tools/releases/v$version"
$setup = "$release/RedTick-v$version-Windows-x64-Setup.exe"
$dest = Join-Path $env:LOCALAPPDATA 'Programs\RedTick Launcher'
$app = Join-Path $dest 'RedTick.exe'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'RedTick Launcher.lnk'
$uninstall = Join-Path $dest 'Uninstall.exe'
$registration = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\local.redtick.launcher'
if ((Test-Path -LiteralPath $dest) -or (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath $registration)) {
    throw 'Refusing to touch an existing install.'
}
function Invoke-SilentInstaller([string]$Program) {
    $process = Start-Process -FilePath $Program -ArgumentList '/S' -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -ne 0) {throw "Installer returned $($process.ExitCode). Check WebView2 and VM prerequisites."}
}
function Test-Installation {
    $manifest = Get-Content -LiteralPath "$release/SHA256SUMS.txt"
    $line = (Get-FileHash -LiteralPath $app).Hash + '  RTL/RedTick.exe'
    if ($manifest -cnotcontains $line -or [IO.File]::ReadAllText("$dest\RTL.portable") -cne 'RedTick-1' -or
        !(Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath $uninstall) -or
        (Get-ItemProperty -LiteralPath $registration).DisplayVersion -cne $version) {throw 'Installed package mismatch.'}
    foreach ($doc in 'HELP.md','PRIVACY.md','THIRD_PARTY.md','LICENSES.md') {
        if ((Get-FileHash -LiteralPath "$dest\docs\$doc").Hash -ne
            (Get-FileHash -LiteralPath "$repo\docs\$doc").Hash) {throw "Incorrect document $doc"}
    }
}
Invoke-SilentInstaller $setup
Test-Installation
$saves = [IO.Directory]::CreateDirectory("$dest\data\.minecraft\instances\demo\game\saves\fixture")
$sentinel = Join-Path $saves.FullName 'level.dat'
[IO.File]::WriteAllText($sentinel, 'untouched')
foreach ($attempt in 1,2) {
    Invoke-SilentInstaller $uninstall
    if ((Test-Path -LiteralPath $app) -or (Test-Path -LiteralPath $registration) -or
        (Test-Path -LiteralPath "$dest\docs\HELP.md") -or (Test-Path -LiteralPath "$dest\docs\PRIVACY.md") -or
        (Test-Path -LiteralPath $shortcut) -or !(Test-Path -LiteralPath "$dest\RTL.portable") -or
        [IO.File]::ReadAllText($sentinel) -cne 'untouched') {throw 'Uninstall failed or modified data.'}
    if ($attempt -eq 1) {
        Invoke-SilentInstaller $setup
        Test-Installation
    }
}
