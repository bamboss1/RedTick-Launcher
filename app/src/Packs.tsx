import {tr} from "./locale"
import { useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { FileOutput, FolderOpen, Globe, ListChecks, RefreshCw } from "lucide-react"
import { loaders, type Profile } from "./Profiles"
import { size } from "./Downloads"
import { SelectValue } from "./SelectValue"
import "./packs.css"

const types = {mod:"模组",resourcepack:"资源包",shader:"光影"}
type FileEntry={item:{title:string;number:string;kind:keyof typeof types;project:string;version:string;size:number}}
type Config={path:string;size:number;sha512:string;client:boolean}
type Comparison={old_release:string;old_game:string;added:number;changed:number;omitted:number}
export type Plan={
  packwiz?:boolean
  name:string;release:string;game:string;fabric:string|null;loader?:Profile["loader"];ticket:string
  files:FileEntry[];size:number;skipped:number;project:string|null;version:string|null;archive_hash:string
  optional?:FileEntry[];configs?:Config[];config_size?:number;update?:Comparison|null
}
type Choice={id:string;number:string;date:string;size:number;hash:string;games:string[];loaders:string[];newer:boolean}
type Choices={release:string;project:string;versions:Choice[]}
type ExportPlan=Pick<Plan,"files"|"skipped"|"size"|"ticket">
type Props={profiles?:Profile[];locked?:boolean;onPreview?:(plan:Plan)=>void;onBrowse?:()=>void}

export function packLoader(plan:Plan):Profile["loader"]{
  if(plan.loader&&Object.hasOwn(loaders,plan.loader))return plan.loader
  if(plan.fabric==null)return "vanilla"
  if(plan.fabric==="0.19.3")return "fabric193"
  if(plan.fabric==="0.20.1")return "fabric201"
  throw Error(tr("当前暂不支持该整合包的加载器版本。"))
}
function FileList({files}:{files:FileEntry[]}){
  return files.map(({item})=><div className="row rt-pack-file" key={item.project}>
    <div className="grow">{item.title} {item.number}<br/><small className="muted">{item.project} / {item.version}</small></div>
    <small>{tr(types[item.kind])}　{size(item.size)}</small>
  </div>)
}
type SummaryProps={plan:Plan;onChange?:(p:Plan)=>void;onPending?:(v:boolean)=>void;locked?:boolean}
export function PackSummary({plan,onChange,onPending,locked}:SummaryProps){
  const [error,fail]=useState(""),[busy,wait]=useState(false)
  const {optional=[],configs=[],update}=plan
  const selected=new Set(plan.files.map(f=>f.item.version))
  const picked=optional.filter(f=>selected.has(f.item.version)).map(f=>f.item.version)
  const none=!plan.files.length&&!configs.length
  async function toggle(id:string,checked:boolean){
    if(busy||locked||!onChange)return
    wait(true);onPending?.(true);fail("")
    try{
      const versions=checked?[...picked,id]:picked.filter(v=>v!==id)
      const next=await invoke<Plan>("select_pack_files",{ticket:plan.ticket,versions})
      onChange(next)
      if(!checked&&next.files.some(f=>f.item.version===id))fail(tr("其他资源需要这一项。请先取消依赖它的可选资源。"))
    }catch(e){fail(String(e))}
    finally{wait(false);onPending?.(false)}
  }
  return <section className="rt-pack-summary">
    <h3>{plan.name} {plan.release}</h3>
    <p>{plan.project?"Modrinth "+plan.project+" / "+plan.version:plan.packwiz?tr("本地 packwiz"):tr("本地 .mrpack")}　{plan.game} {tr(loaders[packLoader(plan)])}</p>
    {update&&<p>{tr("与原安装清单")} {update.old_release}（{update.old_game}{tr("）相比，新增")} {update.added} {tr("项，更换版本")} {update.changed} {tr("项，不再包含")} {update.omitted} {tr("项。未计入安装后的手动改动。")}</p>}
    {update&&update.old_game!==plan.game&&<p>{tr("游戏版本会变化。创建新版实例前会备份原实例的世界，备份失败将停止安装。")}</p>}
    <b>{tr("下载")} {size(plan.size)}　{tr("配置")} {size(plan.config_size??0)}</b>
    <p>{tr("新建独立实例，保留原实例，不迁入存档和个人设置。下载量不含游戏本体、加载器和 Java。")}</p>
    {!!optional.length&&<details>
      <summary>{tr("可选资源　已选")} {picked.length} / {optional.length}</summary>
      {optional.map(({item})=><label className="rt-pack-choice" key={item.version}>
        <input type="checkbox" checked={selected.has(item.version)} disabled={busy||locked||!onChange} onChange={e=>void toggle(item.version,e.target.checked)}/>
        <span>{item.title} {item.number}</span><small>{size(item.size)}</small>
      </label>)}
      <p>{tr("必需依赖自动勾选。新增冲突时保留上一次选择。")}</p>
    </details>}
    {error&&<p role="alert">{tr(error)}</p>}
    {none&&<p role="alert">{tr("请至少选择一项客户端资源。")}</p>}
    {!!configs.length&&<details>
      <summary>{tr("将写入")} {configs.length} {tr("份文本配置")}</summary>
      {configs.map(f=><div className="row rt-pack-file" key={f.path}>
        <span className="grow">{f.path}</span><small>{f.client?tr("客户端"):tr("通用")}　{size(f.size)}</small>
      </div>)}
      <p>{tr("同名时采用客户端配置，仅在新实例内写入。")}</p>
    </details>}
    <details>
      <summary><ListChecks/>{tr("资源清单与校验")}　{plan.files.length} {tr("项")}</summary>
      <FileList files={plan.files}/>
      <p>{tr("跳过")} {plan.skipped} {tr("个未选资源或服务端文件。")}</p>
      <p>{tr("整合包 SHA-512")}　{plan.archive_hash}</p>
    </details>
    <p>{tr("清单未提供作者内存要求，建议先使用自动分配。模组会执行第三方代码，配置可能改变游戏行为，请确认来源可信。")}</p>
  </section>
}

export function Packs({profiles=[],locked,onPreview,onBrowse}:Props){
  const [error,fail]=useState(""),[busy,wait]=useState(""),[saved,notify]=useState("")
  const [chosen,choose]=useState(""),[version,select]=useState("")
  const [updates,offer]=useState<Choices|null>(null)
  const [output,prepare]=useState<ExportPlan|null>(null)
  const live=useRef(true)
  const available=profiles.filter(p=>!p.archived)
  const id=available.find(p=>p.id===chosen)?.id??available[0]?.id
  const selected=updates?.versions.find(v=>v.id===version)
  const disabled=!!busy||locked
  useEffect(()=>{live.current=true;return ()=>{live.current=false}},[])
  useEffect(()=>{offer(null);prepare(null);fail("");notify("")},[id])
  async function run(label:string,action:()=>Promise<void>){
    if(disabled)return
    wait(label);fail("");notify("")
    try{await action()}catch(e){if(live.current)fail(String(e))}
    finally{if(live.current)wait("")}
  }
  function local(){
    void run(tr("选择后将向 Modrinth 核对资源与依赖…"),async()=>{
      const plan=await invoke<Plan|null>("preview_pack")
      if(live.current&&plan)onPreview?.(plan)
    })
  }
  function check(){
    void run(tr("正在检查整合包版本…"),async()=>{
      offer(null);prepare(null)
      const choices=await invoke<Choices>("pack_updates",{id})
      if(live.current){offer(choices);select(choices.versions[0]?.id??"")}
    })
  }
  function compare(){
    if(!selected)return
    void run(tr("正在比对新旧清单…"),async()=>{
      const plan=await invoke<Plan>("preview_pack_update",{id,version:selected.id,hash:selected.hash})
      if(live.current)onPreview?.(plan)
    })
  }
  function review(){
    void run(tr("正在核对本地文件与 Modrinth 公开版本…"),async()=>{
      prepare(null);offer(null)
      const plan=await invoke<ExportPlan>("pack_exports",{id})
      if(live.current)prepare(plan)
    })
  }
  function save(){
    if(!output)return
    void run(tr("正在复核清单并生成文件…"),async()=>{
      const path=await invoke<string>("export_pack",{id,ticket:output.ticket})
      if(live.current){prepare(null);notify(tr("已导出至 ")+path)}
    })
  }
  return <section className="rt-packs">
    <div className="row rt-pack-actions">
      <h2 className="grow">{tr("导入整合包")}</h2>
      {onBrowse&&<button onClick={onBrowse} disabled={disabled}><Globe/>{tr("在线浏览")}</button>}
      <button className="primary" onClick={local} disabled={disabled}><FolderOpen/>{tr("选择整合包")}</button>
    </div>
    <p>{tr("选择 .mrpack 或本地 packwiz 的 pack.toml。确认后创建独立空实例，保留已有实例与存档。")}</p>
    <details>
      <summary>{tr("支持的格式与安全检查")}</summary>
      <p>{tr("packwiz 1.1 需在同目录保留 index.toml、配套 .pw.toml 和配置。仅接受有校验值的 Modrinth 客户端资源及受支持文本配置。更新时重新选择新版清单，安装为新实例。")}</p>
      <p>{tr("支持 Modrinth .mrpack v1 客户端包与部分文本配置。在线资源仅采用可核验的 Modrinth 正式版主文件，校验 SHA-1 和 SHA-512。不会运行安装脚本。")}</p>
      <p>{tr("压缩包最大 16 MiB，解压后最多 12 MiB 配置与清单。最多 256 项下载，合计 1 GiB，单项 128 MiB。普通 ZIP 和其他启动器的专用格式暂不支持。")}</p>
    </details>
    {id&&<div className="rt-pack-manage">
      <h3>{tr("更新与导出")}</h3>
      <div className="row rt-pack-actions">
        <select className="grow" value={id} aria-label={tr("选择整合包实例")} disabled={disabled} onChange={e=>choose(e.target.value)}>
          <SelectValue/>{available.map(p=><option key={p.id} value={p.id}>{p.name}　{p.version} {tr(loaders[p.loader])}</option>)}
        </select>
        <button onClick={check} disabled={disabled}><RefreshCw/>{tr("检查更新")}</button>
        <button onClick={review} disabled={disabled}><FileOutput/>{tr("预览导出")}</button>
      </div>
      <p>{tr("在线安装的整合包可检查新版本。本地包请重新选择新版文件。更新会新建独立实例。")}</p>
      {updates&&<div className="rt-pack-review">
        <b>{tr("原版本")} {updates.release}　Modrinth {updates.project}</b>
        {!updates.versions.some(v=>v.newer)&&<p>{tr("暂未找到更新的正式版。")}</p>}
        {selected&&<>
          <div className="row rt-pack-actions">
            <select value={version} className="grow" aria-label={tr("选择整合包版本")} disabled={disabled} onChange={e=>select(e.target.value)}>
              <SelectValue/>{updates.versions.map(v=><option key={v.id} value={v.id}>{v.number}　{v.date.slice(0,10)} {v.newer?tr("新版"):tr("历史版本")}</option>)}
            </select>
            <button disabled={disabled} onClick={compare}>{tr("对比并预览")}</button>
          </div>
          <small>{selected.games.slice(0,4).join(" / ")}　{selected.loaders.join(" / ")}　{tr("清单包")} {size(selected.size)}</small>
        </>}
      </div>}
      {output&&<div className="rt-pack-review">
        <b>{tr("导出 .mrpack 资源清单")}　{output.files.length} {tr("项")}</b>
        <p>{tr("仅记录已启用资源的公开下载地址、校验值及游戏和加载器版本。重新安装需下载")} {size(output.size)}{tr("。跳过")} {output.skipped} {tr("个本地或未启用的登记项。")}</p>
        <p>{tr("不打包模组本体、手动文件、个人配置、存档和账号信息。不会上传或发布。")}</p>
        <details><summary>{tr("查看导出内容")}</summary><FileList files={output.files}/></details>
        <div className="actions">
          <button className="ghost" disabled={disabled} onClick={()=>prepare(null)}>{tr("取消")}</button>
          <button className="primary" disabled={disabled} onClick={save}>{tr("确认导出")}</button>
        </div>
      </div>}
    </div>}
    {busy&&<p role="status">{tr(busy)}</p>}
    {saved&&<p role="status">{tr(saved)}</p>}
    {error&&<p role="alert">{tr(error)}</p>}
  </section>
}
