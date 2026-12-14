# Exercise the real helper on local generated PE fixtures, never run the fixtures.
#Requires -Version 5.1
$ErrorActionPreference = 'Stop'
$work = Join-Path (Split-Path -Parent $PSScriptRoot) ('.tools\tmp\升级 (テスト) ' + [guid]::NewGuid().ToString('N'))
$old = "$work\RTL\RedTick.exe"
$new = "$work\Next\RedTick.exe"
$script = "$work\RTL\Update-RedTick.ps1"
$game = "$work\RTL\data\.minecraft\instances\fixture\game\saves\untouched\level.dat"
$lock = "$work\RTL\data\launcher.lock"
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($game)) | Out-Null
[IO.Directory]::CreateDirectory("$work\Next")|Out-Null
[IO.File]::WriteAllText($game,'must remain')
[IO.File]::WriteAllText("$work\RTL\RTL.portable",'RedTick-1')
Copy-Item -LiteralPath "$PSScriptRoot\Update-RedTick.ps1" -Destination $script

function New-Fixture([string]$path,[string]$version) {
    [IO.File]::WriteAllText("$path.cs",(@"
using System.Reflection;
[assembly: AssemblyProduct("RedTick Launcher")]
[assembly: AssemblyInformationalVersion("$version")]
static class Test { static void Main() {} }
"@))
    & "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /platform:x64 /target:winexe "/out:$path" "$path.cs"
    if ($LASTEXITCODE) {throw 'Could not create synthetic version fixture.'}
}

New-Fixture $old '0.1.0-alpha.1'
New-Fixture $new '0.1.0-alpha.2'
$oh = (Get-FileHash -LiteralPath $old).Hash
$nh = (Get-FileHash -LiteralPath $new).Hash
function Assert-Blocked([string]$hash,[string]$reason) {
    try {
        & $script -File $new -TrustedSha256 $hash -Confirm:$false
        throw 'Unsafe update accepted.'
    } catch {
        if ($_.Exception.Message -notlike "*$reason*") {throw}
    }
    if ((Get-FileHash -LiteralPath $old).Hash -ne $oh) {throw 'Blocked update modified the old program.'}
}
Assert-Blocked ('0'*64) '摘要不匹配'
[IO.File]::WriteAllText("$work\RTL\RTL.portable","RedTick-1 ")
Assert-Blocked $nh '独立便携包'
[IO.File]::WriteAllText("$work\RTL\RTL.portable",'RedTick-1')
& {
    # No real Java is needed. Simulate each supported launcher-owned JVM process.
    function Get-Process {return [pscustomobject]@{Path="$work\RTL\data\$jre\bin\javaw.exe"}}
    foreach ($jre in 'redtick-jre','redtick-jre-8','redtick-jre-17','redtick-jre-21') {
        Assert-Blocked $nh '游戏仍在运行'
    }
}
$locked = [IO.File]::Open($lock,'OpenOrCreate','ReadWrite','None')
try { Assert-Blocked $nh '独占' } finally { $locked.Dispose() }
& $script -File $new -TrustedSha256 $nh -Confirm:$false
if ((Get-FileHash -LiteralPath $old).Hash -ne $nh) {throw 'Update failed.'}
$prev = (Get-ChildItem -LiteralPath "$work\RTL\backups\program" -File -Filter '*.exe').FullName
& $script -File $prev -TrustedSha256 $oh -Confirm:$false -Rollback
if ((Get-FileHash -LiteralPath $old).Hash -ne $oh) {throw 'Rollback failed.'}
foreach ($version in '0.1.0-beta.3','0.1.0-rc.1','0.1.0-rc.11','0.1.0') {
    $file = "$work\Next\$version.exe"
    New-Fixture $file $version
    $hash = (Get-FileHash -LiteralPath $file).Hash
    $previous = (Get-FileHash -LiteralPath $old).Hash
    if ($version -ne '0.1.0-rc.11') {
        try {
            & $script -File $file -TrustedSha256 $hash -Confirm:$false
            throw 'Unexpected channel switch.'
        } catch {if ($_.Exception.Message -notlike '*AllowChannelChange*') {throw}}
        if ((Get-FileHash -LiteralPath $old).Hash -ne $previous) {throw 'Changed channel without consent.'}
    }
    & $script -File $file -TrustedSha256 $hash -Confirm:$false -AllowChannelChange:($version -ne '0.1.0-rc.11')
    if ((Get-FileHash -LiteralPath $old).Hash -ne $hash) {throw 'Channel upgrade failed.'}
    $backup = Get-ChildItem -LiteralPath "$work\RTL\backups\program" -File -Filter '*.exe' |
        Where-Object {(Get-FileHash -LiteralPath $_.FullName).Hash -eq $previous} |
        Select-Object -First 1
    if (!$backup) {throw 'Missing prior program.'}
    try {
        & $script -File $backup.FullName -TrustedSha256 $previous -Confirm:$false -AllowChannelChange
        throw 'Unexpected downgrade.'
    } catch {if ($_.Exception.Message -notlike '*没有更高版本*') {throw}}
    if ((Get-FileHash -LiteralPath $old).Hash -ne $hash) {throw 'Downgrade changed the program.'}
}
if ([IO.File]::ReadAllText($game) -ne 'must remain') {throw 'Sentinel changed.'}
Write-Host 'Program update, rollback, channel order, explicit RC switch, digest, lock, Java and save preservation checks passed.'
