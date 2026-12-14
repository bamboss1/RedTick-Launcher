import {invoke} from "@tauri-apps/api/core"
import {browse, projects, categories, type Category, type Hit} from "./marketClient"
import {searchTerm} from "./resourceCatalog"
import type {Profile} from "./Profiles"

export const channels={all:"全部来源",modpack:"整合包",datapack:"数据包",mod:"模组",shader:"光影包",resourcepack:"资源包",github:"GitHub",sites:"网页与导入"}
export const platforms={ftb:"FTB",atlauncher:"ATLauncher",technic:"Technic Solder",smithed:"Smithed",github:"GitHub Releases",curseforge:"CurseForge"}
export type Channel=keyof typeof channels
export type Source=keyof typeof platforms|Category
export type FileInfo={name:string;size:number|null;hash?:string;optional?:boolean}
export type Version={name:string;id?:string;games?:string[];loaders?:string[];deps?:string[];data?:boolean;resources?:boolean;date?:string|number;files?:FileInfo[];preview?:boolean}
export type Entry={id:string;title:string;note?:string;author?:string;versions:Version[]}
export type Results={rows:Entry[];more:boolean;missed?:number}
export type Receipt={ticket:string;target:string;game:string;version:string;title:string;size:number;hash:string}
// Treat pre-releases separately. A tag or digest alone never authorizes execution.
export function releaseStatus(current:string,rows:Version[]){
  function core(name:string){
    const m=/^v?(0|[1-9]\d{0,6})\.(0|[1-9]\d{0,6})\.(0|[1-9]\d{0,6})$/.exec(name)
    return m?m.slice(1).map(Number):null
  }
  const base=core(current.split("-")[0])
  if(!base)return "本机版本无法比较。"
  let latest:number[]|null=null
  function higher(a:number[],b:number[]){
    return (a[0]-b[0]||a[1]-b[1]||a[2]-b[2])>0
  }
  for(const row of rows){
    const tag=core(row.name)
    if(!row.preview&&tag&&(!latest||higher(tag,latest)))latest=tag
  }
  if(!latest)return "本页暂无可比较的正式版。"
  return higher(latest,base)||current.includes("-")&&!higher(base,latest)?
    "发现较新的正式版 "+latest.join(".")+"，请前往原站核对。":"本页未发现更新的正式版。"
}
export function modrinth(key:Source):key is Category{return Object.hasOwn(categories,key)}
export function label(key:Source){return modrinth(key)?"Modrinth  "+categories[key]:platforms[key]}
export function sources(kind:Channel):Source[]{
  switch(kind){
    case "all":return ["mod","modpack","ftb","atlauncher","technic","datapack","smithed","resourcepack","shader","curseforge"]
    case "modpack":return ["modpack","ftb","atlauncher","technic","curseforge"]
    case "datapack":return ["datapack","smithed","curseforge"]
    case "github":return ["github"]
    case "sites":return []
    default:return [kind,"curseforge"]
  }
}
export async function search(provider:Source,query:string,page:number,p:Profile|null):Promise<Results>{
  if(!modrinth(provider))return invoke("source_search",{provider,query,page,game:p?.version??null})
  const filters={...projects(provider,p),query:searchTerm(query),page,sort:query?"relevance":"downloads"}
  const {hits,total}=await browse<{hits:Hit[];total:number}>("resource_search",{filters})
  return {rows:hits.map(h=>({id:h.id,title:h.title,author:h.author,note:h.description,versions:[]})),more:total>(page+1)*12}
}
export const links=[
  ["皮肤",["skins","NameMC"],["planet-skins","Planet Minecraft"],["little","LittleSkin"]],
  ["地图与投影",["maps","Planet Minecraft"],["mc-maps","Minecraft Maps"],["schematics","Minecraft Schematics"],["abfielder","Abfielder"]],
  ["模组与中文支持",["optifine","OptiFine 官网"],["mcmod","MC 百科"],["cfpa","CFPA 游戏内汉化"],["packwiz","packwiz 文档"]],
  ["历史版本资料",["mojang","Minecraft 文章"],["prism","Prism 实验索引"],["betacraft","BetaCraft"],["omni","Omniarchive"]],
  ["旧版组件",["legacyfix","LegacyFix"],["babric","Babric"],["ornithe","Ornithe"],["cleanroom","Cleanroom"]]
] as const
