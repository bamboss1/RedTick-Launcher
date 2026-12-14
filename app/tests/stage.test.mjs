import test, {before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement as h} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server
let playbook, statusText
const components={}
const stub=()=>{}
const profile={id:"one",name:"实例一",loader:"fabric201",version:"26.3-snapshot-3",color:1,mode:"light",limit:null}
const world={name:"红石演示",folder:"Demo World",version:profile.version,icon:null}
const host={id:"alpha",address:"example.invalid",name:"演示服",instance:profile.id}
const features={worlds:[world],singleplayer:true,multiplayer:true,reason:null}
const guest={busy:false,playing:false,state:{configured:false,players:[]}}
const render=(key,props)=>renderToStaticMarkup(h(components[key],props))
const panel=(props={})=>render("LaunchPanel",{profile,account:guest,features,skin:false,prefer:false,
  locked:false,item:null,clear:stub,start:stub,setPrefer:stub,install:stub,...props})
const list=(book,props={})=>render("PlayList",{book,profiles:[profile],profile,quick:true,locked:false,busy:false,
  chosen:null,targets:{[profile.id]:features},select:stub,refresh:stub,clear:stub,change:stub,data:stub,install:stub,...props})
before(async()=>{
  globalThis.localStorage={getItem(){return null}}
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  for(const name of ["Profiles","Versions","Online","LocalPlay","Mods","Market","Downloads","Worlds","Settings","Packs","Preferences","LaunchPanel"]){
    Object.assign(components,await server.ssrLoadModule("/src/"+name+".tsx"))
  }
  playbook=await server.ssrLoadModule("/src/Playbook.ts")
  ;({PlayList:components.PlayList,statusText}=await server.ssrLoadModule("/src/PlayList.tsx"))
})
after(async()=>{await server?.close();delete globalThis.localStorage})

test("release and snapshot search is independent of category",()=>{
  const a=[{id:"26.2",snapshot:false,installed:true},{id:profile.version,snapshot:true,installed:false}]
  const ids=(tab,s="")=>components.matchingVersions(a,tab,s).map(v=>v.id)
  assert.deepEqual(ids("正式版"),["26.2"])
  assert.doesNotMatch(render("Versions",{transfer:{task:{phase:"idle"}}}),/>已安装<\/button>/)
  assert.deepEqual(ids("快照版"),[profile.version])
  assert.deepEqual(ids("正式版","  SNapShot-3 "),[profile.version])
})
test("paused install follows the selected version on both pages",()=>{
  const transfer={task:{version:profile.version,phase:"paused",total:800,done:200,downloaded:0,bytes:0}}
  for(const key of ["Downloads","Versions"]){
    const out=render(key,{transfer,create:stub})
    assert.match(out,/26.3-snapshot-3/)
    assert.match(out,/25%/)
    assert.match(out,/继续/)
  }
})
test("game preferences exclude archived instances and show the active loader",()=>{
  const profiles=[profile,{...profile,id:"two",name:"藏起来",archived:true}]
  const out=render("Preferences",{section:"game",profiles,current:profile,settings:{value:components.defaults}})
  assert.doesNotMatch(out,/藏起来/)
  assert.match(out,/selected="">实例一 26\.3-snapshot-3 Fabric 0\.20\.1/)
})
test("switching inheritance previews actual defaults without replacing independent values",()=>{
  const initial=Object.freeze({...profile,inherit:true,limit:2304,window:[1920,1080]})
  const defaults={...components.defaults,mode:"balanced",limit:3840,window:[1366,768]}
  const inherited=render("Editor",{initial,defaults})
  assert.match(inherited,/切换为独立设置/)
  assert.match(inherited,/<fieldset disabled=""/)
  assert.match(inherited,/<output aria-label="游戏版本">26\.3-snapshot-3 Fabric 0\.20\.1<\/output>/)
  for(const label of ["均衡","1366 × 768"])assert.ok(inherited.includes('selected="">'+label+'<'))
  assert.match(inherited,/type="range"[^>]*disabled=""[^>]*aria-valuetext="3\.75 GiB"[^>]*value="3840"/)
  const single=render("Editor",{initial:{...initial,inherit:false},defaults})
  assert.match(single,/恢复继承/)
  assert.doesNotMatch(single,/<fieldset disabled|1366 × 768/)
  for(const label of ["轻量","1920 × 1080"])assert.ok(single.includes('selected="">'+label+'<'))
  assert.match(single,/type="range"[^>]*aria-valuetext="2\.25 GiB"[^>]*value="2304"/)
  const full=render("Editor",{initial,defaults:{...defaults,fullscreen:true,window:null}})
  assert.match(full,/value="fullscreen" selected="">全屏</)
  assert.doesNotMatch(full,/rt-hint/)
})
test("curated list does not offer 26.2 mods on a snapshot",()=>{
  const list=render("Mods",{profile})
  assert.doesNotMatch(list,/安装并启用/)
  assert.match(list,/仅适配 26.2/)
  const market=render("Market",{profile})
  for(const item of ["26.3-snapshot-3","Fabric 0.20.1","光影","资源包","模组"])assert.ok(market.includes(item))
})
test("the launch panel starts in local mode and locks the account and launch while a process runs",()=>{
  const out=panel()
  assert.match(out,/aria-pressed="true">离线登录/)
  assert.match(out,/aria-pressed="false">正版登录/)
  assert.match(out,/<label for="local-player">玩家名称/)
  assert.match(out,/<input id="local-player"[^>]+value="Player"/)
  assert.match(out,/实例一/)
  assert.match(out,/26\.3-snapshot-3 Fabric 0\.20\.1/)
  assert.match(out,/启动后进入 Minecraft 主菜单/)
  assert.equal(out.match(/启动游戏<\/button>/g)?.length,1)
  assert.doesNotMatch(out,/启动后直达|disabled=""/)
  const running=panel({locked:true,account:{...guest,playing:true,stage:"游戏进程已启动"}})
  assert.match(running,/role="status".*游戏进程已启动/)
  assert.match(running,/<input id="local-player"[^>]+disabled=""/)
  assert.equal(running.match(/<button[^>]+disabled=""/g)?.length,4)
  assert.match(panel({account:{...guest,busy:true}}),/class="primary launch" disabled=""/)
  const empty=panel({profile:undefined})
  assert.match(empty,/下载游戏<\/button>/)
  assert.doesNotMatch(empty,/启动游戏<\/button>|class="primary launch start-install" disabled=""/)
})
test("world launch summary follows the selected target, preference and verified capability",()=>{
  const item=playbook.worldItem(profile.id,world)
  const normal=panel({item})
  assert.match(normal,/存档 红石演示/)
  assert.match(normal,/aria-label="取消选择目标"/)
  assert.match(normal,/启动后直达所选存档/)
  assert.match(normal,/启动后进入 Minecraft 主菜单/)
  assert.doesNotMatch(normal,/checked=""|启动后自动进入/)
  const direct=panel({item,prefer:true})
  assert.match(direct,/type="checkbox" checked=""/)
  assert.match(direct,/启动后自动进入：红石演示/)
  assert.ok(direct.indexOf("启动游戏</button>")>0 && direct.indexOf("启动游戏</button>")<direct.indexOf('id="launch-result"'))
  assert.match(direct,/aria-describedby="launch-result"/)
  for(const [props,reason] of [
    [{features:undefined},"暂未确认"],
    [{features:{...features,singleplayer:false,reason:"直达不可用"}},"直达不可用"],
    [{features:{...features,worlds:[]}},"未找到这个存档"],
    [{item:{...item,missing:true}},"目标已丢失"]
  ]){
    const out=panel({item,prefer:true,...props})
    assert.ok(out.includes(reason))
    assert.match(out,/启动后进入 Minecraft 主菜单/)
    assert.doesNotMatch(out,/启动后直达|启动后自动进入|type="checkbox"/)
  }
})
test("server launch needs an active signed-in mode even if an account exists",()=>{
  const item=playbook.serverItem(host)
  for(const account of [guest,{...guest,state:{configured:true,players:["Test_1"]}}]){
    const out=panel({account,item,prefer:true})
    assert.match(out,/直达服务器需要正版登录/)
    assert.match(out,/启动后进入 Minecraft 主菜单/)
    assert.doesNotMatch(out,/启动后自动连接|启动后直达所选服务器|Test_1/)
  }
  const plan=playbook.destination(profile,item,features,true,true)
  assert.equal(plan.summary,"启动后自动连接：演示服")
  assert.equal(plan.direct.address,host.address)
  for(const [v,caps] of [[profile,{...features,multiplayer:false}],[{...profile,id:"other"},features]]){
    assert.equal(playbook.destination(v,item,caps,true,true).direct,null)
  }
})
test("role names are validated and a rejected preference store never blocks the page",()=>{
  for(const name of ["ABC","1_3","a".repeat(16)])assert.ok(components.validRole(name))
  for(const name of ["",null,123,"ab","a".repeat(17),"中文名","a b","../b","abc\n","abc-"])assert.ok(!components.validRole(name))
  const previous=globalThis.localStorage
  try{
    const values=new Map()
    globalThis.localStorage={getItem:key=>values.get(key),setItem:(key,val)=>values.set(key,val)}
    components.rememberRole("Local_1")
    components.rememberRole("bad name")
    assert.equal(components.readRole(),"Local_1")
    assert.match(panel(),/value="Local_1"/)
    assert.deepEqual([...values.keys()],["rt.singleplayer.name.v1"])
    values.set("rt.singleplayer.name.v1","../../other")
    assert.equal(components.readRole(),"Player")
    globalThis.localStorage={getItem(){throw Error("blocked")},setItem(){throw Error("blocked")}}
    components.rememberRole("Local_2")
    assert.match(panel(),/value="Player"/)
  }finally{globalThis.localStorage=previous}
})
test("launch progress distinguishes verification from a running process",()=>{
  assert.match(components.launchLabel(["files",37,55]),/37 \/ 55/)
  assert.match(components.launchLabel(["files",0,0]),/依赖/)
  assert.match(components.launchLabel(["running",0,0]),/进程已启动/)
})
test("local IPC sends only local fields and the optional world, with no login or network fallback",async()=>{
  const requests=[]
  const previous=globalThis.window
  globalThis.window={__TAURI_INTERNALS__:{invoke:async(cmd,args)=>{
    requests.push([cmd,args])
    if(cmd==="play")throw Error("sign-in required")
    return {code:0,seconds:5}
  }}}
  try{
    await assert.rejects(components.runSession("one",{mode:"local",name:".."},false),/角色名/)
    assert.equal(requests.length,0)
    const result=await components.runSession("one",{mode:"local",name:"Local_9",join:"example.org"},true)
    assert.deepEqual(result,{code:0,seconds:5})
    assert.deepEqual(requests,[["play_local",{id:"one",name:"Local_9",minimize:true}]])
    await components.runSession("one",{mode:"local",name:"Local_9",world:world.folder},false)
    await assert.rejects(components.runSession("one",{mode:"microsoft",player:"Sample",join:"example.org"},false),/sign-in required/)
    await assert.rejects(components.runSession("one",{mode:"microsoft",player:"Sample",world:world.folder},true),/sign-in required/)
    assert.deepEqual(requests.slice(1),[
      ["play_local",{id:"one",name:"Local_9",world:world.folder,minimize:false}],
      ["play",{id:"one",player:"Sample",join:"example.org",minimize:false}],
      ["play",{id:"one",player:"Sample",join:null,world:world.folder,minimize:true}]
    ])
  }finally{
    if(previous===undefined)delete globalThis.window
    else globalThis.window=previous
  }
})
test("worlds, quick play and diagnostics start without any external game data",()=>{
  assert.doesNotMatch(render("Worlds",{profile,locked:false}),/投影/)
  assert.match(render("Worlds",{profile,locked:false}),/导入地图 ZIP/)
  const s=list(playbook.emptyBook())
  assert.match(s,/还没有快捷游玩项/)
  assert.match(s,/查看实例/)
  assert.match(s,/aria-label="刷新列表"/)
  assert.match(s,/添加<\/button>/)
  assert.doesNotMatch(s,/上次游玩|上次启动实例|在线人数| ms/)
  assert.match(render("Diagnostics",{profile}),/实例一/)
})
test("mixed favorites keep one recent row pinned and retain it when unstarred",()=>{
  const worldItem=playbook.worldItem(profile.id,world)
  const serverItem=playbook.serverItem(host)
  const withHost=playbook.updateHost(playbook.emptyBook(),host,true)
  const stars=playbook.toggleStar(withHost,worldItem)
  const ordered=list(stars)
  assert.ok(ordered.indexOf("演示服")<ordered.indexOf("红石演示"))
  assert.match(ordered,/服务器 实例一 example.invalid/)
  assert.match(ordered,/存档 实例一 26\.3-snapshot-3 Fabric 0\.20\.1/)
  assert.match(ordered,/aria-label="演示服 更多操作"/)
  assert.match(ordered,/未检测/)
  assert.doesNotMatch(ordered,/ ms|上次游玩/)
  const done=playbook.afterExit(stars,profile.id,{code:0,recent:{kind:"world",key:world.folder}},features)
  const pinned=list(done,{chosen:serverItem})
  assert.ok(pinned.indexOf("红石演示")<pinned.indexOf("演示服"))
  assert.equal(pinned.match(/上次游玩/g)?.length,1)
  assert.equal(pinned.match(/aria-label="红石演示 更多操作"/g)?.length,1)
  assert.equal(pinned.match(/aria-label="取消收藏"/g)?.length,2)
  assert.equal(pinned.match(/class="select-item grow" aria-pressed="true"/g)?.length,1)
  const unstarred=playbook.toggleStar(done,worldItem)
  const again=list(unstarred)
  assert.equal(again.match(/上次游玩/g)?.length,1)
  assert.match(again,/aria-label="收藏"[^>]+aria-pressed="false"/)
  assert.equal(again.match(/aria-label="取消收藏"/g)?.length,1)
  assert.deepEqual(unstarred.stars.map(t=>t.key),[host.id])
  assert.deepEqual(stars.stars.map(t=>t.key),[host.id,world.folder])
})
test("reordered mixed favorites survive a reload without copying world metadata or modifying legacy servers",()=>{
  const previous=globalThis.localStorage
  try{
    const old=JSON.stringify([{name:host.name,address:host.address}])
    const data=new Map([["rt.servers.v1",old]])
    globalThis.localStorage={getItem:key=>data.get(key)??null}
    const legacy=playbook.readBook(profile.id)
    assert.equal(legacy.servers[0].instance,profile.id)
    const target=playbook.worldItem(profile.id,{...world,icon:"data:image/png;base64,example"})
    const added=playbook.toggleStar(legacy,target)
    const stars=playbook.move(added.stars,1,-1)
    assert.equal(stars[0].kind,"world")
    assert.equal(added.stars[0].kind,"server")
    assert.equal(playbook.move(stars,0,-1),stars)
    assert.equal("icon" in stars[0],false)
    data.set("rt.playbook.v1",JSON.stringify({...added,stars}))
    const out=list(playbook.readBook("two"))
    assert.ok(out.indexOf("红石演示")<out.indexOf("演示服"))
    assert.equal(data.get("rt.servers.v1"),old)
    data.set("rt.playbook.v1",'{"stars":"invalid"}')
    assert.throws(()=>playbook.readBook(profile.id),/无法读取/)
    assert.equal(data.get("rt.playbook.v1"),'{"stars":"invalid"}')
  }finally{globalThis.localStorage=previous}
})
test("a failed exit never implies play and a menu visit preserves the previous confirmed target",()=>{
  const book=playbook.updateHost(playbook.emptyBook(),host,false)
  const error=playbook.afterExit(book,profile.id,{code:1,recent:{kind:"world",key:world.folder}},features)
  assert.deepEqual(error,book)
  assert.doesNotMatch(list(error),/上次游玩|上次启动实例/)
  const online=playbook.afterExit(book,profile.id,{code:0,recent:{kind:"server",key:"EXAMPLE.INVALID:25565"}},features)
  assert.equal(online.recent.key,host.id)
  assert.match(list(online),/上次游玩/)
  const menu=list(playbook.afterExit(online,profile.id,{code:0,recent:null},features))
  assert.match(menu,/上次启动实例/)
  assert.match(menu,/上次游玩/)
  assert.doesNotMatch(list(playbook.afterExit(book,profile.id,{code:0},features)),/上次游玩/)
})
test("instance rows respect bindings, indicate missing targets and display real ping numbers only",()=>{
  const other={...host,id:"other",instance:"two",name:"另一个服"}
  const book=playbook.updateHost(playbook.updateHost(playbook.emptyBook(),host,false),other,true)
  const out=list(book,{quick:false})
  assert.match(out,/aria-pressed="true">全部/)
  assert.match(out,/红石演示/)
  assert.match(out,/演示服/)
  assert.doesNotMatch(out,/另一个服|上次游玩| ms/)
  const missing=list(book)
  assert.match(missing,/目标已丢失或实例已归档/)
  assert.match(missing,/class="select-item grow"[^>]+disabled=""/)
  assert.deepEqual([undefined,"checking","unknown","timeout"].map(x=>statusText(x)),["未检测","检测中…","状态未知","检测超时"])
  assert.equal(statusText({online:0,max:12,latency:43}),"0 / 12 人 43 ms")
  assert.equal(statusText({online:null,max:null,latency:10}),"人数未知 10 ms")
})
test("presets are opt in and import limits visible",()=>{
  const video=render("Settings",{profile})
  for(const s of ["性能优先","均衡","挂机","画质优先","模拟距离"])assert.ok(video.includes(s))
  const packs=render("Packs",{})
  for(const s of ["独立空实例",".mrpack","SHA-512"])assert.ok(packs.includes(s))
  assert.doesNotMatch(packs,/26\.3-snapshot-3|当前实例|切换或新建/)
  assert.doesNotMatch(packs,/确认安装<\/button>/)
})

test("only complete and valid local roles enter the bounded selector",()=>{
  const saved=globalThis.localStorage
  try{
    const data=new Map()
    globalThis.localStorage={getItem:key=>data.get(key),setItem:(key,value)=>data.set(key,value)}
    let list=[]
    for(let i=0;i<10;i++)list=components.saveRoles(list,"Player_"+i)
    assert.equal(list.length,8)
    assert.equal(list[0],"Player_9")
    assert.deepEqual(components.saveRoles(list,"../bad"),list)
    assert.deepEqual(components.localRoles(),list)
    assert.match(panel(),/list="local-roles"/)
    assert.doesNotMatch(panel(),/切换本地角色/)
    assert.deepEqual(components.saveRoles(list,"Player_9",true),list.slice(1))
  } finally{globalThis.localStorage=saved}
})
