import {locale,tr} from "./locale"
import { useEffect, useMemo, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ArrowLeft, ChevronLeft, ChevronRight, Check, ExternalLink, FolderOpen, Download, Search, SlidersHorizontal, RotateCw, Layers, Blocks, Package, Sun, Upload, Trash2, Undo2, X, Star, FileBox } from "lucide-react"
import { loaders, type Profile } from "./Profiles"
import { Mods, recommended } from "./Mods"
import { SelectValue } from "./SelectValue"
import type { Task } from "./Tasks"
import type { Plan } from "./Packs"
import {
  categories, loaderFor, nameOf, human, projects, supports, initialRelease, versionPage, versionReason, fileState,
  indexDependencies, browse, enqueue, resourceEvent, type Category, type Hit, type Project,
  type Entry, type Changes, type Notes, type Pick, type FilterOptions, type Filters, type Inventory
} from "./marketClient"
import "./market.css"
import {ManagedMods} from "./ManagedMods"
import {UpdateHistory} from "./UpdateHistory"
import {useFavorites, projectLink, searchTerm, type Selection} from "./resourceCatalog"
import {DownloadData} from "./DataLibrary"

type Props={initial?:Selection;onBack?:()=>void;manageOnly?:boolean;kind:Category;profile:Profile|null;installed:boolean;locked:boolean;onTask:(t:Task)=>void;onPack:(plan:Plan)=>void;create:()=>void}
type SearchResult={hits:Hit[];total:number}
const compact=(language:string)=>new Intl.NumberFormat(language,{notation:"compact",maximumFractionDigits:1})
const count={"zh-CN":compact("zh-CN"),en:compact("en")}
const icons={mod:Blocks,shader:Sun,resourcepack:Layers,modpack:Package,datapack:FileBox}
const empty:Inventory={entries:[],curated:[],external:[],active:{}}
const names:Record<string,string>={adventure:"冒险",optimization:"性能优化",library:"前置库",decoration:"装饰",technology:"科技",equipment:"装备",utility:"实用工具",magic:"魔法",worldgen:"世界生成",social:"社交",storage:"储存",food:"食物",realistic:"写实",simplistic:"简约",themed:"主题",tweaks:"微调",combat:"战斗",mobs:"生物",transportation:"交通",minigame:"小游戏",multiplayer:"多人",lightweight:"轻量",quests:"任务",audio:"音效",cartoon:"卡通",blocks:"方块",environment:"环境",items:"物品","vanilla-like":"原版风格",locale:"语言",models:"模型"}
const fallbackLoader=(kind:Category,p:Profile)=>kind==="resourcepack"?"minecraft":loaderFor(kind,p)
const tag=(s:string)=>Object.hasOwn(names,s)?tr(names[s]):s
function sideName(value?:string){
  return value==="required"?tr("必需"):value==="optional"?tr("可选"):value==="unsupported"?tr("不支持"):tr("未声明")
}
const status=(hit:Hit,kind:Category,p:Profile|null,inv:Inventory)=>{
  if(kind==="modpack")return tr("查看整合包")
  if(kind==="mod"&&hit.client==="unsupported")return tr("仅服务端")
  if(!p)return tr("待选择实例")
  if(inv.active[hit.id])return kind==="mod"?tr("已安装"):kind==="datapack"?tr("已在数据包库"):tr("已下载")
  if(kind==="shader"&&!p.loader.startsWith("fabric"))return tr("需 Fabric")
  if(kind==="mod"&&p.loader==="vanilla")return tr("需模组加载器")
  if(!hit.games?.length)return tr("兼容性未知")
  if(!hit.games.includes(p.version))return tr("无匹配版本")
  if(!hit.categories?.length&&kind!=="resourcepack")return tr("兼容性未知")
  if(kind!=="resourcepack"&&!hit.categories.includes(loaderFor(kind,p)))return tr("缺少运行支持")
  return tr("查看匹配版本")
}

export function Cover({kind,id,url,photo=false}:{kind:Category;id:string;url?:string|null;photo?:boolean}){
  const ref=useRef<HTMLSpanElement>(null)
  const [data,show]=useState("")
  const Icon=icons[kind]
  useEffect(()=>{
    const node=ref.current
    if(!node||!url)return
    let mounted=true
    const observer=new IntersectionObserver(rows=>{
      if(rows.some(row=>row.isIntersecting)){
        observer.disconnect()
        browse<string>("resource_media",{project:id,url}).then(src=>{if(mounted)show(src)}).catch(()=>{})
      }
    },{rootMargin:"70px"})
    observer.observe(node)
    return ()=>{mounted=false;observer.disconnect()}
  },[id,url])
  return <span className={photo?"rb-photo":"rb-cover"} ref={ref}>
    {data?<img alt={photo?tr("作者预览图"):""} src={data} decoding="async"/>:<Icon aria-hidden="true"/>}
  </span>
}

function Support({p,kind,inv,inspect}:{p:Profile;kind:Category;inv:Inventory;inspect:(s:Selection)=>void}){
  if(kind==="modpack")return null
  if(kind==="datapack")return <p className="rb-note">{tr("下载到实例的数据包库，再选择世界创建带数据包的独立副本。原世界保持不变。")}</p>
  if(kind==="resourcepack")return <p className="rb-note">{tr("下载后在游戏的「选项 → 资源包」中启用并调整顺序。")}</p>
  if(kind==="mod")return p.loader==="vanilla"?<p className="rb-note">{tr("原版实例仅可浏览模组，请选择带加载器的实例安装。")}</p>:null
  if(!p.loader.startsWith("fabric"))return <p className="rb-note">{tr("此实例仅支持浏览光影包。安装需要 Fabric 实例。")}</p>
  if(kind==="shader")return <div className="rb-inline rb-note">
    <span>{inv.active.YL57xq9U?tr("已检测到 Iris，请在游戏内启用光影。"):tr("未检测到托管的 Iris。可下载光影，使用前请确认已安装适配的 Iris。")}</span>
    {!inv.active.YL57xq9U&&<button className="ghost" onClick={()=>inspect({id:"YL57xq9U",kind:"mod"})}>{tr("查看 Iris")}<ChevronRight/></button>}
  </div>
  return null
}
function Details({selection,profile,inv,locked,filters,onPack,inspect,back,create,prepare,quick}:{
  selection:Selection; profile:Profile|null; inv:Inventory; locked:boolean; filters:{game:string;loader:string}
  quick:{current:boolean}
  onPack:Props["onPack"];inspect:(s:Selection)=>void;back:()=>void;create:()=>void;prepare:(p:Changes)=>void
}){
  const {kind,id}=selection
  const saved=useFavorites()
  const [info,set]=useState<Project|null>(null),[version,choose]=useState("")
  const [notes,describe]=useState<Notes|null>(null),[optional,select]=useState<string[]>([])
  const [busy,wait]=useState(""),[error,fail]=useState(""),[retry,reload]=useState(0)
  const [notesError,warn]=useState(false),[all,unfilter]=useState(!!selection.version)
  const alive=useRef(true)
  useEffect(()=>{alive.current=true;return ()=>{alive.current=false}},[])
  useEffect(()=>{
    let live=true
    set(null);choose("");fail("")
    const game=all?"":filters.game
    const loader=kind==="datapack"?"datapack":all?"":filters.loader
    browse<Project>("resource_project",{project:id,version:null,game,loader,history:true},retry>0).then(meta=>{
      if(!live)return
      if(meta.kind!==kind){fail(tr("资源类型发生变化，请重新搜索。"));return}
      saved.enrich(meta)
      const selected=initialRelease(kind,meta.versions,profile,selection.version)
      if(selection.version&&!selected)fail(tr("当前列表中没有链接指定的版本。请核对筛选条件或手动选择其他版本。"))
      set(meta);choose(selected?.id??"")
    }).catch(e=>{if(live)fail(String(e))})
    return ()=>{live=false}
  },[id,kind,retry,all])
  useEffect(()=>{
    let live=true
    select([]);describe(null);warn(false)
    if(version)browse<Notes>("resource_project",{project:id,version,game:"",loader:""},retry>0)
      .then(n=>{if(live)describe(n)}).catch(()=>{if(live)warn(true)})
    return ()=>{live=false}
  },[version,retry])
  const v=info?.versions.find(f=>f.id===version)
  const page=versionPage(info?.versions??[],version)
  const pick=(id:string)=>{quick.current=false;choose(id);fail("")}
  const reason=tr(versionReason(kind,v,profile,inv))||(kind==="datapack"&&notes?.deps.some(d=>d.dependency_type==="required")?tr("依赖其他数据包，暂不支持组合安装"):"")
  const pack=kind==="modpack"
  const author=selection.author||info?.author
  async function preview(){
    quick.current=false
    if(!v||busy||reason)return
    wait(pack?tr("正在核对整合包…"):tr("正在核对依赖…"));fail("")
    try{
      if(pack){
        const plan=await invoke<Plan>("resource_pack",{project:id,version,hash:v.hash})
        if(alive.current)onPack(plan)
      }else if(profile){
        const plan=await invoke<Changes>("resource_plan",{id:profile.id,picks:[{project:id,version,optional}]})
        if(alive.current)prepare(plan)
      }
    }catch(e){fail(String(e))}finally{wait("")}
  }
  // The favorites shortcut prepares a review only. Never enqueue without the
  // normal confirmation, skip optional choices, or redirect an in-flight plan.
  useEffect(()=>{
    if(!quick.current||locked||!info||(!notes&&!notesError))return
    quick.current=false
    if(reason||notesError||kind==="datapack"||notes?.deps.some(d=>d.dependency_type==="optional"))return
    void preview()
  },[locked,info,notes,notesError,reason])
  return <div className="rb-detail">
    <div className="rb-inline">
      <button className="ghost" onClick={back}><ArrowLeft/>{tr("返回")}</button>
      <button className="ghost rb-end" onClick={()=>invoke("resource_open",{kind,project:id,id:null}).catch(e=>fail(String(e)))}><ExternalLink/>{tr("Modrinth 来源")}</button>
    </div>
    {error&&<div role="alert">{tr(error)} <button className="ghost" onClick={()=>reload(n=>n+1)}>{tr("重新获取")}</button></div>}
    {!info&&!error&&<p className="rb-note" role="status">{tr("正在读取项目资料…")}</p>}
    {info&&<>
      <div className="rb-inline rb-heading">
        <Cover id={id} kind={kind} url={info.icon}/>
        <div className="grow"><h2>{info.title}</h2>
          <small>{author&&author+" "}{count[locale()].format(info.downloads)} {tr("次下载")} {info.updated?.slice(0,10)} {info.license} {info.categories.map(tag).join(" / ")}</small>
        </div>
        <button className="ghost square" aria-label={saved.has(selection)?tr("取消收藏"):tr("收藏资源")} aria-pressed={saved.has(selection)} onClick={()=>saved.toggle({kind,id,title:info.title,author,icon:info.icon,description:info.description})}>
          <Star fill={saved.has(selection)?"currentColor":"none"}/>
        </button>
      </div>
      {saved.error&&<p role="alert">{tr(saved.error)}</p>}
      <p>{info.description}</p>
      {kind==="mod"&&info.client&&<small>{tr("客户端")} {sideName(info.client)}　{tr("服务端")} {sideName(info.server)}</small>}
      {profile&&<Support p={profile} inv={inv} inspect={inspect} kind={kind}/>}
      <div className="rb-summary">
        <div className="rb-inline">
          <strong>{tr("版本历史")}　{info.versions.length}</strong>
          <select aria-label={tr("选择资源版本")} disabled={!!busy||!info.versions.length} value={version} onChange={e=>pick(e.target.value)}>
            <SelectValue/>
            {!version&&<option disabled value="">{info.versions.length?tr("请选择版本"):tr("没有匹配版本")}</option>}
            {page.rows.map(r=><option key={r.id} value={r.id}>{r.number} {r.channel&&r.channel!=="release"?r.channel:""} {r.date.slice(0,10)} {r.loaders.join("/")}</option>)}
          </select>
          {kind==="datapack"&&profile?<DownloadData key={id+version} profile={profile} version={v} title={info.title} project={id} locked={locked||!!busy} reason={reason}/>:profile||pack?<button className="primary" disabled={locked||!!busy||!!reason} onClick={preview}><Download/>{tr(busy)||reason||(pack?tr("预览整合包"):tr("查看安装清单"))}</button>
            :<button className="primary" onClick={create}>{tr("创建实例")}</button>}
        </div>
        <div className="rb-inline">
          <small className="grow">{v&&<>{!pack&&profile&&supports(kind,v,profile)&&v===info.versions.find(r=>supports(kind,r,profile))&&<b className="rb-recommended">{tr("推荐")}　</b>}{v.games.slice(0,4).join(" / ")}{v.games.length>4?tr(" 等 ")+v.games.length+tr(" 个版本"):""} {human(v.size)} {v.id}{!reason&&!pack&&tr(" 可安装，仍需核对依赖")}</>}</small>
          {page.total>1&&<>
            <button className="ghost" aria-label={tr("较新版本")} disabled={!!busy||!page.prev} onClick={()=>page.prev&&pick(page.prev)}><ChevronLeft/></button>
            <small>{page.page+1} / {page.total}</small>
            <button className="ghost" aria-label={tr("较早版本")} disabled={!!busy||!page.next} onClick={()=>page.next&&pick(page.next)}><ChevronRight/></button>
          </>}
          {(filters.game||filters.loader)&&<button className="ghost" disabled={!!busy} onClick={()=>{quick.current=false;unfilter(!all)}}>{all?tr("恢复版本筛选"):tr("查看其他版本")}</button>}
        </div>
      </div>
      {info.gallery.length>0&&<div className="rb-gallery">{info.gallery.map(src=><Cover photo key={src} id={id} kind={kind} url={src}/>)}</div>}
      {version&&<>
        <h3>{tr("依赖与兼容性")}</h3>
        {notesError?<div className="rb-note">{tr("依赖说明读取失败，安装时将再次校验。")}<button className="ghost" onClick={()=>reload(n=>n+1)}>{tr("重试")}</button></div>:!notes?<p role="status">{tr("正在核对版本声明…")}</p>:<>
          {notes.deps.length===0&&<p>{tr("作者未在此版本中声明依赖。")}{!pack&&tr("仍需在游戏中确认实际兼容性。")}</p>}
          {notes.deps.map((d,i)=>{
            const code=d.project_id, active=code&&inv.active[code]
            const found=!!active&&(!d.version_id||active===d.version_id)
            const title=code?notes.names[code]||code:"外部文件"
            return <div className="rb-dep rb-inline" key={i}>
              {code&&d.dependency_type==="optional"&&!found&&!pack&&kind!=="datapack"?
                <input type="checkbox" aria-label={tr("选择可选依赖 ")+title} checked={optional.includes(code)} disabled={!!busy} onChange={e=>select(e.target.checked?[...optional,code]:optional.filter(x=>x!==code))}/>:null}
              <b className="grow">{title}</b>
              <small>{d.version_id} {tr({required:"必需",optional:"可选",embedded:"内置",incompatible:"不兼容"}[d.dependency_type])}</small>
              {!pack&&<span>{d.dependency_type==="embedded"?tr("随包提供"):d.dependency_type==="incompatible"?(found?tr("存在冲突"):tr("未检测到")):found?tr("已满足"):active?tr("版本不符"):d.dependency_type==="required"?kind==="datapack"?tr("需单独核对"):tr("将一并检查"):tr("未安装")}</span>}
            </div>
          })}
          <h3>{tr("更新说明")}</h3><p className="rb-notes">{notes.changelog||tr("作者未提供此版本的更新说明。")}</p>
        </>}
      </>}
    </>}
  </div>
}

function Confirm({p,plan,locked,close,start}:{p:Profile;plan:Changes;locked:boolean;close:()=>void;start:()=>void}){
  const local=plan.changes.some(c=>c.item.project.startsWith("local-"))
  return <section className="rb-detail">
    <div className="rb-inline"><button className="ghost" onClick={close}><ArrowLeft/>{tr("返回")}</button><h3>{tr("确认安装")}</h3></div>
    <div className="rb-summary">
      <div className="rb-inline">
        <div className="grow"><b>{tr("安装到")}　{nameOf(p)} {tr(loaders[p.loader])}</b>
          <p>{plan.changes.length} {tr("项")} {local?tr("复制"):tr("下载")} {human(plan.size)}</p></div>
        <button disabled={locked} className="primary" onClick={start}><Download/>{tr("确认安装")}</button>
      </div>
      <p>{local?tr("只复制你选择的文件。未验证本地文件的来源、全部依赖或版本兼容性。"):tr("将从 Modrinth 下载并校验 SHA-512。旧版本会停用并保留，不删除已有文件。")}</p>
      {plan.changes.some(c=>c.item.kind==="mod")&&<p>{tr("模组会在启动游戏时运行第三方代码，请确认来源可信。")}</p>}
      {plan.changes.some(c=>c.item.kind==="mod"&&c.before_file)&&<p>{tr("替换模组前会备份该实例的所有世界。备份失败时将停止更新，原模组保持不变。")}</p>}
      {plan.changes.some(c=>c.item.kind!=="mod")&&<p>{tr("资源包与光影下载后需要在游戏内手动启用。")}</p>}
    </div>
    {plan.changes.map(({item,role,action,before,file,before_file})=><div className="rb-inline rb-line" key={item.version}>
      <div className="grow"><b>{item.title}</b><small>{tr(role)} {before&&before+" → "}{item.number}</small>{file&&<small>{before_file&&before_file+" → "}{file}</small>}</div>
      <span>{human(item.size)}</span><strong>{tr(action)}</strong>
    </div>)}
  </section>
}

function Installed({inv,profile:p,kind,locked,inspect,refresh,fail,report,prepare}:{
  inv:Inventory;profile:Profile;kind:Category;locked:boolean;inspect:(s:Selection)=>void
  refresh:()=>void;fail:(v:string)=>void;report:(v:string)=>void;prepare:(p:Changes)=>void
}){
  const [query,filter]=useState(""),[removed,recycle]=useState(false),[confirm,ask]=useState("")
  const [busy,wait]=useState("")
  const [updates,offer]=useState<Record<string,Pick>>({}),[selected,choose]=useState<string[]>([])
  const [checked,mark]=useState<string[]>([])
  const live=useRef(true)
  useEffect(()=>{live.current=true;return()=>{live.current=false}},[])
  useEffect(()=>{choose([]);offer({});mark([]);ask("")},[inv])
  const key=query.trim().toLowerCase()
  const match=(name:string)=>!key||name.toLowerCase().includes(key)
  const dependents=useMemo(()=>indexDependencies(inv),[inv])
  const all=inv.entries.filter(e=>e.item.kind===kind)
  const rows=all.filter(e=>match(e.item.title+" "+e.item.number)&&removed===(e.state==="removed"))
  const eligible=rows.filter(e=>e.state==="enabled"&&!e.item.project.startsWith("local-"))
  const curated=kind==="mod"&&!removed?inv.curated.filter(c=>match(recommended[c.slug]?.[0]||c.slug)):[]
  const unknown=removed?[]:inv.external.filter(e=>e.kind===kind&&match(e.name))
  const disabled=!!busy||locked
  async function run(label:string,action:()=>Promise<void>){
    if(busy)return
    fail("");report("");wait(label)
    try{await action()}catch(e){fail(String(e))}finally{wait("")}
  }
  function mutation(command:string,args:Record<string,unknown>){
    void run(tr("正在校验文件…"),async()=>{
      await invoke(command,{id:p.id,...args});refresh();ask("");choose([]);offer({});mark([])
    })
  }
  function local(){
    void run(tr("选择本地文件并检查格式…"),async()=>{
      const plan=await invoke<Changes|null>("resource_local",{id:p.id,kind})
      if(plan&&live.current)prepare(plan)
    })
  }
  function check(){
    void run(tr("正在检查更新…"),async()=>{
      const targets=eligible.slice(0,16)
      const next:Record<string,Pick>={}
      const known:string[]=[]
      let failures=0
      choose([]);mark([]);offer({})
      for(const {item} of targets){
        if(!live.current)return
        wait(tr("检查更新 ")+(known.length+failures+1)+" / "+targets.length)
        try{
          const info=await browse<Project>("resource_project",{project:item.project,game:p.version,loader:fallbackLoader(kind,p),version:null},true)
          const versions=info.versions.filter(v=>supports(kind,v,p))
          const current=versions.findIndex(v=>v.id===item.version)
          if(current<0){failures++;continue}
          if(current>0)next[item.project]={project:item.project,version:versions[0].id}
          known.push(item.project)
        }catch{failures++}
      }
      offer(next);mark(known)
      report(targets.length?tr("已核对 ")+known.length+tr(" 项，发现 ")+Object.keys(next).length+tr(" 个新版本。")+(failures?tr("另有 ")+failures+tr(" 项无法核对。"):""):tr("没有可检查更新的已启用 Modrinth 文件。"))
    })
  }
  function upgrade(){
    void run(tr("正在核对依赖…"),async()=>{
      const plan=await invoke<Changes>("resource_plan",{id:p.id,picks:selected.map(k=>updates[k])})
      if(live.current)prepare(plan)
    })
  }
  return <>
    <div className="rb-inline rb-installed-tools">
      <label className="rb-search"><Search/><input type="search" aria-label={tr("搜索已安装")} placeholder={tr("搜索名称或版本")} value={query} onChange={e=>filter(e.target.value)}/></label>
      <button disabled={!!busy} onClick={()=>invoke("resource_open",{kind,id:p.id,project:null}).catch(e=>fail(String(e)))}><FolderOpen/>{tr("打开目录")}</button>
      <button disabled={disabled||(kind!=="resourcepack"&&!p.loader.startsWith("fabric"))} onClick={local}><Upload/>{tr("本地导入")}</button>
      <button disabled={disabled||removed} onClick={check}><RotateCw/>{tr("检查更新")}</button>
      <UpdateHistory key={p.id} profile={p} disabled={disabled} refresh={refresh} report={report}/>
    </div>
    {eligible.length>16&&<p className="rb-note">{tr("每次检查前 16 个匹配的 Modrinth 项目，可搜索名称来缩小范围。")}</p>}
    {(removed||all.some(e=>e.state==="removed"))&&<div className="rb-inline rb-note">
      {removed&&<span className="grow">{tr("文件保留在原实例中，可恢复。")}</span>}
      <button className="rb-end" onClick={()=>{recycle(!removed);ask("");choose([])}}>{removed?tr("返回资源列表"):tr("已移除 ")+all.filter(e=>e.state==="removed").length}</button>
    </div>}
    {busy&&<p role="status">{tr(busy)}</p>}
    {!!selected.length&&<button className="primary" disabled={disabled} onClick={upgrade}>{tr("预览所选更新")} {selected.length}</button>}
    {rows.map(e=>{
      const {item}=e
      const localFile=item.project.startsWith("local-")
      const deps=dependents(item)
      const update=e.state==="enabled"&&updates[item.project]
      const enabled=e.state==="enabled"
      return <div className="rb-local-item" key={item.version}>
        <div className="rb-line rb-inline">
          {update&&<input type="checkbox" aria-label={tr("选择更新 ")+item.title} disabled={disabled} checked={selected.includes(item.project)} onChange={ev=>choose(ev.target.checked?[...selected,item.project]:selected.filter(x=>x!==item.project))}/>}
          <Cover id={item.project} kind={kind}/>
          <div className="grow">
            <b className="rb-cut" title={item.title}>{item.title}</b>
            <small title={item.hash}>{localFile?tr("本地文件"):"Modrinth"} {item.number} {human(item.size)}</small>
            {enabled&&deps.length>0&&<small className="rb-dependents">{deps.length} {tr("个项目仍依赖此文件，暂不能停用。")}</small>}
          </div>
          <small>{update?tr("有更新"):enabled&&checked.includes(item.project)?tr("已是最新"):fileState(e)}</small>
          {!localFile&&<button className="ghost" onClick={()=>inspect({kind,id:item.project})}>{tr("版本")}</button>}
          {!removed&&e.state!=="conflict"&&(kind==="mod"||!enabled)&&
            <button disabled={disabled||!!(deps.length&&enabled)} onClick={()=>mutation("market_library",{change:[item.version,!enabled]})}>
              {kind==="mod"?(enabled?tr("停用"):tr("启用")):tr("恢复文件")}
            </button>}
          {removed?<button disabled={disabled} onClick={()=>mutation("resource_remove",{version:item.version,restore:true})}><Undo2/>{tr("恢复")}</button>
            :<button className="ghost" disabled={disabled||e.state==="conflict"} aria-label={tr("移除 ")+item.title} onClick={()=>ask(confirm===item.version?"":item.version)}><Trash2/></button>}
        </div>
        {confirm===item.version&&<div className="rb-summary rb-inline">
          <div className="grow">{enabled&&deps.length?tr("仍有项目依赖它，请先停用 ")+deps.join("、")+"。":tr("移除后文件将被保留，可从「已移除」恢复。")}</div>
          <button className="ghost" onClick={()=>ask("")}>{tr("取消")}</button>
          <button className="danger" disabled={disabled||!!(enabled&&deps.length)} onClick={()=>mutation("resource_remove",{version:item.version,restore:false})}><Trash2/>{tr("确认移除")}</button>
        </div>}
      </div>
    })}
    {curated.map(c=><div className="rb-line rb-inline" key={c.slug}>
      <Cover id={c.project} kind={kind}/><div className="grow"><b>{recommended[c.slug]?.[0]||c.slug}</b><small>{tr("Modrinth 优化清单")} {c.version} {human(c.size)}</small></div>
      <small>{c.state==="enabled"?tr("已启用"):c.state==="disabled"?tr("已停用"):tr("文件异常")}</small>
      <button className="ghost" onClick={()=>inspect({kind,id:c.project})}>{tr("版本")}</button>
      <button disabled={disabled||c.state==="conflict"} onClick={()=>mutation("manage_mods",{change:[c.slug,c.state==="enabled"?"disable":"enable"]})}>{c.state==="enabled"?tr("停用"):tr("启用")}</button>
    </div>)}
    {unknown.map(f=><div className="rb-line rb-inline" key={f.name}>
      <Cover id="" kind={kind}/><div className="grow"><b className="rb-cut" title={f.name}>{f.name}</b><small>{tr("本地文件")} {human(f.size)}</small></div><small>{tr("来源未知")}</small>
    </div>)}
    {!rows.length&&!curated.length&&!unknown.length&&!busy&&<p className="rb-empty">{query?tr("没有匹配的文件。"):removed?tr("没有已移除的文件。"):tr("此实例暂无")+tr(categories[kind])+tr("。可从本机导入，或前往「资源」搜索。")}</p>}
  </>
}

function ResourceScreen({initial,onBack,manageOnly,kind,profile:p,installed,locked,onTask,onPack,create}:Props){
  const pack=kind==="modpack"
  const local=(manageOnly||installed)&&!pack
  const saved=useFavorites()
  const [filters,setFilters]=useState(()=>projects(kind,p))
  const [term,write]=useState("")
  const [results,show]=useState<SearchResult|null>(null)
  const [advanced,toggle]=useState(false),[options,store]=useState<FilterOptions|null>(null)
  const [error,fail]=useState(""),[searchError,searchFailed]=useState(""),[message,report]=useState("")
  const [inv,load]=useState<Inventory>(empty),[loaded,ready]=useState(!p||pack)
  const [history,stack]=useState<Selection[]>(initial?[initial]:[]),[plan,prepare]=useState<Changes|null>(null)
  const [retry,reload]=useState(0),[curated,curate]=useState(false)
  const previousRetry=useRef(retry)
  const quick=useRef(!!initial?.installFor&&initial.installFor===(pack?"new":p?.id))
  const point=useRef<HTMLDivElement>(null),scroll=useRef(0),live=useRef(true),sequence=useRef(0)
  const top=()=>point.current?.closest(".main-scroll, article")??point.current?.parentElement
  const selected=history[history.length-1]
  const inspect=(s:Selection)=>{
    quick.current=false
    if(!selected)scroll.current=top()?.scrollTop??0
    stack(v=>[...v,s]);fail("");report("");top()?.scrollTo({top:0})
  }
  const back=()=>{
    if(initial&&history.length===1){onBack?.();return}
    if(kind==="datapack")refresh()
    fail("");report("")
    stack(v=>v.slice(0,-1))
    requestAnimationFrame(()=>top()?.scrollTo({top:history.length===1?scroll.current:0}))
  }
  const fresh=(values:Partial<Filters>)=>{setFilters(old=>({...old,page:0,...values}));searchFailed("");curate(false)}
  const refresh=()=>{
    if(!p||pack)return
    const seq=++sequence.current
    const reading=kind==="datapack"?invoke<{key:string;local:boolean}[]>("data_library",{id:p.id})
      .then(rows=>({...empty,active:Object.fromEntries(rows.filter(r=>!r.local).map(r=>r.key.split("-")))})):
      invoke<Inventory>("resource_inventory",{id:p.id})
    reading.then(v=>{
      if(live.current&&seq===sequence.current){load(v);ready(true)}
    }).catch(e=>{if(live.current&&seq===sequence.current){fail(String(e));ready(false)}})
  }
  useEffect(()=>{
    live.current=true
    refresh()
    const changed=(event:Event)=>{
      const data=(event as CustomEvent<{id:string;message:string}>).detail
      if(p?.id===data.id){refresh();report(data.message)}
    }
    window.addEventListener(resourceEvent,changed)
    return()=>{live.current=false;window.removeEventListener(resourceEvent,changed)}
  },[])
  useEffect(()=>{
    if(local||curated||initial)return
    let current=true
    show(null);searchFailed("")
    const forced=retry!==previousRetry.current
    previousRetry.current=retry
    browse<SearchResult>("resource_search",{filters},forced).then(res=>{if(current)show(res)}).catch(e=>{if(current)searchFailed(String(e))})
    return()=>{current=false}
  },[filters,local,curated,retry])
  useEffect(()=>{
    if(!advanced||options)return
    let current=true
    browse<FilterOptions>("resource_filters",{}).then(v=>{if(current)store(v)}).catch(e=>{if(current){fail(String(e));toggle(false)}})
    return()=>{current=false}
  },[advanced])
  const planFor=(c:Changes)=>{prepare(c);top()?.scrollTo({top:0})}
  const lookup=useRef(0)
  async function search(){
    const seq=++lookup.current
    const raw=term.trim()
    fail("");report("")
    if(/^https?:/i.test(raw)){
      const link=projectLink(raw)
      if(!link){fail(tr("仅识别 Modrinth 的 HTTPS 项目或版本链接。"));return}
      try{
        const result=await browse<Selection>("resource_resolve",link)
        if(!live.current||seq!==lookup.current)return
        if(result.kind!==kind){fail(tr("这个链接属于「")+categories[result.kind]+tr("」，请在对应分类打开。"));return}
        inspect(result)
      }catch(e){if(live.current&&seq===lookup.current)fail(String(e))}
      return
    }
    const query=searchTerm(raw)
    fresh({query,sort:query?"relevance":filters.sort})
  }
  function launch(){
    if(!p||!plan||p.id!==plan.id||locked)return
    enqueue(plan,nameOf(p),onTask)
    if(initial&&onBack){onBack();return}
    prepare(null);stack([]);report(tr("已加入下载任务，可继续浏览。"))
  }
  const override=selected&&selected.kind!==kind
  return <div className="rb" ref={point}>
    {locked&&<p className="rb-note" role="status">{tr("实例正在使用中，结束后即可更改资源文件。")}</p>}
    {error&&<div role="alert">{tr(error)}<button className="ghost" onClick={()=>{fail("");refresh()}}>{tr("刷新")}</button></div>}
    {message&&<div className="rb-note rb-inline" role="status"><span className="grow">{tr(message)}</span><button className="ghost" aria-label={tr("关闭提示")} onClick={()=>report("")}><X/></button></div>}
    {p&&plan&&<Confirm p={p} plan={plan} locked={locked} close={()=>prepare(null)} start={launch}/>}
    <div hidden={!!plan}>
      {selected&&<Details key={selected.id+history.length} selection={selected} profile={p} inv={inv} locked={locked||!loaded} inspect={inspect} quick={quick}
        filters={override||local||curated?projects(selected.kind,p):filters} onPack={onPack} create={create} back={back} prepare={planFor}/>}
    </div>
    <div hidden={!!selected||!!plan}>
      {!p&&!pack&&<div className="rb-note rb-inline">{local?tr("请先创建或导入要管理的实例。"):tr("安装前请创建或导入实例。")}<button onClick={create}>{tr("创建实例")}</button></div>}
      {p&&<Support p={p} kind={kind} inv={inv} inspect={inspect}/>}
      {local?p&&loaded?kind==="mod"?<ManagedMods profile={p} inv={inv} locked={locked} inspect={inspect} refresh={refresh} fail={fail} report={report} prepare={planFor}/>:<Installed profile={p} kind={kind} inv={inv} locked={locked} inspect={inspect} refresh={refresh} fail={fail} report={report} prepare={planFor}/>:p&&!error&&<p>{tr("读取本地文件…")}</p>:
      curated&&p?<><button className="ghost" onClick={()=>curate(false)}><ArrowLeft/>{tr("返回模组列表")}</button>
        <Mods profile={p} inspect={id=>inspect({id,kind})}/></>:<>
        <form className="rb-inline rb-tools" onSubmit={e=>{e.preventDefault();void search()}}>
          <label className="rb-search"><Search/><input type="search" aria-label={tr("搜索 Modrinth")} maxLength={250} placeholder={locale()==="en"?tr("资源名称或 Modrinth 链接"):categories[kind]+"名称或 Modrinth 链接"} value={term} onChange={e=>write(e.target.value)}/></label>
          <button type="submit">{tr("搜索")}</button>
          <select aria-label={tr("排序")} value={filters.sort} onChange={e=>fresh({sort:e.target.value})}>
            <option value="downloads">{tr("下载最多")}</option><option value="relevance">{tr("相关性")}</option><option value="updated">{tr("最近更新")}</option><option value="newest">{tr("最新发布")}</option><option value="follows">{tr("关注最多")}</option>
          </select>
          <button type="button" aria-expanded={advanced} className="ghost" onClick={()=>toggle(!advanced)}><SlidersHorizontal/>{tr("筛选")}</button>
        </form>
        {advanced&&<div className="rb-inline rb-filters">
          <select aria-label={tr("游戏版本")} value={filters.game} onChange={e=>fresh({game:e.target.value})}>
            <option value="">{tr("全部游戏版本")}</option>
            {[...new Set([p?.version,...(options?.games||[])])].map(game=>game&&<option key={game}>{game}</option>)}
          </select>
          {kind!=="resourcepack"&&kind!=="datapack"&&<select aria-label={tr("加载器")} value={filters.loader} onChange={e=>fresh({loader:e.target.value})}>
            <option value="">{tr("全部加载器")}</option>
            {[...new Set([filters.loader,...(options?.loaders.filter(l=>l.kinds.includes(kind)).map(l=>l.name)??[])])].filter(Boolean).map(loader=><option key={loader}>{loader}</option>)}
          </select>}
          <select aria-label={tr("分类")} value={filters.category} onChange={e=>fresh({category:e.target.value})}>
            <option value="">{tr("全部分类")}</option>
            {options?.categories.filter(c=>c.kind===kind).map(c=><option key={c.name} value={c.name}>{tag(c.name)}</option>)}
          </select>
          {kind==="mod"&&<select aria-label={tr("运行端")} value={filters.side??""} onChange={e=>fresh({side:e.target.value})}>
            <option value="">{tr("客户端可用")}</option><option value="client">{tr("仅客户端")}</option>
            <option value="both">{tr("客户端和服务端")}</option><option value="server">{tr("仅服务端（只读）")}</option>
          </select>}
          <button className="ghost" onClick={()=>{setFilters(projects(kind,p));write("")}}>{tr("重置")}</button>
          {options?.types&&!options.types.includes(kind)&&<small>{tr("平台标签未列出此类型，结果以实际响应为准。")}</small>}
        </div>}
        <div className="rb-inline rb-caption"><small className="grow">Modrinth {[filters.game||tr("全部版本"),filters.loader,tag(filters.category),filters.side==="server"?tr("仅服务端（只读）"):filters.side==="both"?tr("双端"):filters.side==="client"?tr("仅客户端"):"",filters.query].filter(Boolean).join(" ")}</small>
          {kind==="mod"&&p?.version==="26.2"&&<button onClick={()=>curate(true)}>{tr("优化模组推荐")}</button>}
          <button className="ghost" aria-label={tr("重新搜索")} onClick={()=>reload(n=>n+1)}><RotateCw/></button>
        </div>
        {searchError?<div role="alert">{searchError}<button onClick={()=>reload(n=>n+1)}>{tr("重试")}</button></div>:
          !results?<p className="rb-empty" role="status">{tr("正在获取")}{tr(categories[kind])}…</p>:<>
          {results.hits.map(hit=><div key={hit.id} className="rb-result"><button className="rb-item" onClick={()=>inspect({id:hit.id,kind,author:hit.author})}>
            <Cover kind={kind} id={hit.id} url={hit.icon}/>
            <span className="grow"><b className="rb-cut">{hit.title}</b><small title={hit.description}>{hit.description}</small></span>
            <span className="rb-author"><small>{hit.author}</small><small>{count[locale()].format(hit.downloads)} {tr("次下载")} {hit.updated?.slice(0,10)}</small></span>
            <span className="rb-state">{status(hit,kind,p,inv)}<ChevronRight/></span>
          </button><button type="button" className={"ghost square"+(saved.has({kind,id:hit.id})?" saved-star":"")}
            aria-label={(saved.has({kind,id:hit.id})?tr("取消收藏 "):tr("收藏 "))+hit.title} aria-pressed={saved.has({kind,id:hit.id})}
            onClick={()=>saved.toggle({kind,id:hit.id,title:hit.title,author:hit.author,icon:hit.icon,description:hit.description})}><Star fill={saved.has({kind,id:hit.id})?"currentColor":"none"}/></button></div>)}
          {saved.error&&<p role="alert">{tr(saved.error)}</p>}
          {!results.hits.length&&<p className="rb-empty">{filters.query?tr("未找到匹配「")+filters.query+tr("」的资源"):tr("未找到匹配的资源")}{tr("。请调整版本或筛选条件。")}</p>}
          <div className="rb-inline rb-pages">
            <button className="ghost" disabled={filters.page===0} onClick={()=>{fresh({page:filters.page-1});top()?.scrollTo({top:0})}}><ChevronLeft/>{tr("上一页")}</button>
            <small>{tr("第")} {filters.page+1} {tr("页")}</small>
            <button className="ghost" disabled={filters.page>=99||(filters.page+1)*12>=results.total} onClick={()=>{fresh({page:filters.page+1});top()?.scrollTo({top:0})}}>{tr("下一页")}<ChevronRight/></button>
          </div>
        </>}
      </>}
    </div>
  </div>
}
export function ResourceBrowser(props:Props){
  return <ResourceScreen key={[props.kind,props.profile?.id,props.initial?.id,props.manageOnly||props.installed].join("-")} {...props}/>
}

// Existing callers can still mount the resource center with a single profile.
export function Market({profile}:{profile:Profile}){
  const [kind,choose]=useState<Category>(profile.loader==="vanilla"?"resourcepack":"mod")
  return <div className="rb">
    <div className="rb-inline"><span className="grow">{profile.name} {profile.version} {tr(loaders[profile.loader])}</span>
      {(["mod","resourcepack","shader"] as const).map(k=><button aria-pressed={kind===k} key={k} onClick={()=>choose(k)}>{tr(categories[k])}</button>)}
    </div>
    <ResourceBrowser kind={kind} profile={profile} installed={false} create={()=>{}} locked={false} onTask={()=>{}} onPack={()=>{}}/>
  </div>
}
