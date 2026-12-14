import {tr} from "./locale"
import {useLayoutEffect,useRef,useState} from "react"
import {ArrowDown,ArrowUp,ArrowUpDown,ChevronRight,Download,Search,Star,Settings2} from "lucide-react"
import type {Profile} from "./Profiles"
import {TargetSelect} from "./Preferences"
import type {Task} from "./Tasks"
import type {Plan} from "./Packs"
import {Cover,ResourceBrowser} from "./Market"
import {type Kind,categories} from "./marketClient"
import {searchTerm,useFavorites,type Selection} from "./resourceCatalog"
import {Schematics} from "./Schematics"
import {DataLibrary} from "./DataLibrary"
import {RowBlocks} from "./RowBlocks"
import "./resource-center.css"

type Shared={profiles:Profile[];profile?:Profile;choose:(id:string)=>void;locked:boolean;create:()=>void;onTask:(t:Task)=>void}
type Managed=Kind|"datapack"|"schematics"
type Props=Shared&{kind:Managed;select:(k:Managed)=>void;tools:(p:Profile)=>void;browse:(k:Exclude<Managed,"schematics">)=>void;revision:number}
export function ResourceManager({profiles,profile:p,choose,kind,select,tools,browse,locked,onTask,create,revision}:Props){
  return <>
    <div className="row page-title"><h1 className="grow">{tr("资源管理")}</h1>
      {p&&<TargetSelect label={tr("管理实例")} profiles={profiles} id={p.id} choose={choose}/>}
    </div>
    {!p?<div className="rb"><p className="rb-note">{tr("还没有可管理的实例。")}</p><button className="primary" onClick={create}>{tr("游戏下载")}</button></div>:<>
      <div className="resource-actions">
        <div className="management-tabs" role="group" aria-label={tr("资源类型")}>
          {(["mod","shader","resourcepack","datapack","schematics"] as const).map(k=>
            <button key={k} aria-pressed={kind===k} onClick={()=>select(k)}>{k==="schematics"?tr("投影"):tr(categories[k])}</button>)}
        </div>
        <button disabled={locked} onClick={()=>tools(p)}><Settings2/>{tr("实例管理")}</button>
        {kind!=="schematics"&&<button className="outline browse-managed" onClick={()=>browse(kind)}>{tr("浏览")}{tr(categories[kind])}<ChevronRight/></button>}
      </div>
      {kind==="schematics"?<Schematics profiles={profiles} profile={p} locked={locked}/>:kind==="datapack"?<DataLibrary key={p.id} profile={p} locked={locked}/>:<ResourceBrowser key={revision} kind={kind} profile={p}
        installed manageOnly locked={locked} onTask={onTask} create={create} onPack={()=>{}}/>}
    </>}
  </>
}

export function SavedResources({profiles,profile,choose,locked,onTask,create,onPack}:Shared&{onPack:(p:Plan)=>void}){
  const {list,toggle,error,move}=useFavorites()
  const heading=useRef<HTMLDivElement>(null)
  const [{selected,index,offset},show]=useState<{selected?:Selection;index?:number;offset?:number}>({})
  const open=(selected:Selection,index:number)=>show({selected,index,offset:heading.current?.closest(".main-scroll")?.scrollTop})
  useLayoutEffect(()=>{
    if(index===undefined)return
    const viewport=heading.current?.closest(".main-scroll")
    viewport?.scrollTo({top:selected?0:offset})
    const focus=selected?".rb-detail button":'[data-saved-row="'+index+'"] .saved-title'
    heading.current?.nextElementSibling?.querySelector<HTMLElement>(focus)?.focus({preventScroll:true})
  },[selected,index,offset])
  const [text,search]=useState(""),[type,filter]=useState("")
  const [ordering,arrange]=useState(false)
  const terms=[text.trim(),searchTerm(text)].map(s=>s.toLowerCase())
  const rows=list.filter(f=>{
    if(type&&type!==f.kind)return false
    const value=[f.title,f.author,f.id,categories[f.kind]].join(" ").toLowerCase()
    return terms.some(term=>value.includes(term))
  })
  return <>
    <div className="row page-title" ref={heading}><h1 className="grow">{tr("收藏资源")}</h1>
      {profile&&selected?.kind!=="modpack"&&<TargetSelect label={tr("安装到")} profiles={profiles} id={profile.id} choose={choose}/>}
    </div>
    {selected?<ResourceBrowser kind={selected.kind} profile={selected.kind==="modpack"?null:profile??null} initial={selected} onBack={()=>show({index,offset})} installed={false} onTask={onTask} create={create} onPack={onPack} locked={locked}/>:
    <div className="rb">
      {error&&<p role="alert">{tr(error)}</p>}
      {list.length>0&&<div className="rb-inline rb-tools">
        <label className="rb-search"><Search/><input type="search" aria-label={tr("搜索收藏")} placeholder={tr("名称、作者或项目 ID")} maxLength={250} value={text} onChange={e=>search(e.target.value)}/></label>
        <select aria-label={tr("收藏分类")} value={type} onChange={e=>filter(e.target.value)}><option value="">{tr("全部分类")}</option>
          {Object.entries(categories).map(([k,label])=><option key={k} value={k}>{tr(label)}</option>)}
        </select>
        {(list.length>1||ordering)&&<button aria-pressed={ordering} onClick={()=>arrange(!ordering)}><ArrowUpDown/>{ordering?tr("完成排序"):tr("调整顺序")}</button>}
      </div>}
      {rows.length>0&&<div className="rb-inline rb-caption"><small role="status">{ordering?tr("按箭头调整顺序，自动保存"):"Modrinth"}　{rows.length} {tr("项")}</small></div>}
      <RowBlocks rows={rows} itemHeight={67} pinned={index}>{(f,i)=><div className="rb-result" data-saved-row={i} key={f.kind+f.id}>
        <button className="rb-item saved-title" onClick={()=>open(f,i)}>
          <Cover id={f.id} kind={f.kind} url={f.icon}/>
          <span className="grow"><b className="rb-cut" title={f.title}>{f.title}</b>
            <small title={f.description}>{tr(categories[f.kind])}　{f.description||f.author||"Modrinth"}</small></span>
          {f.description&&f.author&&<span className="rb-author" title={f.author}>{f.author}</span>}
        </button>
        {ordering?<div className="rb-inline" role="group" aria-label={f.title+tr(" 第 ")+(i+1)+tr(" 项")}>
          <button className="ghost square" disabled={!i} aria-label={tr("上移 ")+f.title} onClick={()=>move(f,rows[i-1])}><ArrowUp/></button>
          <button className="ghost square" disabled={i===rows.length-1} aria-label={tr("下移 ")+f.title} onClick={()=>move(f,rows[i+1])}><ArrowDown/></button>
        </div>:<>
          {profile||f.kind==="modpack"?<button disabled={locked} aria-label={tr("安装 ")+f.title}
            onClick={()=>open({...f,installFor:f.kind==="modpack"?"new":profile?.id},i)}><Download/>{tr("安装")}</button>:<button onClick={create}>{tr("创建实例")}</button>}
          <button className="ghost square saved-star" aria-label={tr("取消收藏 ")+f.title} onClick={()=>toggle(f)}><Star fill="currentColor"/></button>
        </>}
      </div>}</RowBlocks>
      {!rows.length&&!error&&<p className="rb-empty">{list.length?tr("没有匹配的收藏。"):tr("还没有收藏。浏览资源时点击星标即可收藏。")}</p>}
    </div>}
  </>
}
