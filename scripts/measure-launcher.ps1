#Requires -Version 7.3
# Local isolated release benchmark. Never attaches to, stops or moves a user's build.
[CmdletBinding()]
param([string]$Executable="app/src-tauri/target/release/redtick-launcher.exe",
      [switch]$MinimizeDuringIdle,[ValidateRange(1,60)][int]$Cycles=4,[ValidateRange(0,86400)][int]$IdleSeconds=180)
$ErrorActionPreference='Stop'
$base=Split-Path $PSScriptRoot -Parent
$src=Get-Item -LiteralPath (Join-Path $base $Executable)
if($MinimizeDuringIdle -and !('RTLMeasurement' -as [type])){
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class RTLMeasurement {
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr target, int mode);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr target);
}
'@
}
$id=[guid]::NewGuid().ToString('N')
$work=Join-Path $base ".tools/tmp/measure-$id"
$reports=Join-Path $base ".tools/logs/quality"
[void][io.directory]::CreateDirectory($reports)
$log=Join-Path $reports "process-$id.csv"
$dir=Join-Path $work '测试 RTL (初回)'
[void][io.directory]::CreateDirectory($dir)
[io.file]::Copy($src.FullName,"$dir\RedTick.exe",$false)
[io.file]::WriteAllText("$dir\RTL.portable","RedTick-1")
Write-Output "Output $log"
function Measure-Tree([int]$RootId,[double]$At){
    $known=[Collections.Generic.HashSet[int]]::new()
    [void]$known.Add($RootId)
    $rows=Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe' OR Name='RedTick.exe'" -Property ProcessId,ParentProcessId
    do{
        $new=$false
        foreach($child in $rows){
            if($known.Contains($child.ParentProcessId) -and $known.Add($child.ProcessId)){$new=$true}
        }
    }while($new)
    $processes=@(Get-Process -Id ([int[]]$known) -ErrorAction SilentlyContinue)
    $top=Get-Process -Id $RootId
    $sample=[ordered]@{Cycle=$cycle;WindowMs=$ms;Age=[math]::Round($At,2);Processes=$processes.Length;
        MainWS=[math]::Round($top.WorkingSet64/1MB,1);
        TreeWS=[math]::Round(($processes|Measure-Object WorkingSet64 -Sum).Sum/1MB,1);
        PrivateMiB=[math]::Round(($processes|Measure-Object PrivateMemorySize64 -Sum).Sum/1MB,1);
        CpuSec=[math]::Round(($processes|Measure-Object CPU -Sum).Sum,3);
        Responding=$top.Responding}
    [pscustomobject]$sample|Export-Csv -LiteralPath $log -Append
    Write-Output ($sample|ConvertTo-Json -Compress)
}
for($cycle=1;$cycle -le $Cycles;$cycle++){
    $watch=[Diagnostics.Stopwatch]::StartNew()
    $proc=Start-Process -WindowStyle Hidden -FilePath "$dir\RedTick.exe" -WorkingDirectory $work -PassThru
    do{
        Start-Sleep -Milliseconds 25
        $proc.Refresh()
        if($proc.HasExited -or $watch.Elapsed.TotalSeconds -gt 30){throw "No responsive window"}
    }until($proc.MainWindowTitle -ceq 'RedTick Launcher' -and $proc.Responding)
    $ms=$watch.ElapsedMilliseconds
    Start-Sleep -Seconds 3
    $profiles="$dir\data\.minecraft\profiles.json"
    if(!(Test-Path -LiteralPath $profiles) -or !(Test-Path -LiteralPath "$dir\data\webview")){throw "Missing portable data"}
    if((Get-Content "$dir\logs\launcher.log" -Raw) -match 'ERROR '){throw "Application error in fixture"}
    if($cycle -eq 1){
        $hash=(Get-FileHash -LiteralPath $profiles).Hash
        [io.file]::WriteAllText("$dir\data\.minecraft\marker.test",$id)
    }elseif((Get-FileHash -LiteralPath $profiles).Hash -ne $hash -or [io.file]::ReadAllText("$dir\data\.minecraft\marker.test") -ne $id){throw 'Data changed across move'}
    Measure-Tree $proc.Id $watch.Elapsed.TotalSeconds
    if($cycle -eq $Cycles){
        if($MinimizeDuringIdle){
            $proc.Refresh()
            if($proc.HasExited){throw "Test exited before idle sample ($($proc.ExitCode))"}
            $handle=$proc.MainWindowHandle
            if(!$handle){throw "No test window to minimize"}
            [void][RTLMeasurement]::ShowWindowAsync($handle,7)
            Start-Sleep -Milliseconds 500
            if(![RTLMeasurement]::IsIconic($handle)){throw "Test window did not minimize"}
            Write-Output "Idle samples with test window minimized"
        }
        $start=$watch.Elapsed.TotalSeconds
        while($watch.Elapsed.TotalSeconds -lt ($start+$IdleSeconds)){
            $sampleDelay=[math]::Min(15,[math]::Max(1,$start+$IdleSeconds-$watch.Elapsed.TotalSeconds))
            if($proc.WaitForExit([int]($sampleDelay*1000))){throw "Test exited before scheduled close, code $($proc.ExitCode) after $($watch.Elapsed.TotalSeconds) s"}
            if($MinimizeDuringIdle -and ![RTLMeasurement]::IsIconic($handle)){throw "Test window was restored"}
            Measure-Tree $proc.Id $watch.Elapsed.TotalSeconds
        }
    }
    if(!$proc.CloseMainWindow() -or !$proc.WaitForExit(20000) -or $proc.ExitCode -ne 0){throw "The test copy did not exit normally"}
    $proc.Dispose()
    Start-Sleep -Seconds 2
    if($cycle -eq 1){
        $next=Join-Path $work '已移动 RTL (日本語) 测试'
        if(!(Split-Path $dir -Parent).Equals($work) -or (Get-Item -LiteralPath $dir).LinkType){throw 'Unexpected fixture directory'}
        # WebView2 utility processes sometimes hold a handle after the UI exits.
        for($attempt=0;;$attempt++){
            if((Split-Path $next -Parent) -ne $work -or (Get-Item -LiteralPath $dir).LinkType){throw "Non-local move"}
            try{[io.directory]::Move($dir,$next); break}
            catch [IO.IOException],[UnauthorizedAccessException] {
                if($attempt -ge 20){throw}
                Start-Sleep -Seconds 1
            }
        }
        $dir=$next
    }
}
$size=(Get-ChildItem "$dir\data" -File -Recurse -Force|Measure-Object Length -Sum).Sum
Write-Output "Data bytes: $size"
Write-Output "Logical processors: $([Environment]::ProcessorCount)"
