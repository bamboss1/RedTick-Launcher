#Requires -Version 7.3
[CmdletBinding()]
param(
    [switch]$PackageOnly,
    [ValidatePattern('^[a-fA-F0-9]{64}\z')][string]$ExpectedSha256,
    [switch]$PortableOnly,
    [string]$Tag = ''
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-StrictMode -Version Latest
if (!$IsWindows -or ![Environment]::Is64BitProcess) {throw 'Use x64 PowerShell on Windows.'}
$repo = Split-Path -Parent $PSScriptRoot
$app = Join-Path $repo 'app'
$tools = Join-Path $repo '.tools'

function Get-ReleaseVersion {
    $pkg = Get-Content -Raw -LiteralPath "$app/package.json" | ConvertFrom-Json
    $version = $pkg.version
    $lock = Get-Content -Raw -LiteralPath "$app/package-lock.json" | ConvertFrom-Json -AsHashtable
    $tauri = Get-Content -Raw -LiteralPath "$app/src-tauri/tauri.conf.json" | ConvertFrom-Json
    $rust = Get-Content -Raw -LiteralPath "$app/src-tauri/Cargo.toml"
    $cargoLock = Get-Content -Raw -LiteralPath "$app/src-tauri/Cargo.lock"
    if ($version -cnotmatch '^((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))(?:-(?:alpha|beta|rc)\.(?:0|[1-9][0-9]*))?\z') {
        throw "Expected x.y.z, x.y.z-alpha.n, x.y.z-beta.n or x.y.z-rc.n, got $version"
    }
    $cratePattern = '(?m)^name = "redtick-launcher"\r?\nversion = "' + [regex]::Escape($version) + '"\r?$'
    if ($lock.version -cne $version -or $lock.packages[''].version -cne $version -or
        $tauri.version -cne $version -or $tauri.productName -cne 'RedTick Launcher' -or
        $rust -cnotmatch $cratePattern -or $cargoLock -cnotmatch $cratePattern -or
        ($Tag -and $Tag -cne "v$version")) { throw 'Release version mismatch in npm, Tauri, Cargo or Git tag.' }
    return $version
}

function New-InstallerBanner([string]$work) {
    # Paint the application icon onto the native wizard's left panel.
    Add-Type -AssemblyName System.Drawing
    $panel=[Drawing.Bitmap]::new(164,314,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $graphics=[Drawing.Graphics]::FromImage($panel)
    $icon=[Drawing.Icon]::new("$work/icon.ico",64,64)
    try {
        $graphics.Clear([Drawing.Color]::FromArgb(28,28,28))
        $graphics.DrawIcon($icon,[Drawing.Rectangle]::new(50,125,64,64))
        $panel.Save("$work/banner.bmp",[Drawing.Imaging.ImageFormat]::Bmp)
    } finally {
        $icon.Dispose()
        $graphics.Dispose()
        $panel.Dispose()
    }
}

function Get-ReleaseCompiler([string]$work) {
    # Use a freshly expanded compiler on each build. Never trust a cached executable.
    $pin = 'BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8'
    $url = 'https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.13/nsis-3.13.zip'
    $cache = [IO.Directory]::CreateDirectory("$tools/packaging").FullName
    $archive = Join-Path $cache 'nsis-3.13.zip'
    if (![IO.File]::Exists($archive)) {
        $temp = Join-Path $work 'download.zip'
        Invoke-WebRequest -Uri $url -OutFile $temp -MaximumRetryCount 2
        if ((Get-FileHash -LiteralPath $temp).Hash -cne $pin) { throw 'Downloaded NSIS hash mismatch.' }
        [IO.File]::Move($temp,$archive)
    }
    $zip = [IO.File]::Open($archive,'Open','Read','Read')
    try {
        if ((Get-FileHash -InputStream $zip).Hash -cne $pin) {throw 'NSIS hash mismatch. Quarantine .tools/packaging/nsis-3.13.zip.'}
        [IO.Compression.ZipFile]::ExtractToDirectory($archive,$work)
    } finally {$zip.Dispose()}
    return Join-Path $work 'nsis-3.13/makensis.exe'
}

function Test-ReleaseArchive([string]$file, [string]$stage, [string[]]$entries) {
    $archive = [IO.Compression.ZipFile]::OpenRead($file)
    try {
        if ($archive.Entries.Count -ne $entries.Count) {throw 'Unexpected archive size.'}
        foreach ($item in $entries) {
            $stream = $archive.GetEntry("RTL/$item").Open()
            try {
                if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash -LiteralPath "$stage/$item").Hash) {
                    throw "ZIP file hash mismatch for $item"
                }
            } finally {$stream.Dispose()}
        }
    } finally {$archive.Dispose()}
}

$version = Get-ReleaseVersion
if ($PackageOnly -and !$ExpectedSha256) {throw 'Provide -ExpectedSha256 for the independently built distribution executable.'}
# Preview packages never upgrade installed copies or ship an in-place updater.
if ($version -match '^0\.[56]\.0-alpha\.') { $PortableOnly=$true }
$stem = "RedTick-v$version-Windows-x64"
$final = Join-Path $tools "releases/v$version"
if (Test-Path -LiteralPath $final) {throw "$final already exists. Keep a separate copy before rebuilding."}
if (!$PackageOnly) {
    Push-Location -LiteralPath $app
    try {
        . "$app/tools.ps1"
        npm.cmd ci --ignore-scripts
        npm.cmd ci --prefix lint --ignore-scripts
        npm.cmd run lint
        npm.cmd run build:release
        npm.cmd test
        $arguments = @('--locked','--features','custom-protocol','--manifest-path','src-tauri/Cargo.toml')
        cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
        cargo clippy @arguments --all-targets --no-deps -- -D warnings
        cargo test @arguments -- --test-threads=1
        cargo build @arguments --release
        node.exe ../scripts/notices.mjs --check
    } finally {Pop-Location}
}

$binary = "$app/src-tauri/target/release/redtick-launcher.exe"
$digest = (Get-FileHash -LiteralPath $binary).Hash
if ($ExpectedSha256 -and $ExpectedSha256 -ne $digest) {throw 'Distribution SHA-256 mismatch.'}
Push-Location -LiteralPath $app
try {
    . "$app/tools.ps1"
    node.exe scripts/verify-bundle.mjs
    & "$PSScriptRoot/Assert-EmbeddedFrontend.ps1" -Program $binary -Dist "$app/dist"
} finally {Pop-Location}
$info = [Diagnostics.FileVersionInfo]::GetVersionInfo($binary)
if ($info.ProductVersion -cne $version -or $info.ProductName -cne 'RedTick Launcher') {
    throw "Unexpected build $($info.ProductName) $($info.ProductVersion)"
}
$pe = [IO.BinaryReader]::new([IO.File]::OpenRead($binary))
try {
    $pe.BaseStream.Position = 60
    $pe.BaseStream.Position = $pe.ReadUInt32()
    if ($pe.ReadUInt32() -ne 0x4550 -or $pe.ReadUInt16() -ne 0x8664) {throw 'Expected a Windows AMD64 PE image.'}
} finally {$pe.Dispose()}

$work = Join-Path $tools ('tmp/pack-' + [Guid]::NewGuid().ToString('N'))
$stage = Join-Path $work 'RTL'
$output = Join-Path $work 'artifacts'
foreach ($path in "$stage/docs",$output,"$tools/releases") { [IO.Directory]::CreateDirectory($path) | Out-Null }
if (!$PortableOnly) { $compiler = Get-ReleaseCompiler $work }
$inputs = [ordered]@{
    'RedTick.exe' = $binary
    'README.txt' = "$PSScriptRoot/installer/README.txt"
    'Update-RedTick.ps1' = "$PSScriptRoot/Update-RedTick.ps1"
    'LICENSE' = "$repo/LICENSE"
    'docs/LICENSES.md' = "$repo/docs/LICENSES.md"
    'docs/THIRD_PARTY.md' = "$repo/docs/THIRD_PARTY.md"
    'docs/HELP.md' = "$repo/docs/HELP.md"
    'docs/PRIVACY.md' = "$repo/docs/PRIVACY.md"
}
if ($PortableOnly) {
    $inputs.Remove('Update-RedTick.ps1')
    if ($version -match '^0\.[56]\.0-alpha\.') {
        $inputs['README.txt'] = "$PSScriptRoot/installer/TEST-PACK.txt"
    }
}
foreach ($file in $inputs.Keys) {
    $source = Get-Item -LiteralPath $inputs[$file] -Force
    if (($source.Attributes -band [IO.FileAttributes]::ReparsePoint) -or $source.Length -le 0) { throw "Invalid input $file" }
    [IO.File]::Copy($source.FullName,"$stage/$file")
}
if ((Get-FileHash -LiteralPath "$stage/RedTick.exe").Hash -ne $digest) {throw 'Program changed while staging.'}
[IO.File]::WriteAllText("$stage/RTL.portable",'RedTick-1',[Text.Encoding]::ASCII)
$archive = "$output/$stem-Portable.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$archive,'Optimal',$true)
Test-ReleaseArchive $archive $stage (@($inputs.Keys) + 'RTL.portable')
$artifacts = @("$stem-Portable.zip","RTL/RedTick.exe")
if (!$PortableOnly) {
[IO.File]::Copy("$PSScriptRoot/installer/RedTick.nsi","$work/RedTick.nsi")
[IO.File]::Copy("$app/src-tauri/icons/icon.ico","$work/icon.ico")
New-InstallerBanner $work
& $compiler /V2 /WX "/DVERSION=$version" "/DNUMERIC=$($version.Split('-')[0]).0" "$work/RedTick.nsi"
$artifacts += "$stem-Setup.exe"
}
$sums = foreach ($entry in $artifacts) {
    $path = if ($entry.StartsWith('RTL/')) { "$work/$entry" } else { "$output/$entry" }
    (Get-FileHash -LiteralPath $path).Hash + '  ' + $entry
}
[IO.File]::WriteAllLines("$output/SHA256SUMS.txt",[string[]]$sums,[Text.Encoding]::ASCII)
[IO.Directory]::Move($output,$final)
Write-Host "Verified archive and packaged $final"
$sums
