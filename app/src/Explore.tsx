import {tr} from "./locale"
import {useRef,useState,type ComponentProps} from "react"
import {invoke} from "@tauri-apps/api/core"
import {ExternalLink, Search} from "lucide-react"
import {TargetSelect} from "./Preferences"
import {Modal} from "./Tasks"
import {ResourceBrowser} from "./Market"
import {version} from "../package.json"
import {browse,human} from "./marketClient"
import type {Profile} from "./Profiles"
import {projectLink,type Selection} from "./resourceCatalog"
import {channels,label,links,modrinth,releaseStatus,search,sources,type Entry,type Version,type Results,type Source,type Channel,type Receipt,type FileInfo} from "./sourceClient"
import "./explore.css"

type Props=Pick<ComponentProps<typeof ResourceBrowser>,"locked"|"profile"|"onTask"|"create"|"onPack">&{
  profiles:Profile[];choose:(id:string)=>void;open:(topic:"modpack"|"skins"|"schematics")=>void
}
type Slice={page:number;error?:string;data?:Results}
type Query={text:string;results:Partial<Record<Source,Slice>>}
const currentRepo="bamboss1/RedTick-Launcher"
function Files({files}:{files:FileInfo[]}){
  const [page,turn]=useState(0)
  return <details><summary>{tr("文件清单")}　{files.length} {tr("项")}</summary>
    {files.slice(page*20,page*20+20).map((f,i)=><p key={i}>{f.name}　{f.size!=null&&human(f.size)} {f.optional&&tr("可选")}<br/>{f.hash}</p>)}
    {files.length>20&&<Pages page={page} more={(page+1)*20<files.length} turn={turn}/>}
  </details>
}
function Pages({page,more,turn}:{page:number;more:boolean;turn:(n:number)=>void}){
  return <div className="row"><button disabled={!page} onClick={()=>turn(page-1)}>{tr("上一页")}</button>
    <span>{page+1}</span><button disabled={!more} onClick={()=>turn(page+1)}>{tr("下一页")}</button></div>
}
type Actions={source:Source;entry:Entry;profile:Profile|null;busy:boolean;preview:(id:string,version:string)=>void}
function Build({source,entry,profile,busy,preview,v}:Actions&{v:Version}){
  const [manifest,set]=useState<{files:FileInfo[];skipped:number;game?:string;loader?:string}>(),[error,fail]=useState(""),[loading,wait]=useState(false)
  const compatible=profile&&v.games?.includes(profile.version)
  return <div className="ex-build">
    <div className="row"><b>{v.name}</b>{v.preview&&tr("预发布")} {v.date&&new Date(typeof v.date==="number"?v.date*1000:v.date).toLocaleDateString()}
      {(source==="ftb"||source==="technic")&&!manifest&&<button disabled={loading} onClick={()=>{
        fail("");wait(true);invoke<{files:FileInfo[];skipped:number;game?:string;loader?:string}>(source==="technic"?"solder_manifest":"ftb_manifest",{project:entry.id,version:v.id}).then(set).catch(e=>fail(String(e))).finally(()=>wait(false))
      }}>{loading?tr("读取中…"):tr("查看清单")}</button>}
      {source==="smithed"&&(v.deps?.length||v.resources||!v.data?<span>{tr("需要手动配套")}</span>:!compatible?<span>{profile?tr("版本不匹配"):tr("先创建实例")}</span>:
        <button disabled={busy} onClick={()=>preview(entry.id,v.name)}>{tr("下载并核对")}</button>)}
    </div>
    {v.games?.length?<p>Minecraft {v.games.join(" / ")}　{v.loaders?.join(" / ")}</p>:null}
    {!!v.deps?.length&&<p>{tr("依赖")}　{v.deps.join("、")}</p>}{v.resources&&<p>{tr("含配套资源包")}</p>}
    {v.files&&<Files files={v.files}/>}
    {manifest&&<>{manifest.game&&<p>Minecraft {manifest.game}　{manifest.loader}</p>}<Files files={manifest.files}/><p>{source==="ftb"?tr("已排除 ")+manifest.skipped+tr(" 个服务端文件。"):""}{tr("清单仅供核对。")}</p></>}
    {error&&<p role="alert">{tr(error)}</p>}
  </div>
}
function Versions(props:Actions){
  const [page,turn]=useState(0)
  const list=props.entry.versions
  return <>{list.slice(page*8,page*8+8).map((v,i)=><Build key={page+"_"+i} {...props} v={v}/>)}
    {list.length>8&&<Pages page={page} more={(page+1)*8<list.length} turn={turn}/>}
    {!list.length&&<p>{tr("此页没有公开发行记录。")}</p>}</>
}
export function Explore({profile,choose,profiles,open,...props}:Props){
  const [channel,select]=useState<Channel>("all"),[text,input]=useState(""),[state,set]=useState<Query>()
  const [selection,view]=useState<Selection>(),[error,fail]=useState(""),[message,notify]=useState("")
  const [receipt,setReceipt]=useState<Receipt>(),[busy,wait]=useState(false)
  const [provider,scope]=useState("all")
  const [expanded,expand]=useState(""),[slug,edit]=useState("")
  const epoch=useRef(0)
  function reset(){
    epoch.current++;set(undefined);expand("");fail("");notify("")
  }
  async function request(provider:Source,query:string,page:number,seq:number){
    function save(slice:Slice){
      if(seq===epoch.current)set(s=>({text:query,results:{...s?.results,[provider]:slice}}))
    }
    save({page})
    try{save({page,data:await search(provider,query,page,profile)})}catch(e){save({page,error:String(e)})}
  }
  function submit(raw:string){
    if(busy)return
    reset()
    const query=raw.trim()
    const technic=/^https:\/\/(?:www\.technicpack\.net\/modpack|api\.technicpack\.net\/modpack|solder\.technicpack\.net\/api\/modpack)\/([a-zA-Z0-9_-]+)\/?$/.exec(query)
    if(technic&&channel!=="github"){
      select("modpack");scope("technic");input(technic[1]);void request("technic",technic[1],0,epoch.current);return
    }
    if(channel!=="github"){
      const link=projectLink(query)
      if(link){
        const seq=epoch.current
        notify(tr("正在读取 Modrinth 项目…"))
        void browse<Selection>("resource_resolve",link).then(item=>{if(seq===epoch.current)view(item)})
          .catch(e=>{if(seq===epoch.current)fail(String(e))}).finally(()=>{if(seq===epoch.current)notify("")})
        return
      }
    }
    if(channel!=="github"&&(/[:/\\?#@]/.test(query)||query.length>80)){fail(tr("只需输入资源名称。仓库地址请切到 GitHub。"));return}
    for(const source of active)void request(source,query,0,epoch.current)
  }
  async function preview(project:string,version:string){
    if(!profile||busy)return
    fail("");notify("");wait(true)
    try{setReceipt(await invoke<Receipt>("preview_smithed",{id:profile.id,project,version}))}
    catch(e){fail(String(e))}finally{wait(false)}
  }
  async function finish(confirm:boolean){
    if(!receipt||busy)return
    wait(true);fail("")
    try{
      await invoke("download_smithed",{ticket:receipt.ticket,confirm})
      if(confirm)notify(tr("已保存到 ")+receipt.target+tr(" 的数据包库。可在资源管理中应用到新的世界副本。"))
    }catch(e){fail(String(e))}finally{setReceipt(undefined);wait(false)}
  }
  function site(key:string,id=""){
    fail("");void invoke("source_site",{key,id}).catch(e=>fail(String(e)))
  }
  const active=sources(channel).filter(s=>provider==="all"||(modrinth(s)?"modrinth":s)===provider)
  if(selection)return <ResourceBrowser {...props} initial={selection} kind={selection.kind} profile={selection.kind==="modpack"?null:profile} installed={false} onBack={()=>view(undefined)}/>
  return <section className="rt-install ex">
    <div className="row page-title"><h1 className="grow">{tr("多源搜索")}</h1>
      {channel!=="sites"&&channel!=="github"&&channel!=="modpack"&&(profile?<TargetSelect label={tr("安装到")} profiles={profiles} id={profile.id} choose={id=>{reset();choose(id)}}/>:<button onClick={props.create}>{tr("创建实例")}</button>)}
    </div>
    <div className="rt-install-loaders row">{(Object.keys(channels) as Channel[]).map(c=>
      <button key={c} disabled={busy} aria-pressed={channel===c} onClick={()=>{reset();scope("all");select(c);if(c==="github"||channel==="github")input("")}}>{tr(channels[c])}</button>)}</div>
    {channel==="sites"?<>
      <p>{tr("在浏览器中查看原站。请按作者许可获取文件，手动导入支持的格式。")}</p>
      <div className="row"><button onClick={()=>open("skins")}>{tr("导入皮肤")}</button>
        <button onClick={()=>open("schematics")}>{tr("导入投影")}</button><button onClick={()=>open("modpack")}>{tr("导入整合包")}</button></div>
      {links.map(([title,...items])=><section className="ex-source" key={title}><h3>{title}</h3><div className="row">{items.map(([k,name])=>
        <button className="ghost" key={k} onClick={()=>site(k)}>{tr(name)}<ExternalLink/></button>)}</div></section>)}
      <form className="row" onSubmit={e=>{e.preventDefault();site("technic",slug.trim().replace(/^https:\/\/www\.technicpack\.net\/modpack\//,"").replace(/\/$/,""))}}>
        <input aria-label={tr("Technic 项目标识")} value={slug} maxLength={150} onChange={e=>edit(e.target.value)} placeholder={tr("Technic 项目链接或标识")}/>
        <button disabled={!slug.trim()}>{tr("打开 Technic")}<ExternalLink/></button></form>
    </>:<>
      <form className="row" onSubmit={e=>{e.preventDefault();submit(text)}}>
        {sources(channel).length>2&&<select aria-label={tr("来源")} value={provider} disabled={busy} onChange={e=>{reset();scope(e.target.value)}}>
          <option value="all">{tr("全部平台")}</option><option value="modrinth">Modrinth</option>
          {sources(channel).filter(s=>!modrinth(s)&&s!=="curseforge").map(s=><option value={s} key={s}>{label(s)}</option>)}
        </select>}
        <input className="grow" type="search" value={text} maxLength={160} aria-label={tr("多源搜索关键词")}
          placeholder={channel==="github"?tr("项目链接或 作者/仓库"):tr("资源名称或 Modrinth 链接")} onChange={e=>input(e.target.value)}/>
        <button className="primary" disabled={busy||channel==="github"&&!text.trim()}><Search/>{tr("搜索")}</button>
        {channel==="github"&&<button type="button" onClick={()=>{input(currentRepo);submit(currentRepo)}}>{tr("查看 RedTick 发行记录")}</button>}
      </form>
      <p>{channel==="github"?tr("仅查看公开发行记录和文件摘要。未核验签名的文件不会自动安装。"):tr("搜索时将关键词发送到 ")+[...new Set(active.filter(s=>s!=="curseforge").map(s=>modrinth(s)?"Modrinth":label(s)))].join("、")+tr("。整合包单独创建实例。CurseForge 等待授权。")}</p>
    </>}
    <div className="ex-feedback" role="status">{busy?tr("正在核对数据包，请稍候…"):tr(message)}</div>
    {error&&<p role="alert">{tr(error)}</p>}
    {state&&active.map(source=>{
      const block=state.results[source]
      if(!block)return null
      const {data,page}=block
      const turn=(n:number)=>{expand("");void request(source,state.text,n,epoch.current)}
      return <section className="ex-source" key={source}>
        <div className="row"><h3 className="grow">{label(source)}</h3>
          {data&&(data.more||page>0)&&<Pages page={page} more={data.more&&page<(modrinth(source)?99:199)} turn={turn}/>}
        </div>
        {block.error?<div className="row"><p className="grow">{tr(block.error)}</p>{source!=="curseforge"&&<button onClick={()=>turn(page)}>{tr("重试")}</button>}</div>:
          !data?<p>{tr("查询中…")}</p>:!data.rows.length?<p>{tr("本页没有匹配的公开资源。")}</p>:null}
        {!!data?.missed&&<p>{tr("本页有")} {data.missed} {tr("个项目暂时无法读取。")}</p>}
        {data?.rows.map(entry=>{
          const key=source+"/"+entry.id,shown=expanded===key
          return <div className="ex-entry" key={key}>
            <button className="ghost" aria-expanded={modrinth(source)?undefined:shown} onClick={()=>modrinth(source)?view({kind:source,id:entry.id,author:entry.author}):expand(shown?"":key)}>
              <b className="grow">{entry.title||entry.id}</b><span>{entry.author}</span>{modrinth(source)?tr("详情"):shown?tr("收起"):tr("查看版本")}</button>
            {source==="github"&&entry.id.toLowerCase()===currentRepo.toLowerCase()&&<p>{tr("当前")} {version}　{releaseStatus(version,entry.versions)}</p>}
            {shown?<><p>{tr(entry.note)}</p><button onClick={()=>site(source,entry.id)}>{tr("前往原站")}<ExternalLink/></button>
              <Versions source={source} entry={entry} profile={profile} busy={busy||props.locked} preview={preview}/></>:
              entry.note&&<p title={tr(entry.note)}>{tr(entry.note)}</p>}
          </div>
        })}
      </section>
    })}
    {receipt&&<Modal title={tr("保存 Smithed 数据包")} close={()=>void finish(false)}>
      <p>{receipt.title}　{receipt.version}　{human(receipt.size)}</p>
      <p>{tr("保存到")} {receipt.target}　Minecraft {receipt.game}{tr("。不会修改已有世界。")}</p>
      <p>{tr("以下 SHA-512 由本机计算，来源没有提供独立摘要。数据包可包含游戏指令，请确认信任作者。")}</p>
      <code>{receipt.hash}</code><div className="row"><button disabled={busy} onClick={()=>void finish(false)}>{tr("取消")}</button>
        <button className="primary" disabled={busy||props.locked} onClick={()=>void finish(true)}>{tr("确认保存")}</button></div>
    </Modal>}
  </section>
}
