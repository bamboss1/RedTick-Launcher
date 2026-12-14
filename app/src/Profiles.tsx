import {tr} from "./locale"
import { useEffect, useRef, useState } from "react"
import { X } from "lucide-react"
import { invoke } from "@tauri-apps/api/core"
import type { Defaults } from "./Preferences"
import type { Budget } from "./Preflight"
import { MemoryControl, WindowControl } from "./PerformanceControls"
import "./instances.css"
export { mem } from "./PerformanceControls"

import {JavaChoice} from "./JavaRuntime"
export const loaders = {vanilla:"原版",fabric201:"Fabric 0.20.1",fabric193:"Fabric 0.19.3",forge:"Forge 47.4.28",neoforge:"NeoForge 21.1.268"}
export const modes = {balanced:"均衡",light:"轻量"}
export type Profile = {java?:number|null;xms?:number|null;inherit?:boolean;id:string; name:string; version:string; archived?:boolean; window?:[number,number]|null; fullscreen?:boolean; mode:keyof typeof modes; loader:keyof typeof loaders; color:number;limit:number|null}
export type Catalogue = {active:string;entries:Profile[]}
export const blank:Profile={id:"",name:"",version:"26.2",loader:"vanilla",inherit:true,color:1,mode:"balanced",limit:null}

type VersionInfo=Pick<Profile,"version"|"loader">
export const versionText=({version,loader}:VersionInfo)=>version+" "+tr(loaders[loader])

export function suggestedName(seed:string,profiles:Profile[],suffix=""){
  const name=Array.from(seed.replace(/[\u0000-\u001f\u007f]/g,"").trim()||"新实例")
  const names=new Set(profiles.map(p=>p.name.toLowerCase()))
  for(let n=1;;n++){
    const tail=suffix+(n===1?"":" ("+n+")")
    const next=name.slice(0,36-tail.length).join("").trimEnd()+tail
    if(!names.has(next.toLowerCase()))return next
  }
}

// Only new suggestions may replace historical version-only labels. Renaming
// an existing profile never rewrites its name or its legacy color field.
export function nameSeed(v:VersionInfo&{name:string}){
  const name=v.name.trim()
  const legacy=[v.version,...[" ","-"," · "].map(space=>v.version+space+loaders[v.loader])]
  return legacy.includes(name)?"新实例":name
}

export function copyProfile(v:Profile,profiles:Profile[]):Profile{
  return {...v,id:"",name:suggestedName(nameSeed(v),profiles,tr(" 副本"))}
}

export function ProfileVersion({value}:{value:VersionInfo}){
  return <div className="rt-profile-version">
    <span>{tr("游戏版本")}</span><output aria-label={tr("游戏版本")}>{versionText(value)}</output>
  </div>
}
export function XmsChoice({value,disabled,onChange}:{value?:number|null;disabled?:boolean;onChange:(xms:number|null)=>void}){
  return <select value={value??""} disabled={disabled} aria-label={tr("JVM 初始内存")}
    onChange={event=>onChange(event.target.value?Number(event.target.value):null)}>
    <option value="">{tr("默认 256 MiB")}</option>
    {[128,256,512,768,1024].map(size=><option key={size} value={size}>{size} MiB</option>)}
  </select>
}
type EditorProps={initial:Profile;defaults?:Defaults;save:(v:Profile)=>Promise<void>;close:()=>void}
export function Editor({initial,defaults,save,close}:EditorProps){
  const dialog=useRef<HTMLDialogElement>(null)
  const [v,set]=useState(initial), [error,fail]=useState(""), [busy,working]=useState(false)
  const [budget,setBudget]=useState<Budget|null>(null)
  const [budgetError,setBudgetError]=useState("")
  const [saving,indicate]=useState(false)
  const saved=useRef(initial)
  const pending=useRef<Promise<boolean>|null>(null)
  const draft=useRef(initial)
  const [composing,compose]=useState(false)
  // Serialize writes. A late reply must never replace a newer slider position
  // or a name typed while the previous setting was being saved.
  function flush(){
    if(pending.current)return pending.current
    async function drain(){
      indicate(true);fail("")
      try{
        while(saved.current!==draft.current){
          const next=draft.current
          if(!next.name.trim())throw new Error("请填写实例名称。")
          await save({...next,name:next.name.trim()})
          saved.current=next
        }
        return true
      }catch(e){fail(e instanceof Error?e.message:String(e));return false}
      finally{indicate(false)}
    }
    pending.current=drain().finally(()=>{pending.current=null})
    return pending.current
  }
  useEffect(()=>{
    if(!v.id||busy||composing||saved.current===v)return
    draft.current=v
    fail("")
    const timer=window.setTimeout(flush,v.name!==saved.current.name?450:0)
    return ()=>window.clearTimeout(timer)
  },[v,busy,composing])
  async function finish(){
    if(busy)return
    if(!v.id){close();return}
    draft.current=v
    if(await flush())close()
  }
  useEffect(()=>{
    let active=true
    invoke<Budget>("memory_budget")
      .then(value=>{if(active)setBudget(value)})
      .catch(()=>{if(active)setBudgetError("暂时无法读取系统内存。启动游戏时会重新检查。")})
    return ()=>{active=false}
  },[])
  // Only the displayed values follow defaults. Keep this instance's overrides
  // intact when switching modes, renaming the instance or saving inheritance.
  const shown=v.inherit&&defaults?defaults:v
  const disabled=!!v.inherit||busy
  useEffect(()=>{dialog.current?.showModal()},[])
  return <dialog className="profile-editor" ref={dialog} onCancel={e=>{e.preventDefault();void finish()}} aria-label={v.id?tr("编辑实例"):tr("复制实例配置")}>
    <form onSubmit={async e=>{
      e.preventDefault()
      if(v.id){await finish();return}
      if(busy||!v.name.trim())return
      working(true)
      try{await save(v);close()}catch(err){fail(String(err));working(false)}
    }}>
      <div className="row"><h2 className="grow">{v.id?tr("编辑实例"):tr("复制实例配置")}</h2>
        {v.id&&<small role="status">{error?tr("未保存"):saving?tr("正在保存…"):v!==saved.current?tr("等待保存"):v===initial?tr("自动保存"):tr("已自动保存")}</small>}
        <button type="button" className="ghost square" onClick={finish} disabled={busy} aria-label={tr("关闭")}><X size={18}/></button></div>
      <label>{tr("实例名称")}<input autoFocus required maxLength={36} value={v.name} disabled={busy} placeholder={tr("例如红石实验室")}
        onCompositionStart={()=>compose(true)} onCompositionEnd={()=>compose(false)} onChange={e=>set({...v,name:e.target.value})}/></label>
      <ProfileVersion value={initial}/>
      <div className="row">
        <b className="grow">{v.inherit?tr("继承全局设置"):tr("实例独立设置")}</b>
        <button className="soft" type="button" disabled={busy} onClick={()=>set({...v,inherit:!v.inherit})}>
          {v.inherit?tr("切换为独立设置"):tr("恢复继承")}
        </button>
      </div>
      <small className="profile-inherit">{v.inherit?tr("Java、性能、内存和窗口跟随全局设置。切换后可编辑本实例的独立设置。"):tr("仅对当前实例生效。恢复继承后，独立设置仍会保留。")}</small>
      <fieldset disabled={disabled}>
        <label className="profile-mode"><span>{tr("独立 Java")}</span><JavaChoice value={shown.java} disabled={disabled} onChange={java=>set({...v,java})}/></label>
        <label className="profile-mode"><span>{tr("JVM 初始内存")}</span><XmsChoice value={shown.xms} disabled={disabled} onChange={xms=>set({...v,xms})}/></label>
        <label className="profile-mode"><span>{tr("性能模式")}</span><select value={shown.mode} onChange={e=>set({...v,mode:e.target.value as Profile["mode"]})}><option value="balanced">{tr("均衡")}</option><option value="light">{tr("轻量")}</option></select></label>
        <MemoryControl value={shown.limit} mode={shown.mode} budget={budget} disabled={disabled} onChange={limit=>set(old=>({...old,limit}))}/>
        {budgetError&&<small role="status">{budgetError}</small>}
        <WindowControl window={shown.window} fullscreen={shown.fullscreen} disabled={disabled} onChange={fields=>set(old=>({...old,...fields}))}/>
      </fieldset>{!v.id&&<p>{tr("仅复制配置，不复制存档和模组。")}</p>}
      {error&&<p role="alert">{tr(error)}</p>}
      {v.id?<div className="actions end">
        {error&&<button type="button" disabled={saving} onClick={close}>{tr("放弃未保存的更改")}</button>}
        <button type="submit" disabled={saving||!v.name.trim()}>{error?tr("重试"):tr("完成")}</button>
      </div>:<button className="primary" disabled={busy||!v.name.trim()}>{tr("复制并选用")}</button>}
    </form>
  </dialog>
}
