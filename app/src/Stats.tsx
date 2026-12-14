import {locale,tr} from "./locale"
import {useEffect, useRef, useState} from "react"
import {invoke} from "@tauri-apps/api/core"
import {RefreshCw} from "lucide-react"
import {type Profile, modes, mem, versionText} from "./Profiles"
import type {Budget} from "./Preflight"
import type {Defaults} from "./Preferences"
import {memoryPreview} from "./PerformanceControls"
import {SelectValue} from "./SelectValue"
import {compatibleMod,duration,modArgs,periods,summarize,type GameStats} from "./gameStats"
import {browse,type Project} from "./marketClient"
import {recommended} from "./Mods"
import "./stats.css"

type Props={profiles:Profile[];current?:Profile;locked:boolean;defaults:Defaults;edit:(v:Profile)=>void}
const date=(ms:number)=>new Date(ms).toLocaleString(locale(),{hour12:false,dateStyle:"medium",timeStyle:"short"})
const day=(ms:number)=>new Date(ms).toLocaleDateString(locale(),{month:"numeric",day:"numeric"})
function ProfileFilter({label,profiles,id,choose,all}:{
  label:string;profiles:Profile[];id:string;choose:(id:string)=>void;all?:boolean
}){
  return <label className="target-select"><span>{tr(label)}</span>
    <select value={id} onChange={e=>choose(e.target.value)} aria-label={tr(label)}>
      <SelectValue/>
      {all&&<option value="">{tr("全部实例")}</option>}
      {profiles.map(p=><option key={p.id} value={p.id}>{p.name} {versionText(p)}{p.archived?tr(" 已归档"):""}</option>)}
    </select>
  </label>
}

export function Overview({data,profiles,filter,weekly=false,now=new Date()}:{
  data:GameStats;profiles:Profile[];filter:string;weekly?:boolean;now?:Date
}){
  const {elapsed,launches,failed,last,world}=summarize(data.totals,filter)
  if(!launches)return <p>{tr("还没有已结束的游戏进程。游戏退出后，这里会显示本地统计。")}</p>
  const rows=periods(data.recent,filter,weekly,now)
  const max=Math.max(...rows.map(r=>r.elapsed),1)
  const name=(id:string)=>profiles.find(p=>p.id===id)?.name??tr("原实例不可用")
  return <>
    <dl className="stats-totals">
      <div><dt>{tr("累计进程时长")}</dt><dd>{duration(elapsed)}</dd></div>
      <div><dt>{tr("启动次数")}</dt><dd>{launches}{failed>0&&<small>　{tr("含")} {failed} {tr("次异常退出")}</small>}</dd></div>
      <div><dt>{tr("最近确认游玩")}</dt><dd>{last?date(last):tr("暂无游戏记录")}</dd></div>
    </dl>
    {world&&<p>{tr("最近世界")}　<b>{world.name}</b>　{name(world.id)}　{date(world.at)}</p>}
    <div className="stats-bars" role="list" aria-label={weekly?tr("每周进程时长"):tr("每日进程时长")}>
      {rows.map(r=><div key={r.from} role="listitem">
        <span>{day(r.from)}{weekly&&tr(" 起")}</span>
        <div aria-hidden="true"><i style={{width:(100*r.elapsed/max)+"%"}}/></div>
        <span>{duration(r.elapsed)}</span>
        <span>{r.launches} {tr("次")}{r.failed>0?tr("　异常 ")+r.failed:""}</span>
      </div>)}
    </div>
    <p>{tr("最近")} {weekly?tr("8 周，周一开始"):tr("7 天")}{tr("，按本地时间跨日分摊，启动次数计在启动当日。")}{data.recent.length===4096&&tr("图表只含最近 4096 次记录，累计值不受影响。")}</p>
  </>
}

export function Comparison({data,profiles}:{data:GameStats;profiles:Profile[]}){
  return <div className="stats-compare">
    <h3>{tr("实例对比")}</h3>
    <table>
      <thead><tr><th>{tr("实例")}</th><th>{tr("进程时长")}</th><th>{tr("正常 / 异常")}</th><th>{tr("平均启动准备")}</th></tr></thead>
      <tbody>{profiles.map(p=>{
        const item=data.totals[p.id]
        const normal=item?item.launches-item.failed:0
        return <tr key={p.id}>
          <td>{p.name}{p.archived&&tr("（已归档）")}<small>{versionText(p)}</small></td>
          <td>{item?duration(item.elapsed_ms):"—"}</td>
          <td>{item?normal+" / "+item.failed:"—"}</td>
          <td>{normal?Math.round(item.preparation_ms/normal).toLocaleString()+" ms":"—"}</td>
        </tr>
      })}</tbody>
    </table>
    <p>{tr("平均启动准备只统计正常退出样本，从开始检查到创建进程。版本、模组和系统负载会影响结果，不能据此比较游戏帧率。")}</p>
  </div>
}

function ModAdvice({profile}:{profile:Profile}){
  const [pending,busy]=useState(false)
  const [results,show]=useState<string[]>([])
  const active=useRef(true)
  useEffect(()=>{active.current=true;return ()=>{active.current=false}},[])
  if(profile.loader==="vanilla")return <p>{tr("当前为原版。需要优化模组时，请新建匹配游戏版本和加载器的实例，保留现有实例。")}</p>
  async function lookup(){
    if(pending)return
    busy(true);show([])
    const lines:string[]=[]
    for(const slug of ["sodium","ferrite-core","lithium"]){
      if(!active.current)return
      const [name,project,detail]=recommended[slug]
      try{
        const info=await browse<Project>("resource_project",modArgs(profile,project))
        const version=compatibleMod(profile,project,info)
        lines.push(version?name+" "+version.number+"　"+detail:name+tr("　未找到匹配的客户端正式版"))
      }catch{lines.push(name+tr("　查询失败，暂时无法判断兼容性"))}
    }
    if(active.current){show(lines);busy(false)}
  }
  return <>
    <div className="setting-row">
      <div className="grow"><b>{tr("优化模组")}</b><p>{tr("按游戏版本和加载器向 Modrinth 查询三个项目。请先在资源管理中检查重复项，再核对正式版和必要依赖。")}</p></div>
      <button disabled={pending} onClick={()=>void lookup()}>{pending?tr("查询中…"):tr("查询兼容模组")}</button>
    </div>
    <div role="status">{results.map(line=><p key={line}>{tr(line)}</p>)}</div>
  </>
}

export function Advice({profile,defaults,budget,required}:{
  profile:Profile;defaults:Defaults;budget:Budget|null;required:number|null
}){
  const config=profile.inherit?defaults:profile
  const java=config.java, mismatch=!!java&&!!required&&java!==required
  const preview=memoryPreview(budget,config.mode,config.limit)
  const cap=budget?.[config.mode]
  return <>
    <p className={mismatch?"warn":undefined}>
      {profile.inherit?tr("继承全局设置"):tr("使用独立设置")}　{java?tr("已指定 Java ")+java:tr("Java 自动匹配")}。
      {required?(mismatch?tr("版本不兼容，会阻止启动。请改为自动匹配或指定 Java ")+required+"。":tr("此版本使用 Java ")+required+"。"):tr("暂未取得版本要求。")}
    </p>
    <p className={preview?.heap===null?"warn":undefined}>
      {tr(modes[config.mode])}{tr("模式，初始堆")} {config.xms??256} MiB。
      {!preview?tr("暂时无法读取内存预算。"):preview.heap===null?tr("当前安全预算不足 2 GiB，请关闭其他应用后刷新。"):
        tr("预计堆上限 ")+mem(preview.heap)+tr("，启动时重新检查。")+
        (cap&&config.limit&&config.limit>cap?tr("手动上限高于当前预算，建议改为自动分配。"):
          cap&&config.limit&&config.limit<cap&&profile.loader!=="vanilla"?tr("若遇到堆内存不足，改为自动分配可将当前上限提高到 ")+mem(cap)+"。":
          config.mode==="light"&&budget?.balanced&&budget.balanced>preview.heap&&config.limit===null?
          tr("若遇到堆内存不足，可切换均衡模式，预计上限 ")+mem(budget.balanced)+"。":tr("不建议只为提高帧率增加内存。"))}
    </p>
    <p>{tr("若开启光影后卡顿，可先在游戏内关闭光影对照，再将渲染距离调到 8 区块测试。请保持同一世界和分辨率。")}</p>
    <ModAdvice key={profile.id} profile={profile}/>
  </>
}

export function Stats({profiles,current,defaults,locked,edit}:Props){
  const [data,setData]=useState<GameStats|null>(null)
  const [error,fail]=useState("")
  const [filter,change]=useState("")
  const [weekly,weeks]=useState(false)
  const [revision,refresh]=useState(0)
  const [selected,choose]=useState("")
  const [budget,setBudget]=useState<Budget|null>(null)
  const [java,setJava]=useState<{version:string;major:number}|null>(null)
  const active=profiles.filter(p=>!p.archived)
  const profile=active.find(p=>p.id===(selected||current?.id))??active[0]
  const version=profile?.version
  useEffect(()=>{
    let mounted=true
    fail("");setData(null);setBudget(null)
    invoke<GameStats>("game_stats").then(next=>{if(mounted)setData(next)}).catch(e=>{if(mounted)fail(String(e))})
    invoke<Budget>("memory_budget").then(b=>{if(mounted)setBudget(b)}).catch(()=>{if(mounted)setBudget(null)})
    return ()=>{mounted=false}
  },[revision,locked])
  useEffect(()=>{
    let mounted=true
    setJava(null)
    if(version)invoke<number>("runtime_required",{version}).then(major=>{if(mounted)setJava({version,major})}).catch(()=>{if(mounted)setJava(null)})
    return ()=>{mounted=false}
  },[version,revision])
  return <div className="stats-page">
    <p>{tr("仅记录本机 V0.8 起由启动器观察到退出的游戏进程，包含菜单、加载及异常退出。无法可靠统计世界内时长。最近游玩只采信游戏提供的本次访问记录。")}</p>
    <div className="row stats-tools">
      <ProfileFilter label={tr("统计范围")} profiles={profiles} id={filter} choose={change} all/>
      <div className="segments" role="group" aria-label={tr("统计周期")}>
        <button aria-pressed={!weekly} onClick={()=>weeks(false)}>{tr("每日")}</button>
        <button aria-pressed={weekly} onClick={()=>weeks(true)}>{tr("每周")}</button>
      </div>
      <button onClick={()=>refresh(v=>v+1)} disabled={!data&&!error}><RefreshCw/>{tr("刷新")}</button>
    </div>
    {error?<p role="alert">{tr(error)}</p>:data?<Overview data={data} profiles={profiles} filter={filter} weekly={weekly}/>:<p role="status">{tr("读取中…")}</p>}
    {data&&data.recent.length>0&&<Comparison data={data} profiles={profiles}/>}
    {profile&&<>
      <h3>{tr("性能建议")}</h3>
      <div className="row stats-tools">
        <ProfileFilter label={tr("查看建议")} profiles={active} id={profile.id} choose={choose}/>
        <button disabled={locked} onClick={()=>edit(profile)}>{tr("编辑实例")}</button>
      </div>
      <Advice profile={profile} defaults={defaults} budget={budget} required={java&&java.version===version?java.major:null}/>
    </>}
  </div>
}
