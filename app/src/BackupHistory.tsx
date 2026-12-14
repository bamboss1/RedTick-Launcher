import {locale,tr} from "./locale"
import {useState} from "react"
import {Trash2} from "lucide-react"
import {SelectValue} from "./SelectValue"
import {Modal} from "./Tasks"

type Place="instance"|"archive"
export type Policy={onExit:boolean;keep:number;limitMiB:number;location:Place}
export type HistoryEntry={
  folder:string;info:{name:string;version:string;played:number};bytes:number;modified:number
  backup?:{world:string;reason:"manual"|"exit"|"mods"|"upgrade"|"legacy";note:string;integrity:"unchecked"|"damaged";location:Place}
}
const reasons={manual:"手动备份",upgrade:"游戏版本变更前",mods:"模组变更前",exit:"正常退出",legacy:"旧版备份"}
const places={instance:"实例目录",archive:"独立备份库"}
export const size = (n: number) => n < 1024 ? n + " B" : n < 1024 ** 2 ? (n / 1024).toFixed(1) + " KiB"
  : n < 1024 ** 3 ? (n / 1024 ** 2).toFixed(1) + " MiB" : (n / 1024 ** 3).toFixed(2) + " GiB"
export const date = (n: number) => n ? new Date(n).toLocaleString(locale(), { hour12:false, dateStyle:"medium", timeStyle:"medium" }) : tr("时间未知")

export function BackupSettings({policy,save,close}:{policy:Policy;save:(value:Policy)=>void;close:()=>void}){
  const [value,set]=useState(policy)
  return <Modal title={tr("备份设置")} close={close}>
    <form className="stack backup-form" onSubmit={e=>{e.preventDefault();save(value)}}>
      <label className="checkline"><input type="checkbox" checked={value.onExit} onChange={e=>set({...value,onExit:e.target.checked})}/>{tr("正常退出游戏后备份本次修改的世界")}</label>
      <label>{tr("新备份的位置")}
        <select value={value.location} onChange={e=>set({...value,location:e.target.value as Place})}><SelectValue/>
          <option value="instance">{tr("当前实例内的 world-backups")}</option>
          <option value="archive">{tr("游戏根目录下的 world-archives")}</option>
        </select>
      </label>
      <small>{tr("两个位置的记录都可以查看。更换位置不会迁移已有备份。请另存重要备份到其他磁盘。")}</small>
      <label>{tr("每个世界最多保留（份）")}
        <input type="number" required min={1} max={100} value={value.keep||""} onChange={e=>set({...value,keep:Number(e.target.value)})}/>
      </label>
      <label>{tr("当前实例备份容量上限（MiB）")}
        <input type="number" required min={64} max={1048576} value={value.limitMiB||""} onChange={e=>set({...value,limitMiB:Number(e.target.value)})}/>
      </label>
      <small>{tr("达到上限后暂停新备份，不会自动删除。依赖备份的更新也会暂停。")}</small>
      <div className="actions end"><button type="button" className="ghost" onClick={close}>{tr("取消")}</button><button className="primary">{tr("保存备份设置")}</button></div>
    </form>
  </Modal>
}

export type BackupAction="verify"|"export"|"delete"|"restore"
export function BackupRow({entry:e,disabled,checked,run}:{
  entry:HistoryEntry;disabled:boolean;checked?:string;run:(action:BackupAction)=>void
}){
  const backup=e.backup
  const damaged=backup?.integrity==="damaged"
  return <article className="backup-entry">
    <div className="row"><b className="grow">{date(e.modified)}</b><span>{tr(reasons[backup?.reason??"legacy"])}</span></div>
    <p>{e.info.name}　{e.info.version||tr("未知版本")}　{size(e.bytes)}　{tr(places[backup?.location??"instance"])}</p>
    {backup?.world&&backup.world!==e.info.name&&<small>{backup.world}</small>}
    {backup?.note&&<p className="backup-note">{backup.note}</p>}
    <div className="row backup-tools">
      <small className={"grow "+(damaged||checked==="校验失败"?"warn":checked?"ok":"")}>{damaged?tr("记录异常"):tr(checked)||tr("待校验")}</small>
      <button className="ghost" disabled={disabled} onClick={()=>run("verify")}>{tr("校验")}</button>
      <button className="ghost" disabled={disabled||damaged} onClick={()=>run("export")}>{tr("导出")}</button>
      <button className="ghost" disabled={disabled||damaged||checked==="校验失败"} onClick={()=>run("delete")}><Trash2/>{tr("删除")}</button>
      <button className="soft" disabled={disabled||damaged} onClick={()=>run("restore")}>{tr("恢复为新副本")}</button>
    </div>
  </article>
}

export function BackupConfirm({entry,action,close,confirm}:{entry:HistoryEntry;action:"delete"|"export";close:()=>void;confirm:()=>void}){
  const remove=action==="delete"
  return <Modal title={remove?tr("删除这份备份？"):tr("导出这份备份？")} close={close}>
    <div className="stack backup-form">
      <b>{entry.info.name}　{entry.info.version}</b><span>{date(entry.modified)}　{size(entry.bytes)}　{tr(places[entry.backup?.location??"instance"])}</span>
      <small>{entry.folder}</small>
      {entry.backup?.note&&<p>{entry.backup.note}</p>}
      <p className={remove?"warn":""}>{remove?tr("删除后无法撤销。原世界和其他备份不会改变。"):tr("校验后会在当前实例的 exports 目录内新建 ZIP。世界可能包含玩家信息，分享前请核对内容。")}</p>
      <div className="actions end"><button autoFocus className="soft" onClick={close}>{tr("取消")}</button><button className={remove?"danger":"primary"} onClick={confirm}>{remove?<><Trash2/>{tr("确认删除这份备份")}</>:tr("确认导出")}</button></div>
    </div>
  </Modal>
}
