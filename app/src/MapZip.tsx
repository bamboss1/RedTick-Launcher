import {tr} from "./locale"
import {useEffect,useRef,useState,type ComponentProps} from "react"
import {invoke} from "@tauri-apps/api/core"
import type {Profile} from "./Profiles"
import {ConfirmCopy} from "./Worlds"

type Preview=ComponentProps<typeof ConfirmCopy>["preview"]
type Props={profile:Profile;locked:boolean;onImported?:()=>void}
type Progress={ticket:string;done:number;total:number;cancel:boolean}
export function MapZip(props:Props){
  return <ImportMap key={props.profile.id} {...props}/>
}
function ImportMap({profile,locked,onImported}:Props){
  const guard=useRef(false)
  const [preview,show]=useState<Preview|null>(null)
  const [checking,scan]=useState(false),[ticket,track]=useState("")
  const [status,report]=useState(""),[error,fail]=useState("")
  const [progress,display]=useState<Progress|null>(null)
  useEffect(()=>{
    if(!ticket)return
    let active=true
    let timer:number|undefined
    async function poll(){
      try{
        const p=await invoke<Progress|null>("world_progress")
        if(active&&p?.ticket===ticket)display(p)
      }catch{/* An unavailable progress read cannot decide the outcome. */}
      finally{if(active)timer=window.setTimeout(poll,500)}
    }
    void poll()
    return ()=>{active=false;window.clearTimeout(timer)}
  },[ticket])
  async function select(){
    if(locked||guard.current)return
    guard.current=true
    scan(true);report("");fail("")
    try{show(await invoke<Preview|null>("preview_map_zip",{id:profile.id}))}
    catch(e){fail(String(e))}
    finally{scan(false);guard.current=false}
  }
  async function start(){
    if(!preview||guard.current)return
    if(locked){show(null);fail(tr("当前实例忙碌，请稍后重新选择。"));return}
    guard.current=true
    show(null);display(null);track(preview.ticket);fail("")
    try{
      await invoke("import_map_zip",{id:profile.id,ticket:preview.ticket})
      report(tr("已创建地图副本「")+preview.target+"」。")
      onImported?.()
    }catch(e){fail(String(e))}
    finally{track("");guard.current=false}
  }
  return <div className="map-zip">
    <div className="row">
      <button type="button" disabled={locked||checking||!!ticket} onClick={select}>
        {checking?tr("正在检查地图…"):ticket?tr("正在创建副本…"):tr("导入地图 ZIP")}
      </button>
      {ticket&&<button type="button" className="soft" disabled={progress?.cancel} onClick={()=>
        void invoke("cancel_world_copy",{ticket}).catch(e=>fail(String(e)))}>{progress?.cancel?tr("正在取消…"):tr("取消")}</button>}
    </div>
    {ticket&&<progress aria-label={tr("创建地图副本")} max={progress?.total||1} value={progress?.total?progress.done:undefined}/>}
    {status&&<p role="status">{tr(status)}</p>}
    {error&&<p role="alert">{tr(error)}</p>}
    {preview&&<ConfirmCopy preview={preview} profile={profile} action="import" close={()=>show(null)} confirm={()=>void start()}/>}
  </div>
}
