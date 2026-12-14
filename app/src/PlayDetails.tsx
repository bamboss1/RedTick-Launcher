import {locale,tr} from "./locale"
import {useEffect, useState} from "react"
import {invoke} from "@tauri-apps/api/core"
import {Clock3, Globe2, Server, Signal, X} from "lucide-react"
import {Modal} from "./Tasks"
import {size} from "./Downloads"
import {versionText, type Profile} from "./Profiles"
import {keyOf, serverCompatibility, type Host, type Item, type Status, type Targets, type Visit} from "./Playbook"
import "./play-details.css"

export type CheckResult={status:Status;time:number;error?:string;cooling?:boolean}
const states={checking:"检测中…",unknown:"状态未知",timeout:"检测超时"}
export function statusText(value?:Status){
  if(!value)return tr("未检测")
  if(typeof value==="string")return tr(states[value])
  return (value.online==null?tr("人数未知"):value.online+(value.max==null?tr(" 人"):" / "+value.max+tr(" 人")))+" "+value.latency+" ms"
}

const dates=new Map<string,Intl.DateTimeFormat>()
export function playDate(ms?:number){
  if(!ms||!Number.isSafeInteger(ms)||ms<0||ms>8640000000000000)return tr("暂无记录")
  const language=locale()
  const dateFormat=dates.get(language)??new Intl.DateTimeFormat(language,{year:"numeric",month:"2-digit",day:"2-digit",hour:"2-digit",minute:"2-digit"})
  dates.set(language,dateFormat)
  return dateFormat.format(ms)
}

function WorldSize({item}:{item:Item}){
  const [value,set]=useState("正在统计…")
  useEffect(()=>{
    let active=true
    invoke<number>("world_size",{id:item.instance,key:item.key})
      .then(bytes=>{if(active)set(size(bytes))})
      .catch(e=>{if(active)set(tr("未能统计。")+String(e))})
    return ()=>{active=false}
  },[item.instance,item.key])
  return <dd>{tr(value)}</dd>
}

type DetailsProps={
  profile:Profile;item:Item;features?:Targets;host?:Host;result?:CheckResult;visit?:Visit
  query:(address:string)=>void;close:()=>void;data:()=>void
}
export function PlayDetails({profile,item,features,host,result,visit,query,close,data}:DetailsProps){
  const ping=typeof result?.status==="object"?result.status:undefined
  const icon=ping?.icon||item.icon
  const support=host?features?.multiplayer:features?.singleplayer
  return <Modal title={host?tr("服务器详情"):tr("存档详情")} close={close}>
    <div className="row rt-play-target">
      {icon?<img src={icon} className="world-icon" alt=""/>:<span className="world-icon">{host?<Server/>:<Globe2/>}</span>}
      <div className="grow"><b>{item.name}</b><p>{profile.name}　{versionText(profile)}</p></div>
    </div>
    <dl className="rt-play-info">
      {host?<><dt>{tr("服务器地址")}</dt><dd>{host.address}</dd>
        <dt>{tr("分组")}</dt><dd>{host.group||tr("未分组")}</dd>
        <dt>{tr("最近访问")}</dt><dd>{playDate(visit?.played_ms)}</dd>
        <dt>{tr("上次检测")}</dt><dd aria-live="polite">{ping?tr("在线　"):""}{tr(statusText(result?.status))}
          {!!result?.time&&<small>{playDate(result.time)}</small>}</dd>
        {ping&&<>
          <dt>{tr("服务端版本")}</dt><dd>{ping.version||tr("未提供")}</dd>
          <dt>{tr("版本兼容性")}</dt><dd>{serverCompatibility(profile,features,ping)}</dd>
          {ping.motd&&<><dt>{tr("服务器公告")}</dt><dd>{ping.motd}</dd></>}
        </>}
      </>:<>
        <dt>{tr("文件夹")}</dt><dd>{item.key}</dd>
        <dt>{tr("存档版本")}</dt><dd>{item.version||tr("未知")}</dd>
        <dt>{tr("存档大小")}</dt><WorldSize item={item}/>
        <dt>{tr("最近游玩")}</dt><dd>{playDate(visit?.played_ms)}</dd>
        {!!item.played&&item.played<=Date.now()&&<><dt>{tr("存档自带时间")}</dt><dd>{playDate(item.played)}</dd></>}
      </>}
      <dt>{tr("快捷直达")}</dt><dd>{item.reason||(!support?features?.reason||tr("直达能力未确认，将进入主菜单。"):
        host?tr("需要正版登录，并满足服务器要求。"):tr("支持。勾选直达后再启动游戏。"))}</dd>
    </dl>
    {result?.error&&<p role="alert">{tr(result.error)}</p>}
    <div className="actions end">
      {host?<button disabled={result?.status==="checking"||result?.cooling} onClick={()=>query(host.address)}><Signal/>{result?.cooling?tr("检测间隔 10 秒"):tr("检测状态")}</button>:
        <button onClick={()=>{close();data()}}>{tr("存档与备份")}</button>}
      <button className="ghost" onClick={close}>{tr("关闭")}</button>
    </div>
  </Modal>
}

type HistoryProps={visits:Visit[];profiles:Map<string,Profile>;select:(p:Profile,t:Item)=>void;forget:(v:Visit)=>void;close:()=>void}
export function VisitHistory({visits,profiles,select,forget,close}:HistoryProps){
  return <Modal title={tr("最近游玩")} close={close}>
    <p>{tr("显示游戏记录确认过的最近 32 个目标。单击只选择实例和目标。")}</p>
    <div className="rt-play-visits">
      {visits.map(v=>{
        const profile=profiles.get(v.instance)
        return <div className="row" key={keyOf(v)}>
          <button type="button" className="grow ghost" disabled={!profile} onClick={()=>{if(profile){close();select(profile,v)}}}>
            <Clock3/><span className="grow"><b className="ellipsis">{v.name}</b>
              <small className="ellipsis">{v.kind==="world"?tr("存档"):tr("服务器")}　{profile?.name||tr("实例不可用")}　{playDate(v.played_ms)}</small></span>
          </button>
          <button className="ghost square" title={tr("移除此条游玩记录")} aria-label={tr("移除游玩记录 ")+v.name} onClick={()=>forget(v)}><X/></button>
        </div>
      })}
      {!visits.length&&<p className="empty">{tr("暂无游玩记录")}</p>}
    </div>
  </Modal>
}
