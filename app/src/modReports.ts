import {tr} from "./locale"
import type {Profile} from "./Profiles"
import {supports, type Entry, type Inventory, type Project, type Release} from "./marketClient"

export type Relation={
  id:string; range:string; provider:string|null
  kind:"required"|"optional"|"incompatible"|"warning"|"embedded"|"alias"
  status:"ok"|"missing"|"version"|"conflict"|"provided"|"clear"|"unknown"
}
export type ModRow={
  key:string; file:string; source:"modrinth"|"local"|"curated"|"external"
  name:string; id:string; number:string; loader:string; size:number; icon:string|null
  project:string; release:string; server:boolean; state:Entry["state"]
  relations:Relation[]; issues:{code:string;detail:string}[]
}
export type Report={rows:ModRow[];skipped:number}
export type Offers=Map<string,Release|null>
export const origins={modrinth:"Modrinth",local:"本地导入",curated:"优化清单",external:"本地文件"}
export const states={enabled:"已启用",disabled:"已停用",removed:"已移除",conflict:"文件异常"}
export const scopes={all:"全部模组",enabled:"已启用",disabled:"已停用",updates:"可更新",issues:"需要检查",missing:"缺少前置",duplicate:"重复模组",conflicts:"不兼容",embedded:"含内嵌模组",local:"本地文件",removed:"已移除"}
export const sorts={name:"名称",size:"体积从大到小",state:"优先已启用",issues:"优先异常",number:"版本号"}
export type Scope=keyof typeof scopes
export type Order=keyof typeof sorts
export function matchesScope(row:ModRow,filter:Scope,offers:Offers){
  if(row.state==="removed"||filter==="removed")return row.state===filter
  switch(filter){
    case "all":return true
    case "updates":return !!offers.get(row.key)
    case "issues":return !!row.issues.length
    case "duplicate":case "missing":return row.issues.some(i=>i.code===filter)
    case "conflicts":return row.issues.some(i=>["incompatible","warning","loader","version"].includes(i.code))
    case "embedded":return row.relations.some(d=>d.kind==="embedded")
    case "local":return row.source==="local"||row.source==="external"
    default:return filter===row.state
  }
}
const compare=new Intl.Collator("zh-CN",{numeric:true,sensitivity:"base"})
export function present(rows:ModRow[],filter:Scope,query:string,sort:Order,offers:Offers){
  const words=query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const eligible=rows.filter(r=>{
    if(!matchesScope(r,filter,offers))return false
    if(!words.length)return true
    const text=[r.name,r.id,r.number,r.file,r.loader,origins[r.source],r.project,...r.relations.map(d=>d.id)].join(" ").toLowerCase()
    return words.every(w=>text.includes(w))
  })
  return eligible.sort((a,b)=>{
    const byOrder=sort==="size"?b.size-a.size:sort==="number"?compare.compare(b.number,a.number)
      :sort==="issues"?b.issues.length-a.issues.length:sort==="state"?Number(b.state==="enabled")-Number(a.state==="enabled"):0
    return byOrder||compare.compare(a.name,b.name)||compare.compare(a.file,b.file)
  })
}
export const managed=(r:ModRow)=>r.source==="local"||r.source==="modrinth"
export const canCheck=(r:ModRow)=>r.state==="enabled"&&r.source==="modrinth"
export function updateFor(p:Profile,r:ModRow,project:Project):Release|null{
  if(!canCheck(r)||project.kind!=="mod"||r.project!==project.id||project.client==="unsupported")throw Error(tr("项目不匹配"))
  const compatible=project.versions.filter(v=>supports("mod",v,p)&&v.size>0&&v.size<=128*1024*1024)
  const installed=compatible.find(v=>v.id===r.release)
  if(!installed||!Number.isFinite(Date.parse(installed.date)))throw Error(tr("当前版本无法核对"))
  return compatible.filter(v=>v.hash!==installed.hash&&Date.parse(v.date)>Date.parse(installed.date))
    .sort((a,b)=>Date.parse(b.date)-Date.parse(a.date))[0]??null
}
export function dependencyGraph(rows:ModRow[],inv:Inventory){
  const index=new Map(rows.map(r=>[r.key,r]))
  const releases=new Map(rows.filter(r=>r.project&&r.state==="enabled").map(r=>[r.project,r]))
  const usedBy=new Map<string,Set<ModRow>>()
  const missing=new Set<string>()
  const entries=new Map(inv.entries.map(e=>[e.item.version,e.item]))
  function require(provider:ModRow|undefined,user:ModRow){
    if(!provider||provider===user||user.state!=="enabled")return
    if(!usedBy.has(provider.key))usedBy.set(provider.key,new Set())
    usedBy.get(provider.key)!.add(user)
  }
  for(const r of rows){
    for(const d of r.relations)if(d.kind==="required"&&d.provider)require(index.get(d.provider),r)
    for(const d of entries.get(r.release)?.deps??[]){
      if(d.dependency_type!=="required"||!d.project_id)continue
      const current=inv.active[d.project_id]
      if(!current||d.version_id&&current!==d.version_id)missing.add(r.key)
      else require(releases.get(d.project_id),r)
    }
  }
  return {index,usedBy,missing,current:releases}
}
