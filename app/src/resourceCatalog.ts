import {useState,useEffect} from "react"
import {categories,type Category} from "./marketClient"
export type Favorite={kind:Category;id:string;title:string;author?:string;icon?:string|null;description?:string}
export type Selection={kind:Category;id:string;author?:string;version?:string;installFor?:string}
const key="rt.market.saved.v1"
const changed="rt:resource-bookmarks"
const isKind=(v:string):v is Category=>Object.hasOwn(categories,v)
function ok(s:unknown,n:number):s is string{
  return typeof s==="string"&&s.trim().length>0&&s.length<=n
}
// Keep only a project-scoped URL, never image bytes. The native media command
// independently checks the path, file size, type and dimensions before display.
function iconUrl(id:string,input:unknown){
  const prefix="https://cdn.modrinth.com/data/"+id+"/"
  if(!ok(input,192)||!input.startsWith(prefix))return
  const name=input.slice(prefix.length).replace(/^images\//,"")
  if(name.length<128&&!name.includes("..")&&/^[A-Za-z0-9_.-]*\.(?:png|webp)$/.test(name))return input
}
const matches=(v:Selection)=>(f:Favorite)=>v.id===f.id&&v.kind===f.kind
export function swapFavorites(list:Favorite[],from:Selection,to:Selection){
  // Filtered lists move just these two records, leaving hidden rows in place.
  const a=list.findIndex(matches(from)),b=list.findIndex(matches(to))
  if(a<0||b<0)throw Error("收藏已变化。")
  const next=list.slice()
  next[a]=list[b]
  next[b]=list[a]
  return next
}
export function decodeFavorites(data:string|null):Favorite[]{
  const items:unknown=JSON.parse(data??"[]")
  if(!Array.isArray(items)||items.length>400)throw Error("收藏记录异常，已保留原内容。")
  const unique=new Map<string,Favorite>()
  for(const v of items){
    if(!v||typeof v!=="object"||!ok(v.id,8)||!/^[a-zA-Z0-9]{8}$/.test(v.id)||!ok(v.kind,16)||!isKind(v.kind)||!ok(v.title,256)){
      throw Error("收藏记录异常，已保留原内容。")
    }
    unique.set(v.kind+"/"+v.id,{kind:v.kind,id:v.id,title:v.title,author:ok(v.author,128)?v.author:undefined,
      icon:iconUrl(v.id,v.icon),description:ok(v.description,512)?v.description:undefined})
  }
  return [...unique.values()]
}
export function useFavorites(){
  function read(){
    try{return {list:decodeFavorites(localStorage.getItem(key)),error:""}}
    catch{return {list:[] as Favorite[],error:"无法读取收藏，原记录未修改。"}}
  }
  const [state,change]=useState(read)
  useEffect(()=>{
    const refresh=()=>change(read())
    window.addEventListener(changed,refresh)
    return ()=>window.removeEventListener(changed,refresh)
  },[])
  const has=(v:Selection)=>state.list.some(matches(v))
  function save(update:(current:Favorite[])=>Favorite[]){
    try{
      const current=decodeFavorites(localStorage.getItem(key))
      const rest=update(current)
      if(rest===current)return
      if(rest.length>400){change({...state,error:"收藏最多保留 400 项。"});return}
      localStorage.setItem(key,JSON.stringify(decodeFavorites(JSON.stringify(rest))))
      window.dispatchEvent(new Event(changed))
    }catch{change({...state,error:"收藏保存失败，请检查本地存储。"})}
  }
  const toggle=(v:Favorite)=>save(current=>{
    const same=matches(v)
    return current.some(same)?current.filter(f=>!same(f)):[v,...current]
  })
  const move=(from:Favorite,to:Favorite)=>save(current=>swapFavorites(current,from,to))
  // Older bookmarks have no artwork. Enrich them only from a detail request
  // the player already made, without sending a list of favorites to the API.
  function enrich(v:Favorite){
    if(!has(v))return
    save(current=>{
      const f=current.find(matches(v))
      if(!f)return current
      const icon=iconUrl(v.id,v.icon)??f.icon
      const description=ok(v.description,512)?v.description:f.description
      if(icon===f.icon&&description===f.description)return current
      return current.map(row=>row===f?{...f,icon,description}:row)
    })
  }
  return {...state,toggle,has,move,enrich}
}
// Parse a project reference locally. A pasted URL never becomes a request target.
export function projectLink(value:string){
  const m=/^https:\/\/(?:www\.)?modrinth\.com\/(mod|shader|resourcepack|datapack|modpack|project)\/([a-zA-Z0-9_-]{1,64})(?:\/version\/([a-zA-Z0-9_-]{1,64}))?\/?(?:[?#][^\s]*)?$/.exec(value.trim())
  return m?{kind:m[1],slug:m[2],version:m[3]??null}:null
}
const aliases:Record<string,string>={
  "钠":"Sodium","锂":"Lithium","连锁采矿":"VeinMiner","连锁挖矿":"VeinMiner","小地图":"Minimap",
  "光影":"Shader","高清修复":"OptiFine","玉":"Jade","树叶快速腐烂":"Fast Leaf Decay",
  "简易背包":"Backpacks","背包":"Backpack","地图":"Map","机械动力":"Create","暮色森林":"Twilight Forest",
  "旅行地图":"JourneyMap","投影":"Litematica","苹果皮":"AppleSkin","模组菜单":"Mod Menu",
  "实体渲染优化":"Entity Culling","动态帧率":"Dynamic FPS","食物":"Food","优化":"Optimization",
  "一键砍树":"Tree Harvester","小木斧":"WorldEdit","农夫乐事":"Farmer's Delight","地形":"Terrain"
}
export function searchTerm(term:string){
  const input=term.trim()
  return Object.hasOwn(aliases,input)?aliases[input]:input
}
