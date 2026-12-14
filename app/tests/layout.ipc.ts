// Test-only Vite alias. No real IPC or persisted preferences in headless layout tests.
const name = "极寒群岛迷雾山谷生存与工业自动化建造联机整合包超长中文实例"
const version = "26.3-snapshot-3"
const stress=window.name==="stress"
const entries = Array.from({length: stress?100:14}, (_, i) => ({
  id: String(i + 1).padStart(32, "0"), name: name + (i + 1), version, color:i % 5,
  loader:"fabric201", mode:"balanced", limit:null, inherit:true
}))
const instance = entries[0].id
const world = {kind:"world", instance, key:"fixture", name:"存档" + name}
const server = {kind:"server", instance, key:"host", name:"服务器" + name}
const data = new Map([["rt.playbook.v1", JSON.stringify({
  servers:[{id:server.key, name:server.name, instance, address:"fixture.invalid"}],
  stars:[world, server], recent:world, order:[], last:instance
})]])
if(window.name.startsWith("shot-")){
  data.clear()
  entries.splice(window.name==="shot-fresh"?0:3)
  for(const [i,p] of entries.entries())Object.assign(p,{name:["生存建造","红石实验室","原版探索"][i],version:i===2?"1.21.1":"26.2",loader:i===2?"vanilla":"fabric201"})
  if(entries.length){
    Object.assign(world,{name:"云杉河谷"})
    Object.assign(server,{name:"联机服务器"})
    data.set("rt.playbook.v1",JSON.stringify({servers:[{id:server.key,name:server.name,instance,address:"demo.invalid"}],
      recent:world,stars:[world,server],last:instance,order:[]}))
  }
}
if(window.name==="empty"){
  data.clear()
  entries.splice(1)
  Object.assign(entries[0],{name:"原版探索",version:"26.2",loader:"vanilla"})
}
Object.defineProperty(window, "localStorage", {value:{
  getItem:(key:string) => data.get(key) ?? null,
  setItem:(key:string, value:string) => data.set(key, value),
  removeItem:(key:string) => data.delete(key)
}})
const hits = entries.map((p, i) => ({
  id: p.id.slice(-8), title:"资源" + p.name, author:"示例作者", downloads:90000 + i,
  description:name.repeat(3), icon:null, categories:["fabric"], games:[version]
}))
const replies:Record<string, unknown> = {
  interrupted_resources:null,
  download_tasks:[],
  runtime_required:25,
  data_mode:"portable",
  ui_failure:null,
  profiles:{entries, active:instance},
  preferences:{mode:"balanced", limit:null, window:null, parallelism:6, retries:2, compact:false,
    animation:false, skin:true, direct:true, notifications:true},
  accounts:{configured:false, players:[]},
  window_action:false,
  play_targets:{worlds:[{folder:world.key, name:world.name, version, icon:null}],
    singleplayer:true, multiplayer:true, reason:null},
  list_versions:[{id:"26.2", installed:false, snapshot:false, date:"2026-12-08"}],
  runtime_list:[8,17,21,25].map(major=>({major,build:"测试",size:102400,state:major===25?"present":"missing"})),
  runtime_check:"ready",
  installation_target:{game:"RedTick Launcher 测试目录",id:"0000000000000066"},
  memory_budget:{total:32768, available:16384, balanced:4096, light:2560},
  inspect_java:[],
  list_schematics:{files:[],skipped:0},
  list_worlds:{worlds:[],backups:[],skipped:0},
  video_settings:{exists:false,revision:"",current:[null,null,null,null],presets:Array(4).fill(["12","60","0","true"]),undo:null,conflicts:0,depth:0},
  resource_search:{hits, total:hits.length},
  resource_filters:{categories:[], games:[version], loaders:[]},
  mod_report:{rows:[],skipped:0},
  data_library:[],
  resource_inventory:{entries:[], active:{}, external:[], curated:[]}
}
if(window.name.startsWith("shot-")){
  replies.profiles={entries,active:entries.length?instance:""}
  replies.play_targets={worlds:[{folder:world.key,name:world.name,version:"26.2",icon:null}],singleplayer:true,multiplayer:true,reason:null}
  replies.resource_search={hits:[],total:0}
}
if(stress){
  const worlds=Array.from({length:500},(_,i)=>({folder:"world"+i,name:"存档"+i,version,icon:null}))
  const servers=Array.from({length:500},(_,i)=>({id:"srv"+i,name:"服务器"+i,address:"s"+i+".invalid",instance}))
  const stars=worlds.map(({folder:key,name})=>({kind:"world",instance,key,name})).concat(
    servers.map(({id:key,name})=>({kind:"server",instance,key,name})))
  data.set("rt.playbook.v1",JSON.stringify({servers,stars,recent:stars[0],last:instance,order:entries.map(p=>p.id)}))
  replies.play_targets={worlds,singleplayer:true,multiplayer:true,reason:null}
  const mods=Array.from({length:1000},(_,i)=>({state:"enabled",item:{
    title:"压力模组"+i,project:"project"+i,number:"1.0",version:"version"+i,kind:"mod",size:1024,hash:"demo",
    deps:i?[{dependency_type:"required",project_id:"project"+(i-1),version_id:null}]:[]
  }}))
  replies.resource_inventory={entries:mods,active:Object.fromEntries(mods.map(({item:m})=>[m.project,m.version])),curated:[],external:[]}
  replies.mod_report={skipped:0,rows:mods.map(({state,item:m},i)=>({
    state,key:m.version,release:m.version,project:m.project,name:m.title,number:m.number,file:m.project+".jar",
    source:"modrinth",size:m.size,id:m.project,icon:null,loader:"Fabric",issues:[],
    relations:i?[{id:"project"+(i-1),range:"*",kind:"required",status:"ok",provider:"version"+(i-1)}]:[]
  }))}
}
export const unhandled = new Set<string>()
export const calls = new Map<string,number>()
export const savedProfiles:typeof entries=[]
const savedBook=data.get("rt.playbook.v1")!
export function restoreBook(){data.set("rt.playbook.v1",savedBook)}
export let finishSession:undefined|(()=>void)
if(window.name==="recovery")data.set("rt.playbook.v1","{bad json")
let mirrorEnabled=false
export async function invoke(command:string,args?:{filters?:{query?:string};picks?:{version:string}[];value?:unknown;profile?:typeof entries[number];id?:string;world?:string;loader?:string|null;version?:string}){
  calls.set(command,(calls.get(command)??0)+1)
  if(command==="asset_mirror"){
    const enabled=(args as {enabled?:boolean|null})?.enabled
    if(typeof enabled==="boolean")mirrorEnabled=enabled
    return {enabled:mirrorEnabled,requests:0,verified:0,last:null}
  }
  if(command==="download_cache"){
    const confirm=(args as {confirm?:string})?.confirm
    if(confirm&&confirm!=="preview")unhandled.add("bad cache ticket")
    return confirm?{count:0,removable:0,bytes:0,ticket:""}:{count:2,removable:2048,bytes:2048,ticket:"preview"}
  }
  if(window.name==="recovery"){
    if(command==="play_targets"&&calls.get("play_local")===30&&!calls.get("install_version")){
      return {...(replies.play_targets as object),needs_install:true}
    }
    if(command==="install_version"){
      if(args?.version!==version||args?.loader!=="fabric201")unhandled.add("wrong repair loader")
      return {version,phase:"complete",message:"",done:1,total:1,bytes:0,downloaded:0}
    }
    if(command==="interrupted_resources")return "26.2"
    if(command==="preferences"&&calls.get(command)===1)throw Error("配置读取失败")
    if(command==="preferences"&&args?.value)unhandled.add("unexpected configuration write")
    if(command==="resource_inventory"&&calls.get(command)===1)return {entries:null}
    if(command==="ui_failure"&&args&&Object.keys(args).length)unhandled.add("unredacted UI failure")
    if(command==="play_local"){
      if(args?.id!==instance||args?.world!==world.key)unhandled.add("incorrect target")
      await new Promise<void>(resolve=>{finishSession=resolve})
      finishSession=undefined
      throw Error("模拟启动失败")
    }
    if(command==="launch_status")return ["instance",0,0]
  }
  if(command==="save_profile"&&args?.profile&&["rename","editor"].includes(window.name)){
    const next=args.profile
    if(next.version!==version||next.id!==instance||next.loader!=="fabric201")throw Error("实例身份改变")
    if(next.name==="重名实例")throw Error("该实例名称已存在。")
    savedProfiles.push(next)
    await new Promise(resolve=>setTimeout(resolve,90))
    entries[0]=next
    return {entries:[...entries],active:instance}
  }
  if(command==="preferences"&&args?.value)return args.value
  if(window.name==="bookmarks"){
    if(command==="resource_search"&&args?.filters?.query&&args.filters.query!=="Sodium")unhandled.add("missing alias")
    if(command==="resource_resolve")return {id:hits[0].id,kind:"mod",version:args?.version}
    if(command==="resource_project"&&args?.version)return {deps:[],names:{},changelog:"测试记录"}
    const item={project:hits[0].id,version:"match001",title:"样例模组",size:1024,kind:"mod",number:"1.0",deps:[]}
    if(command==="resource_project")return {...hits[0],kind:"mod",title:item.title,gallery:[],license:"MIT",
      versions:["other002","match001"].map((id,i)=>({id,loaders:[i?"fabric":"neoforge"],games:[version],size:1024,number:"1."+i,date:"2026-12-14"}))}
    if(command==="resource_plan"){
      if(args?.picks?.[0]?.version!==item.version)unhandled.add("wrong release")
      return {id:args?.id,ticket:"fixture",size:1024,changes:[{item,role:"已选",action:"新增",file:"fixture.jar"}]}
    }
  }
  if(command==="resource_search"&&window.name==="community")unhandled.add("unexpected network search")
  if(window.name==="transfer"){
    if(command==="install_version")return new Promise(()=>{})
    if(command==="resource_status")return {phase:"running",version,done:37,total:100,downloaded:102400,bytes:512000,message:""}
  }
  if (Object.hasOwn(replies, command)) return replies[command]
  unhandled.add(command)
  throw new Error("未模拟 " + command)
}
