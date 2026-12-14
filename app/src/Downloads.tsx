import {tr} from "./locale"
import { useCallback, useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Check, Pause, RefreshCw, ShieldCheck, X } from "lucide-react"
import { loaders, type Catalogue, type Profile } from "./Profiles"
import "./downloads.css"

type Phase="idle"|"running"|"complete"|"paused"|"failed"|"cancelled"
type Stage="java"|"game"|"loader"|"pack"|"publish"
type Progress={phase:Phase;version?:string;receiving?:number;remaining?:number|null;processing?:boolean;done:number;total:number;bytes:number;downloaded:number;message:string}
type Job={stage:Stage;id:string;active:boolean;done:number;total:number;bytes:number;cancelling:boolean}
type Loader=Profile["loader"]|null
type Status=Progress & {target?:string;id?:string;stage?:Stage;speed?:number;loader?:Loader}
type RuntimeStatus={state:""|"ready"|"changed"|"missing";busy:""|"check"|"install";error:string;major?:number}
type RecordPhase=Exclude<Phase,"idle">|"interrupted"|"blocked"
type DownloadRecord={key:string;phase:RecordPhase;version:string;loader:Loader;profile:Profile|null;pack:boolean;message:string}
type CheckStatus={kind:"game";task:Status}|{kind:"java";runtime:RuntimeStatus}
const initialRuntime:RuntimeStatus={state:"",busy:"",error:""}
export const phases={idle:"待校验",running:"正在处理",complete:"校验通过",paused:"已暂停",failed:"未完成",cancelled:"已取消"}
const historyLabels:Record<RecordPhase,string>={...phases,complete:"已完成",failed:"失败",interrupted:"已中断",blocked:"需核对"}
export const size=(n:number)=>n>=1048576?(n/1048576).toFixed(1)+" MiB":n>=1024?Math.round(n/1024)+" KiB":Math.round(n)+" B"
export function progressRatio({done,total}:{done?:number;total?:number}){
  if(done==null||total==null||!Number.isSafeInteger(done)||!Number.isSafeInteger(total)||
    total<=0||done<0||done>total)return undefined
  return done/total
}
export const transferRatio=(task:Status)=>task.stage==="java"||task.stage==="publish"?undefined:progressRatio(task)
export const percent=(task:Status)=>transferRatio(task)==null?undefined:Math.floor(100*task.done/task.total)
const empty:Status={phase:"idle",done:0,total:0,bytes:0,downloaded:0,message:""}
const stages={java:"检查或安装独立 Java",game:"校验并补齐游戏文件",loader:"校验并补齐加载器依赖",pack:"安装整合包资源",publish:"登记新实例"}

export function statusText(task:Status) {
  if(task.phase==="complete"&&task.id)return tr("安装完成")
  if(task.phase==="running"&&task.stage==="loader"&&!task.total)return tr("正在处理加载器文件")
  if(task.phase==="running"&&task.stage==="game"&&!task.id&&!task.total)return tr("准备运行环境与游戏文件")
  if(task.phase==="running"&&task.stage)return tr(stages[task.stage])
  return tr(phases[task.phase])
}

export function progressFor(base:Progress,job?:Job):Status {
  const step=job?.stage??"game"
  return {
    ...base,stage:base.processing&&step==="game"?"loader":step,phase:"running",
    done:step==="game"?base.done:step==="pack"?job!.done:0,
    total:step==="game"?base.total:step==="pack"?job!.total:0,
    remaining:step==="game"?base.remaining:null,
    downloaded:base.downloaded+(base.receiving||0)+(job?.bytes||0),
  }
}

type Active={id?:string;version?:string;target?:string;started:number;request?:"cancel"|"pause";warning?:string;loader?:Loader}
export const pollDelay=(light:boolean,hidden:boolean)=>hidden?2000:light?900:450
export function useTransfer(light=false,onCreated?:(catalogue:Catalogue)=>void,blocked=false){
  const [task,set]=useState<Status>(empty)
  const [lastCheck,remember]=useState<CheckStatus>()
  // A Java check must not erase a paused game's resume action.
  const [runtime,updateRuntime]=useState(initialRuntime)
  const runtimeBusy=useRef(false)
  const [pausing,pause]=useState(false)
  const active=useRef<Active|null>(null)
  const touched=useRef(false)
  const [legacyError,reportRecovery]=useState("")
  const [history,setHistory]=useState<DownloadRecord[]>([])
  const [historyError,reportHistory]=useState("")
  const [actionError,reportAction]=useState("")
  const generation=useRef(0)
  const managedIds=useRef(new Set<string>())
  // Preview tickets intentionally expire with the process or a new preview.
  const tickets=useRef(new Map<string,string>())
  const refresh=useCallback(async()=>{
    const seq=++generation.current
    try{
      const records=await invoke<DownloadRecord[]>("download_tasks")
      if(seq!==generation.current)return
      for(const record of records)if(record.profile)managedIds.current.add(record.key)
      setHistory(records)
      reportHistory("")
    }catch(e){if(seq===generation.current)reportHistory(String(e))}
  },[])
  const action=history.some(r=>r.message===actionError)?"":actionError
  const recoveryError=[...new Set([historyError,legacyError,action].filter(Boolean))].join(" ")
  const running=task.phase==="running"||!!runtime.busy

  useEffect(()=>{
    let alive=true
    void refresh()
    // Never resume automatically or allow a late startup reply to replace
    // an operation that the user has already begun in this session.
    void invoke<string|null>("interrupted_resources").then(version=>{
      if(!alive||touched.current||version===null)return
      const previous:Status={...empty,version,phase:"paused",
        message:tr("上次任务中断。记录只含游戏版本，继续会补齐游戏和全部 Fabric 文件，不会自动创建实例。")}
      set(previous)
      remember({kind:"game",task:previous})
    }).catch(error=>{
      if(alive&&!touched.current)reportRecovery(String(error))
    })
    return ()=>{alive=false;generation.current++}
  },[refresh])

  useEffect(()=>{
    const work=active.current
    if(!running||!work)return
    let live=true,timer:number|undefined
    async function poll(){
      if(!work||!live||work!==active.current)return
      try{
        const [base,job]=await Promise.all([
          invoke<Progress>("resource_status"),
          work.id?invoke<Job>("pack_status"):undefined
        ])
        if(!live||work!==active.current)return
        if(base.phase==="running"&&base.version===(work.version??"")&&(!work.id||job?.active&&job.id===work.id)){
          const next=progressFor(base,job)
          const elapsed=(performance.now()-work.started)/1000
          const message=work.warning||next.message
          const speed=elapsed>=1&&next.downloaded>0?Math.round(next.downloaded/elapsed):undefined
          set(old=>old.stage===next.stage&&old.done===next.done&&old.total===next.total&&
            old.downloaded===next.downloaded&&old.remaining===next.remaining&&old.message===message&&old.speed===speed?old:
            {...next,id:work.id,target:work.target,loader:work.loader,message,speed})
        }
      } catch {
        if(live&&active.current===work)set(old=>({...old,message:tr("暂时无法获取进度，正在重试。任务结果以实际完成情况为准。")}))
      }
      if(live&&active.current===work)timer=window.setTimeout(poll,pollDelay(light,document.hidden))
    }
    timer=window.setTimeout(poll,150)
    return ()=>{live=false;window.clearTimeout(timer)}
  },[running,task.id,task.version,light])

  function start(version?:string,profile?:Profile,loader?:Loader) {
    if(active.current||runtimeBusy.current)throw Error(tr("已有下载任务正在进行。"))
    touched.current=true
    const work:Active={id:profile?.id,version,target:profile?.name,loader,started:performance.now()}
    active.current=work
    reportAction("")
    updateRuntime(initialRuntime)
    set({...empty,id:work.id,target:work.target,phase:"running",version,loader,stage:version?"java":"game"})
    return work
  }
  function finish(work:Active,result:Progress){
    active.current=null
    pause(false)
    const completed={...result,id:work.id,target:work.target,loader:work.loader}
    set(completed)
    void refresh()
    if(!work.id)remember({kind:"game",task:completed})
    if(result.phase==="complete"){
      try{localStorage.setItem("rt.assets."+(result.version||"26.2"),new Date().toLocaleString("zh-CN"))}catch{/* optional history */}
    }
  }
  async function run(version?:string,loader:Loader=null){
    if(active.current||runtimeBusy.current)return
    const work=start(version,undefined,loader)
    try{
      const result=version?await invoke<Progress>("install_version",{version,loader}):await invoke<Progress>("sync_resources")
      finish(work,result)
    }catch(e){finish(work,{...empty,version,phase:"failed",message:String(e)})}
  }
  async function install(profile:Profile,ticket?:string) {
    const work=start(profile.version,profile,profile.loader)
    if(ticket)tickets.current.set(profile.id,ticket)
    try{
      const catalogue=await invoke<Catalogue>("create_installation",{profile,ticket:ticket??null})
      tickets.current.delete(profile.id)
      finish(work,{...empty,version:profile.version,phase:"complete",message:""})
      return catalogue
    }catch(e){
      const stopped=work.request&&/取消|已暂停/.test(String(e))
      const phase=stopped?work.request==="pause"?"paused":"cancelled":"failed"
      if(phase==="cancelled"||String(e).includes("预览已失效"))tickets.current.delete(profile.id)
      const message=phase==="paused"?tr("已暂停，可在下载任务中继续。"):phase==="cancelled"?tr("已取消安装。已校验的游戏文件可复用。"):String(e)
      finish(work,{...empty,version:profile.version,phase,message})
      throw message
    }
  }
  async function requestStop(cancel:boolean){
    const current=active.current
    if(!current||current.id!==task.id||current.loader!==task.loader||(current.version||"")!==(task.version||"")||current.request||task.stage==="publish")return
    current.request=cancel?"cancel":"pause";current.warning=undefined
    pause(true)
    try{
      if(current.version)await invoke("interrupt_download",{id:current.id??null,version:current.version,loader:current.loader??null,cancel})
      else await invoke("pause_resources")
    }catch(e){
      if(active.current===current){
        current.request=undefined;pause(false)
        const message=tr("暂时无法停止任务，请稍后再试。")+String(e)
        current.warning=message
        set(old=>({...old,message}))
      }
    }
  }
  async function forget(record:DownloadRecord){
    try{
      await invoke("forget_download",{key:record.key})
      if(record.profile)tickets.current.delete(record.profile.id)
      if(!record.profile&&task.phase!=="running"&&task.version===record.version&&task.loader===record.loader)set(empty)
      if(!record.profile&&lastCheck?.kind==="game"&&lastCheck.task.version===record.version&&lastCheck.task.loader===record.loader)remember(undefined)
      reportAction("")
      await refresh()
    }catch(e){reportAction(String(e))}
  }
  function canResume(record:DownloadRecord){
    return ["interrupted","paused","failed"].includes(record.phase)&&
      (!record.pack||!!(record.profile&&tickets.current.has(record.profile.id)))
  }
  async function resume(record:DownloadRecord){
    if(blocked||active.current||runtimeBusy.current||!canResume(record))return
    if(!record.profile)return run(record.version,record.loader)
    try{
      const result=await install(record.profile,record.pack?tickets.current.get(record.profile.id):undefined)
      onCreated?.(result)
    }catch(e){
      if(!/取消|已暂停/.test(String(e)))reportAction(String(e))
    }
  }
  async function checkRuntime(major:number){
    if(active.current||runtimeBusy.current)return
    touched.current=true
    const previous=runtime.major===major?runtime:{...initialRuntime,major}
    const install=previous.state==="missing"
    runtimeBusy.current=true
    // The title bar counts standalone Java checks separately from saved jobs.
    if(task.id)set(lastCheck?.kind==="game"?lastCheck.task:empty)
    updateRuntime({...previous,busy:install?"install":"check",error:""})
    let result:RuntimeStatus
    try{
      const state=await invoke<RuntimeStatus["state"]>("runtime_check",{install,major})
      result={state,busy:"",error:"",major}
    }catch(e){
      result={...previous,busy:"",error:String(e)}
    }finally{runtimeBusy.current=false}
    updateRuntime(result)
    remember({kind:"java",runtime:result})
  }
  const manages=(id:string)=>managedIds.current.has(id)||task.phase==="running"&&id==="install-"+task.id
  return {task,running,run,install,stop:()=>requestStop(true),pauseTask:()=>requestStop(false),
    pausing,runtime,checkRuntime,lastCheck,recoveryError,history,resume,canResume,forget,manages,blocked}
}

export type Transfer=ReturnType<typeof useTransfer>

export function TransferSummary({transfer,statusOnly=false}:{transfer:Transfer;statusOnly?:boolean}) {
  const {task,stop,pausing,run}=transfer
  const running=task.phase==="running"
  const value=percent(task)
  const label=statusText(task)
  const subject=task.target||(!task.id&&(!running||!task.stage)?tr("游戏文件"):"")
  return <section className="rt-download-summary" role="status">
    <div className="row">
      <div className="grow"><b>{[subject,task.version||"26.2",task.loader?tr(loaders[task.loader]):task.loader===null?tr("全部 Fabric"):"",tr(label)].filter(Boolean).join(" ")}</b>
        {value!=null&&<p>{task.done.toLocaleString()} / {task.total.toLocaleString()} {tr("项")}　{value}%</p>}
      </div>
      {task.phase==="complete"&&<Check aria-label={tr("完成")}/>}
      {running&&task.stage!=="publish"&&<div className="rt-task-actions">
        <button type="button" className="soft" disabled={pausing} onClick={transfer.pauseTask}>
          <Pause/>{pausing?tr("正在停止…"):tr("暂停")}
        </button>
        {task.version&&<button type="button" className="ghost" disabled={pausing} onClick={stop}><X/>{tr("取消")}</button>}
      </div>}
      {!statusOnly&&!task.id&&(task.phase==="paused"||task.phase==="failed")&&<button disabled={transfer.running} onClick={()=>run(task.version,task.loader)}><RefreshCw/>{tr("继续校验")}</button>}
    </div>
    {running&&<progress value={transferRatio(task)} max="1" aria-label={tr("当前阶段进度")}/>}
    {running&&pausing&&<p>{tr("正在等待当前步骤安全停止，已校验的游戏文件会保留。")}</p>}
    {running&&task.remaining!=null&&task.remaining>0&&<p>{tr("待处理")} {size(task.remaining)}{tr("，含本地校验")}</p>}
    {task.downloaded>0&&<small className="muted">{tr("已下载")} {size(task.downloaded)}{running&&!!task.speed&&tr("　平均 ")+size(task.speed)+"/s"}</small>}
    {task.message&&task.message!==label&&<p role={task.phase==="failed"?"alert":"status"}>{tr(task.message)}</p>}
  </section>
}

function currentCheck({task,runtime,lastCheck}:Transfer):CheckStatus|undefined{
  if(runtime?.busy)return {kind:"java",runtime}
  if(task.id)return lastCheck
  if(task.phase==="running")return {kind:"game",task}
  if(runtime?.error||runtime?.state)return {kind:"java",runtime}
  return task.phase==="idle"?lastCheck:{kind:"game",task}
}

const activeInstall=({task}:Transfer)=>!!task.id&&task.phase==="running"
export const hasTransferStatus=(transfer:Transfer)=>!!(currentCheck(transfer)||activeInstall(transfer)||transfer.history?.length||transfer.recoveryError)

function sameTarget(record:DownloadRecord,task:Status){
  return record.profile?record.profile.id===task.id:
    !task.id&&record.version===task.version&&record.loader===task.loader
}

function HistoryRow({record,transfer}:{record:DownloadRecord;transfer:Transfer}){
  const {profile,version,loader,message,phase,pack}=record
  const retry=transfer.canResume(record)
  const label=profile?profile.name:tr("游戏文件")
  const detail=[pack?tr("整合包"):"",version,loader?loaders[loader]:tr("全部 Fabric")].filter(Boolean).join(" ")
  const paused=phase==="paused"||phase==="interrupted"
  return <section className="rt-task-history">
    <div className="row"><b className="grow">{tr(label)}</b><small>{tr(historyLabels[phase])}</small></div>
    <p>{tr(detail)}</p>
    {message&&<p role={phase==="failed"||phase==="blocked"?"alert":undefined}>{tr(message)}</p>}
    {pack&&!retry&&(paused||phase==="failed")&&<p>{tr("整合包预览已失效。请重新预览并确认文件清单后安装。")}</p>}
    <div className="rt-task-actions">
      {retry&&<button type="button" className="soft" disabled={transfer.running||transfer.blocked}
        onClick={()=>transfer.resume(record)}>{paused?tr("继续"):tr("重试")}{profile?tr("安装"):tr("校验")}</button>}
      <button type="button" className="ghost" disabled={phase==="running"}
        title={tr("仅移除这条任务记录，保留已下载的文件和实例。")} onClick={()=>transfer.forget(record)}>{tr("移除记录")}</button>
    </div>
  </section>
}

// Only resume the exact recorded operation. New checks still live in the repair dialog.
export function TransferStatus({transfer}:{transfer:Transfer}){
  const check=currentCheck(transfer)
  const records=(transfer.history??[]).filter(r=>!(transfer.task.phase==="running"&&sameTarget(r,transfer.task)))
  const show=check?.kind==="game"&&!records.some(r=>sameTarget(r,check.task))
  if(!hasTransferStatus(transfer))return null
  return <div className="rt-check-status">
    {transfer.recoveryError&&<p role="alert">{tr(transfer.recoveryError)}</p>}
    {transfer.blocked&&records.some(transfer.canResume)&&<p>{tr("游戏运行或实例切换期间暂不能继续任务。")}</p>}
    {activeInstall(transfer)&&<TransferSummary transfer={transfer} statusOnly/>}
    {check?.kind==="java"&&<RuntimePanel transfer={{...transfer,runtime:check.runtime}} statusOnly/>}
    {show&&<TransferSummary transfer={{...transfer,task:check.task}} statusOnly/>}
    {records.map(record=><HistoryRow key={record.key} record={record} transfer={transfer}/>)}
  </div>
}

export function Downloads({transfer,version="26.2",loader}:{transfer:Transfer;version?:string;loader?:Profile["loader"]}){
  const {task,running,run,lastCheck}=transfer
  const [all,setAll]=useState(false)
  const [required,setRequired]=useState<{version:string;major?:number;error?:string}>()
  useEffect(()=>{
    if(version==="26.2")return
    let live=true
    invoke<number>("runtime_required",{version}).then(major=>{
      if(live)setRequired({version,major})
    }).catch(e=>{if(live)setRequired({version,error:String(e)})})
    return ()=>{live=false}
  },[version])
  const major=version==="26.2"?25:required?.version===version?required.major:undefined
  const fullRepair=loader&&version.startsWith("26.")&&(loader==="vanilla"||loader.startsWith("fabric"))
  const choice=fullRepair&&all?null:loader
  const previous=lastCheck?.kind==="game"?lastCheck.task:undefined
  const repair=!task.id&&task.phase!=="idle"?task:previous
  const alreadyShown=repair&&(repair.version||"26.2")===version&&repair.loader===choice&&["running","paused","failed"].includes(repair.phase)
  return <div className="rt-downloads">
    {transfer.recoveryError&&<p role="alert">{tr(transfer.recoveryError)}</p>}
    {repair&&<TransferSummary transfer={{...transfer,task:repair}}/>}
    {!alreadyShown&&<div className="row">
      <ShieldCheck/><div className="grow"><b>{tr("游戏文件")} {version} {choice?tr(loaders[choice]):""}</b></div>
      <button type="button" disabled={running} title={tr("检查独立的游戏文件与匹配的 Java，自动补齐缺失的文件。")} onClick={()=>run(version,choice)}>{tr("校验修复")}</button>
    </div>}
    {fullRepair&&<label className="checkline"><input type="checkbox" checked={all} disabled={running} onChange={e=>setAll(e.target.checked)}/>{tr("同时校验全部 Fabric 版本")}</label>}
    {required?.version===version&&required.error?<p role="alert">{tr(required.error)}</p>:<RuntimePanel transfer={transfer} major={major} pending={!major}/>}
  </div>
}
function RuntimePanel({transfer,statusOnly=false,major=transfer.runtime?.major??25,pending=false}:{transfer:Transfer;statusOnly?:boolean;major?:number;pending?:boolean}){
  const runtime=transfer.runtime??initialRuntime
  const {state,busy,error}=runtime.major&&runtime.major!==major?initialRuntime:runtime
  const messages:Record<string,string>={ready:tr("已通过完整性校验"),missing:tr("独立运行环境缺失"),changed:tr("运行环境异常，已停止使用并保留原目录")}
  const action=state==="missing"?tr("安装 Java"):tr("校验 Java")
  const progress=busy==="install"?tr("正在安装 Java…"):busy==="check"?tr("正在校验 Java…"):""
  return <div role="status">
    <div className="row"><ShieldCheck/><div className="grow"><b>{tr("独立 Java")} {pending?"":major}</b>
      {!error&&(progress||messages[state])&&<p>{tr(progress)||tr(messages[state])}</p>}</div>
    {!statusOnly&&<button type="button" disabled={transfer.running||pending} onClick={()=>transfer.checkRuntime(major)}>{error?tr("重试")+tr(action):tr(action)}</button>}</div>
    {busy&&<><progress aria-label={tr("Java 任务进度")}/><p>{tr("Java 任务暂不支持暂停。")}</p></>}
    {!statusOnly&&state==="missing"&&!busy&&<p>{tr("优先使用已校验的缓存，否则下载对应版本。不会修改系统 Java。")}</p>}
    {error&&<p role="alert">{tr(error)}</p>}
  </div>
}
