import {tr} from "./locale"
import { useState, useEffect, useMemo, useRef } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ArrowDown, ArrowUp, ChevronRight, Clock3, Ellipsis, FolderInput, FolderOpen, Globe2, HardDrive, Info, Pencil, Plus, RefreshCw, Server, Signal, Star, Trash2 } from "lucide-react"
import { loaders, versionText, type Profile } from "./Profiles"
import { useMenu, type Action } from "./Desktop"
import { Modal } from "./Tasks"
import { SelectValue } from "./SelectValue"
import { RowBlocks } from "./RowBlocks"
import { type Book, type Host, type Item, type Ping, type Targets, forgetVisit, hostGroups, keyOf, move, quickItems, removeHost, same, serverCompatibility, serverItem, toggleStar, updateHost, validGroup, worldItem } from "./Playbook"
import {type CheckResult, PlayDetails, VisitHistory, playDate, statusText} from "./PlayDetails"
export {statusText} from "./PlayDetails"

function HostForm({profiles,initial,groups,close,save}:{profiles:Profile[];initial:Host&{star:boolean};groups:string[];close:()=>void;save:(v:Host,star:boolean)=>string}){
  const [name,setName]=useState(initial.name)
  const [group,setGroup]=useState(initial.group||"")
  const [,host="",port=""]=initial.address.match(/^(\[.+?\]|[^:]*)(?::(\d+))?$/)||[]
  const [address,setHost]=useState(host),[number,setNumber]=useState(port||"25565")
  const [instance,bind]=useState(initial.instance),[star,fav]=useState(initial.star)
  const [error,fail]=useState(""),[busy,lock]=useState(false)
  return <Modal title={initial.id?tr("编辑服务器"):tr("添加服务器")} close={close}><form className="stack" onSubmit={async e=>{
    e.preventDefault()
    if(busy)return
    if(!validGroup(group))return fail("分组最多 20 个字符，请去掉控制字符。")
    const value=address.trim().toLowerCase()+(number&&Number(number)!==25565?":"+Number(number):"")
    lock(true)
    try{await invoke("validate_server",{value})
      const issue=save({id:initial.id||crypto.randomUUID(),instance,name:name.trim()||value,address:value,group:group.trim()},star)
      if(issue)fail(issue);else close()
    }catch(e){fail(String(e))}finally{lock(false)}
  }}>
    <div className="fields"><label>{tr("服务器名称")}<input autoFocus placeholder={tr("默认使用地址")} maxLength={64} value={name} onChange={e=>setName(e.target.value)}/></label>
      <label>{tr("分组")}<input list="rt-host-groups" placeholder={tr("未分组")} maxLength={20} value={group} onChange={e=>setGroup(e.target.value)}/>
        <datalist id="rt-host-groups">{groups.map(g=><option key={g} value={g}/>)}</datalist>
      </label></div>
    <div className="host-address"><label>{tr("地址")}<input required placeholder={tr("例如 play.example.com")} value={address} maxLength={255} onChange={e=>{
      const raw=e.target.value
      const m=raw.trim().match(/^(\[.+?\]|[^:]+):(\d+)$/)
      if(m){setHost(m[1]);setNumber(m[2])}else setHost(raw)
    }}/></label><label>{tr("端口")}<input type="number" value={number} min="1" max="65535" required onChange={e=>setNumber(e.target.value)}/></label></div>
    <label>{tr("首选实例")}<select value={instance} onChange={e=>bind(e.target.value)}><SelectValue/>{profiles.map(v=><option key={v.id} value={v.id}>{v.name} {versionText(v)}</option>)}</select></label>
    <label className="checkline"><input type="checkbox" checked={star} onChange={e=>fav(e.target.checked)}/>{tr("收藏到快捷游玩")}</label>
    {error&&<p role="alert">{tr(error)}</p>}
    <div className="actions end"><button type="button" className="ghost" onClick={close}>{tr("取消")}</button><button disabled={!instance||busy} className="primary">{tr("保存")}</button></div>
  </form></Modal>
}

type Props={profiles:Profile[];profile?:Profile;quick:boolean;book:Book;locked:boolean;targets:Record<string,Targets>;busy:boolean;error?:string;chosen:Item|null
  change:(fn:(b:Book)=>Book)=>boolean;select:(v:Profile,t?:Item)=>void;clear:()=>void;refresh:()=>void;data:(v:Profile)=>void}
export function PlayList({profiles,profile:v,quick,book,locked,targets,busy,error,chosen,change,select,clear,refresh,data}:Props){
  const [filter,set]=useState("全部"),[edit,form]=useState<(Host&{star:boolean})|null>(null)
  const [remove,ask]=useState<Host|null>(null),[results,status]=useState<Map<string,CheckResult>>(()=>new Map())
  const [group,setGroup]=useState(""),[detail,inspect]=useState<Item|null>(null),[history,showHistory]=useState(false)
  const [problem,report]=useState<string|{address:string;error:string}>("")
  const checking=useRef(new Set<string>())
  const {menu,open}=useMenu()
  useEffect(()=>{set("全部");setGroup("");report("")},[v?.id,quick])
  // Retire stale display data without issuing a network refresh.
  useEffect(()=>{
    const times=[...results.values()].filter(s=>s.time).map(s=>s.time+(s.cooling?10000:300000))
    if(!times.length)return
    const timer=setTimeout(()=>{
      const now=Date.now()
      status(old=>{
        const next=new Map(old)
        for(const [address,result] of old){
          if(!result.time)continue
          if(now-result.time>=300000)next.delete(address)
          else if(result.cooling&&now-result.time>=10000)next.set(address,{...result,cooling:false})
        }
        return next
      })
    },Math.max(1,Math.min(...times)-Date.now()))
    return ()=>clearTimeout(timer)
  },[results])
  const local=v&&targets[v.id]
  const last=profiles.find(p=>p.id===book.last)
  const stars=useMemo(()=>new Map(book.stars.map((s,i)=>[keyOf(s),i])),[book.stars])
  const byProfile=useMemo(()=>new Map(profiles.map(p=>[p.id,p])),[profiles])
  const byHost=useMemo(()=>new Map(book.servers.map(s=>[s.id,s])),[book.servers])
  const visits=useMemo(()=>new Map(book.visits?.map(t=>[keyOf(t),t])),[book.visits])
  const localHosts=useMemo(()=>quick?[]:book.servers.filter(s=>s.instance===v?.id),[quick,book.servers,v?.id])
  const groups=useMemo(()=>hostGroups(localHosts),[localHosts])
  const detailProfile=detail&&byProfile.get(detail.instance)
  const detailHost=detail?.kind==="server"?byHost.get(detail.key):undefined
  const items=useMemo(()=>quick?quickItems(book,targets,profiles):[
    ...(local?.worlds||[]).map(w=>worldItem(v!.id,w)),
    ...localHosts.filter(s=>filter!=="服务器"||!group||group==="g:"+(s.group||"")).map(serverItem)
  ].filter(t=>filter==="全部"||filter===(t.kind==="server"?"服务器":"存档")),[quick,book,targets,profiles,local,v?.id,filter,localHosts,group])
  const issue=typeof problem==="string"?problem:
    results.get(problem.address)?.error&&items.some(t=>t.address===problem.address)?problem.address+"　"+problem.error:""
  const add=()=>v&&form({name:"",address:"",instance:v.id,id:"",star:quick})
  const addMenu:Action[]=[
    {label:tr("添加服务器"),icon:Server,run:add},
    {label:quick?tr("从实例收藏存档"):tr("导入存档副本"),icon:quick?Star:FolderInput,run:()=>{if(v){if(quick)select(v);else data(v)}}}
  ]
  async function query(address:string){
    if(checking.current.has(address)||results.get(address)?.cooling)return
    function put(result:CheckResult){
      status(old=>{
        const next=new Map(old)
        next.delete(address);next.set(address,result)
        if(next.size>32)next.delete(next.keys().next().value!)
        return next
      })
    }
    checking.current.add(address)
    put({status:"checking",time:0});report("")
    try{const value=await invoke<Ping>("server_status",{value:address});put({status:value,time:Date.now(),cooling:true})}
    catch(e){
      const error=e instanceof Error?e.message:String(e)
      put({status:error.includes("超时")?"timeout":"unknown",time:Date.now(),error,cooling:true})
      report({address,error})
    }
    finally{checking.current.delete(address)}
  }
  if(!v)return <section className="play-list">
    <div className="row page-title"><h1 className="play-heading">{tr("快捷游玩")}</h1></div>
    <div className="empty-play first-steps"><h2>{tr("开始第一次游玩")}</h2>
      <p>{tr("在右侧下载游戏，安装后选择实例并启动。")}</p>
      <p>{tr("收藏的存档和服务器会显示在这里。")}</p>
    </div>
  </section>
  return <section className="play-list">
    <div className="row page-title">
      <h1 className="grow play-heading">
        <span className="ellipsis" title={quick?undefined:v?.name}>{quick?tr("快捷游玩"):v?.name||tr("游戏实例")}</span>
        {!quick&&v&&<small>{versionText(v)}</small>}
      </h1>
      {quick&&!!book.visits?.length&&<button className="ghost square" disabled={locked} title={tr("最近游玩")} aria-label={tr("最近游玩")} onClick={()=>showHistory(true)}><Clock3/></button>}
      {v&&<><button type="button" className="ghost square" disabled={busy||locked} aria-label={tr("刷新列表")} title={tr("刷新列表")} onClick={refresh}><RefreshCw className={busy?"spin":""}/></button>
      <button className="soft" disabled={locked} onClick={e=>open(e,addMenu)}><Plus/>{tr("添加")}</button></>}
    </div>
    {!quick&&<div className="tabs filters">{["全部","存档","服务器"].map(label=><button key={label} aria-pressed={label===filter} onClick={()=>set(label)}>{tr(label)}</button>)}
      {filter==="服务器"&&groups.length>0&&<select className="server-groups" aria-label={tr("筛选服务器分组")} value={group} onChange={e=>setGroup(e.target.value)}>
        <SelectValue/><option value="">{tr("全部分组")}</option>
        {groups.map(g=><option key={g} value={"g:"+g}>{g}</option>)}
        {localHosts.some(s=>!s.group)&&<option value="g:">{tr("未分组")}</option>}
      </select>}
    </div>}
    {error&&<div className="row result" role="alert"><span className="grow">{tr(error)}</span><button onClick={refresh}>{tr("重试")}</button></div>}
    {issue&&<p role="alert">{tr(issue)}</p>}
    <div className="play-rows" key={quick?"quick":v?.id+":"+filter+":"+group}>
      {quick&&last&&(!book.recent||book.unconfirmed)&&<button className="last-instance row" disabled={locked} onClick={()=>select(last)}>
        <span>{tr("上次启动实例")}</span><span className="grow"><b className="ellipsis">{last.name}</b><small className="ellipsis">{versionText(last)}</small></span><ChevronRight/></button>}
      <RowBlocks rows={items} itemHeight={70}>{t=>{
        const key=keyOf(t),index=stars.get(key)??-1,star=index>=0,top=quick&&same(t,book.recent)
        const profile=byProfile.get(t.instance)
        const host=t.kind==="server"?byHost.get(t.key):undefined
        const result=host&&results.get(host.address),info=result?.status
        const ping=typeof info==="object"?info:undefined
        const pic=ping?.icon||t.icon
        const features=targets[t.instance]
        const mismatch=ping?.protocol&&features?.protocol&&ping.protocol!==features.protocol
        const visit=visits.get(key)
        const actions:Action[]=[]
        const toggle=()=>change(b=>toggleStar(b,t))
        if(profile&&!t.missing)actions.push({label:host?"服务器详情":"存档详情",icon:Info,run:()=>inspect(t)})
        if(host){
          actions.push({label:"检测服务器",icon:Signal,run:()=>query(host.address),disabled:info==="checking"||result?.cooling},
            {label:"编辑服务器",icon:Pencil,run:()=>form({...host,star})},
            {label:"移除服务器",icon:Trash2,run:()=>ask(host)})
        }else if(profile){
          actions.push({label:"存档与备份",icon:HardDrive,run:()=>data(profile)},
            {label:"打开实例目录",icon:FolderOpen,run:()=>invoke("open_profile",{id:profile.id}).catch(e=>report(String(e)))})
        }
        if(!t.missing||star)actions.push({label:star?"取消收藏":"收藏",run:toggle,icon:Star})
        if(quick&&star&&!top){
          for(const d of [-1,1]){
            const to=index+d*(same(book.stars[index+d]??null,book.recent)?2:1)
            actions.push({label:d<0?"上移":"下移",icon:d<0?ArrowUp:ArrowDown,disabled:!book.stars[to],run:()=>change(b=>({...b,stars:move(b.stars,index,to-index)}))})
          }
        }
        if(top)actions.push({label:"清除上次游玩记录",run:()=>change(b=>forgetVisit(b,t)),icon:Clock3})
        const game=t.version&&profile&&t.version===profile.version?t.version+" "+loaders[profile.loader]:(t.version||"版本未知")+(t.reason?" 请核对":"")
        const sub=t.missing?tr("目标已丢失或实例已归档"):tr(host?"服务器":"存档")+" "+(quick?profile?.name+" ":"")+(host?(host.group?host.group+" ":"")+host.address:game)
        const more=[sub,visit&&tr("最近游玩 ")+playDate(visit.played_ms),t.reason].filter(Boolean).join("\n")
        const check=ping&&profile?[tr("上次检测在线 ")+playDate(result?.time),ping.version,serverCompatibility(profile,features,ping),ping.motd].filter(Boolean).join("\n"):tr(result?.error)||tr("点击检测服务器状态")
        return <div className={"play-item row"+(same(t,chosen)?" is-picked":"")} key={key} onContextMenu={e=>{if(!locked)open(e,actions)}}>
          <button type="button" className="select-item grow" aria-pressed={same(t,chosen)} disabled={t.missing||locked} onClick={()=>profile&&select(profile,t)}>
            {pic?<img src={pic} className="world-icon" alt="" loading="lazy" decoding="async"/>:<span className="world-icon">{host?<Server/>:<Globe2/>}</span>}
            <span className="grow"><span className="item-title"><b title={t.name} className="ellipsis">{t.name}</b>{top&&<small>{tr("上次游玩")}</small>}</span><small className="ellipsis" title={more}>{sub}</small></span>
          </button>
          {host&&<button title={check+(result?.cooling?tr("\n检测间隔 10 秒"):"")} aria-label={tr("检测 ")+host.name+"　"+statusText(info)} disabled={info==="checking"||result?.cooling} className={"ghost ping"+(ping?" has-result":"")} onClick={()=>query(host.address)}>
            {ping?<><span className="ellipsis">{statusText(info)}</span><small className={"ellipsis"+(mismatch?" protocol-warning":"")}>{mismatch?tr("协议不同"):tr("在线 ")+ping.version}</small></>:<><Signal/>{statusText(info)}</>}
          </button>}
          <button className="ghost square fav" aria-label={star?tr("取消收藏"):tr("收藏")} title={star?tr("取消收藏"):tr("收藏")} aria-pressed={star} onClick={toggle} disabled={!!t.missing&&!star}><Star fill={star?"currentColor":"none"}/></button>
          <button className="ghost square" title={tr("更多操作")} disabled={!actions.length||locked} aria-label={t.name+tr(" 更多操作")} onClick={e=>open(e,actions)}><Ellipsis/></button>
        </div>
      }}</RowBlocks>
      {!items.length&&!busy&&<div className="empty-play">
        <h2>{quick?tr("还没有快捷游玩项"):filter==="服务器"?tr("还没有服务器"):filter==="存档"?tr("还没有存档"):tr("还没有存档或服务器")}</h2>
        {quick&&<p>{tr("在实例里给存档或服务器加星，即可在这里选择。")}</p>}
        <button className="outline" title={quick?tr("在实例中给存档或服务器加星即可收藏"):filter==="服务器"?tr("添加服务器地址并选择首选实例"):tr("启动游戏可以创建世界，也可导入已有存档")} disabled={locked} onClick={()=>quick?select(v):filter==="服务器"?add():data(v)}>
          {quick?tr("查看实例"):filter==="服务器"?tr("添加服务器"):tr("导入存档")}
        </button>
      </div>}
      {busy&&!items.length&&<p className="empty">{tr("正在检查实例…")}</p>}
    </div>
    {menu}
    {history&&<VisitHistory profiles={byProfile} visits={book.visits||[]} select={select} close={()=>showHistory(false)} forget={t=>change(b=>forgetVisit(b,t))}/>}
    {detail&&detailProfile&&<PlayDetails item={detail} profile={detailProfile} features={targets[detail.instance]}
      host={detailHost} result={detailHost&&results.get(detailHost.address)} visit={visits.get(keyOf(detail))}
      query={query} close={()=>inspect(null)} data={()=>data(detailProfile)}/>}
    {edit&&<HostForm profiles={profiles} groups={hostGroups(book.servers)} initial={edit} close={()=>form(null)} save={(server,star)=>{
      if(book.servers.some(s=>s.id!==server.id&&s.address.toLowerCase().replace(/:25565$/,"")===server.address.toLowerCase()))return "该地址已存在，可直接修改首选实例。"
      if(!change(b=>updateHost(b,server,star)))return "保存失败，请检查本地存储权限。"
      if(chosen?.kind==="server"&&chosen.key===server.id)clear()
      const p=profiles.find(p=>p.id===server.instance)
      if(p&&(!quick||!star))select(p)
      set("全部");setGroup("");report("");return ""
    }}/>}
    {remove&&<Modal title={tr("移除服务器")} close={()=>ask(null)}><p>{tr("从 RedTick Launcher 移除「")}{remove.name}{tr("」、收藏和最近访问记录？")}</p><div className="actions end">
      <button onClick={()=>ask(null)}>{tr("取消")}</button><button className="danger" onClick={()=>{if(change(b=>removeHost(b,remove.id))){if(chosen?.kind==="server"&&chosen.key===remove.id)clear();setGroup("");ask(null)}}}><Trash2/>{tr("移除服务器")}</button>
    </div></Modal>}
  </section>
}
