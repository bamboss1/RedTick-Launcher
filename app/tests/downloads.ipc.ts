// Vite alias for the offline drawer test. The target is deliberately different
// from the launcher's active profile and the current resource destination.
import {invoke as fallback,unhandled} from "./layout.ipc"
const profile={id:"00000000000000ab",version:"26.2",loader:"fabric193",name:"中断的安装",color:0,
  mode:"balanced",inherit:true,limit:null}
const install={profile,key:"install-"+profile.id,version:profile.version,loader:profile.loader,phase:"interrupted",message:"",pack:false}
const pack={...install,key:"install-00000000000000ac",profile:{...profile,id:"00000000000000ac",name:"待确认的整合包"},pack:true}
const repair={profile:null,key:"repair-26.4-vanilla",version:"26.4",loader:"vanilla",phase:"failed",message:"校验连接中断",pack:false}
const saved=[install,pack,repair]
export const events:string[]=[]
let target:typeof install|typeof repair|undefined
let interrupt:((phase:string)=>void)|undefined
type Args=Parameters<typeof fallback>[1]&{cancel?:boolean;ticket?:string;key?:string}
const progress=()=>({version:target?.version,phase:"running",done:5,total:10,downloaded:65536,remaining:51200,bytes:100000,message:""})

export async function invoke(command:string,args?:Args){
  if(command==="download_tasks")return structuredClone(saved)
  if(command==="forget_download"){
    const index=saved.findIndex(r=>r.key===args?.key)
    if(index<0)throw Error("未知记录")
    saved.splice(index,1)
    events.push("forget")
    return
  }
  if(command==="resource_status")return progress()
  if(command==="pack_status")return {id:profile.id,active:true,stage:"game",bytes:0}
  if(command==="interrupt_download"){
    if(args?.id!==(target?.profile?.id??null)||args?.version!==target?.version||args?.loader!==target?.loader||!interrupt){
      unhandled.add("wrong interruption target")
      throw Error("未匹配当前任务")
    }
    events.push(args?.cancel?"cancel":"pause")
    interrupt(args?.cancel?"cancelled":"paused")
    interrupt=undefined
    return
  }
  if(command==="install_version"||command==="create_installation"){
    if(target)unhandled.add("concurrent job")
    const creating=command==="create_installation"
    if(creating){
      if(args?.profile?.id!==profile.id||args.profile.loader!==profile.loader||
         args.profile.version!==profile.version||args.ticket!=null)unhandled.add("changed install target")
    }else if(args?.loader!==repair.loader||args?.version!==repair.version)unhandled.add("changed repair target")
    target=creating?install:repair
    events.push(creating?"install":"repair")
    target.phase="running"
    target.message=""
    const attempt=events.filter(e=>e==="install").length
    const phase=creating&&attempt>=2?(attempt===2?"failed":"complete"):
      await new Promise<string>(resolve=>{interrupt=resolve})
    const result={...progress(),phase}
    target.phase=phase
    target.message=phase==="failed"?"模拟网络中断":""
    target=undefined
    if(!creating)return result
    if(phase==="complete"){
      const catalogue=await fallback("profiles") as {entries:unknown[]}
      return {...catalogue,entries:[...catalogue.entries,profile]}
    }
    throw phase==="failed"?"模拟网络中断":"已取消安装。"
  }
  return fallback(command,args)
}
