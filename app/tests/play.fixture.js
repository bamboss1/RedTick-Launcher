import {createRoot} from "react-dom/client"
import {createElement, useState} from "react"
import "../src/style.css"
import {PlayList} from "../src/PlayList"
import {worldItem, afterExit, emptyBook, updateHost, toggleStar} from "../src/Playbook"
import {calls} from "./play.ipc"

const profile={id:"one",name:"测试实例",version:"26.2",loader:"vanilla"}
const server={id:"server",instance:profile.id,name:"测试一",address:"example.invalid",group:"好友"}
const other={...server,id:"timeout",name:"测试二",address:"timeout.invalid",group:"红石"}
const world={folder:"world",name:"被验证的世界",version:"26.1",reason:"版本不匹配，请先备份。",played:1700000000000}
const features={worlds:[world],protocol:42,singleplayer:true,multiplayer:true}
const initial=toggleStar(updateHost(updateHost(emptyBook(),server,true),other,true),worldItem(profile.id,world))
const withVisit=afterExit(initial,profile.id,{code:0,recent:{kind:"server",key:server.address},played_ms:1710000000000},features)
const withWorld=afterExit(withVisit,profile.id,{code:0,recent:{kind:"world",key:"world"},played_ms:1720000000000},features)
const selections=[]
function Fixture(){
  const [book,setBook]=useState(withWorld)
  const [quick,switchQuick]=useState(true)
  const [chosen,point]=useState(null)
  return createElement("div",{style:{width:350,padding:5,height:"100%",display:"flex",flexDirection:"column"}},
    createElement("button",{id:"instance",onClick:()=>switchQuick(false)},"选择实例"),
    createElement(PlayList,{profiles:[profile],profile,quick,book,targets:{one:features},busy:false,locked:false,chosen,
      change:fn=>{setBook(fn);return true},select:(p,t)=>{point(t||null);selections.push([p.id,t?.key])},clear:()=>point(null)}))
}
const failures=[],unhandled=[]
const one=selector=>document.querySelector(selector)
const button=name=>[...document.querySelectorAll("button")].find(b=>b.textContent.trim()===name&&!b.disabled)
const check=(condition,message)=>{if(!condition)throw Error(message)}
window.addEventListener("unhandledrejection",e=>unhandled.push(String(e.reason)))
window.addEventListener("error",e=>unhandled.push(e.message))
async function wait(checkFn){
  const start=performance.now()
  while(!checkFn()){
    await new Promise(r=>requestAnimationFrame(r))
    check(performance.now()-start<4500,"timeout "+checkFn+" "+one("#root")?.textContent?.slice(0,400))
  }
  return checkFn()
}
async function click(name){
  const node=await wait(()=>button(name)||one(name.startsWith(".")||name.startsWith("[")?name:"#__missing"))
  node.click()
}
const dialog=()=>one("dialog[open]")
async function dismiss(){
  await wait(dialog)
  check(dialog().scrollWidth<=dialog().clientWidth,"dialog overflow")
  dialog().querySelector("[aria-label=关闭]").click()
  await wait(()=>!dialog())
}
async function run(){
  createRoot(one("#root")).render(createElement(Fixture))
  await wait(()=>one(".select-item"))
  check(calls.length===0,"unexpected startup IPC")
  await click("[aria-label=最近游玩]")
  await wait(dialog)
  check(dialog().querySelectorAll(".row").length===3,"history count")
  await click(".rt-play-visits .ghost")
  await wait(()=>one(".select-item[aria-pressed=true]"))
  check(JSON.stringify(selections)==='[["one","world"]]'&&!calls.length,"history launched a game or scanned")
  await click("[aria-label='被验证的世界 更多操作']")
  await click("存档详情")
  await wait(()=>dialog()?.textContent.includes("4.0 MiB"))
  check(dialog().textContent.includes("版本不匹配")&&dialog().textContent.includes("存档自带时间"),"missing world facts")
  await dismiss()
  await click("选择实例")
  await click("服务器")
  const groups=await wait(()=>one(".server-groups"))
  groups.value="g:好友"
  groups.dispatchEvent(new Event("change",{bubbles:true}))
  await wait(()=>document.querySelectorAll(".select-item").length===1)
  check(one(".select-item").textContent.includes("测试一"),"wrong group")
  await click(".ping")
  await wait(()=>one(".ping.has-result"))
  check(one(".ping").textContent.includes("协议不同")&&one(".ping").textContent.includes("49 ms"),"missing ping")
  check(one(".play-rows").scrollWidth<=one(".play-rows").clientWidth,"server overflow")
  await click(".ping")
  await click("[aria-label='测试一 更多操作']")
  await click("服务器详情")
  await wait(dialog)
  check(dialog().textContent.includes("协议版本不同")&&dialog().textContent.includes("测试服"),"missing server details")
  await dismiss()
  check(calls.filter(cmd=>cmd==="server_status").length===1,"repeat ping escaped cooldown")
  groups.value="g:红石"
  groups.dispatchEvent(new Event("change",{bubbles:true}))
  await wait(()=>one(".select-item").textContent.includes("测试二"))
  await click(".ping")
  await wait(()=>one(".ping").textContent.includes("检测超时"))
  check(!one(".ping").textContent.includes("离线"),"timeout shown as offline")
  groups.value=""
  groups.dispatchEvent(new Event("change",{bubbles:true}))
  await click("[aria-label='测试一 更多操作']")
  await click("编辑服务器")
  await wait(dialog)
  const group=one("dialog input[list]")
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(group,"自定义分组")
  group.dispatchEvent(new Event("input",{bubbles:true}))
  await click("保存")
  await wait(()=>!dialog()&&one(".play-rows").textContent.includes("自定义分组"))
  check(calls.join(",")==="world_size,server_status,server_status,validate_server","unexpected commands "+calls)
}
run().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled,metrics:{calls}})
})
