import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,LaunchPanel
const previous=Object.getOwnPropertyDescriptor(globalThis,"localStorage")
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  ;({LaunchPanel}=await server.ssrLoadModule("/src/LaunchPanel.tsx"))
})
after(async()=>{
  if(previous)Object.defineProperty(globalThis,"localStorage",previous)
  else delete globalThis.localStorage
  await server.close()
})
function render(mode,state){
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{getItem:key=>key==="rt.identity.mode"?mode:null}})
  return renderToStaticMarkup(createElement(LaunchPanel,{
    account:{state,busy:false,playing:false},profile:{name:"fixture",version:"26.2",loader:"vanilla"},locked:false
  }))
}
test("external identity never enables Microsoft launch, including a role with the same name",()=>{
  for(const mode of ["pending","test","approved"]){
    const html=render("external",{configured:true,players:["Example"],external:{mode,roles:[{id:"fixture",name:"Example"}],selected:"fixture"}})
    assert.match(html,/aria-pressed="true">外置账号/)
    assert.match(html,/class="primary launch" disabled=""/)
    assert.match(html,/不授予 Minecraft 正版权益/)
    assert.doesNotMatch(html,/使用微软账号登录|切换正版角色/)
    if(mode==="pending")assert.doesNotMatch(html,/使用设备授权|切换外置角色/)
    if(mode==="test")assert.match(html,/仅限应用创建者/)
  }
})
test("device flow requires both access gates, registration alone shows a reason",()=>{
  const blocked=render("microsoft",{configured:false,players:[],device:true})
  assert.match(blocked,/准入待审核/)
  assert.doesNotMatch(blocked,/使用微软账号登录|使用设备代码登录/)
  const configured=render("microsoft",{configured:true,players:[],device:false})
  assert.match(configured,/使用微软账号登录/)
  assert.doesNotMatch(configured,/使用设备代码登录/)
  assert.match(render("microsoft",{configured:true,players:[],device:true}),/使用设备代码登录/)
})
