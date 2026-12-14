import {tr} from "./locale"
import {useEffect,useRef,useState} from "react"
import {invoke} from "@tauri-apps/api/core"
import {Modal} from "./Tasks"
import {copyProfile,versionText,type Catalogue,type Profile} from "./Profiles"
import "./profile-tools.css"

type View="overview"|"clone"|"transfer"
type Kind="mod"|"resourcepack"|"shader"
type Resource={name:string;kind:Kind;size:number;disabled:boolean;sha512:string}
type Summary={total:number;resources:Resource[];free:number;ignored:number;interrupted:boolean}
type Preview={ticket:string;source:string;target:string;files:Resource[];bytes:number;skipped:number;completed:boolean}
type Props={
  source:Profile;profiles:Profile[];initial?:View;close:()=>void;onChanged:(data:Catalogue)=>void
}
const kinds:Kind[]=["mod","resourcepack","shader"]
const sections:View[]=["overview","clone","transfer"]
const labels={mod:"模组",resourcepack:"资源包",shader:"光影"}
const tabs={overview:"用量与导出",clone:"克隆实例",transfer:"复制资源"}
export function compatibleTargets(source:Profile,profiles:Profile[]){
  return profiles.filter(v=>!v.archived&&v.id.toLowerCase()!==source.id.toLowerCase()
    &&v.loader===source.loader&&v.version===source.version)
}
export function storageSize(bytes:number){
  if(bytes<1024)return bytes+" B"
  if(bytes<1024**2)return (bytes/1024).toFixed(1)+" KiB"
  if(bytes<1024**3)return (bytes/1024**2).toFixed(1)+" MiB"
  return (bytes/1024**3).toFixed(2)+" GiB"
}
export function resourceCounts(files:Resource[]){
  return kinds.map(kind=>{
    const rows=files.filter(file=>file.kind===kind)
    return {kind,count:rows.length,size:rows.reduce((total,file)=>total+file.size,0)}
  })
}
function FileList({files}:{files:Resource[]}){
  const [open,expand]=useState(false)
  const [page,select]=useState(0)
  const pageSize=50
  if(!files.length)return <p>{tr("没有符合条件的资源文件。")}</p>
  return <details className="pt-files" onToggle={e=>{expand(e.currentTarget.open);select(0)}}><summary>{tr("查看文件清单（")}{files.length}）</summary>
    {open&&<ul key={page}>{files.slice(page*pageSize,(page+1)*pageSize).map(file=><li key={file.kind+"/"+file.name}>
      <span>{tr(labels[file.kind])}{file.disabled?tr("　停用"):""}</span>
      <span>{file.name}</span><span>{storageSize(file.size)}</span>
    </li>)}</ul>}
    {open&&files.length>pageSize&&<div className="row">
      <button type="button" disabled={!page} onClick={()=>select(page-1)}>{tr("上一页")}</button>
      <span>{page+1} / {Math.ceil(files.length/pageSize)}</span>
      <button type="button" disabled={(page+1)*pageSize>=files.length} onClick={()=>select(page+1)}>{tr("下一页")}</button>
    </div>}
  </details>
}
export function ProfileTools({source,profiles,initial="overview",close,onChanged}:Props){
  const [view,setView]=useState(initial)
  const [data,show]=useState<Summary|null>(null)
  const [preview,confirm]=useState<Preview|null>(null)
  const [message,report]=useState(""),[error,fail]=useState("")
  const [busy,working]=useState(""),[refresh,reload]=useState(0)
  const [name,rename]=useState(()=>copyProfile(source,profiles).name)
  const [selected,choose]=useState("")
  const [include,mark]=useState<Kind[]>(kinds)
  const running=useRef(false)
  const targets=compatibleTargets(source,profiles)
  const target=targets.find(v=>v.id===selected)
  const interrupted=!!data?.interrupted
  const enabled=!!data&&(interrupted||view==="clone"&&!!name.trim()||view==="transfer"&&!!target&&include.length>0)
  useEffect(()=>{
    let mounted=true
    show(null);fail("")
    invoke<Summary>("instance_summary",{id:source.id}).then(result=>{if(mounted)show(result)})
      .catch(e=>{if(mounted)fail(String(e))})
    return ()=>{mounted=false}
  },[source.id,refresh])
  function change(next:View){
    setView(next);confirm(null);fail("");report("")
  }
  async function task(status:string,action:()=>Promise<void>){
    if(running.current)return
    running.current=true
    working(status);fail("");report("")
    try{await action()}catch(e){fail(String(e));confirm(null)}
    finally{running.current=false;working("")}
  }
  function exportJson(kind:"config"|"resources"){
    void task(tr("正在准备导出…"),async()=>{
      const file=await invoke<string|null>("export_instance",{id:source.id,kind})
      if(file)report(tr("已导出 ")+file)
    })
  }
  function plan(){
    if(!enabled)return
    const request={mode:interrupted?"recover":view,source:source.id,
      target:!interrupted&&view==="transfer"?selected:null,name:!interrupted&&view==="clone"?name.trim():null,kinds:include}
    void task(tr("正在核对文件和磁盘空间…"),async()=>confirm(await invoke<Preview>("preview_instance",{request})))
  }
  function commit(){
    if(!preview)return
    void task(tr("正在提交，请勿关闭启动器…"),async()=>{
      const next=await invoke<Catalogue>("commit_instance",{ticket:preview.ticket})
      onChanged(next)
      confirm(null)
      setView("overview");reload(n=>n+1)
      report(interrupted?tr("已恢复，原实例仍保留。"):view==="clone"?tr("已创建独立实例「")+preview.target+"」。":tr("已复制到「")+preview.target+tr("」，原件仍保留。"))
    })
  }
  return <Modal title={tr("实例管理")} close={()=>{if(!running.current)close()}}>
    <div className="pt-panel">
      <div className="pt-source"><strong>{source.name}</strong><span>{versionText(source)}</span></div>
      {!interrupted&&!preview&&<nav className="pt-tabs" aria-label={tr("实例管理功能")}>
        {sections.map(key=><button type="button" key={key} disabled={!!busy} aria-pressed={view===key} onClick={()=>change(key)}>{tr(tabs[key])}</button>)}
      </nav>}
      {!data&&!error&&<p role="status">{tr("正在统计实例文件…")}</p>}
      {interrupted&&!preview&&<p className="warn">{tr("上次复制资源时中断。请先核对已写入的文件并确认恢复，暂时无法启动该实例。")}</p>}
      {data&&!interrupted&&!preview&&view==="overview"&&<>
        <div className="pt-space"><b>{tr("实例共")} {storageSize(data.total)}</b><span>{tr("磁盘可用")} {storageSize(data.free)}</span></div>
        <p>{tr("按文件大小统计，包含存档和备份，不含共用的游戏文件和 Java。")}</p>
        <div className="pt-counts">{resourceCounts(data.resources).map(({kind,count,size})=>
          <div key={kind}><span>{tr(labels[kind])} {count}</span><b>{storageSize(size)}</b></div>)}</div>
        <FileList files={data.resources}/>
        <p>{tr("配置包含实例名称、版本、独立设置和当前生效的设置。资源清单包含文件名、状态和 SHA-512。两个 JSON 均不含游戏文件或账号数据。")}</p>
        <div className="actions end">
          <button disabled={!!busy} onClick={()=>exportJson("config")}>{tr("导出配置")}</button>
          <button disabled={!!busy} onClick={()=>exportJson("resources")}>{tr("导出资源清单")}</button>
        </div>
      </>}
      {data&&!interrupted&&!preview&&view!=="overview"&&<>
        {view==="clone"?<>
          <label>{tr("新实例名称")}<input value={name} maxLength={36} disabled={!!busy} onChange={e=>rename(e.target.value)}/></label>
          <p>{tr("保留原游戏版本、加载器、继承方式和独立设置。可以取消全部资源，仅克隆配置。")}</p>
        </>:<>
          <label>{tr("复制到")}<select value={selected} disabled={!!busy||!targets.length} onChange={e=>choose(e.target.value)}>
            <option value="">{tr("请选择另一实例")}</option>
            {targets.map(v=><option value={v.id} key={v.id}>{v.name}　{versionText(v)}</option>)}
          </select></label>
          {!targets.length&&<p>{tr("暂无相同游戏版本和加载器的其他实例。可以先克隆实例。")}</p>}
        </>}
        <div className="pt-checks">{resourceCounts(data.resources).map(({kind,count})=>
          <label key={kind}><input type="checkbox" checked={include.includes(kind)} disabled={!!busy}
            onChange={e=>mark(e.target.checked?[...include,kind]:include.filter(k=>k!==kind))}/>{tr(labels[kind])} {count}</label>)}</div>
      </>}
      {preview&&<div className="pt-preview">
        <b>{interrupted?tr("确认恢复"):view==="clone"?tr("确认克隆"):tr("确认复制资源")}</b>
        <div>{tr("来源")}　{preview.source}</div>
        {!interrupted&&<div>{tr("目标")}　{preview.target}</div>}
        <div>{preview.files.length} {tr("个文件")}　{storageSize(preview.bytes)}
          {preview.skipped>0&&tr("　已跳过相同文件 ")+preview.skipped+tr(" 个")}</div>
        <FileList files={preview.files}/>
        {interrupted?<p>{preview.completed?tr("文件与清单已全部写入。确认后完成本次提交。"):tr("将已写入的新增文件退回独立暂存目录，保留副本供检查。")}</p>:
          <p className="warn">{tr("模组可能执行代码。请只复制可信文件，手动添加的资源需自行核实兼容性。")}</p>}
      </div>}
      {data&&!interrupted&&<>
        <p>{tr("资源仅统计和复制顶层模组 JAR、资源包及光影 ZIP，保留停用状态。")}{data.ignored? tr("已排除 ")+data.ignored+tr(" 个目录或其他文件。"):""}</p>
        {(preview||view!=="overview")&&<p>{tr("不复制存档、服务器、账号、游戏选项和模组配置。不会删除原件、覆盖同名资源或改变启动实例。")}</p>}
      </>}
      {busy&&<p role="status">{tr(busy)}</p>}
      {message&&<p role="status">{tr(message)}</p>}
      {error&&<p role="alert">{tr(error)}</p>}
      {data&&(interrupted||view!=="overview")&&<div className="actions end">
        {preview&&<button disabled={!!busy} onClick={()=>confirm(null)}>{tr("返回")}</button>}
        <button className="primary" disabled={!!busy||!enabled} onClick={preview?commit:plan}>
          {preview?interrupted?tr("确认恢复"):view==="clone"?tr("确认克隆"):tr("确认复制"):interrupted?tr("预览恢复"):tr("预览并核对")}
        </button>
      </div>}
      {error&&<div className="actions end"><button disabled={!!busy} onClick={()=>reload(n=>n+1)}>{tr("重新检查")}</button></div>}
    </div>
  </Modal>
}
