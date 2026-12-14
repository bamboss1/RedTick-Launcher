import {tr} from "./locale"
import { Download } from "lucide-react"
import { transferRatio, statusText, type Transfer } from "./Downloads"
import { pending, taskRatio, type Task } from "./Tasks"

type IndicatorProps={active:Task[];transfer:Transfer;open:()=>void}
type Segment={name:string;ratio?:number}

export function downloadSummary(active:Task[],transfer:Transfer){
  const {task,runtime}=transfer
  const tasks=new Map<string,Segment>()
  // InstallCenter mirrors the current transfer in JobList. Its report may be
  // one render behind, especially when the stage changes or a retry starts.
  const mirror=task.id?"install-"+task.id:undefined
  for(const job of active){
    if(pending(job)&&job.id!==mirror)tasks.set(job.id,{name:job.name,ratio:taskRatio(job)})
  }
  if(runtime?.busy){
    tasks.set("runtime",{name:(runtime.busy==="install"?tr("安装"):tr("校验"))+" Java "+(runtime.major??25)})
  }else if(task.phase==="running"){
    const stage=task.stage?statusText(task):tr("校验游戏文件")
    const name=[task.target||task.version,stage].filter(Boolean).join(" ")
    tasks.set(mirror??"repair",{name,ratio:transferRatio(task)})
  }
  const count=tasks.size
  if(!count)return null
  // Average complete stage ratios, never add file counts to byte counts.
  // Even one missing denominator makes the combined progress indeterminate.
  const stages=[...tasks.values()]
  let ratio:number|undefined=0
  for(const stage of stages){
    if(stage.ratio==null){ratio=undefined;break}
    ratio+=stage.ratio
  }
  if(ratio!=null)ratio/=count
  const subject=count===1?stages[0].name:count+tr(" 项任务")
  const progress=ratio==null?tr("处理中"):(count===1?tr("当前阶段"):tr("各任务当前阶段平均进度"))+" "+Math.floor(ratio*100+1e-9)+"%"
  return {count,ratio,label:tr("下载任务，")+subject+"，"+progress}
}

export function DownloadIndicator({active,transfer,open}:IndicatorProps){
  const summary=downloadSummary(active,transfer)
  if(!summary)return null
  const {ratio,label}=summary
  return <button type="button" className="rt-download-indicator" onClick={open}
    title={tr(label)} aria-label={tr(label)} aria-haspopup="dialog">
    <svg className={"rt-download-ring"+(ratio==null?" is-pending":"")} viewBox="0 0 28 28" aria-hidden="true">
      <circle cx="14" cy="14" r="13"/>
      <circle cx="14" cy="14" r="13" pathLength="100"
        strokeDasharray={ratio==null?undefined:"100"} strokeDashoffset={ratio==null?undefined:100*(1-ratio)}/>
    </svg>
    <Download aria-hidden="true"/>
  </button>
}
