import {locale,tr} from "./locale"
import {useEffect,useState} from "react"
import {Undo2} from "lucide-react"
import {invoke} from "@tauri-apps/api/core"
import {Modal} from "./Tasks"
import {categories,human,nameOf,type Kind} from "./marketClient"
import type {Profile} from "./Profiles"

type State="enabled"|"disabled"|"removed"
type ResourceFile={title:string;number:string;file:string;kind:Kind;size:number;from:State;to:State}
type Receipt={key:string;created:number;rollback:boolean;available:boolean;files:ResourceFile[]}
type History={entries:Receipt[];skipped:number}
type Props={profile:Profile;disabled:boolean;refresh:()=>void;report:(message:string)=>void}
const labels={enabled:"启用",disabled:"停用",removed:"标记移除"}
const date=(stamp:number)=>new Date(stamp).toLocaleString(locale(),{hour12:false})

export function UpdateHistory(props:Props){
  const [open,show]=useState(false)
  return <>
    <button className="ghost" disabled={props.disabled} onClick={()=>show(true)}>{tr("更新历史")}</button>
    {open&&<HistoryDialog {...props} close={()=>show(false)}/>}
  </>
}

function HistoryDialog({profile,disabled,refresh,report,close}:Props&{close:()=>void}){
  const [data,setData]=useState<History|null>(null)
  const [receipt,select]=useState<Receipt|null>(null)
  const [busy,wait]=useState(false),[error,fail]=useState("")
  useEffect(()=>{
    let live=true
    invoke<History>("resource_history",{id:profile.id}).then(v=>{if(live)setData(v)})
      .catch(e=>{if(live)fail(String(e))})
    return ()=>{live=false}
  },[profile.id])
  async function apply(){
    if(!receipt?.available||disabled||busy)return
    wait(true);fail("")
    try{
      await invoke("resource_rollback",{id:profile.id,key:receipt.key})
      report(tr("已回退「")+profile.name+tr("」的 ")+receipt.files.length+tr(" 个文件。可从更新历史撤回此次操作。"))
      close();refresh()
    }catch(e){fail(String(e));wait(false)}
  }
  const mods=receipt?.files.some(f=>f.kind==="mod")
  return <Modal title={receipt?tr("回退预览"):tr("更新历史")} close={()=>{if(!busy)close()}}>
    <div className="mod-dialog update-history">
      <b>{nameOf(profile)}</b>
      {error&&<p role="alert">{tr(error)}</p>}
      {!data&&!error&&<p role="status">{tr("读取本实例的更新记录…")}</p>}
      {data&&!receipt&&<>
        <p>{tr("显示最近 20 批模组、资源包和光影的版本替换与回退。")}</p>
        {!!data.skipped&&<p role="alert">{data.skipped} {tr("条记录损坏或与现有清单不符，已跳过。")}</p>}
        {!data.entries.length?<p>{tr("暂无可用记录。")}</p>:<ul>
          {data.entries.map(r=><li key={r.key}>
            <div className="row"><b className="grow">{r.rollback?tr("回退"):tr("更新")}　{date(r.created)}</b>
              <button className="ghost" onClick={()=>{fail("");select(r)}}>{r.available?tr("预览回退"):tr("查看记录")}</button>
            </div>
            <small>{r.files[0]?.title}　{tr("共")} {r.files.length} {tr("个文件")}{!r.available&&tr("　状态已变化")}</small>
          </li>)}
        </ul>}
      </>}
      {receipt&&<>
        <p>{date(receipt.created)}　{receipt.rollback?tr("撤回此批回退"):tr("恢复至此批更新之前")}</p>
        {!receipt.available&&<p role="alert">{tr("部分文件的状态已改变。请先检查后续记录，不能直接回退。")}</p>}
        <ul>{receipt.files.map(f=><li key={f.file}>
          <b>{tr(labels[f.from])} → {tr(labels[f.to])}　{f.title} {f.number}</b>
          <small>{tr(categories[f.kind])}　{human(f.size)}　{f.file}</small>
        </li>)}</ul>
        {receipt.available&&<>
          <p>{tr("确认后将重新检查文件和依赖。新增文件会停用，保留所有版本，不恢复或覆盖存档。")}</p>
          {mods&&<p>{tr("会先备份本实例的所有世界，失败时停止回退。仅启用你信任的模组。")}</p>}
        </>}
        {busy&&<p role="status">{tr("正在核对")}{mods?tr("并备份"):""}{tr("，请稍候…")}</p>}
        <div className="actions end">
          <button disabled={busy} onClick={()=>{select(null);fail("")}}>{tr("返回")}</button>
          {receipt.available&&<button className="danger" disabled={disabled||busy} onClick={()=>void apply()}><Undo2/>{tr("确认回退")}</button>}
        </div>
      </>}
    </div>
  </Modal>
}
