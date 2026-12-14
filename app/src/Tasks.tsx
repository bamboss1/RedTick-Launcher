import {tr} from "./locale"
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react"
import { CheckCircle2, CircleAlert, LoaderCircle, RotateCcw, X } from "lucide-react"
import { progressRatio, size } from "./Downloads"

export type Task={id:string;name:string;target:string;phase:"running"|"queued"|"verifying"|"installing"|"complete"|"failed"|"cancelled"|"paused"|"interrupted";message?:string;done?:number;total?:number;bytes?:number;remaining?:number;speed?:number;cancel?:()=>void;pause?:()=>void;retry?:()=>void;dismiss?:()=>void}
const labels={running:"下载中",queued:"排队中",verifying:"校验中",installing:"安装中",complete:"已完成",failed:"失败",cancelled:"已取消",paused:"已暂停",interrupted:"已中断"}
export const pending=(task:Task)=>!["complete","failed","cancelled","paused","interrupted"].includes(task.phase)
// Queued tasks have not started. During publication the downloaded file count
// may already equal the total but does not measure the remaining operation.
export const taskRatio=(task:Task)=>task.phase==="queued"||task.phase==="installing"?undefined:progressRatio(task)
export function mergeTask(list:Task[],task:Task){
  const next=[task,...list.filter(x=>x.id!==task.id)]
  let finished=0
  return next.filter(t=>pending(t)||(t.phase==="paused"&&t.id.startsWith("resource-"))||++finished<=12)
}
// Never serialize a community plan, preview ticket, path or callback. These
// reminders carry no authority to install, even if edited outside the app.
const historyKey="rt.resource-notices.v1"
export function resourceNotices(jobs:Task[]){
  return JSON.stringify(jobs.filter(t=>t.id.startsWith("resource-")).slice(0,16).map(t=>({
    name:t.name.slice(0,160),target:t.target.slice(0,120),phase:pending(t)||t.phase==="paused"?"interrupted":t.phase
  })))
}
export function readNotices(raw:string):Task[]{
  if(raw.length>32768)throw Error()
  const list:unknown=JSON.parse(raw)
  if(!Array.isArray(list)||list.length>16)throw Error()
  return list.map((item,index)=>{
    const {name,target,phase}=item
    if(typeof name!=="string"||name.length>160||typeof target!=="string"||target.length>120||
      !["complete","failed","cancelled","interrupted"].includes(phase))throw Error()
    return {name,target,phase,id:"resource-notice-"+index,
      message:phase==="interrupted"||phase==="failed"?tr("请核对原实例的资源列表，需要时重新预览并确认安装。"):undefined}
  })
}
export function useJobs(){
  const [initial]=useState(()=>{
    try{
      const jobs=readNotices(localStorage.getItem(historyKey)??"[]")
      return {jobs,serialized:resourceNotices(jobs),invalid:false}
    }catch{return {jobs:[],serialized:"[]",invalid:true}}
  })
  const [jobs,update]=useState<Task[]>(initial.jobs)
  const [writeError,fail]=useState(false)
  const saved=useRef(initial.serialized)
  const notices=resourceNotices(jobs)
  useEffect(()=>{
    if(initial.invalid||notices===saved.current)return
    try{
      localStorage.setItem(historyKey,notices)
      saved.current=notices
      fail(false)
    }catch{fail(true)}
  },[notices,initial.invalid])
  const onTask=useCallback((task:Task)=>update(old=>mergeTask(old,task)),[])
  const rows=jobs.map(t=>t.id.startsWith("resource-")&&!pending(t)?{
    ...t,dismiss:()=>update(old=>old.filter(job=>job.id!==t.id||pending(job)))
  }:t)
  if(initial.invalid||writeError)rows.push({id:"history-warning",name:tr("社区任务记录"),target:"",phase:"failed",
    message:initial.invalid?tr("历史记录无法读取，已保留原记录。"):tr("无法保存社区任务记录，重启后可能丢失。")})
  return {jobs:rows,onTask,active:jobs.filter(pending)}
}
export function Modal({title,close,children,drawer=false}:{title:string;close:()=>void;children:ReactNode;drawer?:boolean}){
  const ref=useRef<HTMLDialogElement>(null)
  useLayoutEffect(()=>{
    const dialog=ref.current!,source=document.activeElement
    dialog.showModal()
    return ()=>{
      dialog.close()
      if(source instanceof HTMLElement&&source.isConnected)source.focus({preventScroll:true})
    }
  },[])
  return <dialog className={drawer?"drawer":""} ref={ref} aria-label={tr(title)} onCancel={e=>{e.preventDefault();close()}} onClick={e=>{
    if(e.target!==ref.current)return
    const b=e.currentTarget.getBoundingClientRect()
    if(e.clientX<b.left||e.clientX>b.right||e.clientY<b.top||e.clientY>b.bottom)close()
  }}>
    <div className="row dialog-head"><h2 className="grow">{tr(title)}</h2><button type="button" className="ghost square" onClick={close} aria-label={tr("关闭")}><X/></button></div>
    {children}
  </dialog>
}
export function JobList({jobs}:{jobs:Task[]}){
  return <div className="job-list">{jobs.map(task=>{
    const live=pending(task)
    const ratio=taskRatio(task)
    const Icon=live?LoaderCircle:task.phase==="complete"?CheckCircle2:CircleAlert
    return <div className="job" key={task.id}>
      <div className="row"><Icon className={live?"spin":""}/><b className="grow">{task.name}</b><small>{tr(labels[task.phase])}</small>
      {live&&task.pause&&<button className="soft" onClick={task.pause}>{tr("暂停")}</button>}
      {live&&task.cancel&&<button className="ghost" onClick={task.cancel}>{tr("取消")}</button>}
      {!live&&task.retry&&<button className="soft" onClick={task.retry}><RotateCcw/>{task.phase==="paused"?tr("继续"):tr("重试")}</button>}</div>
      <p>{task.target}{ratio!=null&&"　"+task.done+" / "+task.total}{task.bytes!=null&&"　"+size(task.bytes)}{task.speed!=null&&"　"+size(task.speed)+"/s"}{live&&!!task.remaining&&tr("　待处理 ")+size(task.remaining)}</p>
      {live&&<progress aria-label={task.name} value={ratio} max={1}/>}
      {task.message&&<p className={task.phase==="failed"?"warn":""}>{tr(task.message)}</p>}
      {!live&&task.dismiss&&<button type="button" className="ghost" title={tr("保留已安装的文件。")} onClick={task.dismiss}>{tr("移除记录")}</button>}
    </div>})}{!jobs.length&&<div className="row muted">{tr("本次还没有安装任务")}</div>}</div>
}
