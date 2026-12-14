import {tr} from "./locale"
import { useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import "./java-runtime.css"

type Choice = {value?:number|null; disabled?:boolean; onChange:(major:number|null)=>void}
type State = "present"|"ready"|"missing"|"changed"|"path"
type Runtime = {major:number;build:string;size:number;state:State}
type Action = "install" | "verify" | "import"
const states:Record<State,string> = {
  present:"已检测到，启动前校验",ready:"校验通过",missing:"未安装",changed:"文件异常，已停止使用",path:"当前 Windows 编码无法识别路径"
}
const actions:Record<Action,string>={install:"正在下载并校验",verify:"正在校验",import:"正在导入并校验"}

export function JavaChoice({value,disabled,onChange}:Choice){
  return <select value={value??""} disabled={disabled} aria-label={tr("独立 Java 版本")}
    onChange={e=>onChange(e.target.value?Number(e.target.value):null)}>
    <option value="">{tr("自动匹配")}</option>
    {[8,17,21,25].map(major=><option key={major} value={major}>Java {major}</option>)}
  </select>
}

export function JavaManager({disabled=false}:{disabled?:boolean}){
  const [runtimes,show]=useState<Runtime[]>([])
  const [error,fail]=useState("")
  const [status,report]=useState("")
  const busy=useRef(false)
  async function task(work:()=>Promise<void>,name:string){
    if(busy.current)return
    busy.current=true
    report(name)
    fail("")
    try{await work()}catch(e){fail(String(e))}
    finally{report("");busy.current=false}
  }
  function refresh(){
    void task(async()=>show(await invoke<Runtime[]>("runtime_list")),tr("正在检查可用版本…"))
  }
  function run(major:number,action:Action){
    if(disabled)return
    void task(async()=>{
      const state=action==="import"
        ?await invoke<State|null>("runtime_import",{major})
        :await invoke<State>("runtime_check",{major,install:action==="install"})
      if(state)show(old=>old.map(runtime=>runtime.major===major?{...runtime,state}:runtime))
    },actions[action]+" Java "+major+"…")
  }
  const locked=disabled||!!status
  return <details className="java-manager" onToggle={e=>{if(e.currentTarget.open)refresh()}}>
    <summary>{tr("管理独立 Java")}</summary>
    <div className="row"><p className="grow">{tr("游戏安装时自动准备所需版本。也可以导入下列版本的官方 Temurin Windows x64 JRE ZIP，不修改系统 Java。")}</p>
      <button type="button" disabled={!!status} onClick={refresh}>{tr("刷新")}</button>
    </div>
    {status&&<p role="status">{tr(status)}</p>}
    {error&&<p role="alert">{tr(error)}</p>}
    {runtimes.map(({major,state,build,size})=><div className="row java-item" key={major}>
      <div className="grow">
        <b>Java {major}</b> <small>Temurin {build}</small>
        <p>{tr(states[state])}{state==="missing"?"　"+(size/1048576).toFixed(1)+" MiB":""}</p>
        {state==="changed"&&<p>{tr("请先退出游戏和启动器，备份并移走原 Java 目录，再重新安装。")}</p>}
        {state==="path"&&<p>{tr("请在数据与资源管理中选择纯英文独立游戏路径，重启后安装。原目录不会迁移。")}</p>}
      </div>
      {state==="missing"&&<button type="button" disabled={locked} aria-label={tr("导入 Java ")+major} onClick={()=>run(major,"import")}>{tr("导入 ZIP")}</button>}
      {state!=="path"&&<button type="button" disabled={locked} aria-label={(state==="missing"?tr("安装"):tr("校验"))+" Java "+major}
        onClick={()=>run(major,state==="missing"?"install":"verify")}>
        {state==="missing"?tr("安装"):tr("校验")}
      </button>}
    </div>)}
  </details>
}
