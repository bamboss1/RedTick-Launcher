import {tr} from "./locale"
import { useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { ChevronDown, Check, AlertCircle, FolderOpen, Search } from "lucide-react"
import { versionText, type Profile } from "./Profiles"
import "./instances.css"

export type Runtime = { version:string; major:number; source:string }
export type ExternalVersion = {
  location:string; matched_game:string|null
  name:string; id:string; base:string|null; loader:string; loader_version:string|null
  java:number|null; entry_point:string|null; parent_issue:string|null
  local_mods:number|null; local_config:boolean; local_jar:boolean
}
export type Library = { root:string;entries:ExternalVersion[]; skipped:number; runtimes:Runtime[] }
export type ExternalConfig={version:string;loader:Profile["loader"];name:string;path:string;hint:boolean}

export function importConfig(v:ExternalVersion, ids:string[]):ExternalConfig|null{
  if(v.java&&v.java!==25)return null
  // An absent parent may still have an explicit supported version. Never
  // infer a version from the folder if the reader reported any issue.
  if(v.parent_issue&&(v.parent_issue!=="未找到父版本"||!v.matched_game))return null
  const loader=v.loader==="疑似原版"?"vanilla":v.loader!=="Fabric"?null
    :v.loader_version==="0.19.3"?"fabric193":v.loader_version==="0.20.1"?"fabric201":null
  if(!loader)return null
  // PCL merged profiles may omit inheritsFrom. Only suggest an exact version
  // next to the same Fabric loader in the title, with a visible confirmation.
  const match=loader!=="vanilla"&&v.name.match(/^(.+)-Fabric (\d+\.\d+\.\d+)(?:\s|$)/i)
  const version=v.matched_game||(match&&match[2]===v.loader_version&&!v.base?match[1]:null)
  if(!version||!ids.includes(version))return null
  return {version,loader,name:v.name,path:v.location,hint:!v.matched_game}
}

type ImportAction={ids?:string[];locked?:boolean;onImport?:(cfg:ExternalConfig)=>void}

function Instance({v,runtimes,ids,locked,onImport}:{v:ExternalVersion;runtimes:Runtime[]}&ImportAction){
  const config=importConfig(v,ids??[])
  const match = runtimes.find(j=>j.major===v.java)
  const loader = [v.loader,v.loader_version].filter(Boolean).join(" ")
  const mods = v.local_mods === null ? "" : `${v.local_mods} 个模组文件`
  const data = [mods,v.local_config?tr("有 config 文件夹"):""].filter(Boolean).join(" ")
  const java = v.java ? "Java "+v.java : tr("Java 要求未知")
  const warning = v.parent_issue || (v.java && !match ? tr("未找到匹配的 Java") : null)
  return <li><details>
    <summary>
      <div><b>{v.name}</b>
        <div className="sub">{[config?versionText(config):loader,java,mods].filter(Boolean).join(" ")}</div>
      </div>
      <span className={warning?"warn":match?"ok":"neutral"}>
        {warning?<><AlertCircle size={16}/>{tr(warning)}</>:match?<><Check size={16}/>{tr("Java 版本匹配")}</>:tr("查看详情")}
      </span>
      <ChevronDown className="chevron" size={17}/>
    </summary>
    <dl>
      {v.name!==v.id && <><dt>{tr("版本 ID")}</dt><dd>{v.id}</dd></>}
      <dt>{tr("父版本")}</dt><dd>{v.base || tr("未声明继承")}{v.parent_issue && " "+tr(v.parent_issue)}</dd>
      <dt>{tr("启动入口")}</dt><dd>{v.entry_point || tr("未找到主类")}</dd>
      <dt>{tr("Java 检查")}</dt><dd>{!v.java?tr("未声明 Java 主版本，无法判断"): match?`需要 Java ${v.java}，发现 ${match.version}（${match.source}）`:`需要 Java ${v.java}，常用目录中未找到同主版本运行环境`}</dd>
      <dt>{tr("本地客户端")}</dt><dd>{v.local_jar?tr("检测到同名 JAR，未校验完整性"):tr("未见同名 JAR，可能由其他版本提供")}</dd>
      <dt>{tr("实例目录")}</dt><dd>{data?data+tr("，可能使用独立目录"):tr("未发现独立配置或模组目录，隔离状态未知")}</dd>
      {v.location&&<><dt>{tr("版本路径")}</dt><dd>{v.location}</dd></>}
    </dl>
    {onImport&&<div className="row rt-external-action">
      {config?<><p className="grow">{config.hint?tr("版本由目录名推断，请确认"):tr("将在 RedTick Launcher 新建独立实例")}</p>
        <button className="primary" disabled={locked} onClick={()=>onImport(config)}>{tr("导入配置")}</button></>
        :<p>{v.parent_issue==="版本元数据冲突"?tr("版本信息互相矛盾，无法导入此配置。"):tr("未能确认受支持的版本与加载器。")}{tr("可回到游戏下载页手动选择版本。")}</p>}
    </div>}
  </details></li>
}

export function Instances({library,...props}:{library:Library|null}&ImportAction){
  if(!library?.entries.length) return <div className="empty">
    <h3>{library?tr("没有找到可识别的版本"):tr("还没有选择游戏目录")}</h3>
    {tr("选择 .minecraft 或 versions 文件夹，查看本地版本。")}
  </div>
  return <ul className="rt-external-list">{library.entries.map(v=><Instance key={v.name} v={v} runtimes={library.runtimes} {...props}/>)}</ul>
}

export function ExternalImport(props:ImportAction){
  const [library,set]=useState<Library|null>(null)
  const [busy,wait]=useState(false)
  const [error,fail]=useState("")
  const [query,search]=useState("")
  async function choose(){
    if(busy)return
    wait(true);fail("")
    try{
      const data=await invoke<Library|null>("select_library")
      if(data){set(data);search("")}
    }catch(e){fail(String(e))}
    finally{wait(false)}
  }
  const matches=library?.entries.filter(v=>[v.name,v.matched_game,v.loader,v.loader_version].join(" ").toLowerCase().includes(query.trim().toLowerCase()))??[]
  return <section className="rt-external">
    <div className="row"><h2 className="grow">{tr("导入现有游戏")}</h2><button className="primary" onClick={choose} disabled={busy}>
      <FolderOpen/>{busy?tr("正在读取…"):library?tr("重新选择目录"):tr("选择游戏目录")}</button></div>
    <p>{tr("只读查看外部版本，新建独立实例，不复制账号、模组、设置或存档。")}</p>
    {error&&<p role="alert">{tr(error)}</p>}
    {library&&<>
      <p>{tr("游戏根目录")}　{library.root}</p>
      <div className="row"><label className="rt-install-search grow"><Search/><input type="search" placeholder={tr("筛选名称、版本或加载器")} aria-label={tr("筛选外部实例")} value={query} onChange={e=>search(e.target.value)}/></label>
      <small className="muted">{matches.length} / {library.entries.length} {tr("个版本 跳过")} {library.skipped} {tr("项")}</small></div>
    </>}
    {library&&library.entries.length>0&&!matches.length?<p>{tr("没有匹配的版本。")}</p>:<Instances {...props} library={library?{...library,entries:matches}:null} locked={busy||props.locked}/>}
  </section>
}
