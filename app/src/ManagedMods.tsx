import {tr} from "./locale"
import {useEffect,useMemo,useRef,useState} from "react"
import {invoke} from "@tauri-apps/api/core"
import {Blocks,ChevronDown,FolderOpen,RefreshCw,Search,Trash2,Undo2,Upload} from "lucide-react"
import {Modal} from "./Tasks"
import {UpdateHistory} from "./UpdateHistory"
import {SelectValue} from "./SelectValue"
import {RowBlocks} from "./RowBlocks"
import type {Profile} from "./Profiles"
import {browse,human,projects,supports,type Changes,type Inventory,type Pick,type Project} from "./marketClient"
import {
  canCheck,dependencyGraph,managed,origins,present,scopes,sorts,states,updateFor,
  type ModRow,type Offers,type Order,type Report,type Scope
} from "./modReports"
import "./managed-mods.css"

type Props={
  inv:Inventory;profile:Profile;locked:boolean;inspect:(s:{kind:"mod";id:string;version?:string})=>void
  refresh:()=>void;fail:(v:string)=>void;report:(v:string)=>void;prepare:(p:Changes)=>void
}
const actions={enable:"启用",disable:"停用",remove:"移除",restore:"恢复",rollback:"切换版本"}
type Action=keyof typeof actions
type Pending={action:Action;rows:ModRow[]}
const roles={required:"必需",optional:"可选",embedded:"内嵌",alias:"提供",incompatible:"不兼容",warning:"可能冲突"}
const relations={ok:"已满足",version:"版本不符",missing:"未启用",unknown:"待核对",conflict:"检测到冲突",provided:"随文件提供",clear:"未发现冲突"}
const emptyRows:ModRow[]=[]
type HashReply={checked:boolean;matches:Record<string,{project:string;title:string;number:string;version:string;latest:{id:string;number:string}|null}>}
const recognizable=(r:ModRow)=>r.source!=="curated"&&(r.state==="enabled"||r.state==="disabled")
function IdentifyMods({rows,profile,inspect,close}:{rows:ModRow[];profile:Profile;inspect:Props["inspect"];close:()=>void}){
  const [reply,setReply]=useState<HashReply|null>(null),[busy,wait]=useState(false),[error,fail]=useState("")
  async function identify(){
    wait(true);fail("")
    try{setReply(await invoke<HashReply>("mod_hashes",{id:profile.id,keys:rows.map(r=>r.key)}))}
    catch(e){fail(String(e))}
    finally{wait(false)}
  }
  function view(id:string,version:string){
    close();inspect({kind:"mod",id,version})
  }
  return <Modal title={tr("识别模组来源")} close={close}>
    <div className="mod-dialog">
      <p>{profile.name}　{profile.version}　{rows.length} {tr("个文件")}</p>
      {!reply?<p>{tr("确认后向 Modrinth 发送所选文件的 SHA-512 指纹、游戏版本、加载器和匹配的项目编号，查询公开来源及可用更新。指纹可能透露使用的模组。不会上传文件、文件名或路径。")}</p>
        :<p>{tr("仅显示公开匹配项。识别不会替换文件。安装新版本前，请先停用相同的本地模组。")}</p>}
      {reply&&!reply.checked&&Object.keys(reply.matches).length>0&&<p role="status">{tr("更新查询未完成，请检查网络和实例加载器。")}</p>}
      <ul>{rows.map(r=>{
        const match=reply?.matches[r.key],latest=match?.latest
        return <li key={r.key}>
          <b>{match?match.title+" "+match.number:r.name}</b>
          <small>{r.file}</small>
          {reply&&(match?<div className="actions">
            <button onClick={()=>view(match.project,match.version)}>{tr("查看版本")}</button>
            {latest?<button onClick={()=>view(match.project,latest.id)}>{tr("查看更新")} {latest.number}</button>:reply.checked&&<small>{tr("未发现可推荐的更新")}</small>}
          </div>:<small>{tr("未找到可核实的公开版本")}</small>)}
        </li>
      })}</ul>
      {error&&<p role="alert">{tr(error)}</p>}
      <div className="actions end"><button onClick={close}>{reply||busy?tr("关闭"):tr("取消")}</button>
        {!reply&&<button className="primary" disabled={busy} onClick={identify}>{busy?tr("正在核对…"):error?tr("重新查询"):tr("确认查询")}</button>}
      </div>
    </div>
  </Modal>
}
function BatchDialog({pending,profile,busy,close,apply}:{pending:Pending;profile:Profile;busy:boolean;close:()=>void;apply:()=>void}){
  const {action,rows}=pending
  return <Modal title={tr("确认")+tr(actions[action])} close={close}>
    <div className="mod-dialog">
      <p>{tr("仅更改「")}{profile.name}{tr("」的")} {rows.length} {tr("个文件。")}</p>
      {action==="rollback"&&<p>{tr("切换前会备份本实例的所有世界，备份失败时停止切换。")}</p>}
      <ul>{rows.map((r,i)=><li key={r.key}>
        <b>{action==="rollback"?(i===0?tr("停用"):tr("启用")):tr(actions[action])}　{r.name} {r.number}</b>
        <small>{r.file}</small>
      </li>)}</ul>
      <p>{action==="remove"?tr("移除仅将文件标记为已移除，可在筛选列表中恢复。"):action==="restore"?tr("恢复后保持停用。"):action==="disable"?tr("停用会保留文件与模组配置。"):tr("已保留的文件不会被删除。请确认信任模组来源，启动游戏将运行第三方代码。")}</p>
      <div className="actions end"><button disabled={busy} onClick={close}>{tr("取消")}</button>
        <button className={action==="remove"||action==="rollback"?"danger":"primary"} disabled={busy} onClick={apply}>{action==="remove"?<Trash2/>:action==="rollback"?<Undo2/>:null}{tr("确认")}{tr(actions[action])}</button></div>
    </div>
  </Modal>
}
export function ManagedMods({profile:p,inv,locked,inspect,refresh,fail,report,prepare}:Props){
  const [scan,show]=useState<Report|null>(null),[error,setError]=useState("")
  const [query,search]=useState(""),[scope,filter]=useState<Scope>("all"),[order,sort]=useState<Order>("name")
  const [offers,offer]=useState<Offers>(new Map()),[selected,choose]=useState<string[]>([])
  const [expanded,open]=useState(""),[busy,wait]=useState(""),[pending,ask]=useState<Pending|null>(null)
  const [identifying,identify]=useState<ModRow[]|null>(null)
  const epoch=useRef(0),stop=useRef(false)
  const rows=scan?.rows??emptyRows
  const visible=useMemo(()=>present(rows,scope,query,order,offers),[rows,scope,query,order,offers])
  const graph=useMemo(()=>dependencyGraph(rows,inv),[rows,inv])
  const selectedKeys=useMemo(()=>new Set(selected),[selected])
  const marked=rows.filter(r=>selectedKeys.has(r.key))
  const enabled=marked.filter(r=>r.state==="enabled"),disabled=marked.filter(r=>r.state==="disabled")
  const updates=marked.filter(r=>offers.get(r.key))
  const matching=visible.filter(r=>r.state!=="conflict")
  const all=matching.length>0&&matching.every(r=>selectedKeys.has(r.key))
  const checking=busy==="检查更新…"||busy.startsWith("检查更新 ")
  const blocked=!!busy||locked||!scan
  function clear(){choose([]);open("");ask(null);identify(null)}
  useEffect(()=>{
    const now=++epoch.current
    wait("");setError("");show(null);clear();offer(new Map())
    invoke<Report>("mod_report",{id:p.id}).then(data=>{
      if(now===epoch.current)show(data)
    }).catch(e=>{if(now===epoch.current)setError(String(e))})
    return()=>{epoch.current++}
  },[p.id,inv])
  async function run(label:string,work:(live:()=>boolean)=>Promise<void>){
    if(busy||locked)return
    const now=epoch.current,live=()=>now===epoch.current
    wait(label);fail("");report("")
    try{await work(live)}catch(e){if(live())fail(e instanceof Error?e.message:String(e))}
    finally{if(live())wait("")}
  }
  function local(){
    void run(tr("检查本地文件…"),async live=>{
      const plan=await invoke<Changes|null>("resource_local",{id:p.id,kind:"mod"})
      if(live()&&plan)prepare(plan)
    })
  }
  function change(action:Action,items:ModRow[]){
    if(items.length>32){fail(tr("每批最多更改 32 个文件，请缩小选择范围。"));return}
    if(items.length)ask({action,rows:items})
  }
  function apply(){
    if(!pending)return
    const {action,rows:items}=pending
    ask(null)
    void run(tr("核对依赖和文件…"),async live=>{
      await invoke("mod_batch",{id:p.id,action,keys:items.map(r=>r.key)})
      if(live()){
        clear();report(tr("已")+actions[action]+" "+items.length+tr(" 个文件。"));refresh()
      }
    })
  }
  function metadata(id:string){
    return browse<Project>("resource_project",{project:id,game:p.version,loader:projects("mod",p).loader,version:null},true)
  }
  function check(items:ModRow[]){
    const targets=items.filter(canCheck)
    if(!targets.length){report(tr("仅可检查已启用、由 Modrinth 管理的模组。"));return}
    stop.current=false
    void run("检查更新…",async live=>{
      const next=new Map(offers)
      let done=0,found=0,failed=0
      for(const r of targets){
        if(!live())return
        if(stop.current)break
        wait("检查更新 "+(done+1)+" / "+targets.length)
        next.delete(r.key)
        try{
          const update=updateFor(p,r,await metadata(r.project))
          if(!live())return
          next.set(r.key,update)
          if(update)found++
        }catch(e){
          failed++
          if(String(e).includes("频繁")){stop.current=true;fail(String(e))}
        }
        done++
      }
      if(live()){
        offer(next)
        report((stop.current?tr("已停止。"):"")+tr("已核对 ")+(done-failed)+tr(" 项，发现 ")+found+tr(" 个新版本。")+(failed?failed+tr(" 项暂时无法核对。"):""))
      }
    })
  }
  async function review(picks:Pick[],live:()=>boolean){
    if(picks.length>16)throw Error(tr("每批最多更新 16 个模组，请分批预览。"))
    if(!live())return
    const plan=await invoke<Changes>("resource_plan",{id:p.id,picks})
    if(live())prepare(plan)
  }
  function upgrade(items:ModRow[]){
    void run(tr("核对所选版本和前置依赖…"),live=>review(items.map(r=>({project:r.project,version:offers.get(r.key)!.id})),live))
  }
  function repair(r:ModRow){
    void run(tr("匹配必要前置…"),async live=>{
      if(graph.missing.has(r.key)&&canCheck(r)){
        await review([{project:r.project,version:r.release}],live)
        return
      }
      // Only resolve an explicit, known project mapping. A local mod ID is not a download URL.
      if(!needsApi(r))return
      const project="P7dR8mSH"
      const info=await metadata(project)
      const release=info.versions.filter(x=>supports("mod",x,p)).sort((a,b)=>Date.parse(b.date)-Date.parse(a.date))[0]
      if(!release||info.id!==project||info.kind!=="mod")throw Error(tr("未找到适配此实例的 Fabric API。"))
      await review([{project,version:release.id}],live)
    })
  }
  function needsApi(r:ModRow){
    return p.loader.startsWith("fabric")&&!inv.active.P7dR8mSH&&r.relations.some(d=>
      d.kind==="required"&&d.status==="missing"&&d.id==="fabric-api")
  }
  function focus(r:ModRow){
    search("");filter(r.state==="removed"?"removed":"all");open(r.key)
    requestAnimationFrame(()=>document.getElementById("rt-mod-"+r.key)?.scrollIntoView({block:"nearest"}))
  }
  const empty=!!scan&&!rows.length
  return <section className="managed-mods" aria-label={tr("模组管理")}>
    <div className="rb-inline rb-installed-tools">
      {!empty&&<label className="rb-search"><Search/><input type="search" aria-label={tr("搜索已安装模组")} placeholder={tr("名称、版本、文件名或依赖")} value={query} onChange={e=>search(e.target.value)}/></label>}
      <button disabled={!!busy} onClick={()=>invoke("resource_open",{kind:"mod",id:p.id,project:null}).catch(e=>fail(String(e)))}><FolderOpen/>{tr("打开目录")}</button>
      {p.loader!=="vanilla"&&<button disabled={blocked} onClick={local}><Upload/>{tr("本地导入")}</button>}
      {!empty&&<button disabled={blocked||!visible.some(canCheck)&&!marked.length} onClick={()=>check(marked.length?marked:visible)}>{marked.length?tr("检查所选更新"):tr("检查更新")}</button>}
    </div>
    <div className="rb-inline mod-filters">
      {!empty&&<><select aria-label={tr("筛选模组")} value={scope} onChange={e=>{filter(e.target.value as Scope);clear()}}><SelectValue/>
        {Object.entries(scopes).map(([k,label])=><option key={k} value={k}>{tr(label)}</option>)}
      </select>
      <select aria-label={tr("模组排序")} value={order} onChange={e=>sort(e.target.value as Order)}><SelectValue/>
        {Object.entries(sorts).map(([k,label])=><option key={k} value={k}>{tr(label)}</option>)}
      </select>
      <small className="grow">{scan&&(tr("显示 ")+visible.length+tr(" 项"))}</small></>}
      <UpdateHistory key={p.id} profile={p} disabled={blocked} refresh={refresh} report={report}/>
      <button className="ghost" disabled={!!busy} onClick={refresh}><RefreshCw/>{tr("刷新")}</button>
    </div>
    {error?<p role="alert">{tr(error)}</p>:!scan&&<p role="status">{tr("读取模组与依赖…")}</p>}
    {!!scan?.skipped&&<p role="alert">{scan.skipped} {tr("个链接或异常文件已跳过。")}</p>}
    {busy&&<div className="rb-inline rb-note" role="status">{checking&&busy.startsWith("检查更新 ")?tr("检查更新 ")+busy.slice(5):tr(busy)}{checking&&<button onClick={()=>{stop.current=true}}>{tr("停止检查")}</button>}</div>}
    {(visible.length>0||marked.length>0)&&<div className="rb-inline mod-bulk">
      <label><input type="checkbox" checked={all} disabled={blocked||!matching.length} onChange={()=>choose(all?[]:matching.map(r=>r.key))}/>{tr("全选可见项")}</label>
      {!!marked.length?<><button className="ghost" onClick={()=>choose([])}>{tr("清除选择")} {marked.length}</button>
        {!!disabled.length&&<button disabled={blocked} onClick={()=>change("enable",disabled)}>{tr("启用")} {disabled.length}</button>}
        {!!enabled.length&&<button disabled={blocked} onClick={()=>change("disable",enabled)}>{tr("停用")} {enabled.length}</button>}
        {!!updates.length&&<button disabled={blocked} onClick={()=>upgrade(updates)}>{tr("预览更新")} {updates.length}</button>}
        {marked.every(recognizable)&&(marked.length<=16?<button className="ghost" disabled={blocked} onClick={()=>identify(marked)}>{tr("识别来源")}</button>:<small>{tr("每次最多识别 16 个文件")}</small>)}
        {marked.every(managed)&&<button className="ghost" disabled={blocked} onClick={()=>change(scope==="removed"?"restore":"remove",marked)}>{scope==="removed"?tr("恢复"):tr("移除")} {marked.length}</button>}
      </>:<small>{tr("根据文件声明检查，无法排除所有运行时冲突。")}</small>}
    </div>}
    {scan&&!visible.length&&<p className="rb-empty">{rows.length?tr("没有匹配的模组。"):p.loader==="vanilla"?tr("原版实例不支持模组。请在游戏下载时选择模组加载器。"):tr("还没有模组。点击「浏览模组」，安装前请核对目标实例。")}</p>}
    <RowBlocks rows={visible} itemHeight={66} pinned={expanded?visible.findIndex(r=>r.key===expanded):-1}>{r=>{
      const checked=selectedKeys.has(r.key),available=offers.get(r.key),active=r.state==="enabled"
      const older=r.source==="modrinth"&&r.state==="disabled"?graph.current.get(r.project):undefined
      const users=[...graph.usedBy.get(r.key)??[]]
      const details=expanded===r.key
      return <div className="mod-item" id={"rt-mod-"+r.key} key={r.key}>
        <div className="rb-inline rb-line">
          <input type="checkbox" aria-label={tr("选择 ")+r.name+" "+r.number} checked={checked} disabled={blocked||r.state==="conflict"} onChange={()=>choose(checked?selected.filter(k=>k!==r.key):[...selected,r.key])}/>
          <span className="rb-cover">{r.icon?<img loading="lazy" decoding="async" alt="" src={r.icon}/>:<Blocks/>}</span>
          <button className="grow mod-summary ghost" onClick={()=>open(details?"":r.key)} aria-expanded={details}>
            <b className="rb-cut">{r.name}</b>
            <small>{r.number||tr("未知版本")}　{tr(origins[r.source])}　{human(r.size)}{!!users.length&&<span className="rb-dependents">　{users.length} {tr("项依赖")}</span>}</small>
            {!!r.issues.length&&<small className="mod-warn">{tr(r.issues[0].detail)}{r.issues.length>1?tr(" 等 ")+r.issues.length+tr(" 项"):""}</small>}
          </button>
          <small>{available?tr("可更新"):offers.has(r.key)?tr("已是最新"):tr(states[r.state])}</small>
          {available&&<button disabled={blocked} onClick={()=>upgrade([r])}>{tr("预览更新")}</button>}
          {r.state==="removed"?<button disabled={blocked} onClick={()=>change("restore",[r])}>{tr("恢复")}</button>:
          older?<button disabled={blocked} onClick={()=>change("rollback",[older,r])}>{tr("切换至此版本")}</button>:
          r.state!=="conflict"&&<button disabled={blocked||(!active&&(!r.id||r.server||p.loader==="vanilla"))} onClick={()=>change(active?"disable":"enable",[r])}>{active?tr("停用"):tr("启用")}</button>}
          <button className="ghost square mod-expand" aria-label={r.name+tr(" 依赖与操作")} aria-expanded={details} onClick={()=>open(details?"":r.key)}><ChevronDown/></button>
        </div>
        {details&&<div className="rb-summary mod-relations">
          <div className="rb-inline"><b>{r.name} {r.number}</b><span>{r.loader} {r.id}</span></div>
          <p>{r.file}</p>
          {r.issues.map(i=><p className="mod-warn" key={i.code+i.detail}>{tr(i.detail)}</p>)}
          <div className="rb-inline">
            {r.project&&r.source!=="local"&&<button onClick={()=>inspect({kind:"mod",id:r.project})}>{tr("查看项目与版本")}</button>}
            {canCheck(r)&&<button disabled={blocked} onClick={()=>check([r])}>{tr("单独检查更新")}</button>}
            {recognizable(r)&&<button disabled={blocked} onClick={()=>identify([r])}>{tr("识别来源")}</button>}
            {available&&<button disabled={blocked} onClick={()=>upgrade([r])}>{tr("预览更新至")} {available.number}</button>}
            {(needsApi(r)||graph.missing.has(r.key)&&canCheck(r))&&<button disabled={blocked} onClick={()=>repair(r)}>{tr("预览补齐前置")}</button>}
            {managed(r)&&r.state!=="conflict"&&r.state!=="removed"&&<button disabled={blocked} onClick={()=>change("remove",[r])}>{tr("移除并保留文件")}</button>}
          </div>
          {!!users.length&&<div className="rb-inline mod-users"><span>{tr("依赖此模组")}</span>{users.map(m=><button key={m.key} className="ghost" onClick={()=>focus(m)}>{m.name}</button>)}</div>}
          {r.relations.length?<ul>{r.relations.map((d,i)=>{
            const provider=d.provider&&graph.index.get(d.provider)
            return <li key={i}><small>{tr(roles[d.kind])}</small><span>{d.id} {d.range}</span>
              {provider&&provider.key!==r.key?<button className="ghost" onClick={()=>focus(provider)}>{provider.name} {provider.number}{d.status!=="ok"&&"　"+tr(relations[d.status])}</button>:<small>{tr(relations[d.status])}</small>}
            </li>
          })}</ul>:<p>{tr("未读取到依赖声明。")}</p>}
        </div>}
      </div>
    }}</RowBlocks>
    {pending&&<BatchDialog pending={pending} profile={p} busy={blocked} close={()=>ask(null)} apply={apply}/>}
    {identifying&&<IdentifyMods rows={identifying} profile={p} inspect={inspect} close={()=>identify(null)}/>}
  </section>
}
