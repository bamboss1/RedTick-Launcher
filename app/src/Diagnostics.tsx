import {tr} from "./locale"
import { useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { FileSearch } from "lucide-react"
import type { Profile } from "./Profiles"
import "./diagnostics.css"

const labels={repair:"打开校验与修复",mods:"检查模组与前置",settings:"查看实例设置",check:"运行启动检查"}
const certainty={confirmed:"已确认",possible:"可能原因",unknown:"原因未知"}
type Action=keyof typeof labels
type Hint={
  title:string; cause:string; evidence:string; detail:string
  confidence:keyof typeof certainty; action:Action|"none"
}
type Report={source:string; exitCode:number|null; limited:boolean; hints:Hint[]}
type Preview={key:string; report:Report}
type Options={locked?:boolean;actions?:Partial<Record<Action,()=>void>>}

export function Findings({report,actions,locked}:Options&{report:Report}){
  const {source,exitCode,hints,limited}=report
  const actionsToShow=new Set<Action>()
  for(const hint of hints)if(hint.action!=="none")actionsToShow.add(hint.action)
  if(!hints.length)actionsToShow.add("check")
  return <div className="diagnosis-findings">
    <div role="status">
      <b>{tr(source)}</b>
      {exitCode!==null&&<span>{exitCode===0?tr("本次正常退出"):tr("进程异常退出")}　{tr("退出码")} {exitCode}</span>}
    </div>
    {limited&&<p>{tr("日志过长或目录条目过多，只分析了部分内容。")}</p>}
    {hints.length>0?<p>{tr("结论只针对匹配到的现象。日志里的报错也可能与游戏退出无关。")}</p>:
      <p>{source==="暂无日志"?tr("没有可用的日志。启动检查不会生成游戏日志。"):
        tr("暂未识别出原因。可运行启动检查，再核对最近的模组改动。")}</p>}
    {hints.map(h=><section key={h.title}>
      <div><b>{tr(h.title)}</b><small>{tr(certainty[h.confidence])}</small></div>
      <p>{tr(h.cause)}</p>
      <p>{tr("依据")}　<code>{tr(h.evidence)}</code></p>
      <p>{tr("建议")}　{tr(h.detail)}</p>
    </section>)}
    <div className="actions">
      {[...actionsToShow].map(a=>actions?.[a]&&<button key={a} disabled={locked} onClick={actions[a]}>{tr(labels[a])}</button>)}
    </div>
  </div>
}

export function Diagnostics({profile,actions,locked}:Options&{profile:Profile}){
  const [preview,set]=useState<Preview|null>(null)
  const [busy,work]=useState<"read"|"export"|null>(null)
  const [error,fail]=useState("")
  const [saved,mark]=useState(false)
  const active=useRef(false)
  async function run(task:"read"|"export"){
    if(active.current||locked)return
    active.current=true
    work(task);fail("");mark(false)
    try{
      if(task==="read"){
        set(null)
        set(await invoke<Preview>("diagnose",{id:profile.id}))
      }else if(preview){
        await invoke("export_game_diagnosis",{id:profile.id,key:preview.key})
        mark(true)
      }
    }catch(e){fail(String(e))}
    finally{active.current=false;work(null)}
  }
  return <section className="panel content diagnosis">
    <div className="row"><h3>{tr("游戏崩溃诊断")}</h3>
      <button className="soft" disabled={locked||!!busy} onClick={()=>void run("read")}>
        <FileSearch/>{busy==="read"?tr("正在分析…"):preview?tr("重新分析"):tr("分析最新日志")}
      </button>
    </div>
    <p>{tr("只在本机检查「")}{profile.name}{tr("」的启动记录和最近的游戏日志或崩溃报告。不会上传文件或自动修改设置。")}</p>
    {preview&&<>
      <Findings report={preview.report} actions={actions} locked={locked||!!busy}/>
      <div className="row">
        <p className="grow">{tr("导出仅含启动器版本、退出码和诊断摘要，已排除原始日志、账号和路径。")}</p>
        <button disabled={locked||!!busy||saved} onClick={()=>void run("export")}>
          {saved?tr("已导出"):busy==="export"?tr("正在导出…"):tr("导出脱敏摘要")}
        </button>
      </div>
      {saved&&<p role="status">{tr("已保存到启动器的 logs 文件夹。")}</p>}
    </>}
    {error&&<p role="alert">{tr(error)}</p>}
  </section>
}
