import {latestLabel,tr} from "./locale"
import {useEffect,useMemo,useState} from "react"
import {invoke} from "@tauri-apps/api/core"
import {ArrowLeft, ChevronRight, RefreshCw, Search} from "lucide-react"
import type {Version} from "./Versions"
import {type Profile, loaders} from "./Profiles"
import {SelectValue} from "./SelectValue"
import {category, VersionGroups} from "./VersionGroups"
export {category} from "./VersionGroups"

type Listing={id:string;type:string;releaseTime:string;sha1:string;installable:boolean}
function unavailable(game:Listing,local:Version[]){
  if(local.some(v=>v.id===game.id))return tr("官方文件与本地校验记录不一致，暂不安装。")
  if(game.type==="old_alpha"||game.type==="old_beta")return tr("早期 Alpha 和 Beta 需要旧式启动流程，目前仅提供资料。")
  if(game.releaseTime.slice(0,10)<"2013-12-05")return tr("这版使用旧式资源目录或启动参数，目前仅提供资料。")
  return tr("此版本尚未完成安装配置校验，仅提供资料。")
}
type Index={latest:{release:string;snapshot:string};versions:Listing[]}
type Detail={client:number|null;client_sha1:string|null;reachable:boolean|null;libraries:number|null;assets:string|null;logging:boolean;
  java:number|null;runtime:string|null;installable:boolean}
type Builds={versions:string[];recommended:string|null;latest:string|null;profile_libraries:number|null}
type Loader=Profile["loader"]
type Create=(id:string,loader?:Loader)=>void
type Props={local:Version[];locked:boolean;create:Create;close:()=>void}
const loaderSources={fabric:"Fabric",forge:"Forge",neoforge:"NeoForge",quilt:"Quilt",legacy_fabric:"Legacy Fabric",ornithe:"Ornithe Fabric"}
const runtimes={mojang:"Mojang",temurin:"Eclipse Temurin",zulu:"Azul Zulu CA",foojay:"Foojay Disco",liberica:"BellSoft Liberica"}
type Query<T>={data?:T;pending?:boolean;error?:string}

export function matchBuild(info:Version|undefined,source:string,build:string):Loader|undefined{
  // Only exact, locally reviewed pairs are eligible for the existing installer.
  const label=loaderSources[source as keyof typeof loaderSources]
  return info?.loaders?.find(key=>loaders[key]===label+" "+build)
}

function SourceLookup({game,major,ready,locked,create}:{game:Listing;major?:number;ready?:Version;locked:boolean;create:Create}){
  const java=major!==undefined
  const sources=java?runtimes:loaderSources
  const [source,pick]=useState(java?"mojang":"fabric")
  const [queries,set]=useState<Record<string,Query<Builds>>>({})
  const [selected,select]=useState("")
  const [profiles,show]=useState<Record<string,Query<Builds>>>({})
  const result=queries[source], data=result?.data
  const options=data?.versions??[]
  const preferred=options.find(v=>matchBuild(ready,source,v))
  const version=options.includes(selected)?selected:preferred??data?.recommended??data?.latest??options[0]??""
  const install=matchBuild(ready,source,version)
  const record={version:game.id,sha1:game.sha1}
  async function load(){
    if(result?.pending)return
    set(old=>({...old,[source]:{pending:true}}))
    try{
      const response=java?
        {versions:await invoke<string[]>("java_catalogue",{major,provider:source}),latest:null,recommended:null,profile_libraries:null}:
        await invoke<Builds>("loader_catalogue",{...record,provider:source,build:null})
      set(old=>({...old,[source]:{data:response}}))
    }catch(e){set(old=>({...old,[source]:{error:String(e)}}))}
  }
  async function profile(){
    show(old=>({...old,[version]:{pending:true}}))
    try{
      const value=await invoke<Builds>("loader_catalogue",{...record,provider:"fabric",build:version})
      show(old=>({...old,[version]:{data:value}}))
    }catch(e){show(old=>({...old,[version]:{error:String(e)}}))}
  }
  const current=profiles[version]
  const label=java?tr("Java 来源"):tr("加载器来源")
  return <section className="catalogue-lookup">
    <div className="row">
      <h3 className="grow">{java?"Java "+major+tr(" 运行环境"):tr("加载器版本")}</h3>
      <select aria-label={tr(label)} value={source} onChange={e=>{pick(e.target.value);select("")}}><SelectValue/>
        {Object.entries(sources).map(([id,title])=><option key={id} value={id}>{title}</option>)}</select>
      <button disabled={result?.pending} onClick={()=>void load()}>{result?.pending?tr("查询中…"):result?.error?tr("重试"):data?tr("重新查询"):tr("查询")}</button>
    </div>
    {result?.error&&<p role="alert">{tr(result.error)}</p>}
    {data&&(!options.length?<p role="status">{tr("该来源没有返回匹配的")}{java?tr(" Windows x64 运行环境"):tr("加载器版本")}。</p>:
      <><div className="row">
        <select className="grow" aria-label={java?tr("运行环境清单"):tr("加载器构建")} value={version} onChange={e=>select(e.target.value)}><SelectValue/>
          {options.map(v=><option key={v} value={v}>{v}{v===data.recommended?tr("　推荐"):""}{v===data.latest?tr("　最新"):""}{matchBuild(ready,source,v)?tr("　可安装"):""}</option>)}
        </select>
        <small>{tr("共")} {options.length} {tr("项")}</small>
        {install&&<button className="primary" disabled={locked} onClick={()=>create(game.id,install)}>{tr("安装")} {tr(loaders[install])}</button>}
        {source==="fabric"&&<button disabled={current?.pending} onClick={()=>void profile()}>{current?.pending?tr("读取中…"):tr("核对配置")}</button>}
      </div>
      {source==="fabric"&&current?.error&&<p role="alert">{tr(current.error)}</p>}
      {source==="fabric"&&current?.data&&<p role="status">{tr("Fabric 配置对应")} {game.id}{tr("，声明")} {current.data.profile_libraries} {tr("个依赖库。")}</p>}
      {!java&&!install&&<p>{tr("所选版本来自上游目录，尚未适配安装。仅在已核对的组合上提供安装按钮。")}</p>}
      </>)}
    {java&&<p>{tr("仅查询 Windows x64 元数据。游戏安装时使用经过校验的独立 Temurin，查询不会更改运行环境。")}</p>}
  </section>
}

function Details({game,local,locked,create,close}:Props&{game:Listing}){
  const [query,set]=useState<Query<Detail>>({})
  const [attempt,retry]=useState(0)
  const [head,check]=useState<Query<Detail>>({})
  async function probe(){
    check({pending:true})
    try{
      const data=await invoke<Detail>("official_version_detail",{version:game.id,sha1:game.sha1,probe:true})
      check({data})
    }catch(e){check({error:String(e)})}
  }
  useEffect(()=>{
    let live=true
    invoke<Detail>("official_version_detail",{version:game.id,sha1:game.sha1})
      .then(data=>{if(live)set({data})},e=>{if(live)set({error:String(e)})})
    return ()=>{live=false}
  },[game,attempt])
  const detail=query.data
  const info=detail?.installable?local.find(v=>v.id===game.id):undefined
  return <div className="official-detail">
    <div className="row"><button className="ghost" onClick={close}><ArrowLeft/>{tr("官方目录")}</button>
      <h2 className="grow">{game.id}</h2>
      {info&&<button className="primary" disabled={locked} onClick={()=>create(game.id)}>{tr("选择安装配置")}</button>}
    </div>
    <p>Mojang　{tr(category(game))}　{game.releaseTime.slice(0,10)}</p>
    {query.error?<div className="row" role="alert"><span className="grow">{tr(query.error)}</span>
      <button onClick={()=>{set({});retry(n=>n+1)}}>{tr("重试")}</button></div>:!detail?<p role="status">{tr("正在校验官方版本清单…")}</p>:
      <><dl>
        <dt>{tr("版本描述")}</dt><dd>{tr("官方 JSON 的 SHA-1 已核对")}</dd>
        <dt>{tr("客户端")}</dt><dd>{detail.client?(tr("官方列出 ")+(detail.client/1048576).toFixed(1)+tr(" MiB，仅主文件")):tr("未确认可用的官方下载信息")}</dd>
        {detail.client!=null&&<><dt>{tr("文件可用性")}</dt><dd className="row">
          <button disabled={head.pending} onClick={()=>void probe()}>{head.pending?tr("检查中…"):tr("检查主文件")}</button>
          <small role="status">{tr(head.error)??(head.data?(head.data.reachable?tr("官方主文件可访问，大小吻合"):tr("未能确认主文件可用")):tr("仅请求文件头"))}</small>
        </dd></>}
        <dt>{tr("依赖与资源")}</dt><dd>{detail.libraries??tr("未知")} {tr("个库声明　资源索引")} {detail.assets??tr("未知")}　{detail.logging?tr("含日志配置"):tr("未列出日志配置")}</dd>
        <dt>Java</dt><dd>{detail.java??tr("未声明")}　{detail.runtime??""}{info?.java&&info.java!==detail.java?tr("　安装使用 Java ")+info.java:""}</dd>
        <dt>{tr("安装状态")}</dt><dd>{info?.installed?tr("已检测到本地文件，启动时再次校验"):info?tr("可安装"):unavailable(game,local)}</dd>
      </dl>
      <details><summary>{tr("查看文件摘要")}</summary><p>{tr("版本 JSON")}　{game.sha1}</p><p>{tr("客户端")}　{detail.client_sha1??tr("未声明")}</p></details>
      <p>{tr("元数据校验不代表已下载客户端或通过游戏运行测试。")}</p></>}
    <SourceLookup game={game} ready={info} locked={locked} create={create}/>
    {detail?.java!=null&&<SourceLookup game={game} major={detail.java} locked={locked} create={create}/>}
  </div>
}

type Extra={version:string;releaseTime:string;type:string;sha256:string;experiment:boolean}
type Archive={versions:Extra[];matched:number|null}
type Component={sha1:string|null;size:number|null;mojang:boolean}
function Supplement({close}:{close:()=>void}){
  const [list,set]=useState<Query<Archive>>({})
  const [attempt,retry]=useState(0)
  const [query,search]=useState("")
  const [details,show]=useState<Record<string,Query<Component>>>({})
  useEffect(()=>{
    let live=true
    invoke<Archive>("prism_catalogue",{version:null,sha256:null})
      .then(data=>{if(live)set({data})},e=>{if(live)set({error:String(e)})})
    return ()=>{live=false}
  },[attempt])
  async function inspect({version,sha256}:Extra){
    show(old=>({...old,[version]:{pending:true}}))
    try{
      const data=await invoke<Component>("prism_catalogue",{version,sha256})
      show(old=>({...old,[version]:{data}}))
    }catch(e){show(old=>({...old,[version]:{error:String(e)}}))}
  }
  const rows=list.data?.versions.filter(v=>v.version.toLowerCase().includes(query.trim().toLowerCase()))??[]
  return <section className="official-detail rt-version-list">
    <div className="row">
      <button className="ghost" onClick={close}><ArrowLeft/>{tr("官方目录")}</button>
      <h2 className="grow">{tr("Prism 补充目录")}</h2>
      <label className="rt-install-search"><Search/><input type="search" aria-label={tr("搜索补充版本")} placeholder={tr("搜索补充版本")} value={query} onChange={e=>search(e.target.value)}/></label>
    </div>
    {list.error?<p role="alert">{tr(list.error)} <button onClick={()=>{set({});retry(n=>n+1)}}>{tr("重试")}</button></p>:
      !list.data?<p role="status">{tr("正在核对组件和实验版本清单…")}</p>:<>
        <p>{rows.length} {tr("条匹配记录")}　{list.data.matched===null?tr("实验索引暂不可用"):tr("共 ")+list.data.matched+tr(" 条与实验索引对应")}</p>
        <p>{tr("已排除同名官方版本及重复组件。仅核对元数据，不下载游戏或第三方归档。")}</p>
        {!rows.length&&<p>{tr("未找到匹配的补充版本。")}</p>}
        {rows.map(v=>{
          const result=details[v.version],data=result?.data
          return <div key={v.version}>
            <button className="rt-version-option" disabled={result?.pending} aria-expanded={!!data}
              onClick={()=>data?show(old=>({...old,[v.version]:{}})):void inspect(v)}>
              <span className="grow"><b>{v.version}</b><small>{v.type==="old_snapshot"?tr("历史快照"):v.experiment?tr("实验版本"):v.type}　{v.releaseTime.slice(0,10)}</small></span>
              <span>{data?tr("收起"):result?.pending?tr("核对中…"):tr("核对组件")}</span>
            </button>
            {result?.error&&<p role="alert">{tr(result.error)}</p>}
            {data&&<p>{tr("组件 SHA-256 已通过")}　{data.mojang?tr("列出 Mojang 主文件"):tr("非官方或未核实的文件来源")}　{data.size?(data.size/1048576).toFixed(1)+" MiB":""}<br/>{tr("主文件 SHA-1")}　{data.sha1??tr("未知")}</p>}
          </div>
        })}
      </>}
  </section>
}

export function GameCatalogue({local,locked,create,close}:Props){
  const [request,set]=useState<Query<Index>>({})
  const [attempt,refresh]=useState(0)
  const [query,search]=useState("")
  const [group,pick]=useState("")
  const [current,inspect]=useState<Listing>()
  const [extra,open]=useState(false)
  useEffect(()=>{
    let live=true
    invoke<Index>("official_versions",{refresh:attempt>0})
      .then(data=>{if(live)set({data})},e=>{if(live)set({error:String(e)})})
    return ()=>{live=false}
  },[attempt])
  const index=request.data
  const rows=useMemo(()=>{
    const byId=new Map(local.map(v=>[v.id,v]))
    return index?.versions.map(v=>({...v,series:byId.get(v.id)?.series,installable:v.installable&&byId.has(v.id)}))??[]
  },[index,local])
  const key=query.toLowerCase().trim()
  const matches=useMemo(()=>rows.filter(v=>(!group||category(v)===group)&&v.id.toLowerCase().includes(key)),[rows,group,key])
  const groups=useMemo(()=>[...new Set(rows.map(category))],[rows])
  if(extra)return <Supplement close={()=>open(false)}/>
  if(current)return <Details game={current} local={local} locked={locked} create={create} close={()=>inspect(undefined)}/>
  return <section className="rt-versions official-catalogue">
    <div className="row"><button className="ghost" onClick={close}><ArrowLeft/>{tr("游戏下载")}</button><h2 className="grow">{tr("官方目录")}</h2>
      <label className="rt-install-search"><Search/><input type="search" aria-label={tr("搜索 Mojang 版本")} placeholder={tr("搜索全部官方版本")} value={query} onChange={e=>search(e.target.value)}/></label>
    </div>
    {request.error?<div className="row" role="alert"><span className="grow">{tr(request.error)}</span><button onClick={()=>{set({});refresh(n=>n+1)}}>{tr("重试")}</button></div>:
     !index?<p role="status">{tr("正在读取 Mojang 官方清单…")}</p>:
      <><div className="row rt-versions-filter">
        <select aria-label={tr("官方版本分类")} value={group} onChange={e=>pick(e.target.value)}><SelectValue/>
          <option value="">{tr("全部类型")}</option>{groups.map(name=><option key={name} value={name}>{tr(name)}</option>)}</select>
        <small className="grow">Mojang　{matches.length} {tr("条记录")}　{matches.filter(v=>v.installable).length} {tr("条匹配安装清单")}</small>
        <button onClick={()=>open(true)}>{tr("Prism 补充目录")}</button>
        <button className="ghost" onClick={()=>{set({});pick("");refresh(n=>n+1)}}><RefreshCw/>{tr("刷新")}</button>
      </div>
      <VersionGroups key={group+":"+key} items={matches} query={key} official={index.latest} row={(v,latest)=>
        <button className="rt-version-option" key={v.id} onClick={()=>inspect(v)}>
          <span className="grow"><b>{v.id}</b>{latest&&<small className="rt-install-latest">{latestLabel(category(v))}</small>}
            <small>{!latest&&tr(category(v))+"　"}{v.releaseTime.slice(0,10)}
              {!v.installable&&<span>　{v.type.startsWith("old_")||v.releaseTime.slice(0,10)<"2013-12-05"?tr("旧式客户端未适配"):tr("待核验安装配置")}</span>}</small></span>
          <span className="rt-version-action">{v.installable?tr("核对并安装"):tr("仅看资料")}<ChevronRight/></span>
        </button>}/>
      {!matches.length&&<p>{tr("该分类没有匹配的版本。")}</p>}
    </>}
  </section>
}
