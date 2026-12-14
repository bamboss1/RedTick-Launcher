import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement as h} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server
const app={}
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  for(const component of ["Versions","GameCatalogue","Downloads","Instances","Packs"]){
    Object.assign(app,await server.ssrLoadModule("/src/"+component+".tsx"))
  }
})
after(async()=>{await server?.close()})

const render=(key,props)=>renderToStaticMarkup(h(app[key],props))
const target={id:"0011223344556677",game:"private new instance"}
const draft={name:"我的游戏",version:"26.2",loader:"vanilla",page:"game"}
const source={name:"26.2-Fabric 0.19.3 原版简单模组",location:"PCL2/sample",loader:"Fabric",loader_version:"0.19.3",java:25,base:null}

test("game download keeps the search input paired with an icon and preserves user punctuation",()=>{
  const html=render("Versions",{transfer:{task:{phase:"idle"}}})
  assert.match(html,/游戏下载/)
  assert.match(html,/rt-install-search"><svg[^>]*[\s\S]*?<input type="search"[^>]*aria-label="搜索可安装版本"/)
  assert.match(html,/官方目录/)
  assert.doesNotMatch(html,/游戏安装|已安装|·/)
  for(const label of ["正式版","快照版","预发布"])assert.ok(html.includes(label))
  assert.equal(app.installPayload(target,draft,"A · B","vanilla",0).profile.name,"A · B")
})

test("the online catalogue has independent search and keeps release types distinct",()=>{
  const html=render("GameCatalogue",{local:[],locked:false})
  assert.match(html,/搜索 Mojang 版本/)
  assert.match(html,/正在读取 Mojang 官方清单/)
  for(const [id,type,group] of [
    ["1.14 Pre-Release 2","snapshot","预发布"],["26.4.1-rc-1","snapshot","候选版"],
    ["1.12.2","release","正式版"],["1.18-pre4","snapshot","预发布"],
    ["14w02a","snapshot","快照版"],["b1.7.3","old_beta","早期 Beta"],
    ["c0.30_01c","old_alpha","早期 Alpha"],["future","other","other"]
  ])assert.equal(app.category({id,type}),group)
})

test("an upstream build never expands the reviewed game and loader pairs",()=>{
  const info={id:"1.20.1",loaders:["forge","fabric201"]}
  assert.equal(app.matchBuild(info,"forge","47.4.28"),"forge")
  assert.equal(app.matchBuild(info,"forge","47.4.29"),undefined)
  assert.equal(app.matchBuild(info,"neoforge","21.1.268"),undefined)
  assert.equal(app.matchBuild(info,"quilt","0.20.1"),undefined)
  assert.equal(app.matchBuild(info,"fabric","0.20.1"),"fabric201")
  assert.equal(app.matchBuild(undefined,"fabric","0.20.1"),undefined)
})

test("new game names are independent of the read-only version and loader description",()=>{
  const next=app.newGameDraft("26.3-snapshot-3",[{name:"新实例"},{name:"新实例 (2)",archived:true}])
  assert.equal(next.name,"新实例 (3)")
  const named={...next,name:"我的小屋"}
  for(const [loader,text] of [["vanilla","原版"],["fabric193","Fabric 0.19.3"],["fabric201","Fabric 0.20.1"]]){
    const html=render("InstallForm",{draft:{...named,loader},profiles:[]})
    assert.match(html,/实例名称<input[^>]*value="我的小屋"/)
    assert.ok(html.includes('<output aria-label="游戏版本">26.3-snapshot-3 '+text+'</output>'))
    const {profile}=app.installPayload(target,named,named.name,loader,0)
    assert.equal(profile.version,next.version)
    assert.equal(profile.loader,loader)
    assert.equal(profile.name,named.name)
  }
})

test("new installations default to vanilla and isolate name collisions including archives",()=>{
  const html=render("InstallForm",{draft,profiles:[{name:"我的游戏",archived:true}]})
  assert.match(html,/aria-pressed="true">原版/)
  assert.match(html,/已有同名实例/)
  assert.match(html,/独立 Java 25/)
  assert.match(html,/高级设置/)
  assert.match(html,/type="submit" disabled=""/)
  const names=[{name:"26.2"},{name:"26.2 (2)",archived:true}]
  assert.equal(app.suggestedName("26.2",names),"26.2 (3)")
  const long="长".repeat(36)
  assert.equal(app.suggestedName(long,[{name:long}]).length,36)
  const request=app.installPayload(target,draft," 新名称 ","vanilla",0)
  assert.deepEqual(request.profile,{id:target.id,name:"新名称",version:"26.2",loader:"vanilla",color:0,mode:"balanced",inherit:true,limit:null})
  assert.equal(request.ticket,undefined)
})

test("the installation form flags inherited Java mismatches without changing global preferences",()=>{
  const form=(globalJava,extra={})=>render("InstallForm",{draft,profiles:[],globalJava,...extra})
  const mismatch=form(17)
  assert.match(mismatch,/继承全局 Java 17，.*需要 Java 25/)
  assert.match(mismatch,/前往游戏与性能/)
  assert.match(mismatch,/type="submit" disabled=""/)
  for(const java of [undefined,null,25])assert.doesNotMatch(form(java),/前往游戏与性能/)
  const history={draft:{...draft,version:"1.20.1"},info:{id:"1.20.1",java:17}}
  assert.match(form(25,history),/继承全局 Java 25，.*需要 Java 17/)
  assert.doesNotMatch(form(17,history),/前往游戏与性能/)
  const standalone=app.installPayload(target,draft,"独立实例","vanilla",2560).profile
  assert.equal(standalone.inherit,false)
  assert.equal(standalone.java,undefined)
})

test("external import only accepts supported loader metadata and never passes source path to installation",()=>{
  const external=app.importConfig(source,["26.2"])
  assert.equal(external.hint,true)
  assert.equal(external.loader,"fabric193")
  assert.equal(app.importConfig({...source,matched_game:"26.2"},["26.2"]).hint,false)
  for(const patch of [{loader:"Forge"},{java:17},{loader_version:"0.19.30"},{name:"26.2-Fabric 0.19.30"},{parent_issue:"检测到循环继承"}]){
    assert.equal(app.importConfig({...source,...patch},["26.2"]),null)
  }
  assert.equal(app.importConfig(source,["26.3"]),null)
  const next=app.externalDraft(external,[])
  assert.equal(next.name,"原版简单模组")
  assert.equal(next.external.name,source.name)
  assert.equal(app.externalDraft({...external,name:"26.2-Fabric 0.19.3"},[]).name,"新实例")
  assert.equal(app.externalDraft({...external,name:"红石 · 世界 26.2"},[]).name,"红石 · 世界 26.2")
  const html=render("InstallForm",{draft:next,profiles:[]})
  assert.match(html,/PCL2\/sample/)
  assert.match(html,/推断/)
  assert.match(html,/26\.2 Fabric 0\.19\.3<\/output>/)
  assert.doesNotMatch(html,/rt-install-loaders/)
  assert.match(html,/不复制账号/)
  const body=app.installPayload(target,next,"独立副本","vanilla",2560)
  assert.equal(body.profile.loader,"fabric193")
  assert.equal(body.profile.inherit,false)
  assert.equal(body.profile.limit,2560)
  assert.doesNotMatch(JSON.stringify(body),/PCL2|sample|private new instance/)
})

test("mrpack preview explicitly describes separate instance, required files and digest",()=>{
  const plan={name:"<pack>",release:"v1",game:"26.2",fabric:"0.20.1",ticket:"verified-plan",skipped:1,size:2097152,
    archive_hash:"feed",project:"ABCDEFGH",version:"ijklmnoP",
    files:[{item:{title:"Example",kind:"mod",number:"test",project:"example1",version:"example2",size:2097152}}]}
  assert.match(render("Packs",{}),/独立空实例/)
  const html=render("PackSummary",{plan})
  for(const label of ["&lt;pack&gt;","Fabric 0.20.1","2.0 MiB","example1","SHA-512","未提供作者内存要求"]){
    assert.ok(html.includes(label))
  }
  const body=app.installPayload(target,{...draft,version:"26.3",pack:plan},"整合包","vanilla",0)
  assert.equal(body.profile.version,"26.2")
  assert.equal(body.ticket,plan.ticket)
  assert.equal(body.profile.loader,"fabric201")
  assert.equal(body.profile.id,target.id)
  assert.doesNotMatch(JSON.stringify(body),/example1|files|private new instance/)
  assert.throws(()=>app.packLoader({...plan,fabric:"unknown"}))
})

test("completed game payload does not mark an unfinished pack as installed",()=>{
  const downloaded={phase:"running",version:"26.2",done:100,total:100,downloaded:2048,receiving:1024}
  const pack=app.progressFor(downloaded,{stage:"pack",done:2,total:5,bytes:1024})
  assert.equal(pack.downloaded,4096)
  assert.equal(app.percent(pack),40)
  assert.match(app.statusText(pack),/整合包/)
  const submit=app.progressFor(downloaded,{stage:"publish",bytes:1024})
  const html=render("TransferSummary",{transfer:{task:submit}})
  assert.match(html,/登记新实例/)
  assert.doesNotMatch(html,/100%|安装完成|取消/)
  assert.equal(app.statusText({...submit,phase:"complete",id:target.id}),"安装完成")
  const panel=render("Downloads",{transfer:{task:{...pack,id:target.id,target:"新实例"}},version:"26.3"})
  assert.doesNotMatch(panel,/新实例|安装整合包资源/)
})

test("Java task survives drawer renders while a previous repair stays resumable",()=>{
  const task={phase:"paused",version:"26.3",total:40,done:10,downloaded:1000}
  const runtime={busy:"install",state:"missing",error:""}
  const transfer={task,runtime,running:true}
  const html=render("Downloads",{transfer})
  assert.match(html,/正在安装 Java/)
  assert.match(html,/Java 任务进度/)
  assert.match(html,/26.3.*25%/)
  assert.match(html,/button disabled="".*继续校验/)
  assert.doesNotMatch(html,/取消|正在停止/)
  assert.equal(render("Downloads",{transfer}),html)
  const error=render("Downloads",{transfer:{task,running:false,runtime:{...runtime,busy:"",error:"连接中断"}}})
  assert.match(error,/重试安装 Java/)
  assert.match(error,/连接中断/)
  assert.match(error,/继续校验/)
  assert.doesNotMatch(error,/Java 任务进度|disabled=""/)
  const done=render("Downloads",{transfer:{task,running:false,runtime:{busy:"",state:"ready",error:""}}})
  assert.match(done,/通过完整性校验/)
})

test("expired pack tickets need a fresh selection, not repeated installation",()=>{
  const pack={name:"本地包",release:"v1",game:"26.2",ticket:"expired",files:[],size:0}
  const form=render("InstallForm",{draft:{...draft,pack},profiles:[],error:"预览已失效，请重新选择整合包。"})
  assert.match(form,/button[^>]*>重新选择整合包/)
  assert.doesNotMatch(form,/重试安装/)
})

test("historical catalogue filters runtimes and only renders compatible loaders",()=>{
  const list=[{id:"1.20.1",java:17,loaders:["vanilla","fabric201","forge"]},{id:"1.21.1",java:21,loaders:["vanilla","fabric201","neoforge"]}]
  assert.deepEqual(app.matchingVersions(list,"正式版","Forge"),list.slice(0,1))
  assert.deepEqual(app.matchingVersions(list,"正式版","Java 21"),list.slice(1))
  assert.deepEqual(app.matchingVersions(list,"正式版","Fabric"),list)
  const html=render("InstallForm",{draft:{...draft,version:"1.20.1",loader:"forge"},profiles:[],info:list[0]})
  assert.match(html,/独立 Java 17/)
  assert.match(html,/1.20.1 Forge 47.4.28/)
  assert.doesNotMatch(html,/NeoForge|0.19.3/)
  const old=render("InstallForm",{draft:{...draft,version:"1.12.2"},profiles:[],info:{java:8,loaders:["vanilla"]}})
  assert.match(old,/独立 Java 8/)
  assert.doesNotMatch(old,/Fabric|Forge/)
})
