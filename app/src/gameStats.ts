import {tr} from "./locale"
import type { Profile } from "./Profiles"
import { loaderFor, supports, type Project } from "./marketClient"

export type Total = {
  launches:number
  failed:number
  elapsed_ms:number
  preparation_ms:number
  played_ms:number|null
  world:[string,number]|null
}
type Run = {id:string; start_ms:number; elapsed_ms:number; failed:boolean}
export type GameStats = {totals:Record<string,Total>; recent:Run[]}

export function summarize(totals:Record<string,Total>, filter:string){
  let launches=0,failed=0,elapsed=0,last=0
  let world:{id:string;name:string;at:number}|null=null
  for(const [id,item] of Object.entries(totals)){
    if(filter&&id!==filter)continue
    launches+=item.launches
    failed+=item.failed
    elapsed+=item.elapsed_ms
    last=Math.max(last,item.played_ms??0)
    if(item.world&&item.world[1]>(world?.at??0)){
      world={id,name:item.world[0],at:item.world[1]}
    }
  }
  return {launches,failed,elapsed,last,world}
}

// Use the machine's current local calendar. Adjacent local midnights can
// span 23 or 25 hours. Count each launch once and apportion only its overlap.
export function periods(runs:Run[], filter:string, weekly:boolean, now:Date){
  const year=now.getFullYear(), month=now.getMonth()
  const day=now.getDate()-(weekly?(now.getDay()+6)%7:0)
  const step=weekly?7:1
  return Array.from({length:weekly?8:7},(_,index)=>{
    const from=new Date(year,month,day-index*step).getTime()
    const until=new Date(year,month,day+(1-index)*step).getTime()
    let elapsed=0,launches=0,failed=0
    for(const run of runs){
      if(filter&&run.id!==filter)continue
      const start=run.start_ms
      if(start>=from&&start<until){
        launches++
        if(run.failed)failed++
      }
      elapsed+=Math.max(0,Math.min(until,start+run.elapsed_ms)-Math.max(start,from))
    }
    return {from,until,elapsed,launches,failed}
  })
}

export function duration(ms:number){
  if(ms>0&&ms<1000)return tr("不到 1 秒")
  const seconds=Math.floor(ms/1000)
  return [Math.floor(seconds/3600)+" "+tr("小时"),Math.floor(seconds/60)%60+" "+tr("分"),seconds%60+" "+tr("秒")]
    .filter((part,i)=>!part.startsWith("0 ")||(!seconds&&i===2)).join(" ")
}

// Recommendations use the same public release endpoint and version guard as
// the resource centre. No player, instance name, usage or inventory leaves the UI.
export function modArgs(profile:Profile,project:string){
  return {project,version:null,game:profile.version,loader:loaderFor("mod",profile),preferred:null}
}
export function compatibleMod(profile:Profile,project:string,info:Project){
  if(info.id!==project||info.kind!=="mod"||!["required","optional"].includes(info.client))return
  return info.versions.find(v=>supports("mod",v,profile)&&v.size>0&&v.size<=128*1024*1024)
}
