import {tr} from "./locale"
import { useState } from "react"
import { Download, CircleAlert, LoaderCircle, LogOut, Play, Plus, UserRound, X } from "lucide-react"
import { useAccount, type Launch } from "./Online"
import { localRoles,saveRoles,rememberRole, readRole, readSetting, validRole, nameHint } from "./LocalPlay"
import { loaders, type Profile } from "./Profiles"
import { destination, type Item, type Targets } from "./Playbook"
import { ExternalIdentity } from "./ExternalIdentity"
import { SkinPreview } from "./Skin"

type Props={profile?:Profile;item:Item|null;features?:Targets;account:ReturnType<typeof useAccount>;locked:boolean
  help:()=>void;loading?:boolean;skin:boolean;manageSkins:()=>void;prefer:boolean;setPrefer:(v:boolean)=>void;clear:()=>void;start:(request:Launch)=>void;install:()=>void}
export function LaunchPanel({profile:v,item,features,account:a,locked,help,loading,skin,manageSkins,prefer,setPrefer,clear,start,install}:Props){
  const [mode,choose]=useState(()=>{
    const saved=readSetting("rt.identity.mode")
    return saved==="external"?2:saved==="microsoft"?1:0
  }),[name,edit]=useState(readRole)
  const ms=mode===1,external=mode===2
  const [roles,updateRoles]=useState(localRoles)
  function commitName(value:string){
    rememberRole(value)
    updateRoles(saveRoles(roles,value))
  }
  function sign(value:number){
    a.clearError()
    choose(value)
    try{localStorage.setItem("rt.identity.mode",["local","microsoft","external"][value])}catch{/* Keep the current tab when storage is unavailable. */}
  }
  const players=a.state?.players||[],user=players[0]
  const plan=destination(v,item,features,ms&&!!user,prefer)
  const disabled=external||locked||a.busy||a.playing||!v||(ms?!user:!validRole(name))
  function launch(){
    if(disabled)return
    const world=plan.direct?.kind==="world"?plan.direct.key:undefined
    if(ms)start({mode:"microsoft",player:user,world,join:plan.direct?.address})
    else {commitName(name);start({mode:"local",name,world})}
  }
  return <aside className="launch-column" aria-label={tr("账号与启动")}>
    <div className="identity">
      <div className="segments" aria-label={tr("登录方式")}>{["离线登录","正版登录","外置账号"].map((label,i)=>
        <button key={label} disabled={a.busy||a.playing} aria-pressed={mode===i} onClick={()=>sign(i)}>{tr(label)}</button>)}</div>
    </div>
    {a.busy&&a.code&&<div role="status">{tr("授权码")}　<strong style={{userSelect:"text"}}>{a.code}</strong><p>{tr("只在本次打开的官方授权页输入，请勿分享。")}</p></div>}
    {external?<ExternalIdentity account={a}/>:!ms?<>{skin?<SkinPreview role={validRole(name)?name:readRole()} manage={manageSkins}/>:<div className="skin-spacer"/>}
      <div className="role local-role">
        <div className="row local-name"><label htmlFor="local-player">{tr("玩家名称")}</label>
          <datalist id="local-roles">{roles.map(role=><option key={role} value={role}/>)}</datalist>
        </div>
        <div className="role-input"><UserRound/><input id="local-player" list="local-roles" value={name} autoComplete="off" spellCheck="false" aria-invalid={!validRole(name)}
          disabled={a.playing} onBlur={()=>commitName(name)} onFocus={e=>e.currentTarget.select()} onChange={e=>{edit(e.target.value);rememberRole(e.target.value)}}/></div>
        {!validRole(name)&&<small role="alert">{tr(nameHint)}</small>}
      </div>
    </>:<>
      <div className="role auth-box">
        {!user?<>
          {a.busy||a.state?.configured?<><button disabled={a.playing} className="full" onClick={()=>a.busy?a.cancel():a.action()}>{a.busy?tr("取消登录"):tr("使用微软账号登录")}</button>
            {a.state?.device&&!a.busy&&<button onClick={()=>a.device("device")}>{tr("使用设备代码登录")}</button>}
            <small>{a.busy?tr("请在系统浏览器中完成授权。"):tr("使用拥有 Java 版的账号登录。")}</small></>:
           !a.state?(a.error?<button onClick={a.refresh}>{tr("重新检查")}</button>:<p role="status">{tr("正在检查授权…")}</p>):
           <div className="account-limit"><h3>{tr("暂时无法登录正版账号")}</h3>
             <p>{tr("Minecraft 服务准入待审核，暂不支持皮肤同步和直达服务器。")}</p>
             <button onClick={help}>{tr("查看账号说明")}</button></div>}
        </>:<>
          <select className="full" aria-label={tr("切换正版角色")} value={user} onChange={e=>a.action(e.target.value)} disabled={a.busy||a.playing}>{players.map(n=><option key={n}>{n}</option>)}</select>
          <div className="actions"><button className="ghost" disabled={a.playing} onClick={()=>a.busy?a.cancel():a.action()}><Plus/>{a.busy?tr("取消"):tr("添加账号")}</button>
            {a.state?.renewable&&<button disabled={a.busy||a.playing} className="ghost" onClick={()=>a.renew(user)}>{tr("刷新")}</button>}
            <button className="ghost" onClick={()=>a.action(user,true)} disabled={a.busy||a.playing}><LogOut/>{tr("退出")}</button></div>
        </>}
        {a.error&&<small role="alert">{tr(a.error)}</small>}
      </div>
      <div className="skin-spacer">{user&&a.state?.appearance&&<p>{a.state.appearance.model??tr("默认")}{tr("模型　披风")} {a.state.appearance.capes} {tr("件")}{a.state.appearance.cape_active?tr("，已佩戴"):""}</p>}</div>
    </>}
    <div className="start-box">
      {a.playing?<p className="launch-progress" role="status"><LoaderCircle className="spin"/>{tr(a.stage)}</p>:null}
      {v?<><div className="summary-title" title={v.name}>{v.name}</div>
      {v&&<small>{v.version} {tr(loaders[v.loader])}</small>}
      {item&&<div className="row chosen-target"><span className="ellipsis grow" title={item.name}>{item.kind==="world"?tr("存档"):tr("服务器")} {item.name}</span>
        <button disabled={a.playing} aria-label={tr("取消选择目标")} className="ghost square" onClick={clear}><X/></button></div>}
      {!external&&plan.enabled&&<label className="checkline"><input type="checkbox" disabled={locked} checked={prefer} onChange={e=>setPrefer(e.target.checked)}/>{tr("启动后直达所选")}{item?.kind==="world"?tr("存档"):tr("服务器")}</label>}
      {!external&&plan.reason&&<small className="reason"><CircleAlert/>{tr(plan.reason)}</small>}
      <button className="primary launch" onClick={launch} disabled={disabled} aria-describedby={v?"launch-result":undefined}><Play fill="currentColor"/>{tr("启动游戏")}</button>
      <p id="launch-result" className="explain ellipsis" title={ms&&!user||external?undefined:tr(plan.summary)}>{external?tr("请切换到可用的登录方式"):ms&&!user?tr("正版账号尚未登录"):tr(plan.summary)}</p></>:
      <><button className="primary launch start-install" disabled={loading||locked||a.busy||a.playing} onClick={install}><Download/>{loading?tr("正在读取实例…"):tr("下载游戏")}</button>
        <p className="explain">{tr("选择版本，创建第一个游戏实例")}</p></>}
    </div>
  </aside>
}
