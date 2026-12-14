// In-memory favorites only. No network, files, or real game directories.
import {invoke as base,unhandled} from "./layout.ipc"
export const key="rt.market.saved.v1"
const a={kind:"mod",id:"project1",title:"甲",author:"示例作者"}
const b={...a,id:"project2",title:"乙",icon:"https://cdn.modrinth.com/data/project2/icon.png"}
const hidden={...a,kind:"datapack",title:"中文数据包".repeat(35),icon:"https://example.invalid/icon.png"}
localStorage.setItem(key,JSON.stringify([a,hidden,b]))
export const actions={media:0,details:0,plans:0,installs:0}
type Args=NonNullable<Parameters<typeof base>[1]>&{project?:string;url?:string;picks?:{project:string;version:string}[];ticket?:string}
const instance="1".padStart(32,"0")
const item={project:a.id,title:a.title,version:"match001",number:"1.0",size:1024,kind:"mod"}
export async function invoke(command:string,args?:Args){
  if(command==="resource_media"){
    actions.media++
    if(args?.url!=="https://cdn.modrinth.com/data/"+args?.project+"/icon.png")unhandled.add("unsafe media request")
    return "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII="
  }
  if(command==="resource_project"){
    actions.details++
    if(args?.version)return {deps:[],names:{},changelog:"测试"}
    const source=args?.project===a.id?a:b
    return {...source,description:"测试说明",categories:["fabric"],gallery:[],downloads:1,license:"MIT",
      icon:"https://cdn.modrinth.com/data/"+source.id+"/icon.png",
      versions:["other002",item.version].slice(0,source===a?2:1).map((id,i)=>({
        id,loaders:[i?"fabric":"neoforge"],games:["26.3-snapshot-3"],size:1024,number:"1."+i,date:"2026-12-14"
      }))}
  }
  if(command==="resource_plan"){
    actions.plans++
    if(args?.id!==instance||args.picks?.[0]?.version!==item.version||args.picks[0].project!==a.id)unhandled.add("incorrect target or release")
    return {id:instance,ticket:"fixture",size:1024,changes:[{item,role:"已选",action:"新增",file:"test.jar"}]}
  }
  if(command==="resource_install"){
    actions.installs++
    if(args?.id!==instance||args.ticket!=="fixture")unhandled.add("incorrect installation")
    return
  }
  return base(command,args)
}
