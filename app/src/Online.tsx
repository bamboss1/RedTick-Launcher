import {tr} from "./locale"
import { useState, useEffect, useRef } from "react"
import { invoke } from "@tauri-apps/api/core"
export { Diagnostics } from "./Diagnostics"
import type { Profile } from "./Profiles"
import { nameHint, readSetting, validRole } from "./LocalPlay"

type ExternalAction="renew"|"select"|"logout"
type AccountState={configured:boolean;players:string[];device?:boolean;renewable?:boolean
  appearance?:{model:string|null;capes:number;cape_active:boolean}|null
  external?:{mode:"pending"|"missing"|"test"|"approved";selected:string|null;renewable:boolean;roles:{id:string;name:string}[]}}
type SessionResult={played_ms?:number|null;code:number;seconds:number;preparation_ms:number;recent?:{kind:"world"|"server";key:string;name?:string}|null;warning?:string|null;backup?:string|null}
type LaunchStatus=["idle"|"instance"|"java"|"files"|"starting"|"running"|"backup",number,number]
export function launchLabel([phase,done,total]:LaunchStatus) {
  if(phase==="files"&&total>0)return `正在校验游戏资源　${done} / ${total}`
  return {
    idle:tr("正在准备启动…"),instance:tr("正在检查实例和模组…"),java:tr("正在校验独立 Java…"),
    files:tr("正在校验客户端和依赖…"),starting:tr("正在启动 Java…"),
    backup:tr("游戏已退出，正在检查并备份本次修改的存档…"),
    running:tr("游戏进程已启动。请在游戏内正常退出，关闭启动器窗口会最小化。")
  }[phase]
}
export type Launch={mode:"local";name:string;world?:string}|{mode:"microsoft";player:string;join?:string;world?:string}

// Keep local and signed-in requests separate. An IPC error never changes the selected mode.
export async function runSession(id:string,request:Launch,minimize:boolean){
  if(request.mode==="local"){
    const {name}=request
    if(!validRole(name))throw new Error(nameHint)
    return invoke<SessionResult>("play_local",{id,name,minimize,...(request.world?{world:request.world}:{})})
  }
  return invoke<SessionResult>("play",{id,player:request.player,join:request.join||null,minimize,...(request.world?{world:request.world}:{})})
}
export function useAccount(){
  const [state,set]=useState<AccountState|null>(null)
  const [busy,lock]=useState(false), [error,fail]=useState("")
  const [playing,game]=useState(false), [notice,report]=useState("")
  const [failedId,setFailure]=useState("")
  const [stage,showStage]=useState("")
  useEffect(()=>{
    if(!playing)return
    let stopped=false,timer:number|undefined
    async function poll(){
      try{
        const state=await invoke<LaunchStatus>("launch_status")
        if(stopped)return
        showStage(launchLabel(state))
        if(state[0]!=="running")timer=window.setTimeout(poll,400)
      }catch{if(!stopped)showStage(tr("正在启动或运行游戏…"))}
    }
    void poll()
    return ()=>{stopped=true;window.clearTimeout(timer)}
  },[playing])
  const [minimize,change]=useState(()=>readSetting("rt.minimize")!=="no")
  const generation=useRef(0),working=useRef(false)
  const [code,hint]=useState("")
  function refresh(){
    if(working.current)return
    const current=++generation.current
    invoke<AccountState>("accounts").then(next=>{if(generation.current===current)set(next)})
      .catch(e=>{if(generation.current===current)fail(String(e))})
  }
  useEffect(()=>{refresh();window.addEventListener("focus",refresh);return ()=>window.removeEventListener("focus",refresh)},[])
  async function update(command:string,args:Record<string,unknown>,device=false){
    if(working.current||playing)return
    working.current=true
    const current=++generation.current
    lock(true);fail("");hint("")
    let timer=0
    async function poll(){
      try{
        const result=await invoke<{code:string}|null>("device_hint")
        if(current!==generation.current)return
        hint(result?.code??"")
        timer=window.setTimeout(poll,750)
      }catch{if(current===generation.current)fail(tr("授权码读取失败，请取消后重试。"))}
    }
    try{
      if(device)timer=window.setTimeout(poll,220)
      set(await invoke<AccountState>(command,args))
    }catch(e){
      fail(String(e))
      try{set(await invoke<AccountState>("accounts"))}catch{set(null)}
    }finally{
      generation.current++
      working.current=false
      window.clearTimeout(timer);hint("");lock(false)
    }
  }
  function action(name?:string,remove=false){
    return name?update("choose_account",{name,remove}):update("login",{method:"browser"})
  }
  async function launch(profile:Profile,request:Launch){
    if(playing||busy)return
    showStage(launchLabel(["idle",0,0]));game(true);report("");setFailure("")
    if(request.mode==="microsoft")fail("")
    try{
      const result=await runSession(profile.id,request,minimize)
      if(result.code!==0)setFailure(profile.id)
      const timing=`准备 ${(result.preparation_ms/1000).toFixed(1)} 秒，游戏进程运行 ${result.seconds} 秒`
      report([result.backup,result.warning,profile.name+" "+timing+(result.code===0?tr("，已正常退出。"):tr("，退出码 ")+result.code+"。")].filter(Boolean).join("　"))
      return result
    }catch(e){setFailure(profile.id);report(String(e));if(request.mode==="microsoft")refresh()}finally{game(false)}
  }
  return {state,busy,error,playing,stage,notice,failedId,minimize,action,refresh,launch,code,clearError:()=>fail(""),
    device:(method:"device"|"littleskin")=>update("login",{method},true),
    renew:(name:string)=>update("renew_account",{name}),
    external:(action:ExternalAction,role?:string)=>update("external_account",{action,role:role??null}),
    clearNotice:()=>report(""),
    cancel:()=>invoke("cancel_login").catch(e=>fail(String(e))),
    toggle:()=>{
      try{localStorage.setItem("rt.minimize",minimize?"no":"yes")}catch{fail(tr("运行偏好仅在本次打开时生效。"))}
      change(!minimize)
    }
  }
}
