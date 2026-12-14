import {tr} from "./locale"
import {useMemo, useState, type ReactNode} from "react"
import {ChevronDown, ChevronRight} from "lucide-react"

type Kind={id:string}&({snapshot:boolean}|{type:string})
type Entry=Kind&{series?:string}&({date:string}|{releaseTime:string})
type Latest={release:string;snapshot:string}
type Group<T>={title:string;items:T[];latest?:boolean}
type Row<T>=(version:T,latest:boolean)=>ReactNode

// Mojang uses the same manifest type for weekly snapshots, previews and RCs.
export function category(v:Kind){
  const type="type" in v?v.type:v.snapshot?"snapshot":"release"
  if(type==="release")return "正式版"
  if(type==="old_alpha")return "早期 Alpha"
  if(type==="old_beta")return "早期 Beta"
  if(type!=="snapshot")return type
  if(/^\d+\.\d+(?:\.\d+)?[- ]pre(?:[- ]?release)?[- ]?\d+$/i.test(v.id))return "预发布"
  if(/[- ](?:rc|release[- ]candidate)[- ]?\d+$/i.test(v.id))return "候选版"
  return "快照版"
}

function date(v:Entry){return "date" in v?v.date:v.releaseTime}

export function gameSeries(v:Entry){
  // A week number alone does not identify the target release.
  return /^(\d{1,2}\.\d{1,2})(?=[. -]|$)/.exec(v.series||v.id)?.[1]
}

export function family(v:Entry){
  if("type" in v&&(v.type==="old_alpha"||v.type==="old_beta"))return category(v)
  const series=gameSeries(v)
  if(series){
    const [major,minor]=series.split(".").map(Number)
    if(major===1)return minor<10?"1.0 – 1.9":"1."+Math.floor(minor/10)+"x"
    return major+".x"
  }
  const year=date(v)?.match(/^\d{4}/)?.[0]
  return year&&category(v)==="快照版"?year+" 年快照":"其他版本"
}

export function groupVersions<T extends Entry>(items:T[],query:string,official?:Latest){
  const key=query.trim().toLowerCase()
  // Exact ids must stay on page one even when e.g. 1.21.1 also finds 1.21.10 and 1.21.11.
  const sorted=items.map(v=>({v,time:Date.parse(date(v))||0,kind:category(v),exact:v.id.toLowerCase()===key}))
    .sort((a,b)=>Number(b.exact)-Number(a.exact)||b.time-a.time)
  const top:T[]=[]
  if(!key){
    const release=sorted.find(r=>r.kind==="正式版"&&r.v.id===official?.release)??sorted.find(r=>r.kind==="正式版")
    // latest.snapshot may point at the stable build or a release candidate.
    const snapshot=sorted.find(r=>r.kind==="快照版"&&r.v.id===official?.snapshot)??sorted.find(r=>r.kind==="快照版")
    if(release)top.push(release.v)
    if(snapshot)top.push(snapshot.v)
    const preview=sorted.find(r=>r.kind==="候选版"||r.kind==="预发布")
    if(preview&&preview.time>Math.max(release?.time??0,snapshot?.time??0))top.push(preview.v)
  }
  const families=new Map<string,T[]>()
  for(const {v} of sorted){
    if(top.includes(v))continue
    const name=family(v)
    const list=families.get(name)
    if(list)list.push(v)
    else families.set(name,[v])
  }
  const groups:Group<T>[]=[]
  if(top.length)groups.push({title:"最新版本",items:top,latest:true})
  // Put unassigned historical snapshots after the numbered families.
  const familiesByType=[...families].sort((a,b)=>Number(!!gameSeries(b[1][0]))-Number(!!gameSeries(a[1][0])))
  for(const [title,items] of familiesByType)groups.push({title,items})
  return groups
}

function Section<T extends Entry>({group,searching,row}:{group:Group<T>;searching:boolean;row:Row<T>}){
  const {title,items,latest=false}=group
  const heading=title.endsWith(" 年快照")?title.slice(0,-4)+tr(" 年快照"):tr(title)
  const [open,toggle]=useState(searching||latest)
  const [selected,pick]=useState("")
  const [count,show]=useState(20)
  const series=useMemo(()=>open&&!latest?[...new Set(items.map(gameSeries))].filter(s=>s!==undefined):[],[items,open,latest])
  const filter=series.includes(selected)?selected:""
  const visible=filter?items.filter(v=>gameSeries(v)===filter):items
  return <section className="rt-version-group">
    <h3><button className="rt-version-heading" aria-expanded={open} onClick={()=>toggle(!open)}>
      {open?<ChevronDown/>:<ChevronRight/>}{tr(title)}<small>{items.length} {tr("个版本")}</small>
    </button></h3>
    {open&&<>
      {series.length>1&&<div className="rt-version-series" role="group" aria-label={heading+tr(" 版本系列")}>
        {["",...series].map(s=><button key={s} aria-pressed={filter===s} onClick={()=>{pick(s);show(20)}}>{s||tr("全部")}</button>)}
      </div>}
      {visible.slice(0,count).map(v=>row(v,latest))}
      {visible.length>count&&<button className="ghost rt-version-more" onClick={()=>show(n=>n+20)}>{tr("显示更多　还有")} {visible.length-count} {tr("个")}</button>}
    </>}
  </section>
}

export function VersionGroups<T extends Entry>({items,query,official,row}:{
  items:T[];query:string;official?:Latest;row:Row<T>
}){
  const groups=useMemo(()=>groupVersions(items,query,official),[items,query,official])
  return <div className="rt-version-list">
    {groups.map(group=><Section key={group.title} group={group} searching={!!query.trim()||groups.length===1} row={row}/>)}
  </div>
}
