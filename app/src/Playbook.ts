import {tr} from "./locale"
import { useCallback, useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import type { Profile } from "./Profiles"

export type World={folder:string;name:string;version:string;icon:string|null;reason?:string|null;played?:number}
export type Targets={worlds:World[];singleplayer:boolean;multiplayer:boolean;reason:string|null;needs_install?:boolean;protocol?:number|null}
export type Host={id:string;instance:string;name:string;address:string;group?:string}
export type Ping={version:string;motd:string;online:number|null;max:number|null;latency:number;icon?:string|null;protocol?:number|null}
export type Status=Ping|"checking"|"timeout"|"unknown"
export type Target={kind:"world"|"server";instance:string;key:string;name:string}
export type Visit=Target&{played_ms:number}
export type Book={servers:Host[];stars:Target[];order:string[];recent:Target|null;last:string|null;unconfirmed?:boolean;visits?:Visit[]}
export type Item=Target&{missing?:boolean;icon?:string|null;address?:string;reason?:string|null;version?:string;played?:number}
export const keyOf=(item:Target)=>JSON.stringify([item.kind,item.instance,item.key])
export const same=(a:Target|null,b:Target|null)=>!!a&&!!b&&a.kind===b.kind&&a.instance===b.instance&&a.key===b.key
const canonical=(value:string)=>value.toLowerCase().replace(/:25565$/,"")
export const emptyBook=():Book=>({servers:[],stars:[],order:[],recent:null,last:null})
export const serverItem=(v:Host):Item=>({kind:"server",instance:v.instance,key:v.id,name:v.name,address:v.address})
export const worldItem=(instance:string,w:World):Item=>({kind:"world",instance,key:w.folder,name:w.name||w.folder,version:w.version,icon:w.icon,reason:w.reason,played:w.played})
const compact=({kind,instance,key,name}:Target):Target=>({kind,instance,key,name})
const storage="rt.playbook.v1"
const visitLimit=32
const validTime=(ms?:number|null):ms is number=>typeof ms==="number"&&Number.isSafeInteger(ms)&&ms>0&&ms<=8640000000000000
export const validGroup=(s:string)=>typeof s==="string"&&s.length<=20&&!/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/.test(s)
export const hostGroups=(hosts:Host[])=>Array.from(new Set(hosts.flatMap(v=>v.group?[v.group]:[])))
export function serverCompatibility(profile:Profile,features:Targets|undefined,ping:Ping){
  if(features?.protocol&&ping.protocol){
    if(features.protocol===ping.protocol)return tr("协议版本一致。模组与入服要求仍需核对。")
    return tr("协议版本不同，可能无法加入。请确认服务器是否支持跨版本。")
  }
  if(profile.version===ping.version)return tr("版本名称一致，协议与模组兼容性未确认。")
  return tr("缺少可对照的协议号，请核对服务端版本与模组要求。")
}
export function readBook(active:string):Book{
  const book=emptyBook()
  const raw=localStorage.getItem(storage)
  if(raw!==null){
    const x=JSON.parse(raw)
    const valid=(s:unknown)=>typeof s==="string"&&s.length>0&&s.length<=512
    const target=(t:Target)=>t&&["world","server"].includes(t.kind)&&valid(t.instance)&&valid(t.key)&&valid(t.name)
    if(!Array.isArray(x?.servers)||!Array.isArray(x.stars)||!Array.isArray(x.order)||!x.order.every(valid)||
      !x.servers.every((s:Host)=>s&&valid(s.id)&&valid(s.instance)&&valid(s.address)&&valid(s.name)&&(s.group===undefined||validGroup(s.group)))||
      !x.stars.every(target)||(x.recent!==null&&!target(x.recent))||(x.last!==null&&!valid(x.last))||
      (x.visits!==undefined&&(!Array.isArray(x.visits)||x.visits.length>visitLimit||
        !x.visits.every((v:Visit)=>target(v)&&validTime(v.played_ms))||new Set(x.visits.map(keyOf)).size!==x.visits.length))||
      (x.unconfirmed!==undefined&&typeof x.unconfirmed!=="boolean")||
      new Set(x.servers.map((s:Host)=>s.id)).size!==x.servers.length||
      new Set(x.stars.map(keyOf)).size!==x.stars.length)throw Error(tr("游玩记录无法读取，原内容已保留。"))
    return x
  }
  const legacy=JSON.parse(localStorage.getItem("rt.servers.v1")??"[]")
  if(!Array.isArray(legacy))throw Error(tr("旧服务器记录无法读取。"))
  book.servers=legacy.map((s:Host,i:number)=>{
    if(!s||typeof s.name!=="string"||typeof s.address!=="string")throw Error(tr("旧服务器地址无法读取。"))
    return {id:"old-"+i,instance:active,name:s.name||s.address,address:s.address}
  })
  book.stars=book.servers.map(x=>compact(serverItem(x)))
  return book
}
export function useBook(active:string){
  const [data,set]=useState<Book>(emptyBook)
  const [error,fail]=useState("")
  const [ready,mark]=useState(false)
  const current=useRef<Book|null>(null)
  const retry=useCallback(()=>{
    if(!active)return
    try{
      const next=readBook(active)
      if(next.servers.length&&localStorage.getItem(storage)===null)localStorage.setItem(storage,JSON.stringify(next))
      set(next);current.current=next;mark(true);fail("")
    }catch{fail(tr("无法读取快捷游玩记录，原数据已保留。请检查本地存储权限和配置后重试。"))}
  },[active])
  useEffect(()=>{if(!current.current)retry()},[retry])
  const change=useCallback((fn:(b:Book)=>Book)=>{
    if(!current.current)return false
    const next=fn(current.current)
    try{localStorage.setItem(storage,JSON.stringify(next));current.current=next;set(next);fail("");return true}
    catch{fail(tr("无法保存快捷游玩记录，未更改原数据。"));return false}
  },[])
  return {data,change,error,ready,retry}
}
export function move<T>(values:T[],index:number,delta:number){
  const target=index+delta
  if(index<0||target<0||target>=values.length)return values
  const copy=values.slice()
  const [value]=copy.splice(index,1);copy.splice(target,0,value)
  return copy
}
export function toggleStar(book:Book,item:Target):Book{
  return {...book,stars:book.stars.some(t=>same(t,item))?book.stars.filter(t=>!same(t,item)):[...book.stars,compact(item)]}
}
export function updateHost(book:Book,host:Host,star:boolean):Book{
  const isHost=(t:Target)=>t.kind==="server"&&t.key===host.id
  const item=compact(serverItem(host))
  const servers=book.servers.some(x=>x.id===host.id)?book.servers.map(x=>x.id===host.id?host:x):[...book.servers,host]
  const stars=book.stars.map(t=>isHost(t)?item:t)
  if(star&&!stars.some(isHost))stars.push(item)
  const original=book.servers.find(s=>s.id===host.id)
  const unchanged=original?.instance===host.instance&&canonical(original.address)===canonical(host.address)
  const recent=book.recent&&isHost(book.recent)?(unchanged?item:null):book.recent
  const visits=book.visits?.filter(t=>!isHost(t)||unchanged).map(t=>isHost(t)?{...item,played_ms:t.played_ms}:t)
  return {...book,servers,stars:star?stars:stars.filter(t=>!isHost(t)),recent,visits}
}
export function removeHost(book:Book,id:string):Book{
  const keep=(t:Target)=>t.kind!=="server"||t.key!==id
  return {...book,servers:book.servers.filter(v=>v.id!==id),stars:book.stars.filter(keep),recent:book.recent&&keep(book.recent)?book.recent:null,visits:book.visits?.filter(keep)}
}
export function forgetVisit(book:Book,item:Target):Book{
  const top=same(book.recent,item)
  return {...book,recent:top?null:book.recent,last:top?null:book.last,visits:book.visits?.filter(v=>!same(v,item))}
}
export function resolveItem(t:Target,book:Book,targets:Record<string,Targets>,profiles:Profile[]):Item{
  return resolveUsing(t,profiles.some(v=>v.id===t.instance),targets[t.instance],
    id=>book.servers.find(x=>x.id===id),(data,key)=>data.worlds.find(w=>w.folder===key))
}
function resolveUsing(t:Target,visible:boolean,data:Targets|undefined,
  findHost:(id:string)=>Host|undefined,findWorld:(data:Targets,key:string)=>World|undefined):Item{
  if(visible){
    if(t.kind==="server"){
      const host=findHost(t.key)
      if(host?.instance===t.instance)return serverItem(host)
    }else{
      if(!data)return {...compact(t),reason:tr("暂时无法确认存档状态")}
      const world=findWorld(data,t.key)
      if(world)return worldItem(t.instance,world)
    }
  }
  // A stored target must never provide its own icon or address.
  return {...compact(t),missing:true,reason:tr("目标已丢失或所属实例已归档")}
}
export function quickItems(book:Book,targets:Record<string,Targets>,profiles:Profile[]){
  const rows=book.recent?[book.recent,...book.stars.filter(v=>!same(v,book.recent))]:book.stars
  if(!rows.length)return []
  // Index only referenced, visible instances. The active instance may contain
  // hundreds of saves even when the quick list only contains servers.
  const visible=new Set(profiles.map(v=>v.id))
  const servers=new Map(book.servers.map(v=>[v.id,v]))
  const worlds=new Map<Targets,Map<string,World>>()
  function findWorld(data:Targets,key:string){
    let index=worlds.get(data)
    if(!index){
      index=new Map(data.worlds.map(w=>[w.folder,w]))
      worlds.set(data,index)
    }
    return index.get(key)
  }
  return rows.map(t=>resolveUsing(t,visible.has(t.instance),targets[t.instance],id=>servers.get(id),findWorld))
}
export function afterExit(book:Book,id:string,result:{code:number;played_ms?:number|null;recent?:{kind:"server"|"world";key:string;name?:string}|null},targets:Targets|undefined):Book{
  if(result.code!==0)return book
  let recent:Target|null=null
  const record=result.recent
  if(record?.kind==="world"){
    const entry=targets?.worlds.find(w=>w.folder===record.key)
    recent={instance:id,kind:"world",key:record.key,name:entry?.name||record.name||record.key}
  }else if(record?.kind==="server"){
    const server=book.servers.find(x=>x.instance===id&&canonical(x.address)===canonical(record.key))
    if(server)recent=compact(serverItem(server))
  }
  // A click, a bare exit code, a list ping or a timestamp from imported
  // level.dat cannot create a timed visit. Keep one verified time per target.
  const visits=recent&&validTime(result.played_ms)
    ?[{...recent,played_ms:result.played_ms},...(book.visits||[]).filter(v=>!same(v,recent))].slice(0,visitLimit)
    :book.visits
  return {...book,last:id,recent:recent??book.recent,unconfirmed:!recent,visits}
}

export function destination(profile:Profile|undefined,item:Item|null,features:Targets|undefined,online:boolean,prefer:boolean){
  const matched=item&&profile&&item.instance===profile.id?item:null
  let reason=""
  if(matched){
    if(matched.missing)reason=tr("目标已丢失")
    else if(matched.kind==="server"&&!online)reason=tr("直达服务器需要正版登录")
    else if(!features)reason=tr("暂未确认此版本的直达能力")
    else if(matched.reason)reason=matched.reason
    else if(matched.kind==="server"&&!matched.address)reason=tr("服务器地址不可用")
    else if(!(matched.kind==="world"?features.singleplayer:features.multiplayer))reason=features.reason||tr("此环境不支持直达，将进入主菜单。")
    else if(matched.kind==="world"){
      const current=features.worlds.find(w=>w.folder===matched.key)
      reason=current?current.reason||"":tr("未找到这个存档")
    }
  }
  const enabled=!!matched&&!reason
  const direct=enabled&&prefer?matched:null
  return {enabled,direct,reason,summary:direct?(direct.kind==="world"?tr("启动后自动进入："):tr("启动后自动连接："))+direct.name:tr("启动后进入 Minecraft 主菜单")}
}

// Wait for the local book before the first scan. A damaged book must not block
// the active instance's own saves.
export function targetIds(active:string|undefined,quick:boolean,profiles:Profile[],book:Pick<ReturnType<typeof useBook>,"data"|"ready"|"error">){
  if(!active||(!book.ready&&!book.error))return []
  const ids=new Set([active])
  if(quick){
    const visible=new Set(profiles.map(p=>p.id))
    for(const t of [book.data.recent,...book.data.stars]){
      if(t?.kind==="world"&&visible.has(t.instance))ids.add(t.instance)
    }
  }
  return [...ids]
}

// Scope both outstanding reads and decoded icons to one refresh of this view.
// A late IPC result must never overwrite a newer refresh of the same instance.
export function targetReader(load:(id:string)=>Promise<Targets>){
  const pending=new Map<string,Promise<Targets>>()
  const ready=new Map<string,Targets>()
  let revision=-1
  function retain(ids:string[],next:number){
    if(next!==revision){pending.clear();ready.clear();revision=next}
    const keep=new Set(ids)
    for(const id of pending.keys())if(!keep.has(id))pending.delete(id)
    for(const id of ready.keys())if(!keep.has(id))ready.delete(id)
    return Object.fromEntries(ready)
  }
  function read(id:string){
    const cached=ready.get(id)
    if(cached)return Promise.resolve(cached)
    const current=pending.get(id)
    if(current)return current
    const request=load(id).then(result=>{
      if(pending.get(id)===request)ready.set(id,result)
      return result
    }).finally(()=>{if(pending.get(id)===request)pending.delete(id)})
    pending.set(id,request)
    return request
  }
  return {retain,read}
}

export function useTargets(ids:string[],revision:number,paused:boolean){
  const [reader]=useState(()=>targetReader(id=>invoke<Targets>("play_targets",{id})))
  const [snapshot,set]=useState<{revision:number;map:Record<string,Targets>}>({revision,map:{}})
  const [errors,fail]=useState<Record<string,string>>({})
  const [pending,wait]=useState(false)
  const key=ids.join(",")
  useEffect(()=>{
    const map=reader.retain(paused?[]:ids,revision)
    set(old=>old.revision===revision&&Object.keys(old.map).length===Object.keys(map).length&&
      Object.keys(map).every(id=>old.map[id]===map[id])?old:{revision,map})
    fail(old=>Object.keys(old).length?{}:old)
    const missing=ids.filter(id=>!map[id])
    wait(!paused&&missing.length>0)
    if(paused||!missing.length)return
    let live=true,frame=0
    let results:Record<string,Targets>={}
    // A burst of fast IPC replies for several starred profiles should update
    // the play list together. Slow instances never delay the first one.
    function flush(){
      frame=0
      if(!live||!Object.keys(results).length)return
      const batch=results
      results={}
      set(old=>({revision,map:{...old.map,...batch}}))
    }
    async function load(){
      for(const id of missing){
        if(!live)break
        try{
          const data=await reader.read(id)
          if(!live)return
          results[id]=data
          if(missing.length>1&&!frame)frame=requestAnimationFrame(flush)
        }catch(e){
          if(live)fail(old=>({...old,[id]:String(e)}))
        }
      }
      if(live){if(frame)cancelAnimationFrame(frame);flush();wait(false)}
    }
    void load()
    return ()=>{live=false;if(frame)cancelAnimationFrame(frame)}
  },[key,revision,paused,reader])
  const map=snapshot.revision===revision?snapshot.map:{}
  return {map,errors,pending:pending&&!paused,clear:()=>{reader.retain([],revision);set({revision,map:{}});fail({})}}
}
