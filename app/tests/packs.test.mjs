import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let vite,packs
before(async()=>{
  vite=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  packs=await vite.ssrLoadModule("/src/Packs.tsx")
})
after(async()=>{await vite?.close()})
const render=(name,props)=>renderToStaticMarkup(createElement(packs[name],props))
const instance={id:"fixture",name:"实例一",version:"1.21.1",loader:"neoforge"}
const choice={item:{project:"sample01",version:"example2",title:"额外资源",kind:"mod",size:234}}
const plan={
  game:"1.21.1",name:"<client>",release:"3",loader:"neoforge",fabric:null,
  files:[choice],size:234,optional:[choice],configs:[{path:"config/ui.json",size:28,client:true}],config_size:28,
  archive_hash:"abcdef",skipped:2,update:{old_game:"1.20.1",old_release:"2",added:5,changed:2,omitted:1}
}
test("pack management scopes update and export to non-archived instances",()=>{
  const page=render("Packs",{profiles:[instance,{...instance,id:"old",name:"归档的旧实例",archived:true}]})
  for(const text of ["选择 .mrpack","检查更新","预览导出","实例一","NeoForge 21.1.268","独立空实例","SHA-512"]){
    assert.ok(page.includes(text),text)
  }
  assert.doesNotMatch(page,/归档的旧实例|确认导出/)
  assert.doesNotMatch(render("Packs",{}),/检查更新|预览导出/)
})
test("pack change review shows impact, selected optional files and validated configuration sizes",()=>{
  const review=render("PackSummary",{plan,onChange:()=>{}})
  for(const text of ["&lt;client&gt;","NeoForge 21.1.268","新增 5","更换版本 2","不再包含 1","下载 234 B","配置 28 B","config/ui.json","客户端","额外资源","SHA-512","保留原实例"]){
    assert.ok(review.includes(text),text)
  }
  assert.match(review,/type="checkbox" checked/)
  assert.doesNotMatch(review,/<client>/)
  assert.equal(packs.packLoader({...plan,loader:"forge"}),"forge")
  assert.match(render("PackSummary",{plan:{...plan,files:[],configs:[]}}),/至少选择/)
})
