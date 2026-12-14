// Synthetic metadata, no files, credentials, hashes or remote requests.
import {invoke as base,unhandled} from "./layout.ipc"
const rows=["甲","乙"].map((name,i)=>({
  state:"enabled",key:(i?"b":"a").repeat(48),release:"",project:"",name,number:"1.0",file:name+".jar",
  source:"external",size:1024,id:"mod"+i,icon:null,loader:"Fabric",issues:[],relations:[]
}))
const release=(i:number)=>({
  id:String(i).padStart(8,"0"),number:"1."+i,date:"2026-12-01T00:00:00Z",size:1024,loaders:["fabric"],
  games:["26.3-snapshot-3"],hash:"",channel:i===1249?"beta":"release",blocked:i===1249?"测试版仅可查看":""
})
const project={
  id:"project1",title:"测试模组",kind:"mod",icon:null,categories:["fabric"],description:"本地测试",gallery:[],
  downloads:1,client:"required",server:"optional",license:"测试",versions:Array.from({length:1251},(_,i)=>release(i))
}
export const queries:unknown[]=[]
type Args=NonNullable<Parameters<typeof base>[1]>&{keys?:string[];project?:string;history?:boolean}
export async function invoke(command:string,args?:Args){
  if(command==="mod_report")return {rows,skipped:0}
  if(command==="mod_hashes"){
    queries.push(args)
    if(!args?.id||Object.keys(args).sort().join(",")!=="id,keys"||
      args.keys?.join(",")!==rows.map(r=>r.key).join(","))unhandled.add("unexpected mod identification arguments")
    if(queries.length===1)throw Error("测试网络中断")
    return {checked:true,matches:{[rows[0].key]:{project:project.id,title:project.title,version:release(1249).id,number:"1.0",latest:release(0)}}}
  }
  if(command==="resource_project"){
    if(args?.project!==project.id)unhandled.add("unexpected project")
    if(args?.version)return {deps:[],names:{},changelog:args.version}
    if(!args?.history)unhandled.add("expected complete history")
    return project
  }
  return base(command,args)
}
