# Requires the project's own verified Java and pinned cache. No instances,
# settings, login data, existing worlds or other launchers are inputs.
[CmdletBinding()]
param([switch]$Online,[switch]$Release)
$ErrorActionPreference="Stop"
$root=Split-Path $PSScriptRoot -Parent
Push-Location (Join-Path $root "app")
try{
    . .\tools.ps1
    $src=Join-Path $root ".tools"
    $id="qa-seed-"+[guid]::NewGuid().ToString("N")
    $seed=Join-Path $src "tmp\$id"
    [void][IO.Directory]::CreateDirectory($seed)
    function Copy-TestPayload([string]$from,[string]$to){
        $info=Get-Item -Force -LiteralPath $from
        if($info.Attributes -band [IO.FileAttributes]::ReparsePoint -or $info.LinkType){throw "Unexpected linked input"}
        if($info.PSIsContainer){
            [void][IO.Directory]::CreateDirectory($to)
            foreach($child in Get-ChildItem -Force -LiteralPath $from){
                Copy-TestPayload $child.FullName (Join-Path $to $child.Name)
            }
        }else{[IO.File]::Copy($from,$to,$false)}
    }
    foreach($path in @($src,"$src\redtick-lab","$src\tmp")){
        if((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Linked directory"}
    }
    foreach($item in "redtick-jre","temurin25.zip","redtick-lab\fabric","redtick-lab\assets"){
        Copy-TestPayload (Join-Path $src $item) (Join-Path $seed $item)
    }
    foreach($file in Get-ChildItem -File -LiteralPath "$src\redtick-lab"){
        if($file.Name -match '^([0-9a-f]{40}\.jar|version(-26\.4)?\.json|verified-26\.4)$'){
            Copy-TestPayload $file.FullName (Join-Path $seed "redtick-lab\$($file.Name)")
        }
    }
    [IO.File]::WriteAllText("$seed\.fixture","RedTick tests")
    $env:REDTICK_TEST_SEED=$id
    Write-Output $id
    $flags=@("test","--locked","--offline","--manifest-path","src-tauri/Cargo.toml","--features","custom-protocol")
    if($Release){$flags+="--release"}
    $flags+=@("--","--test-threads=1","--ignored","--nocapture")
    # This seed only carries the 26.x client, Fabric and Java 25. Never fetch
    # other versions or run network tests in the offline lane.
    $flags+=@("--skip","historical_","--skip","full_loader_preparation","--skip","forge::tests::","--skip","runtime::tests::all_runtimes")
    if(!$Online){$flags+=@("lab::tests::","game::tests::","settings::tests::","runtime::tests::install_from_cache")}
    & cargo @flags
    if($LASTEXITCODE){throw "Integration tests failed. Inspect each failure before publishing."}
}finally{
    Remove-Item Env:\REDTICK_TEST_SEED -ErrorAction SilentlyContinue
    Pop-Location
}
