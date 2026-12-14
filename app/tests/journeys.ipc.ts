// Edge fixture only. All files, network replies, accounts and Java commands are
// synthetic and in memory. No action in this module can start or contact a game.
import type { Profile } from "../src/Profiles"
import type { Item, Release } from "../src/marketClient"

const version="26.2"
const primary="0000000000000001"
const entries:Profile[]=[]
const catalogue=()=>({active:entries[0]?.id??"",entries:structuredClone(entries)})
const nextId=()=>String(entries.length+1).padStart(16,"0")
const host={id:"fixture",instance:primary,address:"demo.invalid",name:"测试服务器"}
const data=new Map<string,string>()
Object.defineProperty(window,"localStorage",{value:{
  getItem:(key:string)=>data.get(key)??null,
  setItem:(key:string,value:string)=>data.set(key,value),
  removeItem:(key:string)=>data.delete(key)
}})
const info={name:"测试山谷",version,played:1789000000000}
const world={folder:"valley",info,bytes:2000000,modified:info.played}
const snapshot={...world,folder:"snap",backup:{world:world.folder,location:"instance",reason:"manual",integrity:"unchecked",note:""}}
const copy={...world,folder:"copied",info:{...info,name:"测试山谷副本"}}
const hit={id:"journey1",title:"测试模组",description:"离线界面样例",author:"测试",icon:null,downloads:0,categories:[],games:[version]}
const pack={...hit,id:"journey2",title:"测试整合包"}
const releases:Release[]=["1.0","1.1"].map((number,i)=>({id:"release"+i,number,date:"2026-01-0"+(i+1),size:4096,
  games:[version],loaders:["fabric"],hash:String(i).repeat(128)}))
const item=(release:Release):Item=>({project:hit.id,kind:"mod",title:hit.title,number:release.number,
  version:release.id,size:release.size,hash:release.hash,deps:[]})
const plans=new Map<string,Release>()
export const unhandled:string[]=[]
export const calls:string[]=[]
export const state={installs:0,mod:0,backups:0,restores:0,games:0,worldRequests:0,diagnostics:0,packInstalls:0}
const reject=(message:string):never=>{unhandled.push(message);throw Error(message)}
const assert=(ok:unknown,message:string)=>{if(!ok)reject(message)}

type Args={id?:string;profile?:Profile;world?:string;ticket?:string|null;action?:string;key?:string;filters?:{kind:string};project?:string;version?:string;picks?:{version:string;project:string}[]}
export async function invoke(command:string,args:Args={}){
  calls.push(command)
  const {profile,id,world:target,ticket,project}=args
  switch(command){
    case "profiles":return catalogue()
    case "preferences":return {mode:"balanced",limit:null,window:null,parallelism:6,retries:2,compact:false,
      animation:false,skin:true,direct:true,notifications:true}
    case "accounts":return {configured:false,players:[]}
    case "download_tasks":return []
    case "interrupted_resources":return null
    case "window_action":return false
    case "memory_budget":return {total:32768,available:16384,balanced:4096,light:2560}
    case "runtime_required":return 25
    case "runtime_list":return [{major:25,state:entries.length?"present":"missing",build:"测试",size:102400}]
    case "list_versions":return [{id:version,installed:!!entries.length,snapshot:false,date:"2026-12-08",java:25,loaders:["vanilla","fabric201"]}]
    case "installation_target":return {game:"RedTick 测试目录 "+nextId(),id:nextId()}
    case "create_installation":{
      if(!profile||profile.id!==nextId()||profile.version!==version)return reject("wrong instance")
      if(ticket!==null){
        assert(ticket==="pack-review"&&profile.loader==="fabric201","wrong pack")
        state.packInstalls++
      }
      if(!entries.length){
        assert(profile.loader==="fabric201","wrong initial loader")
        // Seed a distinct, already-favorited test host only when the first
        // profile exists. No recent-world evidence is inserted here.
        data.set("rt.playbook.v1",JSON.stringify({last:primary,order:[],recent:null,
          servers:[host],stars:[{kind:"server",instance:primary,key:host.id,name:host.name}]}))
      }
      state.installs++
      entries.push(profile)
      return catalogue()
    }
    case "play_targets":return {worlds:id===primary&&state.games?[{folder:world.folder,name:info.name,version,icon:null}]:[],
      multiplayer:true,singleplayer:true,reason:null,needs_install:false}
    case "launch_status":return ["instance",0,0]
    case "play_local":{
      assert(id===primary,"wrong launch target")
      state.games++
      if(target){
        assert(target===world.folder,"wrong direct destination")
        state.worldRequests++
      }
      const failed=state.games===3
      return {code:failed?-1:0,seconds:2,preparation_ms:10,played_ms:failed?null:info.played,
        recent:failed?null:{kind:"world",key:world.folder,name:info.name}}
    }
    case "list_worlds":return {worlds:state.restores?[world,copy]:[world],backups:state.backups?[snapshot]:[],skipped:0,
      policy:{onExit:false,keep:5,limitMiB:10240,location:"instance"}}
    case "plan_world_copy":{
      const backup=args.action==="backup"
      assert(id===primary&&(backup?args.key===world.folder:args.action==="restore"&&args.key===snapshot.folder),"wrong backup source")
      return {info,ticket:backup?"backup":"restore",target:backup?snapshot.folder:copy.folder,files:3,total:world.bytes,available:1024**3}
    }
    case "copy_world":{
      assert(id===primary,"wrong world instance")
      if(ticket==="backup")state.backups++
      else if(ticket==="restore"&&state.backups)state.restores++
      else reject("missing backup ticket")
      return
    }
    case "diagnose":{
      assert(id===primary,"wrong failed instance")
      state.diagnostics++
      return {key:"local",report:{source:"游戏崩溃报告",exitCode:-1,limited:false,hints:[
        {title:"缺少模组前置",confidence:"possible",cause:"缺少依赖。",evidence:"fixture dependency",detail:"核对依赖。",action:"mods"}
      ]}}
    }
    case "video_settings":return {exists:false,revision:"",current:[null,null,null,null],presets:Array(4).fill(["12","60","0","true"]),undo:null,conflicts:0,depth:0}
    case "inspect_java":return []
    case "resource_search":return {hits:[args.filters?.kind==="modpack"?pack:hit],total:1}
    case "resource_inventory":{
      const current=state.mod?item(releases[state.mod-1]):undefined
      return {entries:current?[{item:current,state:"enabled"}]:[],active:current?{[current.project]:current.version}:{},curated:[],external:[]}
    }
    case "resource_project":{
      if(args.version)return {deps:[],names:{},changelog:"测试"}
      const isPack=project===pack.id
      return {...(isPack?pack:hit),kind:isPack?"modpack":"mod",client:"required",gallery:[],license:"MIT",
        versions:state.mod&&!isPack?[releases[1],releases[0]]:[releases[0]]}
    }
    case "resource_plan":{
      const picked=args.picks?.[0]
      const release=releases[state.mod]
      assert(id===primary&&picked?.project===hit.id&&picked.version===release.id,"unexpected mod plan")
      const change=!!state.mod
      const key="mod"+state.mod
      plans.set(key,release)
      return {ticket:key,id,size:release.size,changes:[{item:item(release),role:"已选",action:change?"更新":"新增",
        before:change?"1.0":null,before_file:change?"test-1.0.jar":null,file:"test-"+release.number+".jar"}]}
    }
    case "resource_install":{
      assert(id===primary&&ticket&&plans.get(ticket)===releases[state.mod],"unreviewed mod mutation")
      state.mod++
      return
    }
    case "mod_report":{
      const r=releases[state.mod-1]
      return {skipped:0,rows:!r?[]:[{state:"enabled",key:r.id,release:r.id,project:hit.id,name:hit.title,number:r.number,
        file:"test-"+r.number+".jar",source:"modrinth",size:r.size,id:hit.id,icon:null,loader:"Fabric",issues:[],relations:[]}]}
    }
    case "resource_pack":{
      assert(project===pack.id&&args.version===releases[0].id,"wrong pack")
      return {name:pack.title,game:version,loader:"fabric201",release:"1.0",project:pack.id,version:releases[0].id,
        ticket:"pack-review",files:[{item:item(releases[0])}],skipped:0,size:4096,archive_hash:"0".repeat(128)}
    }
    default:return reject("unexpected IPC "+command)
  }
}
