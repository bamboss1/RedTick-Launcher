import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,ui,client,settings,center,catalog
const storage=Object.getOwnPropertyDescriptor(globalThis,"localStorage")
const p={id:"one",name:"实例一",version:"26.2",loader:"fabric201"}
const vanilla={...p,loader:"vanilla"}
const inv={entries:[],curated:[],external:[],active:{}}
const v={id:"v",size:1000,loaders:["fabric"],games:["26.2"]}
before(async()=>{
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{getItem:()=>null}})
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  center=await server.ssrLoadModule("/src/ResourceCenter.tsx")
  catalog=await server.ssrLoadModule("/src/resourceCatalog.ts")
  ui=await server.ssrLoadModule("/src/Market.tsx")
  client=await server.ssrLoadModule("/src/marketClient.ts")
  settings=await server.ssrLoadModule("/src/Preferences.tsx")
})
after(async()=>{
  await server?.close()
  if(storage)Object.defineProperty(globalThis,"localStorage",storage)
  else delete globalThis.localStorage
})

test("catalogue is browsable without an instance and installed view remains local",()=>{
  const render=(kind,profile=null,installed=false)=>renderToStaticMarkup(createElement(ui.ResourceBrowser,{kind,profile,installed}))
  for(const kind of ["mod","shader","resourcepack","modpack"]){
    assert.match(render(kind),/搜索 Modrinth/)
    if(kind!=="modpack"){
      assert.match(render(kind),/创建实例/)
      assert.doesNotMatch(render(kind,p,false),/>已安装<|>浏览<|rb-tabs/)
      const installed=render(kind,p,true)
      assert.doesNotMatch(installed,/搜索 Modrinth|>已安装<|>浏览</)
      assert.match(installed,/读取本地文件|读取模组与依赖/)
    }
  }
  assert.equal(client.projects("modpack",p).game,"")
  assert.equal(client.projects("mod",p).loader,"fabric")
  assert.equal(client.projects("mod",vanilla).loader,"")
  assert.equal(client.projects("shader",p).loader,"iris")
})
const elsewhere={...p,id:"other",name:"另一个实例"}
const preferences=(extra={})=>renderToStaticMarkup(createElement(settings.Preferences,{
  section:"data",profiles:[p,elsewhere,{...p,id:"archived",name:"已归档实例",archived:true}],
  current:p,settings:{value:settings.defaults},
  community:(kind,profile)=>createElement(ui.ResourceBrowser,{kind,profile,installed:true,manageOnly:true}),
  ...extra
}))
test("the resource manager has its own instance and tab independent of settings",()=>{
  const manager=(kind,profile)=>renderToStaticMarkup(createElement(center.ResourceManager,{profiles:[p,elsewhere],profile,kind,revision:0}))
  for(const [kind,label] of [["mod","模组"],["shader","光影包"],["resourcepack","资源包"],["datapack","数据包"]]){
    const html=manager(kind,elsewhere)
    assert.match(html,/资源管理/)
    assert.match(html,/aria-label="管理实例"/)
    assert.match(html,new RegExp('aria-pressed="true">'+label+'<'))
    assert.match(html,/读取本地文件|读取模组与依赖|正在读取数据包/)
    assert.doesNotMatch(html,/搜索 Modrinth|社区资源管理|rb-tabs|rt-hint/)
  }
  assert.match(preferences(),/aria-pressed="true">存档与备份<\/button>/)
  assert.doesNotMatch(preferences(),/management-tabs/)
  assert.match(manager("mod",undefined),/还没有可管理的实例/)
})
test("aliases, trusted project links, and favorites preserve type and reject corrupt input",()=>{
  assert.equal(catalog.searchTerm(" 钠 "),"Sodium")
  assert.equal(catalog.searchTerm("钠扩展"),"钠扩展")
  assert.equal(catalog.searchTerm("constructor"),"constructor")
  assert.deepEqual(catalog.projectLink("https://modrinth.com/datapack/veinminer/version/4klb3qNE?ref=a"),{kind:"datapack",slug:"veinminer",version:"4klb3qNE"})
  for(const url of ["https://modrinth.com.bad/mod/pkg","file:///foo","https://modrinth.com/mod/../slug","https://example.com/mod/foo"])assert.equal(catalog.projectLink(url),null)
  const item={kind:"mod",id:"OhduvhIc",title:"VeinMiner"}
  assert.equal(catalog.decodeFavorites(JSON.stringify([item,item,{...item,kind:"datapack"}])).length,2)
  for(const bad of ["{}", "[",JSON.stringify([{...item,kind:"__proto__"}]),JSON.stringify(Array(401).fill(item))])assert.throws(()=>catalog.decodeFavorites(bad))
  assert.equal(client.versionReason("datapack",{...v,loaders:["datapack"]},vanilla,inv),"")
  assert.equal(client.supports("datapack",v,p),false)
})
test("favorites keep old entries and reject unrelated or unsafe artwork",()=>{
  const item={kind:"mod",id:"OhduvhIc",title:"VeinMiner",author:"测试作者"}
  const prefix="https://cdn.modrinth.com/data/"+item.id+"/"
  const decode=icon=>catalog.decodeFavorites(JSON.stringify([{...item,icon}]))[0]
  for(const icon of [prefix+"images/abc-123.png",prefix+"abc_123.webp"])assert.equal(decode(icon).icon,icon)
  for(const icon of [undefined,null,2,prefix+"i.svg",prefix+"../i.png",prefix+"a..b.png",prefix+"a.png?token=123",
      prefix+"x".repeat(128)+".png","data:image/png;base64,abc",prefix.replace(item.id,"ABCDEFGH")+"a.png"]){
    const saved=decode(icon)
    assert.equal(saved.icon,undefined)
    assert.equal(saved.author,item.author)
    assert.equal(saved.title,item.title)
  }
})
test("reordering filtered favorites keeps hidden rows in place and rejects stale moves",()=>{
  const item={kind:"mod",id:"OhduvhIc",title:"VeinMiner"}
  const dual={...item,kind:"datapack"},other={kind:"mod",id:"ABCDEFGH",title:"Other"}
  const list=[item,dual,other]
  const next=catalog.swapFavorites(list,other,item)
  assert.deepEqual(next,[other,dual,item])
  assert.deepEqual(list,[item,dual,other])
  assert.throws(()=>catalog.swapFavorites([dual,other],item,other))
})
test("settings show essential descriptions inline and keep the public brand",()=>{
  for(const section of ["general","game","network","data","about"]){
    const html=preferences({section})
    assert.doesNotMatch(html,/rt-hint|rt-tooltip|RedTick(?! Launcher)/)
    if(section==="general")assert.match(html,/连接服务器需要正版登录/)
    if(section==="network"){
      assert.match(html,/BMCLAPI 备用源（仅本次运行）/)
      assert.match(html,/bmclapi2\.bangbang93\.com/)
      assert.match(html,/aria-label="BMCLAPI 备用源" aria-checked="false" disabled/)
      assert.equal(Object.hasOwn(settings.defaults,"asset_mirror"),false)
    }
    if(section==="game")assert.match(html,/保留最近 12 次记录/)
    if(section==="about")assert.match(html,/请勿提供账号、密钥或完整日志/)
  }
})
test("resource controls and task captions use spaces without rewriting profile names",()=>{
  const html=renderToStaticMarkup(createElement(ui.ResourceBrowser,{kind:"mod",profile:p,installed:false}))
  assert.match(html,/rb-search"><svg[^>]*[\s\S]*?<input type="search"[^>]*><\/label><button type="submit">搜索/)
  assert.doesNotMatch(html,/·/)
  assert.equal(client.nameOf({...p,name:"A · B"}),"A · B 26.2")
})
test("install reasons distinguish Minecraft version, client loader, archive size and file state",()=>{
  const reason=(kind,profile=p,version=v)=>client.versionReason(kind,version,profile,inv)
  assert.match(reason("mod",null),/选择实例/)
  assert.match(reason("mod",vanilla),/Fabric/)
  for(const loader of ["forge","neoforge"]){
    const other={...p,loader}
    assert.equal(client.projects("mod",other).loader,loader)
    assert.equal(client.supports("mod",v,other),false)
    assert.match(reason("mod",other),/不匹配/)
    assert.equal(reason("mod",other,{...v,loaders:[loader]}),"")
    assert.match(reason("shader",other,{...v,loaders:["iris"]}),/Fabric/)
    assert.equal(reason("resourcepack",other,{...v,loaders:["minecraft"]}),"")
  }
  assert.match(reason("mod",{...p,version:"1.20.1"}),/不匹配/)
  assert.match(reason("mod",p,{...v,loaders:["forge"]}),/不匹配/)
  assert.equal(reason("mod"),"")
  assert.equal(reason("shader",p,{...v,loaders:["iris"]}),"")
  assert.equal(reason("resourcepack",vanilla,{...v,loaders:["minecraft"]}),"")
  assert.match(reason("modpack",null,{...v,size:16777217}),/上限/)
  assert.equal(client.fileState({item:{kind:"shader"},state:"enabled"}),"已下载")
  assert.equal(client.fileState({item:{kind:"mod"},state:"enabled"}),"已启用")
  assert.equal(client.versionReason("mod",v,p,{...inv,curated:[{version:v.id,state:"enabled"}]}),"已安装")
})
test("never substitute a recommended file when a version link cannot be resolved",()=>{
  const other={...v,id:"oldForge",loaders:["forge"]}
  assert.equal(client.initialRelease("mod",[other,v],p),v)
  assert.equal(client.initialRelease("mod",[other,v],p,"oldForge"),other)
  assert.equal(client.initialRelease("mod",[other,v],p,"missing1"),undefined)
  assert.equal(client.initialRelease("mod",[],p),undefined)
})
test("only active mandatory dependencies block removal",()=>{
  const entry=(title,state,type,version_id=null)=>({state,item:{title,deps:[{project_id:"p",version_id,dependency_type:type}]}})
  const entries=[entry("A","enabled","required"),entry("B","enabled","optional"),entry("C","disabled","required"),entry("D","enabled","required","other")]
  assert.deepEqual(client.dependents({...inv,entries},{project:"p",version:"v"}),["A"])
})
test("the dependency index keeps one result per project user across mixed pins",()=>{
  const dep=version_id=>({dependency_type:"required",project_id:"library",version_id})
  const item={project:"library",version:"v"}
  const entries=[
    {state:"enabled",item:{title:"A",deps:[dep(null),dep("v")]}},
    {state:"enabled",item:{title:"B",deps:[dep("w")]}},
    {state:"disabled",item:{title:"C",deps:[dep("v")]}}
  ]
  const dependents=client.indexDependencies({...inv,entries})
  assert.deepEqual(dependents(item),["A"])
  assert.deepEqual(dependents({...item,version:"w"}),["A","B"])
  assert.deepEqual(dependents({...item,project:"other"}),[])
})
test("duplicate task submissions and failed cancellations never leave a stuck cancel button",async()=>{
  const events=[]
  let release,submitted=0,cancelled=0
  globalThis.window={setTimeout,clearTimeout,dispatchEvent(){},
    __TAURI_INTERNALS__:{invoke:async command=>{
      if(command==="resource_cancel"){cancelled++;throw Error("不可用")}
      assert.equal(command,"resource_install")
      submitted++
      return new Promise(resolve=>{release=resolve})
    }}}
  try{
    const plan={id:"one",ticket:"repeat",size:2,changes:[{item:{kind:"mod",title:"测试文件"}}]}
    for(let i=0;i<20;i++)client.enqueue(plan,"实例",t=>events.push(t))
    assert.equal(submitted,1)
    const stop=events.at(-1).cancel
    stop();stop()
    await new Promise(resolve=>setImmediate(resolve))
    assert.equal(cancelled,1)
    assert.match(events.at(-1).message,/无法取消/)
    assert.equal(events.at(-1).cancel,stop)
    release()
    await new Promise(resolve=>setImmediate(resolve))
    assert.equal(events.at(-1).phase,"complete")
  }finally{release?.();delete globalThis.window}
})
test("queued jobs retain their approved instance and cancellation prevents a pending install",async()=>{
  let release
  const requests=[],events=[],tasks=[]
  globalThis.window={setTimeout,clearTimeout,dispatchEvent:e=>events.push(e.detail),
    __TAURI_INTERNALS__:{invoke:(cmd,args)=>{
      requests.push([cmd,args])
      return new Promise(resolve=>{release=resolve})
    }}}
  try{
    const plan=(id,ticket)=>({id,ticket,size:1000,changes:[{item:{kind:"mod",title:"测试文件"}}]})
    client.enqueue(plan("one","first"),"实例一",t=>tasks.push(t))
    client.enqueue(plan("two","second"),"实例二",t=>tasks.push(t))
    assert.equal(tasks.at(-1).phase,"queued")
    tasks.at(-1).cancel()
    assert.equal(tasks.at(-1).phase,"cancelled")
    release()
    await new Promise(resolve=>setImmediate(resolve))
    assert.deepEqual(requests,[["resource_install",{id:"one",ticket:"first"}]])
    assert.equal(tasks.at(-1).phase,"complete")
    assert.equal(tasks.at(-1).target,"实例一")
    assert.equal(events[0].id,"one")
    assert.match(events[0].message,/测试文件/)
  }finally{delete globalThis.window}
})
test("community pause reuses only the approved target, and an expired ticket cannot retry",async()=>{
  const tasks=[],calls=[]
  let stop
  globalThis.window={setTimeout,clearTimeout,dispatchEvent(){},
    __TAURI_INTERNALS__:{invoke:async(cmd,args)=>{
      calls.push([cmd,args])
      if(cmd==="resource_cancel"){stop("已取消安装，未提交更改。");return}
      assert.equal(cmd,"resource_install")
      if(calls.length===1)return new Promise((_,reject)=>{stop=reject})
      throw Error("安装预览已过期，请重新选择。")
    }}}
  try{
    const plan=(id,ticket)=>({id,ticket,size:1000,changes:[{item:{kind:"mod",title:"测试文件"}}]})
    client.enqueue(plan("one","first"),"实例一",t=>tasks.push(t))
    const pause=tasks.at(-1).pause
    client.enqueue(plan("two","second"),"实例二",t=>tasks.push(t))
    tasks.at(-1).pause()
    assert.equal(tasks.at(-1).phase,"paused")
    assert.equal(tasks.at(-1).target,"实例二")
    pause();pause()
    await new Promise(resolve=>setImmediate(resolve))
    const halted=tasks.at(-1)
    assert.equal(halted.phase,"paused")
    assert.equal(halted.target,"实例一")
    halted.retry()
    await new Promise(resolve=>setImmediate(resolve))
    assert.deepEqual(calls,[
      ["resource_install",{id:"one",ticket:"first"}],["resource_cancel",{ticket:"first"}],
      ["resource_install",{id:"one",ticket:"first"}]
    ])
    assert.equal(tasks.at(-1).phase,"failed")
    assert.equal(tasks.at(-1).retry,undefined)
  }finally{delete globalThis.window}
})
