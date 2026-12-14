import {createElement} from "react"
import {createRoot} from "react-dom/client"
import {Schematics} from "../src/Schematics"
import {calls,source} from "./schematics.ipc"
import "../src/style.css"
import "../src/market.css"
import "../src/resource-center.css"

const failures=[],unhandled=[]
const root=createRoot(document.getElementById("root"))
const profile={id:"src",name:"来源实例",version:"26.2",loader:"fabric201"}
const profiles=[profile,{...profile,id:"dest",name:"目标实例"}]
const first=s=>document.querySelector(s)
const button=s=>[...document.querySelectorAll("button")].find(n=>n.textContent.trim()===s)
const content=s=>first("#root").textContent.includes(s)
const dialog=()=>first("dialog[open]")
const check=(v,s)=>{if(!v)throw Error(s)}
window.addEventListener("unhandledrejection",e=>unhandled.push(String(e.reason)))
async function wait(fn){
  const start=performance.now()
  while(!fn()){
    await new Promise(r=>requestAnimationFrame(r))
    check(performance.now()-start<5000,"timeout "+fn+" "+first("[role=alert]")?.textContent)
  }
}
async function click(s){
  try {await wait(()=>button(s)&&!button(s).disabled)}
  catch(e){throw Error(s+" "+String(e)+" "+first("#root").textContent.slice(0,200))}
  button(s).click()
}
function type(selector,text){
  const node=first(selector)
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(node,text)
  node.dispatchEvent(new Event("input",{bubbles:true}))
}
function render(key){
  root.render(createElement("main",{style:{width:532,padding:10,overflow:"auto"}},createElement(Schematics,{key,profiles,profile,locked:false,choose:()=>{throw Error("changed managed profile")}})))
}
async function run(){
  render("initial")
  await wait(()=>content(source))
  check(first("main").scrollWidth<=first("main").clientWidth,"overflow")
  first('[aria-label="收藏 '+source+'"]').click()
  await click("仅收藏")
  await wait(()=>document.querySelectorAll(".rb-item").length===1)
  first(".rb-item").click()
  await wait(()=>content("minecraft:stone")&&content("50 × 12 × 23")&&content("相同.litematic"))
  type('[aria-label="搜索方块 ID"]',"wire")
  await wait(()=>content("minecraft:redstone_wire")&&!content("minecraft:stone"))
  await click("编辑分类")
  await wait(()=>dialog())
  type("dialog input","电路")
  await click("保存分类")
  await wait(()=>!dialog()&&content("电路"))
  await click("导出投影")
  await click("取消")
  await wait(()=>!dialog())
  check(!calls.includes("export_schematic"),"export without permission")
  await click("导出投影")
  await click("确认导出")
  await wait(()=>content("exports/RedTick-demo.litematic"))
  await click("复制投影")
  await wait(()=>dialog())
  check(dialog().textContent.includes("目标实例"),"copy preview wrong target")
  await click("确认复制")
  await wait(()=>content("已复制到「目标实例」"))
  render("reopen")
  await wait(()=>first('[aria-label="取消收藏 '+source+'"]')&&content("电路")&&button("导入投影"))
  type('[aria-label="搜索投影"]',"电路")
  await wait(()=>document.querySelectorAll(".rb-item").length===1)
  await click("导入投影")
  await wait(()=>dialog())
  check(dialog().textContent.includes("来源实例"),"import preview wrong target")
  await click("取消")
  await wait(()=>!dialog())
  check(calls.filter(cmd=>cmd==="copy_world").length===1,"import without permission")
  await click("导入投影")
  await click("确认复制")
  await wait(()=>content("已复制到「来源实例」")&&document.querySelectorAll(".rb-item").length===3)
}
run().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled,metrics:{calls}})
})
