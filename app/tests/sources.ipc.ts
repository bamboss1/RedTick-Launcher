import {invoke as fixture} from "./layout.ipc"
export const queries:string[]=[],decisions:boolean[]=[]
let attempts=0
export async function invoke(command:string,args?:Parameters<typeof fixture>[1]&{provider?:string;confirm?:boolean;ticket?:string}){
  if(command==="source_search"){
    const kind=args?.provider??""
    queries.push(kind)
    if(kind==="curseforge")throw Error("等待授权")
    if(kind==="ftb"&&!attempts++)throw Error("离线测试")
    if(kind==="github")return {rows:[{title:"Release fixture",id:"sample/repo",versions:[]}]}
    return {rows:[{title:"Same title",id:"pack",versions:[{name:"2.0",games:["26.3-snapshot-3"],data:true}]}]}
  }
  if(command==="preview_smithed")return {ticket:"receipt",title:"test",target:"test",version:"2",hash:"f".repeat(128),size:64,game:"26.3-snapshot-3"}
  if(command==="download_smithed"&&args?.ticket==="receipt"){decisions.push(!!args.confirm);return}
  return fixture(command,args)
}
