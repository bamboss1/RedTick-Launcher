import {tr} from "./locale"
import {useEffect,useState,type ComponentProps} from "react"
import {invoke} from "@tauri-apps/api/core"
import {Download,Search,Upload} from "lucide-react"
import {Modal} from "./Tasks"
import {ConfirmCopy} from "./Worlds"
import {human,type Release} from "./marketClient"
import type {Profile} from "./Profiles"

type Pack={key:string;title:string;game:string;number:string;local:boolean;size:number;hash:string}
type World={folder:string;info:{name:string;version:string}}
type Preview=ComponentProps<typeof ConfirmCopy>["preview"]
export function DownloadData({profile,project,version,title,locked,reason}:{
  profile:Profile;project:string;version?:Release;title:string;locked:boolean;reason:string
}){
  const [open,ask]=useState(false),[busy,wait]=useState(false),[error,fail]=useState(""),[saved,set]=useState(false)
  useEffect(()=>{
    let live=true
    invoke<Pack[]>("data_library",{id:profile.id}).then(data=>{
      if(live)set(data.some(p=>p.key===project+"-"+version?.id&&p.hash===version?.hash))
    }).catch(e=>{if(live)fail(String(e))})
    return()=>{live=false}
  },[profile.id,version?.id,project])
  async function download(v:Release){
    if(locked||busy||saved||reason)return
    wait(true);ask(false);fail("")
    try{
      await invoke("add_datapack",{id:profile.id,project,version:v.id,hash:v.hash})
      set(true)
    }catch(e){fail(String(e))}finally{wait(false)}
  }
  return <>
    <button className="primary" disabled={locked||!!reason||saved||busy} onClick={()=>ask(true)}><Download/>{saved?tr("已在数据包库"):busy?tr("正在校验…"):reason||tr("下载数据包")}</button>
    {error&&<p role="alert">{tr(error)}</p>}
    {open&&version&&<Modal title={tr("下载数据包")} close={()=>ask(false)}>
      <p>{title}　{version.number}　{human(version.size)}</p>
      <p>{tr("将下载到「")}{profile.name}{tr("」的数据包库。之后可在资源管理中创建世界副本。不会修改现有存档。")}</p>
      <div className="actions end"><button onClick={()=>ask(false)}>{tr("取消")}</button><button className="primary" disabled={locked||busy} onClick={()=>download(version)}>{tr("确认下载")}</button></div>
    </Modal>}
  </>
}

export function DataLibrary({profile,locked}:{profile:Profile;locked:boolean}){
  const {id}=profile
  const [packs,show]=useState<Pack[]>([]),[worlds,list]=useState<World[]>([]),[selected,choose]=useState("")
  const [preview,ask]=useState<Preview>(),[query,search]=useState(""),[revision,refresh]=useState(0)
  const [error,fail]=useState(""),[busy,wait]=useState(""),[status,report]=useState(""),[loading,read]=useState(true)
  useEffect(()=>{
    let live=true
    read(true)
    Promise.all([invoke<Pack[]>("data_library",{id}),invoke<{worlds:World[]}>("list_worlds",{id})])
      .then(([items,data])=>{if(live){show(items);list(data.worlds);choose(s=>data.worlds.some(w=>w.folder===s)?s:"")}})
      .catch(e=>{if(live)fail(String(e))}).finally(()=>{if(live)read(false)})
    return()=>{live=false}
  },[id,revision])
  const disabled=busy!==""||locked||loading
  async function run(text:string,task:()=>Promise<void>){
    if(disabled)return
    wait(text);fail("");report("")
    try{await task()}catch(e){fail(String(e))}finally{wait("")}
  }
  function apply(p:Preview){
    void run(tr("正在创建并校验副本…"),async()=>{
      ask(undefined)
      await invoke("copy_world",{id,ticket:p.ticket})
      report(tr("已创建 ")+p.target+tr("。原世界未修改，请在游戏中确认数据包生效情况。"))
      refresh(n=>n+1)
    })
  }
  const rows=packs.filter(p=>(p.title+" "+p.number+" "+p.key).toLowerCase().includes(query.trim().toLowerCase()))
  return <div className="rb">
    <div className="rb-inline rb-tools">
      <label className="rb-search"><Search/><input type="search" aria-label={tr("搜索已下载的数据包")} placeholder={tr("搜索数据包")} value={query} onChange={e=>search(e.target.value)}/></label>
      <button disabled={disabled} onClick={()=>run("正在核对本地文件…",async()=>{
        if(await invoke<boolean>("import_datapack",{id})){report("已导入数据包。");refresh(n=>n+1)}
      })}><Upload/>{tr("本地导入")}</button>
    </div>
    {error&&<p role="alert">{tr(error)} <button onClick={()=>{fail("");refresh(n=>n+1)}}>{tr("刷新")}</button></p>}
    {(busy||status)&&<p role="status">{tr(busy)||tr(status)}</p>}
    {packs.length>0&&<><p className="rb-note">{tr("仅在同版本世界的新副本中添加数据包。数据包能运行游戏指令，本地包的兼容性需自行确认。")}</p>
      <select aria-label={tr("选择要复制的世界")} disabled={disabled} value={selected} onChange={e=>choose(e.target.value)}>
        <option value="">{worlds.length?tr("选择要复制的世界"):tr("请先创建或导入世界")}</option>
        {worlds.map(w=><option key={w.folder} value={w.folder} disabled={w.info.version!==profile.version}>{w.info.name}　{w.info.version}　{w.folder}</option>)}
      </select></>}
    {rows.map(p=><div key={p.key} className="rb-inline rb-line">
      <div className="grow"><b>{p.title}</b><small>{p.local?tr("本地文件，版本未知"):p.game+"　"+p.number}　{human(p.size)}</small></div>
      <button disabled={disabled||!selected} onClick={()=>run("正在检查世界与数据包…",async()=>ask(await invoke<Preview>("plan_datapack_copy",{id,key:p.key,world:selected})))}>{tr("创建副本")}</button>
    </div>)}
    {!rows.length&&!error&&<p className="rb-empty">{loading?tr("正在读取数据包…"):query?tr("没有匹配的数据包。"):tr("此实例暂无数据包。")}</p>}
    {preview&&<ConfirmCopy action="datapack" profile={profile} preview={preview} close={()=>ask(undefined)} confirm={()=>apply(preview)}/>}
  </div>
}
