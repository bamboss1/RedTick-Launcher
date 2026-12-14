import {tr} from "./locale"
import { useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { CheckCircle2, AlertCircle, LoaderCircle, ScanLine } from "lucide-react"
import { type Profile, mem, modes, loaders } from "./Profiles"

export type Budget={total:number;available:number;balanced:number|null;light:number|null}
type Report={libraries:number;heap:number;verification_ms:number;java_ms:number;exit_code:number;mode:Profile["mode"];loader:Profile["loader"]}
type RecordItem={name:string;time:string;report:Report}
const key="redtick.history.v2"
function readHistory():RecordItem[]{
  try{
    const value:unknown=JSON.parse(localStorage.getItem(key)||"[]")
    return Array.isArray(value)?value.filter(i=>i?.report&&typeof i.name==="string"&&typeof i.time==="string").slice(0,12):[]
  }catch{return []}
}
export function useProbe(){
  const [history,save]=useState(readHistory)
  const [busy,lock]=useState(false)
  const [error,fail]=useState("")
  const [last,set]=useState<{id:string;report:Report}|null>(null)
  async function run(p:Profile){
    if(busy)return
    set(null);fail("");lock(true)
    try{
      const report=await invoke<Report>("preflight",{id:p.id})
      const list=[{name:p.name,time:new Date().toLocaleString("zh-CN",{hour12:false}),report},...history].slice(0,12)
      save(list)
      set({id:p.id,report})
      try{localStorage.setItem(key,JSON.stringify(list))}catch{fail(tr("结果无法写入本地历史。"))}
    }catch(e){fail(String(e))}
    finally{lock(false)}
  }
  function clear(){set(null);fail("")}
  return {history,busy,last,error,run,clear}
}

export function Result({report}:{report:Report}){
  const ok=report.exit_code===0
  return <div className={"result "+(ok?"ok":"warn")} role="status">
    <b>{ok?<CheckCircle2/>:<AlertCircle/>}{ok?tr("客户端主类加载通过"):tr("Java 检查未通过")}　{tr(modes[report.mode])}</b>
    <p>{tr("校验")} {report.libraries} {tr("个依赖和客户端")}　{report.verification_ms} ms</p>
    <p>{tr("Java 进程")} {report.java_ms} {tr("ms　堆上限")} {mem(report.heap)}　{tr("退出码")} {report.exit_code}</p>
  </div>
}

export function CheckButton({busy,run,disabled}:{busy:boolean;run:()=>void;disabled?:boolean}){
  return <button className="primary" disabled={busy||disabled} onClick={run}>{busy?<LoaderCircle className="spin"/>:<ScanLine/>}{busy?tr("检查中…"):tr("运行启动检查")}</button>
}

export function History({rows}:{rows:RecordItem[]}){
  return <div className="panel list">
    {!rows.length&&<p className="hint">{tr("暂无启动检查记录")}</p>}
    {rows.map(({name,time,report:r},i)=><div className="row instance" key={i}>
      <span className={r.exit_code===0?"ok":"warn"}>{r.exit_code===0?<CheckCircle2/>:<AlertCircle/>}{r.exit_code===0?tr("通过"):tr("失败")}</span>
      <div className="grow"><b>{name}</b><p>{tr(loaders[r.loader])}　{tr(modes[r.mode])}　{mem(r.heap)}</p></div>
      <div className="right"><b>{r.verification_ms+r.java_ms} ms</b><p>{time}</p></div>
    </div>)}
  </div>
}
