import {tr} from "./locale"
import { useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { Archive, CircleCheck, FolderInput, Map, RefreshCw, Search, X } from "lucide-react"
import type { Profile } from "./Profiles"
import { BackupConfirm, BackupRow, BackupSettings, date, size, type BackupAction, type HistoryEntry, type Policy } from "./BackupHistory"
import { MapZip } from "./MapZip"
import { SelectValue } from "./SelectValue"
import "./worlds.css"

type Info = { name: string; version: string; played: number }
type Entry = HistoryEntry
type Action = "import" | "backup" | "restore"
type Section = "worlds" | "backups"
type Props = { profile: Profile; locked: boolean }
type Library = Record<Section, Entry[]> & { skipped: number; interrupted?:number; policy: Policy; policyError?: string|null }
type Preview = {
  ticket: string; info: Info; total: number; files: number; packs: boolean
  available: number; target: string
}
type Progress = { done: number; total: number; ticket: string; cancel: boolean }

const sections: [Section, string][] = [["worlds", "世界"], ["backups", "本地备份"]]
const labels = { import: "导入世界副本", backup: "创建备份", restore: "恢复为新副本", schematic: "导入投影", datapack:"创建带数据包的世界副本" }
const tips = {
  worlds: "选择包含 level.dat 的世界文件夹或本地地图 ZIP。导入前可核对目标实例，确认后创建独立副本。",
  backups: "对世界点击「创建备份」，即可在这里查看备份。恢复时会新建一个世界文件夹。"
}
const empty = { worlds: "当前实例还没有世界", backups: "当前实例还没有本地备份" }
export function ConfirmCopy({ preview, action, profile, close, confirm, location }: {
  preview: Preview; action: Action|"datapack"|"schematic"; profile: Profile; close: () => void; confirm: (note?:string,reason?:"manual"|"upgrade") => void; location?:Policy["location"]
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => { ref.current?.showModal() }, [])
  const [note,annotate]=useState("")
  const [upgrade,mark]=useState(false)
  const info = preview.info
  const low = preview.available < preview.total + 64 * 1024 ** 2
  return <dialog className="world-confirm" aria-label={tr(labels[action])} ref={ref} onCancel={close}>
    <div className="row">
      <h2>{tr(labels[action])}</h2>
      <button aria-label={tr("关闭")} className="ghost" onClick={close}><X /></button>
    </div>
    <p>{tr("请先退出游戏。RedTick Launcher 将在「")}{profile.name}{tr("」中创建独立副本，不覆盖原文件。")}</p>
    <dl>
      <dt>{tr("来源")}</dt><dd>{info.name}{info.version && "　" + info.version}</dd>
      <dt>{tr("复制内容")}</dt><dd>{preview.files} {tr("个文件")}　{size(preview.total)}</dd>
      <dt>{tr("可用空间")}</dt><dd>{size(preview.available)}</dd>
      <dt>{tr("新名称")}</dt><dd>{preview.target}</dd>
    </dl>
    {low && <p role="alert">{tr("可用空间不足，复制后还需要保留至少 64 MiB。")}</p>}
    {action !== "backup" && action !== "schematic" && info.version !== profile.version &&
      <p className="warn">{tr("存档版本与当前实例版本不一致或无法确认。请使用匹配的游戏版本和模组打开副本。")}</p>}
    {preview.packs && action !== "backup" && <p className="warn">{tr("这个世界含有数据包，进入世界时可能运行游戏指令。请先确认来源可信。")}</p>}
    {action === "backup" && <div className="stack backup-form">
      <label>{tr("备份备注")}<input value={note} maxLength={120} placeholder={tr("可选，例如 建好村庄后")} onChange={e=>annotate(e.target.value)}/></label>
      <label className="checkline"><input type="checkbox" checked={upgrade} onChange={e=>mark(e.target.checked)}/>{tr("标记为游戏升级前备份")}</label>
      <small>{tr("将保存在")}{location==="archive"?tr("独立备份库"):tr("当前实例目录")}{tr("。备份完成后会校验文件。")}</small>
    </div>}
    {action === "schematic" && <p>{tr("仅核对文件格式和副本完整性。投影内容及兼容性需在游戏中检查。")}</p>}
    <div className="actions"><button className="soft" onClick={close}>{tr("取消")}</button>
      <button disabled={low} onClick={()=>confirm(note.trim(),upgrade?"upgrade":"manual")}>{tr("确认复制")}</button></div>
  </dialog>
}

export function Worlds(props: Props) {
  return <Workspace key={props.profile.id} {...props} />
}

function Workspace({ profile, locked }: Props) {
  const [data, setData] = useState<Library | null>(null)
  const [section, selectSection] = useState<Section>("worlds")
  const [query, search] = useState("")
  const [pending, setPending] = useState<{ action: Action; preview: Preview } | null>(null)
  const [job, setJob] = useState<Progress | null>(null)
  const [busy, setBusy] = useState("")
  const [error, fail] = useState("")
  const [saved, setSaved] = useState("")
  const [settings,configure]=useState(false)
  const [history,byWorld]=useState("")
  const [checked,record]=useState<Record<string,string>>({})
  const [decision,decide]=useState<{entry:Entry;action:"export"|"delete"}|null>(null)
  const { id } = profile
  function switchTo(tab: Section) { selectSection(tab); search(""); byWorld("") }

  async function load() {
    record({})
    fail(""); setBusy(tr("正在读取存档…"))
    try { setData(await invoke<Library>("list_worlds", { id })) }
    catch (e) { fail(String(e)); setData(null) }
    finally { setBusy("") }
  }
  useEffect(() => { void load() }, [])

  async function plan(action: Action, key?: string) {
    setSaved(""); fail(""); setBusy(tr("正在检查来源，准备文件清单…"))
    try {
      const preview = await invoke<Preview | null>("plan_world_copy", { id, action, key: key ?? null })
      if (preview) setPending({ preview, action })
    } catch (e) { fail(String(e)) }
    finally { setBusy("") }
  }

  useEffect(() => {
    const ticket = job?.ticket
    if (!ticket) return
    let alive = true
    const timer = setInterval(async () => {
      const status = await invoke<Progress | null>("world_progress").catch(() => null)
      if (alive && status?.ticket === ticket) setJob(status)
    }, 400)
    return () => { alive = false; clearInterval(timer) }
  }, [job?.ticket])

  async function operate(label:string,work:()=>Promise<string>,refresh=true){
    if(busy)return
    setSaved("");fail("");setBusy(label)
    try {
      const message=await work()
      if(refresh)await load()
      setSaved(message)
    } catch(e){fail(String(e))}
    finally{setBusy("")}
  }
  function configurePolicy(policy:Policy){
    configure(false)
    void operate(tr("正在保存备份设置…"),async()=>{
      await invoke("set_backup_policy",{id,policy})
      return tr("已保存当前实例的备份设置")
    })
  }
  function act(entry:Entry,action:BackupAction){
    const key=entry.folder
    if(action==="restore"){void plan(action,key);return}
    if(action!=="verify"){decide({entry,action});return}
    void operate(tr("正在逐一核对文件…"),async()=>{
      try{
        await invoke("verify_backup",{id,key})
        record(old=>({...old,[key]:tr("已校验")}))
        return tr("备份校验通过")
      }catch(e){record(old=>({...old,[key]:"校验失败"}));throw e}
    },false)
  }
  function proceed(){
    if(!decision)return
    decide(null)
    const {entry,action}=decision,key=entry.folder
    if(action==="export")void operate(tr("正在校验并导出…"),async()=>{
      const path=await invoke<string>("export_backup",{id,key})
      return tr("已导出至 ")+path
    },false)
    else void operate(tr("正在删除指定备份…"),async()=>{
      await invoke("delete_backup",{id,key,confirmed:true,modified:entry.modified})
      return tr("已删除选中的备份，原世界未改变")
    })
  }
  async function copy(note?:string,reason?:"manual"|"upgrade") {
    if (!pending) return
    const { preview, action } = pending
    setPending(null); setBusy(tr("正在复制并校验…")); fail("")
    setJob({ done: 0, total: preview.total * 2, ticket: preview.ticket, cancel: false })
    try {
      await invoke("copy_world", { id, ticket: preview.ticket, ...(action==="backup"?{note,reason}:{}) })
      switchTo(action === "backup" ? "backups" : "worlds")
      setSaved(tr("副本已校验　")+preview.target)
      setJob(null)
      await load()
    } catch (e) { fail(String(e)) }
    finally { setJob(null); setBusy("") }
  }

  const worldKey=(e:Entry)=>e.backup?.world||""
  const term=query.toLowerCase().trim()
  const items=data?.[section].filter(e=>(!history||worldKey(e)===history)&&
    [e.info.name,e.folder,e.info.version,e.backup?.note,worldKey(e)].join(" ").toLowerCase().includes(term))??[]
  if(section==="backups")items.sort((a,b)=>b.modified-a.modified)
  const keys=new Set([...(data?.worlds.map(w=>w.folder)??[]),...(data?.backups.map(worldKey).filter(Boolean)??[])])
  const policy=data?.policy
  const backup = section === "backups"

  return <section className="worlds">
    <div className="row">
      <div className="modes">
        {sections.map(([tab, label]) => <button key={tab} className="soft" aria-pressed={section === tab} disabled={!!busy}
          onClick={() => { switchTo(tab); setSaved(""); if (data) fail("") }}>{tr(label)}{data && "　" + data[tab].length}</button>)}
      </div>
      <div className="row world-actions">
        <button aria-label={tr("刷新列表")} onClick={() => void load()} disabled={!!busy}><RefreshCw />{tr("刷新")}</button>
        {backup ? <button disabled={!!busy} onClick={() => switchTo("worlds")}><Archive />{tr("选择世界备份")}</button>
          : <>
            <button disabled={locked||!!busy} onClick={() => void plan("import")}><FolderInput />{tr("导入文件夹")}</button>
            <MapZip profile={profile} locked={locked||!!busy} onImported={() => {
              switchTo("worlds"); setSaved(""); void load()
            }}/>
          </>}
      </div>
    </div>
    {backup&&policy?<div className="backup-summary">
      <div className="row backup-tools">
        <select aria-label={tr("按世界查看备份")} value={history} disabled={!!busy} onChange={e=>byWorld(e.target.value)}><SelectValue/>
          <option value="">{tr("全部世界")}</option>
          {[...keys].map(k=><option key={k} value={k}>{k}</option>)}
        </select>
        <button className="soft" disabled={!!busy||!!data.policyError} onClick={()=>configure(true)}>{tr("备份设置")}</button>
      </div>
      <small>{tr("退出备份")}{policy.onExit?tr("已开启"):tr("已关闭")}　{tr("每个世界最多")} {policy.keep} {tr("份　已用")} {size(data.backups.reduce((s,e)=>s+e.bytes,0))} / {size(policy.limitMiB*1024**2)}</small>
      {history&&data.backups.some(b=>!worldKey(b))&&<p>{tr("未记录原目录的旧备份可在「全部世界」查看。")}</p>}
    </div>:<p>{tr(tips[section])}</p>}
    {data?.policyError&&<p role="alert">{tr(data.policyError)}</p>}
    {!!data?.interrupted&&<p className="warn">{tr("发现")} {data.interrupted} {tr("个中断的临时副本。请先检查实例目录中的 .rt-copy- 或 .rt-removing- 文件夹，确认内容后再处理。已完成的备份仍可使用。")}</p>}
    {error && <p role="alert">{tr(error)}</p>}
    {busy && <div role="status" className="panel hint">
      <div className="row"><span><RefreshCw className="spin" />{job?.cancel ? tr("正在取消…") : tr(busy)}</span>
        {job && <button className="soft" disabled={job.cancel} onClick={() => invoke("cancel_world_copy", { ticket: job.ticket }).catch(e => fail(String(e)))}>{tr("取消复制")}</button>}</div>
      {job && <progress aria-label={tr("复制和校验进度")} max={job.total || 1} value={job.done} />}
    </div>}
    {saved && <p className="ok" role="status"><span><CircleCheck />{saved}</span></p>}
    {data && data[section].length > 0 && <label className="search"><Search />
      <input aria-label={tr("筛选列表")} placeholder={backup?tr("搜索名称、版本或备注"):tr("搜索名称、目录或版本")} value={query} onChange={e => search(e.target.value)} /></label>}
    {data && <div className="panel list">
      {!items.length && <p className="empty">{term ? tr("没有匹配的条目") : history?tr("这个世界还没有备份"):tr(empty[section])}</p>}
      {items.map(e => backup?<BackupRow key={e.folder} entry={e} disabled={!!busy} checked={checked[e.folder]} run={a=>act(e,a)}/>:<div key={e.folder} className="instance row">
        <span className="badge hue0"><Map /></span>
        <div className="grow"><b>{e.info.name}</b>
          <p>{e.info.version || tr("未知版本")}　{size(e.bytes)}　{e.info.played ? tr("上次游玩 ") : tr("修改于 ")}
            {date(e.info.played || e.modified)}</p>
          {e.folder !== e.info.name && <small>{e.folder}</small>}
        </div>
        <button className="ghost" disabled={!!busy} onClick={()=>{switchTo("backups");byWorld(e.folder);setSaved("")}}>{tr("历史")}</button>
        <button className="soft" disabled={locked||!!busy||!!data.policyError} onClick={() => void plan("backup",e.folder)}>
          <Archive />{tr(labels.backup)}
        </button>
      </div>)}
    </div>}
    {!!data?.skipped && <p className="warn">{tr("跳过了")} {data.skipped} {tr("个无法识别或不支持的目录、文件。")}</p>}
    {pending && <ConfirmCopy {...pending} profile={profile} location={policy?.location} close={() => setPending(null)} confirm={copy} />}
    {settings&&policy&&<BackupSettings policy={policy} save={configurePolicy} close={()=>configure(false)}/>}
    {decision&&<BackupConfirm {...decision} close={()=>decide(null)} confirm={proceed}/>}
  </section>
}
