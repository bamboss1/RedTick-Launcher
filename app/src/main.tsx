import {tr} from "./locale"
import {useAppearance} from "./locale"
import {createRoot} from "react-dom/client"
import {useCallback, useEffect, useMemo, useRef, useState} from "react"
import {RowBlocks} from "./RowBlocks"
import {invoke} from "@tauri-apps/api/core"
import {Shirt, Cuboid, ChartColumn, Archive, ArrowDown, ArrowUp, Blocks, Box, Boxes, Copy, Database, Ellipsis, FolderInput, FolderOpen, Gauge, Globe, Info, Layers, Map as MapIcon, FileBox, Star, Package, Pencil, Plus, RefreshCw, Settings2, Sun, X, Zap} from "lucide-react"
import {DownloadIndicator, downloadSummary} from "./DownloadIndicator"
import "./style.css"
import "./appearance.css"
import {Rail, TitleBar, useMenu, type Action, type Page} from "./Desktop"
import {Editor, copyProfile, versionText, type Profile, type Catalogue} from "./Profiles"
import {Diagnostics, useAccount, type Launch} from "./Online"
import {Help, type HelpPage} from "./Help"
import {readSetting} from "./LocalPlay"
import {LaunchPanel} from "./LaunchPanel"
import {type Item, type Target, resolveItem, afterExit, move, targetIds, useBook, useTargets} from "./Playbook"
import {PlayList} from "./PlayList"
import {Preferences, TargetSelect, sections, usePreferences, type Section} from "./Preferences"
import {JobList, Modal, useJobs, type Task} from "./Tasks"
import {useTransfer, Downloads, hasTransferStatus, TransferStatus} from "./Downloads"
import {InstallCenter} from "./Versions"
import type {Plan} from "./Packs"
import {Explore} from "./Explore"
import {ResourceBrowser} from "./Market"
import {ProfileTools} from "./ProfileTools"
import {ResourceManager, SavedResources} from "./ResourceCenter"
import type {Kind} from "./marketClient"
import {SkinGallery} from "./SkinGallery"
import {Recovery} from "./Recovery"

const topics={manage:"资源管理",game:"游戏下载",mod:"模组",modpack:"整合包",shader:"光影包",resourcepack:"资源包",datapack:"数据包",world:"世界地图",favorites:"收藏资源",skins:"皮肤",schematics:"投影",explore:"多源搜索"}
type Topic=keyof typeof topics
const sources=[
  {label:"官方资源",topics:["game"]},
  {label:"社区资源",topics:["favorites","explore","mod","modpack","shader","resourcepack","datapack","world"]}
] as const
const icons={favorites:Star,explore:Globe,skins:Shirt,schematics:Cuboid,game:Box,mod:Blocks,shader:Sun,resourcepack:Layers,modpack:Package,datapack:FileBox,world:MapIcon}
const settingIcons={stats:ChartColumn,general:Settings2,game:Gauge,network:Globe,data:Database,about:Info}
const resourceKey="rt.resources.instance"
function App(){
  const {language}=useAppearance()
  const [page,go]=useState<Page>("start"),[quick,showQuick]=useState(true)
  const [topic,choose]=useState<Topic>("game")
  const [managed,manage]=useState(()=>readSetting("rt.manage.instance")||"")
  const [managedKind,selectKind]=useState<Kind|"datapack"|"schematics">("mod")
  const [tools,openTools]=useState<Profile|null>(null)
  const [section,settingsPage]=useState<Section>("general"),[scope,scopeTo]=useState("")
  const [source,sourcePage]=useState<"game"|"external"|"pack">("game")
  const [pack,preview]=useState<Plan|null>(null),[showInstall,mount]=useState(false)
  const [packBrowser,browsePacks]=useState(false)
  const [catalogue,store]=useState<Catalogue|null>(null),[error,fail]=useState("")
  const [target,point]=useState<Target|null>(null),[selecting,wait]=useState(false)
  const [editor,edit]=useState<Profile|null>(null),[archiving,confirm]=useState<Profile|null>(null)
  const [drawer,tasks]=useState(false),[repairing,repair]=useState<Pick<Profile,"version"|"loader">|null>(null)
  const [resource,assign]=useState(()=>readSetting(resourceKey)||"")
  const [revision,reload]=useState(0),[cache,flush]=useState(0)
  const [notice,say]=useState(""),[closing,warn]=useState(false)
  const [help,showHelp]=useState<HelpPage|null>(null),[diagnostic,diagnose]=useState<Profile|null>(null)
  const {menu,open}=useMenu()
  const account=useAccount(),prefs=usePreferences(),transfer=useTransfer(prefs.value.mode==="light",store,account.playing||selecting),jobs=useJobs()
  const v=catalogue?.entries.find(p=>p.id===catalogue.active&&!p.archived)
  const book=useBook(v?.id||"")
  const profiles=useMemo(()=>{
    const order=new Map(book.data.order.map((id,index)=>[id,index]))
    return (catalogue?.entries||[]).filter(p=>!p.archived)
      .sort((a,b)=>(order.get(a.id)??order.size)-(order.get(b.id)??order.size))
  },[catalogue,book.data.order])
  const dest=profiles.find(p=>p.id===resource)||v||profiles[0]
  useEffect(()=>{
    if(page==="library"&&topic!=="game"&&topic!=="manage"&&topic!=="skins"&&topic!=="world"&&topic!=="modpack"&&dest&&dest.id!==resource)chooseResource(dest.id)
  },[page,topic,dest?.id,resource])
  const manager=profiles.find(p=>p.id===managed)??profiles[0]
  const failed=profiles.find(p=>p.id===account.failedId)
  function chooseManager(id:string){
    manage(id)
    try{localStorage.setItem("rt.manage.instance",id)}catch{fail(tr("管理实例仅在本次打开时有效。"))}
  }
  const scopeProfile=profiles.find(p=>p.id===scope)
  const locked=account.playing||selecting
  const otherJobs=jobs.jobs.filter(t=>!transfer.manages(t.id))
  const count=downloadSummary(jobs.active,transfer)?.count??0
  const needed=useMemo(()=>targetIds(v?.id,quick,profiles,book),[v?.id,quick,profiles,book.data,book.error,book.ready])
  const world=useTargets(needed,revision,page!=="start"||account.playing)
  const missing=v&&world.map[v.id]?.needs_install
  useEffect(()=>{
    if(transfer.task.phase==="complete"||transfer.runtime.state==="ready")reload(n=>n+1)
  },[transfer.task.phase,transfer.runtime.state])
  const item=useMemo(()=>target&&target.instance===v?.id?resolveItem(target,book.data,world.map,profiles):null,
    [target,v?.id,book.data,world.map,profiles])
  const selected=profiles.find(p=>p.id===scope)||v
  const body=useRef<HTMLDivElement>(null)
  const initializing=useRef(false)
  function init(){
    if(initializing.current)return
    initializing.current=true
    fail("");invoke<Catalogue>("profiles").then(store).catch(e=>fail(String(e))).finally(()=>{initializing.current=false})
  }
  useEffect(init,[])
  useEffect(()=>{
    // HTML file drop is enabled for local PNGs. Never navigate on a drop anywhere.
    function stay(e:DragEvent){e.preventDefault()}
    window.addEventListener("dragover",stay);window.addEventListener("drop",stay)
    return ()=>{window.removeEventListener("dragover",stay);window.removeEventListener("drop",stay)}
  },[])
  useEffect(()=>{body.current?.scrollTo(0,0)},[page,topic,source,section,packBrowser])
  useEffect(()=>{if(!notice)return;const timer=setTimeout(()=>say(""),5500);return ()=>clearTimeout(timer)},[notice])
  const onTask=useCallback((task:Task)=>{
    jobs.onTask(task)
    if(prefs.value.notifications&&["failed","complete","cancelled","paused"].includes(task.phase)){
      say(task.name+" "+({failed:tr("任务失败"),complete:tr("已完成"),cancelled:tr("已取消"),paused:tr("已暂停")} as Record<string,string>)[task.phase])
    }
  },[jobs.onTask,prefs.value.notifications])
  function pageTo(p:Page){
    if(p==="library")mount(true)
    if(p==="start"&&page!=="start")reload(n=>n+1)
    if(p==="settings"&&page!=="settings"){scopeTo("");settingsPage("general")}
    go(p)
  }
  useEffect(()=>{
    function shortcut(e:KeyboardEvent){
      if(e.defaultPrevented||e.isComposing||e.altKey||e.shiftKey||e.metaKey||e.repeat)return
      if(document.querySelector("dialog[open],.flyout"))return
      if(e.key==="F1"&&!e.ctrlKey){e.preventDefault();showHelp("start");return}
      if(!e.ctrlKey)return
      if(e.key.toLowerCase()==="f"){
        const inputs=body.current?.querySelectorAll<HTMLInputElement>('input[type=search],.rb-search input,.search input,.rt-install-search input')
        const input=Array.from(inputs??[]).find(el=>!el.disabled&&el.getClientRects().length)
        if(input){e.preventDefault();input.focus();input.select()}
        return
      }
      const route=({"1":"start","2":"library","3":"settings"} as const)[e.key as "1"|"2"|"3"]
      if(route){e.preventDefault();pageTo(route)}
    }
    window.addEventListener("keydown",shortcut)
    return ()=>window.removeEventListener("keydown",shortcut)
  },[page])
  function resources(kind:Topic,where:"game"|"external"|"pack"="game"){
    if(kind==="schematics"){
      selectKind("schematics");choose("manage");go("library");return
    }
    mount(true);choose(kind);browsePacks(kind==="modpack"&&where!=="pack");sourcePage(kind==="modpack"?"pack":where);go("library")
  }
  function install(){resources("game")}
  function chooseResource(id:string){
    assign(id)
    try{localStorage.setItem(resourceKey,id)}catch{fail(tr("安装目标只在本次打开时有效。"))}
  }
  function settingsFor(p:Profile,section:Section){scopeTo(p.id);settingsPage(section);go("settings")}
  function manageResources(profile?:Profile){
    if(profile){chooseManager(profile.id);selectKind("mod")}
    else if(topic==="mod"||topic==="shader"||topic==="resourcepack"||topic==="datapack")selectKind(topic)
    choose("manage");go("library")
  }
  const selectingNow=useRef(false),launchLock=useRef(false)
  async function selectId(id:string,t?:Item){
    if(selectingNow.current||launchLock.current||account.playing)return
    selectingNow.current=true;wait(true);fail("");account.clearNotice()
    try{
      if(v?.id!==id)store(await invoke<Catalogue>("switch_profile",{id}))
      point(t||null);if(!t)showQuick(false);go("start")
      if(v?.id!==id||page!=="start")reload(n=>n+1)
    }catch(e){fail(String(e))}finally{selectingNow.current=false;wait(false)}
  }
  async function save(p:Profile){
    const next=await invoke<Catalogue>("save_profile",{profile:p})
    store(next);fail("")
    if(!p.id){point(null);showQuick(false);go("start");reload(n=>n+1)}
  }
  async function archive(p:Profile){
    if(locked||selectingNow.current||launchLock.current)return
    selectingNow.current=true;fail("");wait(true)
    try{
      const next=await invoke<Catalogue>("archive_profile",{id:p.id,archived:!p.archived})
      store(next);confirm(null);reload(n=>n+1)
    }catch(e){confirm(null);fail(String(e))}finally{selectingNow.current=false;wait(false)}
  }
  async function start(request:Launch){
    if(!v||locked||account.busy||count||launchLock.current||selectingNow.current||prefs.busy)return
    if(missing){repair(v);return}
    launchLock.current=true;fail("")
    try{
      const result=await account.launch(v,request)
      if(result?.code===0)book.change(b=>afterExit(b,v.id,result,world.map[v.id]))
      reload(n=>n+1)
    }finally{launchLock.current=false}
  }
  function reorder(p:Profile,delta:number){book.change(b=>({...b,order:move(profiles.map(v=>v.id),profiles.indexOf(p),delta)}))}
  function profileActions(p:Profile,i:number):Action[]{
    return [
      {label:tr("实例管理"),icon:Database,run:()=>openTools(p)},
      {label:tr("实例设置"),icon:Settings2,run:()=>settingsFor(p,"game")},
      {label:tr("重命名与配置"),icon:Pencil,run:()=>edit(p)},
      {label:tr("管理模组"),icon:Blocks,run:()=>manageResources(p)},
      {label:tr("存档与备份"),icon:Database,run:()=>settingsFor(p,"data")},
      {label:tr("打开目录"),icon:FolderOpen,run:()=>invoke("open_profile",{id:p.id}).catch(e=>fail(String(e)))},
      {label:tr("复制配置"),icon:Copy,run:()=>edit(copyProfile(p,catalogue?.entries||profiles))},
      {label:tr("校验修复"),icon:RefreshCw,disabled:count>0,run:()=>{repair(p);void transfer.run(p.version,p.loader)}},
      {label:tr("上移"),divider:true,icon:ArrowUp,disabled:i===0,run:()=>reorder(p,-1)},
      {label:tr("下移"),icon:ArrowDown,disabled:i===profiles.length-1,run:()=>reorder(p,1)},
      {label:tr("从列表移除"),divider:true,icon:Archive,run:()=>confirm(p)}
    ]
  }
  const adding:Action[]=[
    {label:tr("安装新游戏"),icon:Boxes,run:install},
    {label:tr("导入现有游戏 / PCL2 实例"),icon:FolderInput,run:()=>resources("game","external")},
    {label:tr("导入整合包"),icon:Package,run:()=>resources("modpack","pack")}
  ]
  const browsing=topic!=="explore"&&topic!=="skins"&&topic!=="schematics"&&topic!=="game"&&topic!=="manage"&&topic!=="favorites"&&topic!=="world"&&(topic!=="modpack"||packBrowser)
  const feedback=error||prefs.error||book.error
  const close=()=>invoke("window_action",{action:"close"}).catch(e=>fail(String(e)))
  const model=prefs.value
  // The transfer and game-status timers update the title bar independently.
  // Do not reconcile hundreds of unchanged play rows on every progress tick.
  const playList=useMemo(()=>page==="start"&&
    <PlayList key={cache} profiles={profiles} profile={v} quick={quick} targets={world.map} busy={world.pending}
      error={Object.values(world.errors)[0]} chosen={item} select={(p,t)=>selectId(p.id,t)} locked={locked}
      book={book.data} change={book.change} clear={()=>point(null)} data={p=>settingsFor(p,"data")}
      refresh={()=>reload(n=>n+1)}/>,
    [language,page,cache,profiles,v,quick,world.map,world.pending,world.errors,item,locked,account.playing,book.data,book.change])
  function retry(){
    if(book.error)book.retry()
    if(prefs.error)void prefs.write()
    if(error)init()
  }
  return <div className={"app"+(model.compact?" dense":"")+(model.animation&&model.mode!=="light"?"":" still")}>
    <TitleBar close={()=>count&&!account.playing?warn(true):close()}>
      {!!notice&&!drawer&&!repairing&&<button className="task-note" title={tr(notice)} aria-live="polite" onClick={()=>{say("");tasks(true)}}><span className="ellipsis">{tr(notice)}</span></button>}
      <DownloadIndicator active={jobs.active} transfer={transfer} open={()=>tasks(true)}/>
    </TitleBar>
    <div className="desktop">
      <Rail page={page} go={pageTo}/>
      <aside className="sidebar" aria-label={tr("二级导航")}>
        {page==="start"?<>
          <button className="side-link quick-link" aria-current={quick?"page":undefined} onClick={()=>{showQuick(true);point(null)}}><Zap/>{tr("快捷游玩")}</button>
          <div className="group-title"><span>{tr("游戏实例")}</span><button className="ghost square" title={tr("新建或导入实例")} aria-label={tr("新建或导入实例")} onClick={e=>open(e,adding)}><Plus/></button></div>
          <div className="profile-list">
            <RowBlocks rows={profiles} itemHeight={66}>{(p,i)=><div key={p.id} className={"profile-line"+(v?.id===p.id?" current":"")} onContextMenu={e=>{if(!locked)open(e,profileActions(p,i))}}>
              <button className="pick-profile" title={p.name+" "+versionText(p)} disabled={locked} aria-pressed={v?.id===p.id} onClick={()=>selectId(p.id)}>
                <span className="grow"><b className="ellipsis">{p.name}</b><small>{versionText(p)}</small></span>
              </button>
              <button className="ghost square more" disabled={locked} title={tr("实例操作")} aria-label={p.name+tr(" 实例操作")} onClick={e=>open(e,profileActions(p,i))}><Ellipsis/></button>
            </div>}</RowBlocks>
            {!profiles.length&&<p className="hint">{catalogue?tr("暂无实例"):tr("读取实例…")}</p>}
          </div>
        </>:page==="library"?<>
          <button className="side-link resource-manager" aria-current={topic==="manage"?"page":undefined} onClick={()=>manageResources()}><Database/>{tr("资源管理")}</button>
          {sources.map(group=>
          <div key={group.label} className="source-group" role="group" aria-label={tr(group.label)}>
            <div className="source-label">{tr(group.label)}</div>
            {group.topics.map(k=>{
              const Icon=icons[k]
              return <button key={k} className={k==="favorites"?"side-link saved-entry":"side-link"} data-topic={k} aria-current={topic===k?"page":undefined}
                onClick={()=>resources(k)}><Icon/>{tr(topics[k])}</button>
            })}
          </div>)}
          <div className="source-group" role="group" aria-label={tr("本地资源")}>
            <div className="source-label">{tr("本地资源")}</div>
            {(["skins","schematics"] as const).map(k=>{
              const Icon=icons[k]
              return <button key={k} className="side-link" aria-current={topic===k?"page":undefined}
                onClick={()=>resources(k)} data-topic={k}><Icon/>{tr(topics[k])}</button>
            })}
          </div>
        </>:<>
          {(Object.keys(sections) as Section[]).map(k=>{const Icon=settingIcons[k];return <button key={k} className="side-link" aria-current={section===k?"page":undefined} onClick={()=>{settingsPage(k);scopeTo("")}}><Icon/>{tr(sections[k])}</button>})}</>}
      </aside>
      <main className="workspace">
        {page==="start"&&v&&missing&&!feedback&&!account.notice&&!count&&<div role="status" className="feedback row">
          <span className="grow">{tr("此实例还需准备游戏文件或独立 Java。确认后才会下载。")}</span>
          <button disabled={locked} onClick={()=>repair(v)}>{tr("校验与修复")}</button>
        </div>}
        {feedback&&<div role="alert" className="feedback row"><span className="grow">{tr(feedback)}</span><button onClick={retry}>{tr("重试")}</button>{error&&catalogue&&<button className="ghost square" aria-label={tr("关闭错误提示")} onClick={()=>fail("")}><X/></button>}</div>}
        {account.notice&&page==="start"&&<div role="status" className="feedback row"><span className="grow">{tr(account.notice)}</span>
          {failed&&<button disabled={locked} onClick={()=>diagnose(failed)}>{tr("查看诊断")}</button>}
          <button aria-label={tr("关闭提示")} className="ghost square" onClick={account.clearNotice}><X/></button></div>}
        <div ref={body} className={"main-scroll"+(page==="start"?" start-screen":"")}>
          <Recovery area="workspace" view={[page,section,topic,v?.id].join("/")}>
          {catalogue&&playList}
          {showInstall&&<div hidden={page!=="library"||!(topic==="game"||topic==="modpack"&&!browsing)}>
            <InstallCenter page={source} visible={page==="library"&&(topic==="game"||topic==="modpack"&&!browsing)} profiles={catalogue?.entries||[]} transfer={transfer} locked={locked||prefs.busy} onTask={onTask} onCreated={store} onPlay={selectId}
              globalJava={model.java} onJavaSettings={()=>{scopeTo("");settingsPage("game");go("settings")}}
              plan={pack} onBrowsePacks={()=>browsePacks(true)} onClearPlan={()=>preview(null)}/>
          </div>}
          {page==="library"&&topic==="explore"&&<Explore profiles={profiles} profile={dest??null} choose={chooseResource} locked={locked} create={install}
            onTask={onTask} onPack={plan=>{preview(plan);resources("modpack","pack")}} open={kind=>resources(kind,"pack")}/>}
          {page==="library"&&topic==="skins"&&<SkinGallery/>}
          {page==="library"&&topic==="manage"&&<ResourceManager profiles={profiles} profile={manager} choose={chooseManager} kind={managedKind} select={selectKind}
            locked={locked||!!count} onTask={onTask} create={install} tools={openTools} browse={kind=>resources(kind)} revision={revision}/>}
          {page==="library"&&topic==="favorites"&&<SavedResources profiles={profiles} profile={dest} choose={chooseResource} locked={locked} create={install}
            onTask={onTask} onPack={plan=>{preview(plan);resources("modpack","pack")}}/>}
          {page==="library"&&topic==="world"&&<>
            <div className="row page-title"><h1 className="grow">{tr("世界地图")}</h1></div>
            <p className="rb-note">{tr("等待 CurseForge 授权后开放。")}</p>
          </>}
          {page==="library"&&browsing&&<>
            <div className="row page-title"><h1 className="grow">{tr(topics[topic])}</h1>
              {topic==="modpack"?<button onClick={()=>resources("modpack","pack")}><FolderInput/>{tr("导入、导出与更新")}</button>:
                dest?<TargetSelect label={tr("安装到")} profiles={profiles} id={dest.id} choose={chooseResource}/>:<button onClick={install}>{tr("创建实例")}</button>}
            </div>
            <ResourceBrowser kind={topic} profile={topic==="modpack"?null:dest||null} installed={false} locked={locked} create={install} onTask={onTask}
              onPack={plan=>{preview(plan);resources("modpack","pack")}}/>
          </>}
          {page==="settings"&&<Preferences help={showHelp} section={section} settings={prefs} profiles={catalogue?.entries||[]} current={v} target={selected} choose={scopeTo}
            edit={edit} archive={archive} locked={locked} minimize={account.minimize} toggle={account.toggle} downloads={()=>tasks(true)} repair={repair}
            openManager={manageResources} clearCache={()=>{world.clear();flush(x=>x+1)}}
            back={scopeProfile?()=>pageTo("start"):undefined}/>}
          </Recovery>
        </div>
      </main>
      {page==="start"&&<Recovery area="launch" view={v?.id}><LaunchPanel help={()=>showHelp("account")} loading={!catalogue} account={account} profile={v} item={item} features={v?world.map[v.id]:undefined}
        locked={locked||!!count||prefs.busy} start={start} skin={model.skin} manageSkins={()=>{choose("skins");go("library")}} prefer={model.direct} setPrefer={direct=>prefs.patch({direct})} clear={()=>point(null)} install={install}/></Recovery>}
    </div>
    {menu}
    {help&&<Help initial={help} close={()=>showHelp(null)}/>}
    {diagnostic&&<Modal title={tr("启动诊断　")+diagnostic.name} close={()=>diagnose(null)}>
      <Diagnostics profile={diagnostic} locked={locked} actions={{
        repair:()=>{diagnose(null);repair(diagnostic)},
        settings:()=>{diagnose(null);settingsFor(diagnostic,"game")},
        mods:()=>{diagnose(null);manageResources(diagnostic)}
      }}/>
    </Modal>}
    {drawer&&<Modal title={tr("下载任务")} drawer close={()=>tasks(false)}><TransferStatus transfer={transfer}/>
      {(otherJobs.length>0||!hasTransferStatus(transfer))&&<JobList jobs={otherJobs}/>}</Modal>}
    {repairing&&<Modal title={tr("校验与修复")} close={()=>repair(null)}>
      {account.playing?<p>{tr("退出游戏后可校验和修复游戏文件。")}</p>:<Downloads transfer={transfer} version={repairing.version} loader={repairing.loader}/>}</Modal>}
    {tools&&<ProfileTools source={tools} profiles={catalogue?.entries||[]} close={()=>openTools(null)}
      onChanged={next=>{store(next);reload(n=>n+1)}} initial="overview"/>}
    {editor&&<Editor initial={editor} defaults={model} save={save} close={()=>edit(null)}/>}
    {archiving&&<Modal title={tr("从列表移除")} close={()=>confirm(null)}><p>{archiving.id===v?.id?tr("请先选择其他实例，再移除当前启动实例。"):tr("归档「")+archiving.name+tr("」后可从设置中的数据与资源管理恢复。存档、模组和配置全部保留。")}</p>
      <div className="actions end"><button onClick={()=>confirm(null)}>{tr("返回")}</button>{archiving.id!==v?.id&&<button className="primary" onClick={()=>archive(archiving)}>{tr("确认归档")}</button>}</div></Modal>}
    {closing&&<Modal title={tr("还有任务未完成")} close={()=>warn(false)}><p>{tr("退出会中断当前任务。正在写入安装结果时，关闭窗口只会最小化。")}</p><div className="actions end"><button onClick={close}>{tr("退出")}</button><button className="primary" onClick={()=>{warn(false);tasks(true)}}>{tr("查看任务")}</button></div></Modal>}
  </div>
}
createRoot(document.getElementById("root")!).render(<Recovery area="app"><App/></Recovery>)
