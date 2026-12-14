import {tr} from "./locale"
import {useAppearance,setAppearance} from "./locale"
import {Moon,Sun} from "lucide-react"
import {Stats} from "./Stats"
import type {HelpPage} from "./Help"
import logo from "./redtick.svg"
import {Trash2} from "lucide-react"
import { useEffect, useRef, useState, type ReactNode } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ArchiveRestore, ArrowLeft, Download, FolderOpen, RotateCcw, Settings2, ShieldCheck, Upload } from "lucide-react"
import { version } from "../package.json"
import { type Profile, modes, mem, loaders, XmsChoice } from "./Profiles"
import { MemoryControl, WindowControl } from "./PerformanceControls"
import { Settings } from "./Settings"
import { SelectValue } from "./SelectValue"
import { Worlds } from "./Worlds"
import { Diagnostics } from "./Online"
import { type Budget, CheckButton, History, Result, useProbe } from "./Preflight"
import { Modal } from "./Tasks"

import {JavaChoice,JavaManager} from "./JavaRuntime"
export type Defaults=Pick<Profile,"java"|"xms"|"mode"|"limit"|"window"|"fullscreen">&{parallelism:number;retries:number;compact:boolean;animation:boolean;skin:boolean;direct:boolean;notifications:boolean}
export const defaults:Defaults={mode:"balanced",limit:null,window:null,fullscreen:false,parallelism:6,retries:2,compact:false,animation:true,skin:true,direct:false,notifications:true}
export const sections={general:"常规",game:"游戏与性能",network:"下载与网络",data:"数据与资源管理",about:"关于与帮助",stats:"游戏统计"}
export type Section=keyof typeof sections
export function effective(profile:Profile,prefs:Defaults){
  return profile.inherit?{...profile,java:prefs.java,xms:prefs.xms,mode:prefs.mode,limit:prefs.limit,window:prefs.window,fullscreen:prefs.fullscreen??false}:profile
}
export function usePreferences(){
  const [value,update]=useState(defaults),[busy,lock]=useState(true),[error,fail]=useState("")
  const pending=useRef(false),loaded=useRef(false)
  async function write(next?:Defaults){
    // Never persist a patch built from placeholders after a failed read.
    if(pending.current||(next&&!loaded.current))return false
    pending.current=true
    lock(true);fail("")
    try{
      update(await invoke<Defaults>("preferences",{value:next??null}))
      loaded.current=true
      return true
    }
    catch(e){fail(String(e));return false}
    finally{pending.current=false;lock(!loaded.current)}
  }
  useEffect(()=>{void write()},[])
  return {value,busy,error,write,patch:(fields:Partial<Defaults>)=>write({...value,...fields})}
}
function SettingRow({title,detail,children}:{title:string;detail?:string;children:ReactNode}){
  return <div className="setting-row"><div className="grow">
    <b>{title}</b>{detail&&<p>{detail}</p>}
  </div>{children}</div>
}
type CacheInfo={bytes:number;count:number;removable:number;ticket:string}
function cacheSize(n:number){return n<1024?n+" B":n<1048576?(n/1024).toFixed(1)+" KiB":(n/1048576).toFixed(1)+" MiB"}
function DownloadCache(){
  const [value,set]=useState<CacheInfo>(),[busy,wait]=useState(false),[confirm,ask]=useState(false),[error,fail]=useState("")
  async function check(ticket?:string){
    wait(true);fail("");ask(false)
    try{set(await invoke<CacheInfo>("download_cache",{confirm:ticket??null}))}
    catch(e){set(undefined);fail(String(e))}
    finally{wait(false)}
  }
  return <>
    <SettingRow title={tr("社区下载缓存")} detail={value?
      tr("可识别占用 ")+cacheSize(value.bytes)+tr("，已校验可清理 ")+cacheSize(value.removable)+tr("。保留不明、损坏或占用中的文件。"):
      tr("复用已校验的下载副本，最多 512 MiB。按需检查，不包含实例、存档及皮肤。")}>
      <div className="actions">
        <button disabled={busy} onClick={()=>check()}>{busy?tr("检查中…"):tr("检查缓存")}</button>
        {!!value?.count&&<button disabled={busy} onClick={()=>ask(true)}>{tr("清理缓存")}</button>}
      </div>
    </SettingRow>
    {error&&<p role="alert">{tr(error)}</p>}
    {confirm&&value&&<Modal title={tr("清理社区下载缓存")} close={()=>ask(false)}>
      <p>{tr("只删除")} {value.count} {tr("份校验通过的缓存，共")} {cacheSize(value.removable)}{tr("。已安装的文件不会改变，今后安装时可能需要重新下载。")}</p>
      <div className="actions end"><button autoFocus onClick={()=>ask(false)}>{tr("取消")}</button><button className="danger" onClick={()=>check(value.ticket)}><Trash2/>{tr("确认清理")}</button></div>
    </Modal>}
  </>
}
function Switch({label,value,set,disabled}:{label:string;value:boolean;set:()=>void;disabled?:boolean}){
  return <button role="switch" className="switch" aria-label={tr(label)} aria-checked={value} disabled={disabled} onClick={set}><i/></button>
}
type MirrorReport={enabled:boolean;requests:number;verified:number;last:string|null}
function AssetMirror({locked}:{locked:boolean}){
  const [state,set]=useState<MirrorReport>()
  const [busy,wait]=useState(false)
  const [error,fail]=useState("")
  async function refresh(enabled:boolean|null){
    wait(true);fail("")
    try{set(await invoke<MirrorReport>("asset_mirror",{enabled}))}
    catch(e){fail(String(e))}
    finally{wait(false)}
  }
  useEffect(()=>{void refresh(null)},[locked])
  return <>
    <SettingRow title={tr("BMCLAPI 备用源（仅本次运行）")}
      detail={tr("默认关闭。Mojang 下载失败后，仅向 bmclapi2.bangbang93.com 请求游戏资源对象。对方可见网络地址和资源摘要。拒绝跳转，按官方大小和 SHA-1 校验。")}>
      <Switch label={tr("BMCLAPI 备用源")} value={state?.enabled??false} disabled={locked||busy||!state} set={()=>void refresh(!state?.enabled)}/>
    </SettingRow>
    {state&&state.requests>0&&<p role="status">{tr("本次 BMCLAPI 请求")} {state.requests} {tr("次，已校验")} {state.verified} {tr("份。最近请求的 SHA-1")}　{state.last}</p>}
    {error&&<p role="alert">{tr(error)} <button disabled={busy} onClick={()=>void refresh(null)}>{tr("重试")}</button></p>}
  </>
}
export function TargetSelect({label,profiles,id,choose}:{label:string;profiles:Profile[];id:string;choose:(id:string)=>void}){
  return <label className="target-select"><span>{tr(label)}</span><select aria-label={tr(label)} value={id} onChange={e=>choose(e.target.value)}>
    <SelectValue/>
    {profiles.map(v=><option key={v.id} value={v.id}>{v.name} {v.version} {tr(loaders[v.loader])}</option>)}
  </select></label>
}

const areas={worlds:"存档与备份",files:"实例与启动器"}
const windowLabel=(p:Pick<Profile,"window"|"fullscreen">)=>p.fullscreen?tr("全屏"):p.window?.join(" × ")||tr("默认窗口")

type Props={help:(page:HelpPage)=>void;section:Section;settings:ReturnType<typeof usePreferences>;profiles:Profile[];current?:Profile;target?:Profile;
 openManager?:(v:Profile)=>void;backLabel?:string;
 choose:(id:string)=>void;edit:(v:Profile)=>void;archive:(v:Profile)=>void;locked:boolean;minimize:boolean;toggle:()=>void;
 downloads:()=>void;repair:(p:Profile)=>void;clearCache:()=>void;back?:()=>void}
export function Preferences({help,section,settings,profiles,current,target,choose,edit,archive,locked,minimize,toggle,downloads,repair,clearCache,openManager,back,backLabel=tr("返回启动页")}:Props){
  const {value:p,busy,patch}=settings
  const appearance=useAppearance()
  const [status,report]=useState(""),[error,fail]=useState("")
  const [budget,setBudget]=useState<Budget|null>(null),[java,setJava]=useState<string[]|null>(null)
  const [checking,check]=useState(false)
  const [imported,preview]=useState<Defaults|null>(null)
  const [area,changeArea]=useState<keyof typeof areas>("worlds")
  const [layout,showLayout]=useState("legacy"), [pending,working]=useState(false)
  useEffect(()=>{
    if(section!=="data"||area!=="files")return
    let mounted=true
    invoke<string>("data_mode").then(mode=>{if(mounted)showLayout(mode)}).catch(e=>{if(mounted)fail(String(e))})
    return ()=>{mounted=false}
  },[section,area])
  async function systemAction(command:"export_diagnostics"|"switch_data_root"){
    if(pending)return
    working(true);fail("");report("")
    try{
      await invoke(command)
      report(command==="export_diagnostics"?tr("已导出本次运行的脱敏诊断摘要。"):tr("下次打开启动器时切换目录，原有数据已保留。"))
    }catch(e){fail(String(e))}
    finally{working(false)}
  }
  const probe=useProbe()
  useEffect(()=>{if(section!=="data")changeArea("worlds")},[section])
  const items=profiles.filter(v=>!v.archived)
  const chosen=items.find(v=>v.id===(target??current)?.id)
  const applied=chosen&&effective(chosen,p)
  const heap=applied&&budget?.[applied.mode]
  useEffect(()=>{report("");fail("");probe.clear()},[section,chosen?.id])
  function memory(){
    fail("")
    invoke<Budget>("memory_budget").then(setBudget).catch(e=>fail(String(e)))
  }
  function inspect(){
    memory();check(true);setJava(null)
    invoke<{version:string;source:string}[]>("inspect_java")
      .then(rows=>setJava(rows.map(j=>j.version+" "+j.source)))
      .catch(e=>fail(String(e))).finally(()=>check(false))
  }
  useEffect(()=>{if(section==="game")memory()},[section])
  const open=(kind:string)=>invoke("open_location",{kind}).catch(e=>fail(String(e)))
  const flag=(key:"notifications"|"direct",label:string)=><Switch label={tr(label)} value={p[key]} disabled={busy} set={()=>patch({[key]:!p[key]})}/>
  const reset=(v:Partial<Defaults>)=><div className="reset-line"><button disabled={busy} onClick={()=>patch(v)}><RotateCcw/>{tr("恢复默认值")}</button></div>
  const select=chosen&&<TargetSelect label={section==="data"?tr("管理实例"):tr("当前实例")} profiles={items} id={chosen.id} choose={choose}/>
  async function transfer(importing:boolean){
    report("");fail("")
    try{
      const next=await invoke<Defaults|null>("transfer_preferences",{importing})
      if(importing)preview(next);else if(next)report(tr("已导出默认设置并打开导出目录。"))
    }catch(e){fail(String(e))}
  }
  return <section className="prefs">
    <div className="row page-title">{back&&<button onClick={back} className="ghost square" aria-label={tr(backLabel)} title={tr(backLabel)}><ArrowLeft/></button>}
      <h1 className="grow">{tr(sections[section])}</h1></div>
    {error&&<p role="alert">{tr(error)}</p>}{status&&<p role="status">{tr(status)}</p>}
    {section==="stats"&&<Stats defaults={p} profiles={profiles} current={current} locked={locked||busy} edit={edit}/>}
    {section==="general"&&<>
      <SettingRow title={tr("界面语言")}>
        <select className="language-choice" aria-label={tr("界面语言")} value={appearance.language}
          onChange={e=>setAppearance({language:e.target.value==="en"?"en":"zh-CN"})}>
          <SelectValue/><option lang="zh-CN" value="zh-CN">简体中文</option><option lang="en" value="en">English</option>
        </select>
      </SettingRow>
      <SettingRow title={tr("外观")}>
        <div className="theme-choice" role="group" aria-label={tr("外观")}>
          <button aria-pressed={appearance.theme==="light"} onClick={()=>setAppearance({theme:"light"})}><Sun/>{tr("浅色")}</button>
          <button aria-pressed={appearance.theme==="dark"} onClick={()=>setAppearance({theme:"dark"})}><Moon/>{tr("深色")}</button>
        </div>
      </SettingRow>
      {appearance.unsaved&&<p role="alert">{tr("无法保存外观和语言，本次切换仍然生效。")}</p>}
      <SettingRow title={tr("启动后直达所选目标")} detail={tr("跳过主菜单，直接进入所选存档或服务器。连接服务器需要正版登录。")}>{flag("direct","直达偏好")}</SettingRow>
      <SettingRow title={tr("游戏启动后最小化")} detail={tr("退出游戏后自动恢复窗口。请在游戏中保存并退出。")}><Switch label={tr("游戏启动后最小化")} value={minimize} set={toggle}/></SettingRow>
      <SettingRow title={tr("任务完成提示")}>{flag("notifications","任务完成提示")}</SettingRow>
    </>}
    {section==="game"&&<>
      <h3>{tr("全局默认值")}</h3>
      <SettingRow title={tr("性能模式")} detail={p.mode==="balanced"?tr("为游戏预留更多内存。"):tr("降低内存上限，减少动画和后台刷新。")}>
        <select disabled={busy} aria-label={tr("性能模式")} value={p.mode} onChange={e=>patch({mode:e.target.value as Profile["mode"]})}><option value="balanced">{tr("均衡")}</option><option value="light">{tr("轻量")}</option></select>
      </SettingRow>
      <SettingRow title={tr("JVM 初始内存")} detail={tr("默认 256 MiB，不能超过内存上限。")}>
        <XmsChoice value={p.xms} disabled={busy} onChange={xms=>patch({xms})}/>
      </SettingRow>
      <MemoryControl value={p.limit} mode={p.mode} budget={budget} disabled={busy} onChange={limit=>patch({limit})}/>
      <WindowControl window={p.window} fullscreen={p.fullscreen} disabled={busy} onChange={patch}/>
      <SettingRow title={tr("独立 Java")} detail={tr("根据游戏版本自动匹配。")}>
        <JavaChoice disabled={busy||locked} value={p.java} onChange={java=>patch({java})}/>
      </SettingRow>
      <JavaManager disabled={locked}/>
      <details><summary>{tr("本机 Java 检测")}</summary>
        <div className="row"><p className="grow">{tr("仅读取版本，不会运行或切换 Java。")}</p>
          <button disabled={checking} onClick={inspect}>{checking?tr("检测中…"):java?tr("重新检测"):tr("检测 Java")}</button></div>
        {java?.map((line,i)=><p key={i}>{line}</p>)}
        {java?.length===0&&<p role="status">{tr("未检测到可识别的 Java。")}</p>}
      </details>
      {reset({java:null,xms:null,mode:"balanced",limit:null,window:null,fullscreen:false})}
      {chosen&&applied&&<><h3>{tr("实例设置")}</h3>{select}
        <SettingRow title={chosen.inherit?tr("继承全局设置"):tr("独立设置")} detail={[applied.java?"Java "+applied.java:tr("Java 自动"),tr(modes[applied.mode]),tr("初始 ")+(applied.xms??256)+" MiB",heap?tr("上限 ")+mem(Math.min(heap,applied.limit||Infinity)):tr("暂未取得内存预算"),windowLabel(applied)].join("　")}>
          <button disabled={locked} onClick={()=>edit(chosen)}><Settings2/>{tr("编辑实例")}</button>
        </SettingRow>
        <Settings key={chosen.id} profile={chosen}/>
        <SettingRow title={tr("启动检查")} detail={tr("检查 Java 和依赖，不启动游戏。")}><CheckButton busy={probe.busy} disabled={locked} run={()=>void probe.run(chosen)}/></SettingRow>
        <Diagnostics key={"report-"+chosen.id} profile={chosen} locked={locked||probe.busy}
          actions={{repair:()=>repair(chosen),settings:()=>edit(chosen),
            mods:openManager?()=>openManager(chosen):undefined,check:()=>void probe.run(chosen)}}/>
        {probe.last?.id===chosen.id&&<Result report={probe.last.report}/>} {probe.error&&<p role="alert">{tr(probe.error)}</p>}</>}
    </>}
    {section==="network"&&<>
      <SettingRow title={tr("下载任务")} detail={tr("查看进度或继续未完成的任务。")}><button onClick={downloads}><Download/>{tr("查看任务")}</button></SettingRow>
      <SettingRow title={tr("校验与修复")} detail={chosen?tr("检查游戏文件和 Java，按需补齐缺失文件。"):tr("请先在资源页下载游戏并创建实例。")}><button disabled={locked||!chosen} onClick={()=>chosen&&repair(chosen)}><ShieldCheck/>{tr("校验与修复")}</button></SettingRow>
      <SettingRow title={tr("资源目录")}><button onClick={()=>open("cache")}><FolderOpen/>{tr("打开目录")}</button></SettingRow>
      <DownloadCache/>
      <SettingRow title={tr("并发下载数")} detail={tr("网络不稳定时可调低。")}>
        <select aria-label={tr("并发下载数")} disabled={busy} value={p.parallelism} onChange={e=>patch({parallelism:Number(e.target.value)})}>{[1,2,3,4,5,6].map(n=><option key={n}>{n}</option>)}</select></SettingRow>
      <SettingRow title={tr("失败重试次数")} detail={tr("设为 0 关闭自动重试。")}><select aria-label={tr("重试次数")} disabled={busy} value={p.retries} onChange={e=>patch({retries:Number(e.target.value)})}>{[0,1,2,3,4].map(n=><option key={n}>{n}</option>)}</select></SettingRow>
      {reset({parallelism:6,retries:2})}
      <AssetMirror locked={locked}/>
    </>}
    {section==="data"&&<>
      <div className="segments data-tabs" role="group" aria-label={tr("数据类别")}>
        {(Object.keys(areas) as (keyof typeof areas)[]).map(k=><button key={k} aria-pressed={area===k}
          onClick={()=>{changeArea(k);report("");fail("")}}>{tr(areas[k])}</button>)}
      </div>
      {area!=="files"&&(chosen?select:<p>{tr("还没有可管理的实例，请先从资源页下载游戏。")}</p>)}
      {area==="worlds"&&chosen&&<>
        <Worlds key={chosen.id} profile={chosen} locked={locked}/>
        <SettingRow title={tr("恢复中断安装")} detail={tr("仅在资源安装中断时使用，确认后将本实例的资源恢复到安装前的启用状态。")}>
          <button disabled={locked||pending} onClick={async()=>{
            working(true);fail("");report("")
            try{await invoke("recover_install",{id:chosen.id});report("已恢复资源状态，请重新打开资源管理核对。")}
            catch(e){fail(String(e))}finally{working(false)}
          }}>{tr("检查并恢复")}</button>
        </SettingRow>
      </>}
      {area==="files"&&<><h3>{tr("实例与归档")}</h3>
      <SettingRow title={tr("启动器目录")} detail={tr("程序和使用说明所在的文件夹。")}><button onClick={()=>open("launcher")}><FolderOpen/>{tr("打开目录")}</button></SettingRow>
      <SettingRow title={tr("游戏根目录")} detail={tr("独立的游戏资源、配置和实例。")}><button onClick={()=>open("game")}><FolderOpen/>{tr("打开目录")}</button></SettingRow>
      {layout!=="legacy"&&<SettingRow title={tr("独立数据位置")} detail={tr("下次重启生效。切换 Java、实例和设置，不复制或删除文件。")}>
        <button disabled={locked||pending} onClick={()=>systemAction("switch_data_root")}>{layout==="custom"?tr("切回默认位置"):layout==="linked"?tr("切回自定义位置"):tr("选择空文件夹")}</button>
      </SettingRow>}
      {chosen&&openManager&&<SettingRow title={tr("已装资源")} detail={tr("到资源页管理「")+chosen.name+tr("」的模组、光影和资源包。")}><button onClick={()=>openManager(chosen)}>{tr("前往资源管理")}</button></SettingRow>}
      <SettingRow title={tr("独立实例目录")} detail={tr("从列表移除只会归档，恢复后可以继续使用原来的文件。")}><button onClick={()=>open("profiles")}><FolderOpen/>{tr("打开目录")}</button></SettingRow>
      {profiles.filter(v=>v.archived).map(v=><SettingRow key={v.id} title={v.name} detail={v.version+" "+tr(loaders[v.loader])}><button disabled={locked} onClick={()=>archive(v)}><ArchiveRestore/>{tr("恢复")}</button></SettingRow>)}
      <h3>{tr("启动器数据")}</h3>
      <SettingRow title={tr("导入与导出设置")} detail={tr("仅包含启动器偏好，不包含账号、游戏文件或收藏。")}>
        <button onClick={()=>transfer(true)}><Upload/>{tr("导入")}</button><button onClick={()=>transfer(false)}><Download/>{tr("导出")}</button></SettingRow>
      <SettingRow title={tr("临时列表缓存")} detail={tr("清理存档缩略图和服务器检测结果，保留存档与下载文件。")}>
        <button onClick={()=>{clearCache();report("临时列表缓存已清空。")}}>{tr("清理缓存")}</button></SettingRow></>}
    </>}
    {section==="about"&&<>
      <div className="about-name row"><img alt="" src={logo}/><div><h2>RedTick Launcher</h2>
        <p>{version}　Windows x64</p></div></div>
      <p>{tr("非 Minecraft 官方产品，未经 Mojang 或 Microsoft 批准或认可。")}</p>
      <div className="actions about-links">
        <button onClick={()=>help("start")} aria-keyshortcuts="F1">{tr("使用帮助　F1")}</button>
        <button onClick={()=>help("privacy")}>{tr("隐私说明")}</button>
        <button onClick={()=>help("feedback")}>{tr("问题反馈")}</button>
        <button onClick={()=>open("docs")}><FolderOpen/>{tr("许可文件夹")}</button>
      </div>
      <SettingRow title={tr("运行日志")} detail={tr("仅记录时间、级别和事件代码。")}><button onClick={()=>open("logs")}><FolderOpen/>{tr("打开日志")}</button></SettingRow>
      <SettingRow title={tr("脱敏诊断摘要")} detail={tr("包含版本、目录模式与本次事件。反馈时请勿提供账号、密钥或完整日志。")}><button disabled={pending} onClick={()=>systemAction("export_diagnostics")}>{tr("导出报告")}</button></SettingRow>
      <h3>{tr("启动检查记录")}</h3><p>{tr("保留最近 12 次检查结果。")}</p>
      <History rows={probe.history}/>
      <small>{tr("感谢龙腾猫跃及 PCL 贡献者公开技术资料。")}</small>
    </>}
    {imported&&<Modal title={tr("导入全局默认设置")} close={()=>preview(null)}><p>{tr("将修改全局设置和继承这些设置的实例，独立配置保持不变。")}</p>
      <p>{imported.java?"Java "+imported.java:tr("自动匹配 Java")}　{tr(modes[imported.mode])}　{imported.limit?mem(imported.limit):tr("自动内存")}　{tr("初始")} {imported.xms??256} MiB　{windowLabel(imported)}</p>
      <p>{tr("并发")} {imported.parallelism}{tr("，重试")} {imported.retries}，{imported.direct?tr("启用"):tr("关闭")}{tr("直达偏好。同步应用文件中的界面和通知选项。")}</p>
      <div className="actions end"><button onClick={()=>preview(null)}>{tr("取消")}</button><button className="primary" disabled={busy} onClick={async()=>{if(await settings.write(imported))preview(null)}}>{tr("确认应用")}</button></div>
    </Modal>}
  </section>
}
