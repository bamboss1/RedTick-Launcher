#Requires -Version 5.1
<#
便携版手动更新。请先完整备份，退出启动器和游戏。仅接受从独立可信渠道
核实的程序 SHA-256，下载页上附带的哈希只能检查传输错误。没有可信信息请停止。
从当前 RTL 目录运行本地的更新脚本，勿运行未验证的下载脚本。
  .\Update-RedTick.ps1 -File 'D:\新版本\RTL\RedTick.exe' -TrustedSha256 '64位可信摘要'
回退时，确认旧版仍支持当前配置格式，使用上次更新时记下的路径和摘要。
  .\Update-RedTick.ps1 -Rollback -File '.\backups\program\旧程序.exe' -TrustedSha256 '64位原版摘要'
#>
[CmdletBinding(SupportsShouldProcess, ConfirmImpact='High')]
param(
    [Parameter(Mandatory)][string]$File,
    [Parameter(Mandatory)][ValidatePattern('^[\da-fA-F]{64}$')][string]$TrustedSha256,
    [switch]$Rollback,
    [switch]$AllowChannelChange
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Assert-LocalPath([string]$Path, [bool]$Directory) {
    if ($Path -notmatch '^[A-Za-z]:\\[^:]*$') {throw '只支持本地磁盘。'}
    $item = Get-Item -LiteralPath $Path -Force
    if ($item.PSIsContainer -ne $Directory -or $item.LinkType) { throw '路径类型不符或存在链接。' }
    while ($null -ne $item) {
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {throw '拒绝重解析路径。'}
        $item = if ($item -is [IO.DirectoryInfo]) {$item.Parent} else {$item.Directory}
    }
}
function Read-ProgramVersion([string]$Path) {
    $meta = [Diagnostics.FileVersionInfo]::GetVersionInfo($Path)
    if ($meta.ProductName -cne 'RedTick Launcher' -or
        $meta.ProductVersion -cnotmatch '^((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))(?:-(alpha|beta|rc)\.(0|[1-9][0-9]*))?\z') {
        throw '不是受支持的 RedTick Launcher 发行版。'
    }
    $channel = if ($Matches.ContainsKey(2)) {$Matches[2]} else {'stable'}
    $build = if ($Matches.ContainsKey(3)) {[long]$Matches[3]} else {0L}
    $order = @{alpha=0;beta=1;rc=2;stable=3}
    return [pscustomobject]@{Version=$meta.ProductVersion; Core=[Version]$Matches[1]; Channel=$channel; Rank=$order[$channel]; Build=$build}
}
function Assert-NoGame([string]$Data) {
    $roots = @($Data)
    $location = Join-Path $Data 'game-location.json'
    if (Test-Path -LiteralPath $location) {
        Assert-LocalPath $location $false
        if ((Get-Item -LiteralPath $location).Length -gt 16384) {throw '请先检查自定义目录登记文件。'}
        $cfg = Get-Content -LiteralPath $location -Encoding UTF8 -Raw | ConvertFrom-Json
        if ($cfg.version -ne 1 -or $cfg.path -notmatch '^[A-Za-z]:\\[^:]*$') {throw '请先检查自定义目录登记文件。'}
        # Never open a path supplied by configuration. Only compare executable paths.
        $roots += [IO.Path]::GetFullPath($cfg.path)
    }
    foreach ($p in (Get-Process -Name java,javaw -ErrorAction SilentlyContinue)) {
        if (!$p.Path) {throw '无法确认 Java 进程归属，请先退出游戏。'}
        foreach ($root in $roots) {
            # Cover all managed Java folders, including redtick-jre-8/-17/-21.
            if ($p.Path.StartsWith($root.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)) {
                throw '游戏仍在运行。请正常退出游戏后再试。'
            }
        }
    }
}
$exe = Join-Path $PSScriptRoot 'RedTick.exe'
$marker = Join-Path $PSScriptRoot 'RTL.portable'
$source = (Resolve-Path -LiteralPath $File).ProviderPath
Assert-LocalPath $marker $false
Assert-LocalPath $exe $false
Assert-LocalPath $source $false
if ((Get-Item -LiteralPath $marker).Length -ne 9 -or [IO.File]::ReadAllText($marker) -cne 'RedTick-1' -or
    (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'Uninstall.exe'))) {throw '此脚本只适用于独立便携包。'}
$before = Read-ProgramVersion $exe
if ((Get-FileHash -LiteralPath $source).Hash -ne $TrustedSha256) {throw '候选程序摘要不匹配，已停止。'}
$next = Read-ProgramVersion $source
$backups = Join-Path $PSScriptRoot 'backups'
$folder = Join-Path $backups 'program'
if ($Rollback) {
    if ([IO.Path]::GetDirectoryName($source) -ne $folder) { throw '只能从本目录内的程序备份回退。' }
} else {
    if ($before.Channel -ne $next.Channel -and !$AllowChannelChange) {throw '切换测试或稳定渠道必须明确指定 -AllowChannelChange。'}
    if ($next.Core -lt $before.Core -or ($next.Core -eq $before.Core -and (
        $next.Rank -lt $before.Rank -or ($next.Rank -eq $before.Rank -and $next.Build -le $before.Build)))) {
        throw '没有更高版本。回退请使用本地备份。'
    }
}
if (!$PSCmdlet.ShouldProcess($exe, "确认已备份且游戏已退出，替换 $($before.Version) → $($next.Version)")) {return}
$data = Join-Path $PSScriptRoot 'data'
foreach ($path in $data,$backups,$folder) {
    if (!(Test-Path -LiteralPath $path)) {[IO.Directory]::CreateDirectory($path) | Out-Null}
    Assert-LocalPath $path $true
}
$lockFile = Join-Path $data 'launcher.lock'
if (Test-Path -LiteralPath $lockFile) { Assert-LocalPath $lockFile $false }
try {
    $lock = [IO.File]::Open($lockFile,'OpenOrCreate','ReadWrite','None')
} catch { throw '无法独占程序目录。请先退出启动器、游戏和其他更新任务。' }
try {
    Assert-NoGame $data
    $oldHash = (Get-FileHash -LiteralPath $exe).Hash
    if ((Read-ProgramVersion $exe).Version -ne $before.Version) { throw '当前版本已变化，请重新检查。' }
    $id = [Guid]::NewGuid().ToString('N')
    $backup = Join-Path $folder ("RedTick-v$($before.Version)-$id.exe")
    $pending = Join-Path $folder "$id.pending"
    [IO.File]::Copy($source,$pending,$false)
    Assert-LocalPath $pending $false
    if ((Get-FileHash -LiteralPath $pending).Hash -ne $TrustedSha256 -or
        (Read-ProgramVersion $pending).Version -cne $next.Version) {throw '写入校验失败，原程序保留。'}
    Write-Host "回退时使用 $backup"
    Write-Host "原程序 SHA-256  $oldHash"
    [IO.File]::Replace($pending,$exe,$backup)
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $TrustedSha256 -or (Get-FileHash -LiteralPath $backup).Hash -ne $oldHash) {
        throw '替换后校验异常。不要运行程序，请使用更新前的独立备份。'
    }
    Write-Host "程序已切换到 $($next.Version)。未迁移游戏和配置。"
} finally { $lock.Dispose() }
