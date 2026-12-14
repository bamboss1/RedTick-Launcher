import {invoke as fixture} from "./layout.ipc"
import rustIndex from "../src-tauri/src/versions.rs?raw"
import historical from "../src-tauri/src/historical.txt?raw"
import additional from "../src-tauri/src/additional.tsv?raw"

// Feed real historical ids to the offline fixture, preserving spaces in the TSV.
const versions=[
  ...rustIndex.split(/\r?\n/).filter(line=>/^26\.[\d.-]+(?:[a-z]+-\d+)? \d{4}-/.test(line)).map(line=>{
    const [id,date]=line.split(" ")
    return [id,date,"25",id.includes("-")?"snapshot":"release"]
  }),
  ...[historical,additional].flatMap((text,i)=>text.trim().split(/\r?\n/).map(line=>{
    const [id,date,,,major,kind="release",series]=line.split(i?"\t":" ")
    return [id,date,major,kind,series]
  })),
  ["b1.7.3","2011-07-08","8","old_beta"]
]
export const queries:string[]=[]
export async function invoke(command:string,args?:Parameters<typeof fixture>[1]){
  if(command==="list_versions")return versions.filter(v=>v[3]!=="old_beta").map(([id,date,major,type,series])=>({
    id,date,series,snapshot:type==="snapshot",java:Number(major),installed:false,loaders:["vanilla"]
  }))
  if(command==="official_versions"){
    queries.push(command)
    return {latest:{release:"26.4",snapshot:"26.4.1-rc-1"},versions:versions.map(([id,releaseTime,,type])=>({
      id,releaseTime,type,sha1:"a".repeat(40),installable:type!=="old_beta"
    }))}
  }
  if(command==="official_version_detail"){
    queries.push(args?.version??"")
    return {installable:args?.version==="1.20.1",java:17}
  }
  return fixture(command,args)
}
