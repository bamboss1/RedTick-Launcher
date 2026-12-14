import {locale,tr} from "./locale"
import { useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Check, Ellipsis, Star, Trash2, Upload } from "lucide-react"
import { Modal } from "./Tasks"
import { readRole } from "./LocalPlay"
import { Model, Player, Thumbnail, useLibrary } from "./Skin"
import { duplicate, original, parseFile, saveShelf, texture, useEntry, withoutEntry, type Draft, type Entry } from "./skinStore"
import "./gallery.css"

const groups=["全部","默认","已收藏","最近使用"]
export function SkinGallery(){
  const [role]=useState(readRole)
  const {active,shelf,user,recent,apply,busy,run,error,fail,update}=useLibrary(role)
  const [draft,preview]=useState<Draft>(),[selected,select]=useState<Entry>()
  const [name,edit]=useState(""),[remove,confirm]=useState(false)
  const [status,report]=useState(""),[over,drag]=useState(false)
  const [query,search]=useState(""),[filter,pick]=useState("全部"),[sort,order]=useState("最新导入")
  const [history,show]=useState(false)
  const input=useRef<HTMLInputElement>(null)
  const modal=!!(draft||selected||history)
  const rows=(shelf?.rows??[]).filter(r=>(r.id==="default"?tr(r.name):r.name).toLowerCase().includes(query.trim().toLowerCase())&&
    (filter==="全部"||(filter==="默认"?r.id==="default":filter==="已收藏"?r.favorite:recent.has(r.id))))
    .sort((a,b)=>filter==="最近使用"||sort==="最近使用"?(recent.get(b.id)??0)-(recent.get(a.id)??0):
      sort==="名称"?a.name.localeCompare(b.name,"zh-CN"):b.added-a.added)
  function close(){
    preview(undefined);select(undefined);confirm(false);show(false);fail("");edit("")
  }
  function clear(){search("");pick("全部");order("最新导入")}
  function inspect(row:Entry){
    select(row);edit((row.id==="default"?tr(row.name):row.name));report("");fail("")
  }
  async function load(files:File[]){
    drag(false)
    if(!shelf||busy||modal)return
    report("")
    if(files.length!==1){fail("请一次选择一张 PNG。");return}
    await run(async()=>{
      const next=await parseFile(files[0])
      const match=await duplicate(shelf,next.entry.id)
      if(match){inspect(match);report("这张皮肤已在库中，没有重复导入。");return}
      preview(next);edit(next.entry.name)
    })
  }
  const affected=shelf?.owners.filter(o=>o.active===selected?.id)??[]
  function save(){
    if(!shelf||!name.trim())return
    void run(async()=>{
      if(draft){
        const row={...draft.entry,name:name.trim()}
        const next=useEntry({...shelf,rows:[...shelf.rows,row]},role,row.id)
        update(await saveShelf(next,draft))
        clear();report(tr("已导入并用作 ")+role+tr(" 的本地预览。"))
      }else if(selected){
        const rows=shelf.rows.map(r=>r.id===selected.id?{...r,name:name.trim()}:r)
        update(await saveShelf({...shelf,rows}))
        report("已保存名称。")
      }
      close()
    })
  }
  function erase(){
    if(!shelf||!selected)return
    void run(async()=>{
      update(await saveShelf(withoutEntry(shelf,selected.id),undefined,selected.id))
      report(affected.length?"已删除，受影响的角色已恢复默认皮肤。":"已从本地库删除。");close()
    })
  }
  function switchTo(row:Entry){
    void run(async()=>{await apply(row);close();report(tr("已切换为 ")+(row.id==="default"?tr(row.name):row.name)+tr("，仅供本地预览。"))})
  }
  function star(row:Entry){
    if(!shelf)return
    report("")
    void run(async()=>{
      const rows=shelf.rows.map(r=>r.id===row.id?{...r,favorite:!r.favorite}:r)
      update(await saveShelf({...shelf,rows}))
    })
  }
  function exportPNG(row:Entry){
    void run(async()=>{
      const image=await texture(row.id)
      const file=await invoke<string>("export_skin",{rgba:Array.from(image.data)})
      close();report("已导出至 "+file)
    })
  }
  const custom=selected&&selected.id!=="default"
  const feedback=<>{error?<p role="alert">{tr(error)}</p>:status?<p role="status">{tr(status)}</p>:null}</>
  return <section className={"skin-gallery"+(over?" is-over":"")}
    onDragOver={e=>{e.preventDefault();if(!modal&&e.dataTransfer.types.includes("Files"))drag(true)}}
    onDragLeave={e=>{if((!(e.relatedTarget instanceof Node)||!e.currentTarget.contains(e.relatedTarget)))drag(false)}}
    onDrop={e=>{e.preventDefault();void load(Array.from(e.dataTransfer.files))}}>
    <div className="row page-title"><h1 className="grow">{tr("皮肤库")}</h1>
      <button disabled={!shelf||busy} onClick={()=>{report("");fail("");show(true)}}>{tr("使用历史")}</button>
      <button className="primary upload-skin" disabled={!shelf||busy} onClick={()=>input.current?.click()}><Upload/>{tr("导入皮肤")}</button>
      <input hidden type="file" accept="image/png,.png" ref={input} onChange={e=>{
        const files=Array.from(e.currentTarget.files??[]);e.currentTarget.value=""
        if(files.length)void load(files)
      }}/>
    </div>
    <div className="row skin-identity">
      <div className="grow"><b>{role}　{(active.id==="default"?tr(active.name):active.name)}</b><small>{tr("仅在启动器内预览。正版皮肤同步暂不可用。")}</small></div>
      {active.id!=="default"&&<button disabled={busy} onClick={()=>switchTo(original)}>{tr("恢复默认")}</button>}
    </div>
    <div className="actions filters">
      {groups.map(g=><button key={g} aria-pressed={g===filter} onClick={()=>pick(g)}>{tr(g)}</button>)}
      <input type="search" className="grow" placeholder={tr("搜索皮肤")} aria-label={tr("搜索皮肤")} value={query} onChange={e=>search(e.target.value)}/>
      {filter!=="最近使用"&&<select aria-label={tr("皮肤排序")} value={sort} onChange={e=>order(e.target.value)}>
        {["最新导入","名称","最近使用"].map(k=><option key={k} value={k}>{tr(k)}</option>)}
      </select>}
    </div>
    {!modal&&feedback}
    <div className="skin-grid">{rows.map(row=>{
      const current=active.id===row.id
      return <article key={row.id} className={current?"wearing":""}>
        <button className="skin-pick" aria-pressed={current} disabled={busy}
          title={current?tr("查看 ")+(row.id==="default"?tr(row.name):row.name):tr("切换为 ")+(row.id==="default"?tr(row.name):row.name)} onClick={()=>current?inspect(row):switchTo(row)}>
          <Thumbnail row={row}/><b className="ellipsis">{(row.id==="default"?tr(row.name):row.name)}</b>
          <small>{row.slim?tr("纤细手臂"):tr("经典手臂")}</small>
        </button>
        {current&&<span className="skin-flag"><Check/>{tr("使用中")}</span>}
        <button className="ghost square skin-star" aria-label={(row.favorite?tr("取消收藏 "):tr("收藏 "))+(row.id==="default"?tr(row.name):row.name)}
          disabled={busy} aria-pressed={row.favorite} onClick={()=>star(row)}><Star fill={row.favorite?"currentColor":"none"}/></button>
        <button className="ghost square skin-more" aria-label={tr("管理 ")+(row.id==="default"?tr(row.name):row.name)} title={tr("管理皮肤")}
          disabled={busy} onClick={()=>inspect(row)}><Ellipsis/></button>
      </article>
    })}</div>
    {shelf&&!rows.length&&<p className="skin-empty">{tr("没有符合条件的皮肤。")}</p>}
    <small className="skin-drop">{tr("拖入一张 64 × 64 或 64 × 32 的 PNG 也可导入，最大 512 KiB。文件只保存在本机。")}</small>
    {over&&<div className="skin-overlay">{tr("松开以预览 PNG")}</div>}
    {history&&<Modal title={role+tr(" 的使用历史")} close={close}>
      {!user?.history.length?<p>{tr("尚无切换记录。")}</p>:user.history.map(({id,at},i)=>
        <div className="row skin-visit" key={i}><b className="grow">{id==="default"?tr(original.name):shelf?.rows.find(row=>row.id===id)?.name}</b>
          <small>{new Date(at).toLocaleString(locale(),{hour12:false})}</small></div>)}
    </Modal>}
    {(draft||selected)&&<Modal title={remove?tr("删除本地皮肤"):draft?tr("导入皮肤"):tr("管理皮肤")} close={()=>{if(!busy)close()}}>
      {feedback}
      {remove&&selected?<div className="skin-delete">
        <p>{tr("将从本地库移除「")}{selected.name}{tr("」及其使用记录。原始 PNG 保留。此操作无法撤销。")}</p>
        {affected.length>0&&<p role="alert">{affected.map(o=>o.name).join("、")} {tr("正使用这张皮肤，删除后将恢复默认皮肤。")}</p>}
        <div className="actions end"><button disabled={busy} onClick={()=>confirm(false)}>{tr("取消")}</button>
          <button className="skin-danger danger" disabled={busy} onClick={erase}><Trash2/>{tr("确认删除")}</button></div>
      </div>:<>
        <div className="skin-editor">
          {draft?<Player image={draft.image} slim={draft.entry.slim} custom/>:selected&&<Model key={selected.id} entry={selected}/>}
          <div className="field">
            <label className="field">{tr("皮肤名称")}<input maxLength={32} value={name} disabled={busy||selected?.id==="default"} onChange={e=>edit(e.target.value)}/></label>
            {draft?<label className="field">{tr("手臂模型")}<select aria-label={tr("手臂模型")} disabled={busy||draft.image.height===32}
              value={draft.entry.slim?"slim":"wide"} onChange={e=>preview({...draft,entry:{...draft.entry,slim:e.target.value==="slim"}})}>
              <option value="wide">{tr("经典手臂")}</option><option value="slim">{tr("纤细手臂")}</option>
            </select></label>:<small>{selected?.slim?tr("纤细手臂"):tr("经典手臂")}</small>}
            {draft&&<small>{draft.image.height===32?tr("64 × 32 仅支持经典手臂。"):""}{tr("确认后用作")} {role} {tr("的本地预览。")}</small>}
            {selected&&<button disabled={busy} onClick={()=>exportPNG(selected)}>{tr("导出 PNG")}</button>}
          </div>
        </div>
        <div className="actions end">
          {custom&&<button disabled={busy} className="skin-danger danger" onClick={()=>{report("");confirm(true)}}><Trash2/>{tr("删除")}</button>}
          <button className="skin-cancel" disabled={busy} onClick={close}>{tr("取消")}</button>
          {selected&&selected.id!==active.id&&name.trim()===selected.name?
            <button className="primary" disabled={busy} onClick={()=>switchTo(selected)}>{tr("切换皮肤")}</button>:
            (custom||draft)&&<button className="primary skin-confirm" disabled={!name.trim()||busy||name.trim()===selected?.name} onClick={save}>
              {draft?tr("确定导入"):tr("保存名称")}</button>}
        </div>
      </>}
    </Modal>}
  </section>
}
