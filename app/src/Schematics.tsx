import {locale,tr} from "./locale"
import {useState,useEffect,type ComponentProps} from "react"
import {invoke} from "@tauri-apps/api/core"
import {ArrowLeft, ChevronRight, RefreshCw, Search, Star} from "lucide-react"
import {TargetSelect} from "./Preferences"
import type {Profile} from "./Profiles"
import {size,date} from "./BackupHistory"
import {ConfirmCopy} from "./Worlds"
import {RowBlocks} from "./RowBlocks"
import {Modal} from "./Tasks"
import {SelectValue} from "./SelectValue"
import "./schematics.css"

type Props={profiles:Profile[];profile:Profile;locked:boolean}
type FileRow={folder:string;bytes:number;modified:number}
type Catalogue={files:FileRow[];skipped:number}
type Details={
  version:number;regions:number;size:number[]|null;count:number|null
  blocks:[string,number][];hash:string;duplicates:string[]
}
type Preview=ComponentProps<typeof ConfirmCopy>["preview"]
type Label={star:boolean;group:string}
type Labels=Map<string,Label>
const empty:Label={star:false,group:""}
const storageKey=(id:string)=>"rt.schematics.labels.1."+id
function loadLabels(id:string):Labels|null{
  try {
    const list=JSON.parse(localStorage.getItem(storageKey(id))??"[]")
    if(!Array.isArray(list)||list.length>4096)return null
    const tags:Labels=new Map()
    for(const row of list){
      if(!Array.isArray(row))return null
      const [name,label]=row
      if(typeof name!=="string"||typeof label?.star!=="boolean"||typeof label.group!=="string"||label.group.length>24)return null
      tags.set(name,label)
    }
    return tags
  }catch{return null}
}

export function Schematics(props:Props){
  return <Workspace key={props.profile.id} {...props}/>
}

function Workspace({profiles,profile,locked}:Props){
  const {id}=profile
  const [labels,setLabels]=useState(()=>loadLabels(id))
  const [data,store]=useState<Catalogue>({files:[],skipped:0})
  const [query,search]=useState(""),[filter,groupBy]=useState(""),[stars,starOnly]=useState(false)
  const [busy,working]=useState("读取投影列表…"),[error,fail]=useState(""),[status,notify]=useState("")
  const [detail,view]=useState<{file:FileRow;info:Details}|null>(null)
  const [pending,plan]=useState<{preview:Preview;destination:Profile}|null>(null)
  const [confirm,ask]=useState(false)
  const [editing,edit]=useState<string|null>(null)
  const [material,find]=useState("")
  const other=profiles.filter(p=>p.id!==id&&!p.archived)
  const [target,pick]=useState("")
  const to=other.find(p=>p.id===target)??other[0]
  const get=(name:string)=>labels?.get(name)??empty
  const disabled=!!busy||locked||!!pending||confirm
  async function operate(text:string,action:()=>Promise<void>){
    working(text);fail("");notify("")
    try {await action()}catch(e){fail(String(e))}finally{working("")}
  }
  async function load(){
    const result=await invoke<Catalogue>("list_schematics",{id})
    store(result)
  }
  useEffect(()=>{void operate(tr("读取投影列表…"),load)},[])
  function save(name:string,tag:Label){
    if(!labels)return
    const next=new Map(labels)
    if(tag.star||tag.group)next.set(name,tag)
    else next.delete(name)
    if(next.size>4096){fail(tr("每个实例最多记录 4096 份投影的分类与收藏。"));return}
    try {
      localStorage.setItem(storageKey(id),JSON.stringify([...next]))
      setLabels(next);fail("")
    }catch{fail(tr("本地存储不可用，分类与收藏未保存。"))}
  }
  function favorite(name:string){
    const current=get(name)
    return <button className="ghost square" aria-pressed={current.star} disabled={!labels}
      onClick={()=>save(name,{...current,star:!current.star})}
      aria-label={(current.star?tr("取消收藏 "):tr("收藏 "))+name}>
        <Star fill={current.star?"currentColor":"none"}/>
    </button>
  }
  function inspect(file:FileRow){
    void operate(tr("读取投影与方块清单…"),async()=>{
      const info=await invoke<Details>("describe_schematic",{id,key:file.folder})
      view({file,info});find("")
    })
  }
  function upload(){
    void operate(tr("请选择 .litematic 文件…"),async()=>{
      const preview=await invoke<Preview|null>("plan_world_copy",{id,action:"schematic",key:null})
      if(preview)plan({preview,destination:profile})
    })
  }
  function transfer(){
    if(!detail||!to)return
    void operate(tr("检查目标实例与重复文件…"),async()=>{
      const preview=await invoke<Preview>("plan_schematic_copy",{id,key:detail.file.folder,hash:detail.info.hash,target:to.id})
      plan({preview,destination:to})
    })
  }
  function copy(){
    if(!pending||busy||locked)return
    const {destination,preview}=pending
    plan(null)
    void operate(tr("正在复制并校验投影…"),async()=>{
      await invoke("copy_world",{id:destination.id,ticket:preview.ticket})
      notify(tr("已复制到「")+destination.name+tr("」的 schematics 文件夹　")+preview.target)
      if(destination.id===id){
        search("");groupBy("");starOnly(false)
        await load()
      }
    })
  }
  function output(){
    if(!detail||busy||locked||!confirm)return
    ask(false)
    void operate(tr("校验并导出…"),async()=>{
      const path=await invoke<string>("export_schematic",{id,key:detail.file.folder,hash:detail.info.hash,confirmed:true})
      notify(tr("已导出至 ")+path)
    })
  }
  const groups=Array.from(new Set(data.files.map(f=>get(f.folder).group).filter(Boolean))).sort()
  const term=query.trim().toLowerCase()
  const rows=data.files.filter(f=>{
    const tag=get(f.folder)
    return (!stars||tag.star)&&(!filter||tag.group===filter)&&(f.folder+" "+tag.group).toLowerCase().includes(term)
  })
  const current=detail&&get(detail.file.folder)
  const blocks=detail?.info.blocks.filter(([name])=>name.includes(material.toLowerCase().trim()))??[]
  return (
    <section className="rb schematics" aria-label={tr("投影")}>
      {!labels&&<p role="alert">{tr("无法读取本地分类与收藏，已暂停编辑标记。投影文件不受影响。")}</p>}
      {error&&<p role="alert">{tr(error)}</p>}
      {(busy||status)&&<p role="status">{tr(busy)||tr(status)}</p>}
      {detail&&current?<>
        <div className="rb-inline">
          <button className="ghost" disabled={!!busy} onClick={()=>{view(null);notify("");fail("")}}><ArrowLeft/>{tr("全部投影")}</button>
          <span className="grow"/>
          <button className="soft" onClick={()=>edit(current.group)} disabled={!labels}>{tr("编辑分类")}</button>
          {favorite(detail.file.folder)}
        </div>
        <h2>{detail.file.folder}</h2>
        <p>{current.group||tr("未分类")}　{size(detail.file.bytes)}　{tr("格式 v")}{detail.info.version}　{detail.info.regions} {tr("个区域")}</p>
        {detail.info.duplicates.length>0&&<p>{tr("内容相同的文件")}　{detail.info.duplicates.join("、")}</p>}
        <div className="rb-inline schematic-actions">
          {to&&<>
            <TargetSelect label={tr("复制到")} id={to.id} profiles={other} choose={pick}/>
            <button disabled={disabled} onClick={transfer}>{tr("复制投影")}</button>
          </>}
          <button className="soft" disabled={disabled} onClick={()=>ask(true)}>{tr("导出投影")}</button>
        </div>
        {detail.info.size&&detail.info.count!==null?<>
          <h3>{tr("方块清单")}</h3>
          <p>{tr("尺寸 X × Y × Z")}　{detail.info.size.join(" × ")}　{tr("非空气方块")} {detail.info.count.toLocaleString(locale())} {tr("个")}</p>
          <p>{tr("按方块 ID 合并状态，重叠区域分别计数。背包所需物品数量可能不同。")}</p>
          {detail.info.blocks.length>0&&<label className="rb-search"><Search/>
            <input type="search" aria-label={tr("搜索方块 ID")} placeholder={tr("搜索方块 ID")} value={material} onChange={e=>find(e.target.value)}/>
          </label>}
          <RowBlocks rows={blocks} itemHeight={36}>{([name,count])=>
            <div className="row block-count" key={name}><span className="grow">{name}</span><b>{count.toLocaleString(locale())}</b></div>
          }</RowBlocks>
          {!blocks.length&&<small>{tr("没有匹配的非空气方块")}</small>}
        </>:<p>{tr("当前格式或区域数据不足以可靠计算方块清单。")}</p>}
        {editing!==null&&<Modal title={tr("编辑投影分类")} close={()=>edit(null)}>
          <form className="stack" onSubmit={e=>{
            e.preventDefault();save(detail.file.folder,{...current,group:editing.trim()})
            edit(null);groupBy("")
          }}>
            <label>{tr("分类名称")}<input autoFocus maxLength={24} placeholder={tr("例如 红石，留空移除分类")} value={editing} onChange={e=>edit(e.target.value)}/></label>
            <div className="actions"><button type="button" className="soft" onClick={()=>edit(null)}>{tr("取消")}</button><button className="primary">{tr("保存分类")}</button></div>
          </form>
        </Modal>}
        {confirm&&<Modal title={tr("导出投影")} close={()=>ask(false)}>
          <div className="stack">
            <p>{tr("将在「")}{profile.name}{tr("」的 exports 目录创建")} {detail.file.folder} {tr("的独立副本。投影可能含方块实体等额外数据，分享前请检查内容。")}</p>
            <div className="actions"><button className="soft" onClick={()=>ask(false)}>{tr("取消")}</button><button disabled={!!busy||locked} onClick={output}>{tr("确认导出")}</button></div>
          </div>
        </Modal>}
      </>:<>
        <div className="rb-inline rb-tools">
          <label className="rb-search"><Search/><input type="search" aria-label={tr("搜索投影")} placeholder={tr("文件名或分类")} value={query} onChange={e=>search(e.target.value)}/></label>
          <select value={filter} aria-label={tr("投影分类")} onChange={e=>groupBy(e.target.value)}><SelectValue/>
            <option value="">{tr("全部分类")}</option>{groups.map(g=><option key={g}>{g}</option>)}
          </select>
          <button aria-pressed={stars} onClick={()=>starOnly(!stars)}>{tr("仅收藏")}</button>
          <button className="primary" disabled={disabled} onClick={upload}>{tr("导入投影")}</button>
          <button className="ghost square" aria-label={tr("刷新投影")} disabled={!!busy} onClick={()=>{groupBy("");void operate("刷新投影…",load)}}><RefreshCw/></button>
        </div>
        <p>{tr("从当前实例的 schematics 目录读取。导入只复制文件，游戏中使用需要兼容的 Litematica 模组。")}</p>
        {data.skipped>0&&<small>{tr("已跳过")} {data.skipped} {tr("份不可读取的投影。")}</small>}
        {!rows.length&&!busy&&!error&&<p className="rb-empty">{data.files.length?tr("没有匹配的投影"):tr("当前实例还没有投影")}</p>}
        <RowBlocks rows={rows} itemHeight={68}>{file=>
          <div className="rb-result" key={file.folder}>
            <button className="rb-item" disabled={!!busy} onClick={()=>inspect(file)}>
              <span className="grow"><b className="ellipsis" title={file.folder}>{file.folder}</b>
                <small>{get(file.folder).group||tr("未分类")}　{size(file.bytes)}　{date(file.modified)}</small>
              </span><ChevronRight/>
            </button>
            {favorite(file.folder)}
          </div>
        }</RowBlocks>
      </>}
      {pending&&<ConfirmCopy action="schematic" preview={pending.preview} profile={pending.destination} close={()=>plan(null)} confirm={copy}/>}
    </section>
  )
}
