import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createElement} from "react"
import {renderToStaticMarkup as render} from "react-dom/server"
import {createServer} from "vite"

let server,tools,profiles,maps
const source={id:"aaaaaaaaaaaaaaaa",name:"测试实例",version:"26.2",loader:"fabric201",java:17,xms:512,mode:"balanced",limit:2560,color:1}
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,watch:null,hmr:false},optimizeDeps:{noDiscovery:true}})
  tools=await server.ssrLoadModule("/src/ProfileTools.tsx")
  profiles=await server.ssrLoadModule("/src/Profiles.tsx")
  maps=await server.ssrLoadModule("/src/MapZip.tsx")
})
after(async()=>{await server?.close()})
test("copy choices exclude aliases, archives, other versions and different loaders",()=>{
  const target={...source,id:"bbbbbbbbbbbbbbbb"}
  const all=[source,target,{...source,id:source.id.toUpperCase()},{...target,archived:true},{...target,version:"26.3"},{...target,loader:"fabric193"}]
  assert.deepEqual(tools.compatibleTargets(source,all),[target])
  const html=render(createElement(tools.ProfileTools,{source,profiles:all,close(){},onChanged(){}}))
  assert.match(html,/用量与导出/)
  assert.match(html,/克隆实例/)
  assert.match(html,/复制资源/)
  assert.doesNotMatch(html,/确认复制/)
})
test("resource totals and displayed units preserve disabled resources",()=>{
  const result=tools.resourceCounts([{kind:"mod",disabled:true,size:1024},{kind:"mod",size:2048},{kind:"shader",size:48}])
  assert.deepEqual(result.map(r=>[r.count,r.size]),[[2,3072],[0,0],[1,48]])
  assert.equal(tools.storageSize(1024**3),"1.00 GiB")
  assert.equal(tools.storageSize(3072),"3.0 KiB")
})
test("instance JVM selection is a numeric whitelist and inheritance retains hidden overrides",()=>{
  const html=render(createElement(profiles.XmsChoice,{value:512,onChange(){}}))
  assert.deepEqual([...html.matchAll(/<option value="(\d*)"/g)].map(m=>m[1]),["","128","256","512","768","1024"])
  const inherited=render(createElement(profiles.Editor,{initial:{...source,inherit:true},defaults:{...source,xms:768}}))
  assert.match(inherited,/value="768" selected=""/)
  assert.doesNotMatch(inherited,/value="512" selected=""/)
  assert.equal(profiles.copyProfile(source,[source]).xms,512)
})
test("world ZIP import requires a picker before any confirmation",()=>{
  const html=render(createElement(maps.MapZip,{profile:source,locked:true}))
  assert.match(html,/disabled=""/)
  assert.match(html,/导入地图 ZIP/)
  assert.doesNotMatch(html,/确认复制|创建副本/)
})
