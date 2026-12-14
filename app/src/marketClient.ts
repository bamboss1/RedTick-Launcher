import { invoke } from "@tauri-apps/api/core"
import type { Task } from "./Tasks"
import type { Profile } from "./Profiles"

export const categories={mod:"模组",shader:"光影包",resourcepack:"资源包",modpack:"整合包",datapack:"数据包"}
export type Category=keyof typeof categories
export type Kind=Exclude<Category,"modpack"|"datapack">
export type Hit={id:string;title:string;description:string;icon:string|null;author?:string;updated?:string;downloads:number;categories:string[];games:string[];client?:string;server?:string}
export type Release={id:string;number:string;date:string;size:number;loaders:string[];games:string[];hash:string;channel?:string;blocked?:string}
export type Project=Omit<Hit,"games">&{kind:Category;gallery:string[];versions:Release[];client:string;license:string}
export type Dep={project_id:string|null;version_id:string|null;dependency_type:"required"|"optional"|"incompatible"|"embedded"}
export type Notes={deps:Dep[];names:Record<string,string>;changelog:string}
export type Item={project:string;version:string;title:string;number:string;kind:Kind;size:number;hash:string;deps:Dep[]}
export type Entry={item:Item;state:"enabled"|"disabled"|"removed"|"conflict"}
export type Inventory={
  entries:Entry[];active:Record<string,string>
  external:{name:string;size:number;kind:Kind}[]
  curated:{project:string;version:string;size:number;slug:string;state:Entry["state"]}[]
}
export type Pick={project:string;version:string;optional?:string[]}
export type Changes={ticket:string;id:string;size:number;changes:{item:Item;role:string;action:string;before:string|null;file:string;before_file:string|null}[]}
export type Filters={kind:Category;game:string;loader:string;category:string;query:string;sort:string;page:number;side?:string}
export type FilterOptions={categories:{kind:Category;name:string}[];games:string[];loaders:{name:string;kinds:Category[]}[];types?:string[]}
export const nameOf=(p:Profile)=>p.name+" "+p.version
export const human=(n:number)=>n>=1048576?(n/1048576).toFixed(1)+" MiB":Math.ceil(n/1024)+" KiB"
export function loaderFor(kind:Category,p:Profile|null){
  if(kind==="datapack")return "datapack"
  if(kind==="shader")return "iris"
  if(kind!=="mod"||!p||p.loader==="vanilla")return ""
  return p.loader.startsWith("fabric")?"fabric":p.loader
}
export const projects=(kind:Category,profile:Profile|null):Filters=>({
  kind,game:kind==="modpack"?"":profile?.version??"",loader:loaderFor(kind,profile),
  category:"",sort:"downloads",query:"",page:0
})
export function supports(kind:Category,version:Release,p:Profile|null){
  if(version.blocked||version.channel&&version.channel!=="release")return false
  if(kind==="modpack")return true
  if(!p||!version.games.includes(p.version))return false
  if(kind==="resourcepack")return version.loaders.includes("minecraft")
  if(kind==="shader"&&!p.loader.startsWith("fabric"))return false
  const required=loaderFor(kind,p)
  return !!required&&version.loaders.includes(required)
}
export function initialRelease(kind:Category,versions:Release[],profile:Profile|null,preferred?:string){
  if(preferred)return versions.find(r=>r.id===preferred)
  return versions.find(r=>supports(kind,r,profile))??versions.find(r=>!r.blocked&&(!r.channel||r.channel==="release"))??versions[0]
}
export function versionPage(versions:Release[],id:string){
  const size=60
  const index=Math.max(0,versions.findIndex(v=>v.id===id))
  const page=Math.floor(index/size),start=page*size
  return {rows:versions.slice(start,start+size),page,total:Math.ceil(versions.length/size),
    prev:page?versions[start-size]?.id:undefined,next:versions[start+size]?.id}
}
export function versionReason(kind:Category,v:Release|undefined,p:Profile|null,inv:Inventory){
  if(!v)return "没有匹配版本"
  if(v.blocked)return v.blocked
  if(v.channel&&v.channel!=="release")return "测试版仅可查看"
  if(kind==="modpack")return v.size>16*1024*1024?"超过整合包 16 MiB 上限":""
  if(!p)return "请先选择实例"
  if(kind==="shader"&&!p.loader.startsWith("fabric"))return "光影需要 Fabric 实例"
  if(kind==="mod"&&p.loader==="vanilla")return "需要 Fabric、Forge 或 NeoForge 实例"
  if(!supports(kind,v,p))return "此版本与当前实例不匹配"
  if(v.size>128*1024*1024)return "超出单文件 128 MiB 上限"
  if(kind==="datapack")return v.size>32*1024*1024?"超过数据包 32 MiB 上限":""
  const installed=inv.entries.find(e=>e.item.version===v.id)||inv.curated.find(e=>e.version===v.id)
  if(installed)return installed.state==="enabled"?(kind==="mod"?"已安装":"已下载"):"请在资源管理中查看"
  return ""
}
export function fileState(item:Entry){
  if(item.state==="conflict")return "文件异常"
  if(item.state==="removed")return "已移除"
  if(item.state==="disabled")return item.item.kind==="mod"?"已停用":"文件已停用"
  return item.item.kind==="mod"?"已启用":"已下载"
}
export function indexDependencies(inv:Inventory){
  // Include enabled dependents outside the visible filter. A single project
  // may have both a version-specific and an unversioned dependency.
  const byProject=new Map<string,Map<Item,Set<string>>>()
  for(const {state,item} of inv.entries){
    if(state!=="enabled")continue
    for(const dep of item.deps){
      if(dep.dependency_type!=="required"||!dep.project_id)continue
      const project=dep.project_id
      let users=byProject.get(project)
      if(!users){users=new Map();byProject.set(project,users)}
      let versions=users.get(item)
      if(!versions){versions=new Set();users.set(item,versions)}
      versions.add(dep.version_id||"")
    }
  }
  return (item:Item)=>{
    const users=byProject.get(item.project)
    const titles:string[]=[]
    users?.forEach((versions,user)=>{
      if(versions.has("")||versions.has(item.version))titles.push(user.title)
    })
    return titles
  }
}
export const dependents=(inv:Inventory,item:Item)=>indexDependencies(inv)(item)

// Bounded, session-only cache. Only store small metadata, never tokens or game data.
const cache=new Map<string,{until:number;request:Promise<unknown>}>()
export function browse<T>(command:string,args:Record<string,unknown>,fresh=false):Promise<T>{
  const key=command+JSON.stringify(args), hit=cache.get(key)
  if(!fresh&&hit&&hit.until>Date.now())return hit.request as Promise<T>
  if(!hit&&cache.size>=48)cache.delete(cache.keys().next().value!)
  const request=invoke<T>(command,args).catch(e=>{
    if(cache.get(key)?.request===request)cache.delete(key)
    throw e
  })
  cache.set(key,{until:Date.now()+180000,request})
  return request
}
type Progress={phase:Task["phase"];done:number;total:number;bytes:number}
type Job={plan:Changes; target:string; emit:(task:Task)=>void; task:Task}
const queue:Job[]=[]
let running=false
export const resourceEvent="rt:inventory-changed"
function changed(id:string,message:string){
  window.dispatchEvent(new CustomEvent(resourceEvent,{detail:{id,message}}))
}
// Queue lives independently of navigation. Each ticket has a fixed target ID,
// including retries. A changed or expired plan must be reviewed again.
export function enqueue(plan:Changes,target:string,emit:(task:Task)=>void){
  if(queue.some(j=>j.plan.ticket===plan.ticket))return
  const name=plan.changes[0].item.title+(plan.changes.length>1?" 等 "+plan.changes.length+" 项":"")
  const task:Task={id:"resource-"+plan.ticket,target,name,phase:"queued"}
  const job={plan,target,emit,task}
  function stopQueued(pause:boolean){
    if(task.phase!=="queued")return
    const index=queue.indexOf(job)
    if(index===-1)return
    queue.splice(index,1)
    task.phase=pause?"paused":"cancelled"
    emit({...task,pause:undefined,cancel:undefined,retry:pause?()=>enqueue(plan,target,emit):undefined})
  }
  task.cancel=()=>stopQueued(false)
  task.pause=()=>stopQueued(true)
  queue.push(job)
  emit({...task})
  void drain()
}
async function drain(){
  if(running)return
  running=true
  try{
    while(queue.length){
      const {plan,emit,task,target}=queue[0]
      const {id,ticket}=plan
      let alive=true, timer:number|undefined, request:"pause"|"cancel"|undefined,warning=""
      const started=Date.now()
      const stop=async(mode:"pause"|"cancel")=>{
        if(!alive||request)return
        request=mode;warning=""
        try{await invoke("resource_cancel",{ticket})}
        catch{
          if(!alive)return
          request=undefined
          warning="暂时无法"+(mode==="pause"?"暂停":"取消")+"，请稍后再试。"
          emit({...task,message:warning})
        }
      }
      task.phase="running"
      task.cancel=()=>void stop("cancel")
      task.pause=()=>void stop("pause")
      emit({...task})
      const poll=async()=>{
        try{
          const v=await invoke<Progress>("resource_progress",{ticket})
          if(!alive)return
          if(["running","verifying","installing"].includes(v.phase)){
            const canStop=v.phase!=="installing"&&!request
            const elapsed=(Date.now()-started)/1000
            emit({...task,...v,speed:elapsed>1&&v.phase==="running"?v.bytes/elapsed:undefined,
              remaining:plan.size>=v.bytes&&v.phase==="running"?plan.size-v.bytes:undefined,
              message:request?"已请求"+(request==="pause"?"暂停":"取消")+"，正在等待当前操作结束。":warning,
              cancel:canStop?task.cancel:undefined,pause:canStop?task.pause:undefined})
          }
        }catch{
          if(alive)emit({...task,message:"暂时无法获取进度，正在重试。"})
        }
        if(alive)timer=window.setTimeout(poll,typeof document!=="undefined"&&document.hidden?2000:600)
      }
      timer=window.setTimeout(poll,240)
      try{
        await invoke("resource_install",{id,ticket})
        const message=plan.changes.some(c=>c.item.kind!=="mod")?"文件已下载，请在游戏内选择。":"安装完成。"
        emit({...task,phase:"complete",done:plan.changes.length,total:plan.changes.length,bytes:plan.size,cancel:undefined,pause:undefined,message})
        changed(id,task.name+" "+message)
      }catch(e){
        const error=String(e)
        const phase=error.includes("已取消")?request==="pause"?"paused":"cancelled":"failed"
        // Community transactions discard their staging on stop. Re-enter the
        // native preview validator for the same ticket, never retarget it.
        const message=phase==="paused"?"已暂停。继续时会重新准备本批文件，预览到期后需重新确认。":error
        emit({...task,phase,message,cancel:undefined,pause:undefined,
          retry:phase==="cancelled"||/过期|变化|重新确认/.test(error)?undefined:()=>enqueue(plan,target,emit)})
        changed(id,task.name+" "+message)
      }finally{
        alive=false;window.clearTimeout(timer);queue.shift()
      }
    }
  }finally{running=false}
}
