import {latestLabel,tr} from "./locale"
import { useEffect, useMemo, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ArrowLeft, Box, Check, ChevronRight, Coffee, Download, FlaskConical, RefreshCw, Search } from "lucide-react"
import { statusText, TransferSummary, type Transfer } from "./Downloads"
import { ExternalImport, type ExternalConfig } from "./Instances"
import { Packs, PackSummary, packLoader, type Plan } from "./Packs"
import { loaders, nameSeed, ProfileVersion, suggestedName, versionText, type Catalogue, type Profile } from "./Profiles"
export { suggestedName } from "./Profiles"
import { MemoryControl } from "./PerformanceControls"
import type { Budget } from "./Preflight"
import type { Task } from "./Tasks"
import { Hint } from "./Hint"
import { GameCatalogue } from "./GameCatalogue"
import { category, VersionGroups } from "./VersionGroups"
import "./versions.css"

export type Version = {id:string; snapshot:boolean; date:string; series?:string; installed:boolean; java?:number; loaders?:Profile["loader"][]}
const tabs=["全部","正式版","快照版","预发布"] as const
type Tab=typeof tabs[number]
export function matchingVersions(list:Version[],tab:Tab,query:string) {
  const key=query.trim().toLowerCase()
  if(key)return list.filter(v=>{
    if(v.id.toLowerCase().includes(key))return true
    const choices=v.loaders??[]
    if(key==="forge"||key==="neoforge")return choices.includes(key)
    return (v.java&&("java "+v.java).replace(" ","").includes(key.replace(" ","")))||
      choices.some(loader=>loaders[loader].toLowerCase().startsWith(key))
  })
  if(tab==="全部")return list
  return list.filter(v=>{
    const name=category(v)
    return name===tab||(tab==="预发布"&&name==="候选版")
  })
}

type Page="game"|"external"|"pack"
type JavaSettings={globalJava?:number|null;onJavaSettings:()=>void}
type Props=JavaSettings&{
  page:Page;visible?:boolean;plan?:Plan|null;profiles:Profile[];transfer:Transfer;locked:boolean
  onTask:(task:Task)=>void;onCreated:(catalogue:Catalogue)=>void;onPlay:(id:string)=>void
  onBrowsePacks:()=>void;onClearPlan:()=>void
}
type Target={id:string;game:string}
type Draft={page:Page;version:string;loader:Profile["loader"];name:string;pack?:Plan;external?:ExternalConfig}
type Request={page:Page;profile:Profile;ticket?:string;game:string}
type Outcome={request:Request;ok:boolean;error?:string}
type BrowserProps={
  transfer:Transfer;create:(version:string,loader?:Profile["loader"])=>void;locked?:boolean;profiles?:Profile[]
  onList?:(versions:Version[])=>void;hideProgress?:boolean;visible?:boolean
}

export function newGameDraft(version:string,profiles:Profile[]):Draft{
  return {page:"game",name:suggestedName(tr("新实例"),profiles),version,loader:"vanilla"}
}

export function externalDraft(cfg:ExternalConfig,profiles:Profile[]):Draft{
  // For merged Fabric directories keep a custom title after the exact
  // version/loader prefix. The original source metadata remains untouched.
  const prefix=cfg.version+"-"+loaders[cfg.loader]+" "
  const seed=cfg.loader!=="vanilla"&&cfg.name.startsWith(prefix)
    ?cfg.name.slice(prefix.length):nameSeed(cfg)
  return {page:"external",name:suggestedName(seed,profiles),version:cfg.version,loader:cfg.loader,external:cfg}
}

function selectedBuild(draft:Draft,loader:Profile["loader"]){
  if(draft.pack)return {version:draft.pack.game,loader:packLoader(draft.pack)}
  if(draft.external)return {version:draft.external.version,loader:draft.external.loader}
  return {version:draft.version,loader}
}

// IPC payloads contain configuration and an opaque preview ticket only.
// Do not forward external paths, startup arguments, URLs or downloaded file names.
export function installPayload(target:Target,draft:Draft,name:string,loader:Profile["loader"],memory:number){
  const profile:Profile={
    id:target.id,name:name.trim(),...selectedBuild(draft,loader),
    mode:"balanced",color:0,limit:memory||null,inherit:memory===0,
  }
  return {profile,ticket:draft.pack?.ticket}
}

export function Versions({transfer,create,locked,profiles=[],onList,hideProgress,visible=true}:BrowserProps){
  const [list,set]=useState<Version[]|null>(null)
  const [online,browse]=useState(false)
  const [error,fail]=useState("")
  const [tab,choose]=useState<Tab>("全部")
  const [query,search]=useState("")
  const [reload,refresh]=useState(0)
  useEffect(()=>{
    if(!visible)return
    let live=true
    fail("")
    invoke<Version[]>("list_versions")
      .then(result=>{if(live){set(result);onList?.(result)}})
      .catch(e=>{if(live)fail(String(e))})
    return ()=>{live=false}
  },[reload,transfer.task.phase==="complete",onList,visible])
  const matches=useMemo(()=>matchingVersions(list??[],tab,query),[list,tab,query])
  const instances=useMemo(()=>{
    const counts=new Map<string,number>()
    for(const p of profiles)if(!p.archived)counts.set(p.version,(counts.get(p.version)??0)+1)
    return counts
  },[profiles])
  if(online)return <GameCatalogue local={list??[]} create={create} locked={!!locked} close={()=>browse(false)}/>
  return <section className="rt-versions">
    <div className="row"><div className="row grow"><h2><Hint text={tr("可按版本号、Java 版本或加载器名称搜索。同一版本可创建多个实例，共用已校验的游戏文件。")}>{tr("游戏下载")}</Hint></h2></div>
      <label className="rt-install-search"><Search/><input type="search" placeholder={tr("搜索可安装版本")} aria-label={tr("搜索可安装版本")} value={query} onChange={e=>search(e.target.value)}/></label>
      <button onClick={()=>browse(true)}>{tr("官方目录")}<ChevronRight/></button>
    </div>
    <div className="row rt-versions-filter">
      <div className="tabs grow">{tabs.map(t=>
        <button key={t} aria-pressed={!query.trim()&&tab===t} onClick={()=>{choose(t);search("")}}>{tr(t)}</button>
      )}</div>
      <button className="ghost" disabled={transfer.running} onClick={()=>refresh(n=>n+1)}><RefreshCw/>{tr("刷新本地状态")}</button>
    </div>
    {!hideProgress&&transfer.task.phase!=="idle"&&<TransferSummary transfer={transfer}/>}
    {error?<p role="alert">{tr(error)}</p>:!list?<p>{tr("正在读取版本列表…")}</p>
      :!matches.length?<p>{query.trim()?tr("没有匹配的可安装版本。可在「官方目录」查询历史版本和加载器。"):tr("此分类暂无版本。")}</p>
      :<VersionGroups key={tab+":"+query.trim()} items={matches} query={query} row={(v,latest)=>{
          const copies=instances.get(v.id)??0
          const type=category(v)
          return <button key={v.id} className="rt-version-option" disabled={locked} onClick={()=>create(v.id)}>
            <span className="rt-install-icon">{v.snapshot?<FlaskConical/>:<Box/>}</span>
            <span className="grow"><b>{v.id}</b>{latest&&<small className="rt-install-latest">{latestLabel(type)}</small>}
              <small>{!latest&&tr(type)+"　"}{v.date}{v.java?"　Java "+v.java:""}{v.loaders?.includes("forge")?"　Forge":v.loaders?.includes("neoforge")?"　NeoForge":""}{v.installed?tr("　已有本地文件"):""}</small>
            </span>
            {copies>0&&<small>{copies} {tr("个实例")}</small>}
            <span className="rt-version-action">{v.installed?tr("新建实例"):tr("安装")}<ChevronRight/></span>
          </button>
        }}/>}
  </section>
}

export function InstallCenter(props:Props){
  const {page,transfer,profiles,locked,onBrowsePacks}=props
  const [list,record]=useState<Version[]>([])
  const [draft,edit]=useState<Draft|null>(null)
  const [outcome,finish]=useState<Outcome|null>(null)
  const [pending,setPending]=useState<Request|null>(null)
  const current=useRef<Request|null>(null)
  const latest=useRef(props)
  latest.current=props
  const disabled=locked||transfer.running||!!pending
  const {task}=transfer
  const preview=(plan:Plan)=>{
    finish(null)
    edit({page:"pack",name:suggestedName(plan.name,profiles),version:plan.game,loader:packLoader(plan),pack:plan})
  }
  const lastTicket=useRef("")
  useEffect(()=>{
    if(props.plan&&props.plan.ticket!==lastTicket.current){
      lastTicket.current=props.plan.ticket
      preview(props.plan)
    }
  },[props.plan])
  function clear(){
    if(draft?.page==="pack")props.onClearPlan()
    edit(null);finish(null)
  }
  function report(req:Request,info:Omit<Task,"name"|"target"|"id">) {
    latest.current.onTask({id:"install-"+req.profile.id,name:tr(req.ticket?"整合包 ":req.page==="external"?"导入配置 ":"游戏下载 ")+req.profile.version,
      target:req.profile.name+" "+tr(loaders[req.profile.loader]),...info})
  }
  useEffect(()=>{
    const req=current.current
    if(!req||task.id!==req.profile.id||task.phase!=="running")return
    report(req,{
      phase:task.stage==="publish"?"installing":task.stage==="java"||!task.downloaded?"verifying":"running",
      message:task.message||statusText(task),done:task.done,total:task.total,
      bytes:task.downloaded||undefined,speed:task.speed||undefined,
      cancel:task.stage==="publish"||transfer.pausing?undefined:transfer.stop,
    })
  },[task,transfer.pausing])

  async function submit(req:Request){
    const ui=latest.current
    if(current.current?.profile.id===req.profile.id||ui.profiles.some(v=>v.id===req.profile.id))return
    if(current.current||ui.transfer.running||ui.locked){
      report(req,{phase:"failed",message:"请等待当前操作结束后重试。",retry:()=>void submit(req)})
      return
    }
    current.current=req
    setPending(req);finish(null)
    report(req,{phase:"verifying",message:"检查独立 Java"})
    try{
      const data=await ui.transfer.install(req.profile,req.ticket)
      latest.current.onCreated(data)
      finish({request:req,ok:true})
      report(req,{phase:"complete",message:tr("安装完成 ")+req.game})
    }catch(e){
      const error=String(e),cancelled=error.includes("取消"),paused=error.includes("已暂停")
      finish({request:req,ok:false,error:cancelled?"已取消安装。完整的游戏文件可复用。":error})
      report(req,{phase:paused?"paused":cancelled?"cancelled":"failed",message:error,
        retry:paused||cancelled||error.includes("预览已失效")?undefined:()=>void submit(req)})
    }finally{
      current.current=null
      setPending(null)
    }
  }
  const config=draft?.page===page?draft:null
  const done=outcome?.request.page===page?outcome:null
  const success=done&&(done.ok||profiles.some(p=>p.id===done.request.profile.id))
  const inProgress=pending?.page===page
  const showForm=!!config&&!success&&!inProgress
  const showList=!showForm&&!success&&!inProgress
  return <div className="rt-install">
    {inProgress&&<><div className="row"><h2><Hint text={tr("切换页面后下载会继续。提交前取消不会影响已有实例。")}>{tr("正在安装")}</Hint></h2></div><TransferSummary transfer={transfer}/></>}
    {success&&<div className="rt-install-complete">
      <div className="row"><Check/><h2>{tr("安装完成")}</h2></div>
      <h3>{done.request.profile.name}</h3>
      <p>{versionText(done.request.profile)}</p>
      <p>{done.request.game}</p>
      <div className="actions">
        <button className="primary" disabled={locked} onClick={()=>{props.onPlay(done.request.profile.id);clear()}}>{tr("前往启动")}<ChevronRight/></button>
        <button className="ghost" onClick={clear}>{tr("继续安装")}</button>
      </div>
    </div>}
    {draft&&!success&&<div hidden={!showForm}>
      <InstallForm key={draft.page+draft.version+(draft.pack?.ticket??draft.external?.path??"")} draft={draft} info={list.find(v=>v.id===draft.version)}
        globalJava={props.globalJava} onJavaSettings={props.onJavaSettings}
        profiles={profiles} locked={disabled} submit={submit} back={clear} error={done?.error}/>
    </div>}
    <div hidden={!showList||page!=="game"}>
      <Versions transfer={transfer} visible={props.visible!==false&&page!=="pack"&&showList} hideProgress={!!task.id} profiles={profiles} locked={disabled} onList={record}
        create={(version,loader="vanilla")=>{finish(null);edit({...newGameDraft(version,profiles),loader})}}/>
    </div>
    <div hidden={!showList||page!=="external"}><ExternalImport ids={list.map(x=>x.id)} locked={disabled}
      onImport={cfg=>{finish(null);edit(externalDraft(cfg,profiles))}}/></div>
    {showList&&page==="pack"&&<Packs profiles={profiles} locked={disabled} onPreview={preview} onBrowse={onBrowsePacks}/>}
  </div>
}

export function InstallForm({draft,profiles,locked,submit,back,error,info,globalJava,onJavaSettings}:JavaSettings&{
  info?:Version;
  draft:Draft;profiles:Profile[];locked:boolean;submit:(request:Request)=>void;back:()=>void;error?:string
}){
  const [name,rename]=useState(draft.name),[loader,choose]=useState(draft.loader)
  const [memory,limit]=useState(0)
  const [budget,measure]=useState<Budget|null>(null)
  const [target,setTarget]=useState<Target|null>(null)
  const [problem,fail]=useState(""),[runtime,check]=useState("")
  const [reload,refresh]=useState(0)
  const {external}=draft
  const [pack,changePack]=useState(draft.pack)
  const [choosingPack,setChoosingPack]=useState(false)
  const build=selectedBuild(draft,loader)
  const choices=info?.loaders??(draft.version.startsWith("26.")?["vanilla","fabric193","fabric201"] as const:["vanilla"] as const)
  const fabric=choices.filter(v=>v==="fabric201"||v==="fabric193")
  const [major,matchJava]=useState<number|undefined>(info?.java??(draft.version.startsWith("26.")?25:undefined))
  // Choosing a manual memory limit makes the new profile independent.
  // Its Java selection then defaults to automatic, as in installPayload.
  const wrongJava=memory===0&&globalJava!=null&&major!=null&&globalJava!==major
  const conflict=profiles.some(p=>p.name.toLowerCase()===name.trim().toLowerCase())
  const stale=!!pack&&error?.includes("预览已失效")
  const valid=!wrongJava&&!choosingPack&&(!pack||!!pack.files?.length||!!pack.config_size)&&(!info?.loaders||info.loaders.includes(build.loader))&&!!target&&!!name.trim()&&!conflict&&!locked&&!!runtime&&runtime!=="changed"&&runtime!=="path"&&!stale
  const label=pack?"安装整合包":external?"导入配置":"游戏下载"
  useEffect(()=>{
    let live=true
    fail("")
    check("")
    setTarget(null)
    invoke<Target>("installation_target").then(value=>{if(live)setTarget(value)}).catch(e=>{if(live)fail(String(e))})
    const required=info?.java?Promise.resolve(info.java):invoke<number>("runtime_required",{version:draft.version})
    required.then(major=>{
      if(!live)return
      matchJava(major)
      return invoke<{major:number;state:string}[]>("runtime_list").then(list=>{if(live)check(list.find(v=>v.major===major)?.state??"unknown")})
    }).catch(()=>{if(live)check("unknown")})
    return ()=>{live=false}
  },[reload,draft.version,info?.java])
  return <form className="rt-install-form" onSubmit={e=>{
    e.preventDefault()
    if(!target||!valid)return
    submit({...installPayload(target,{...draft,pack},name,loader,memory),page:draft.page,game:target.game})
  }}>
    <div className="row"><button type="button" className="ghost" onClick={back}><ArrowLeft/>{tr("返回")}</button><h2 className="grow">{tr(label)}</h2></div>
    {pack&&<PackSummary plan={pack} onChange={changePack} onPending={setChoosingPack} locked={locked}/>}
    {external&&<section>
      <p>{tr("来源")}　{external.path}</p>
      <p>{tr("只读导入名称、版本和加载器，不复制账号、模组、存档或配置。")}</p>
      {external.hint&&<p role="alert">{tr("已根据版本目录名称推断游戏版本为")} {build.version}{tr("，请核对后再导入。")}</p>}
    </section>}
    <label className="field">{tr("实例名称")}
      <input value={name} maxLength={36} required onChange={e=>rename(e.target.value)} placeholder={tr("输入一个便于识别的名称")}/>
    </label>
    {conflict&&<p role="alert">{tr("已有同名实例，请更换名称。已归档实例也会保留原名。")}</p>}
    {!pack&&!external&&<>
      <div className="field"><div className="row"><Hint text={tr("仅列出与所选游戏版本兼容的加载器。")}>{tr("加载器")}</Hint></div>
        <div className="rt-install-loaders">
          <button type="button" aria-pressed={loader==="vanilla"} onClick={()=>choose("vanilla")}>{tr("原版")}</button>
          {fabric.length>0&&<button type="button" aria-pressed={loader.startsWith("fabric")} onClick={()=>choose(loader.startsWith("fabric")?loader:fabric[0])}>Fabric</button>}
          {choices.map(l=>l==="forge"||l==="neoforge"?<button type="button" key={l} aria-pressed={loader===l} onClick={()=>choose(l)}>{l==="forge"?"Forge":"NeoForge"}</button>:null)}
          {loader.startsWith("fabric")&&fabric.length>1&&<select aria-label={tr("Fabric 版本")} value={loader} onChange={e=>choose(e.target.value as Profile["loader"])}>
            {fabric.map(f=><option key={f} value={f}>{tr(loaders[f].replace("Fabric ",""))}</option>)}
          </select>}
        </div>
      </div>
    </>}
    <ProfileVersion value={build}/>
    <div className="row rt-install-java"><Coffee/><div className="grow"><b>{tr("独立 Java")} {major??tr("自动匹配")}</b>
      {wrongJava?<div role="alert">
        <p>{tr("此实例将继承全局 Java")} {globalJava}{tr("，但游戏需要 Java")} {major}{tr("。请将全局 Java 改为自动匹配，或在下方高级设置中取消继承。")}</p>
        <button type="button" disabled={locked} onClick={onJavaSettings}>{tr("前往游戏与性能")}</button>
      </div>:
      <p>{runtime==="path"?tr("当前系统的 Java 8 无法识别此路径，请在数据与资源管理中选择新的英文空目录并重启。"):runtime==="present"?tr("已检测到匹配版本，安装时将完整校验"):runtime==="missing"?tr("将自动安装并校验所需的 Temurin 运行环境"):runtime==="changed"?tr("校验失败，已保留原目录，请检查 RedTick Launcher 独立 Java 后重试"):runtime==="unknown"?tr("将在安装时再次检查"):tr("正在检查本地运行环境…")}</p>
      }
    </div></div>
    <details onToggle={e=>{
      if(e.currentTarget.open)invoke<Budget>("memory_budget").then(measure).catch(()=>measure(null))
    }}>
      <summary>{tr("高级设置")}</summary>
      <MemoryControl value={memory||null} mode="balanced" budget={budget} disabled={locked} inheritOnAuto onChange={value=>limit(value??0)}/>
    </details>
    <section className="rt-install-review">
      <b>{tr("实例目录")}</b>
      <p>{target?.game||tr("正在准备独立目录…")}</p>
    </section>
    {info?.loaders&&!info.loaders.includes(build.loader)&&<p role="alert">{tr("此游戏版本暂不支持指定加载器，无法导入。")}</p>}
    {problem&&<p role="alert">{tr(problem)}</p>}
    {error&&<p role="alert">{tr(error)}</p>}
    <div className="actions">{stale?<button type="button" className="primary" onClick={back}>{tr("重新选择整合包")}</button>:
      <button className="primary" type="submit" disabled={!valid}><Download/>{error?tr("重试安装"):tr("确认安装")}</button>}
      {(problem||runtime==="changed"||runtime==="path")&&<button type="button" onClick={()=>refresh(n=>n+1)}>{tr("重新检查")}</button>}
    </div>
  </form>
}
