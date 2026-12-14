import {createElement} from "react"
import {createRoot} from "react-dom/client"
import {Worlds} from "../src/Worlds"
import {Diagnostics} from "../src/Diagnostics"
import {calls} from "./history.ipc"
import "../src/style.css"
import "../src/settings.css"

const failures=[],unhandled=[]
const root=createRoot(document.getElementById("root"))
const profile={id:"managed",name:"本地测试",version:"26.2"}
const first=s=>document.querySelector(s)
const button=(s,root=document)=>[...root.querySelectorAll("button")].find(n=>n.textContent.trim()===s)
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
  await wait(()=>button(s)&&!button(s).disabled)
  button(s).click()
}
async function run(){
  root.render(createElement("main",{style:{width:560,padding:10,overflow:"auto"}},createElement(Worlds,{profile})))
  await click("创建备份")
  await wait(()=>dialog())
  const input=first("dialog input[maxlength]")
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,"远行前")
  input.dispatchEvent(new Event("input",{bubbles:true}))
  first("dialog input[type=checkbox]").click()
  await click("确认复制")
  await wait(()=>content("副本已校验")&&content("不可混淆"))
  check(first(".backup-entry").textContent.includes("不可混淆"),"wrong order")
  await click("备份设置")
  await wait(()=>dialog())
  check(dialog().scrollWidth<=dialog().clientWidth,"policy overflow")
  first("dialog input[type=checkbox]").click()
  await click("保存备份设置")
  await wait(()=>content("退出备份已开启"))
  await click("选择世界备份")
  await click("历史")
  await wait(()=>content("测试记录")&&!content("不可混淆"))
  await click("校验")
  await wait(()=>content("备份校验通过"))
  await click("恢复为新副本")
  await wait(()=>dialog())
  check(dialog().textContent.includes("不覆盖原文件"),"missing restore warning")
  await click("取消")
  await click("导出")
  await click("确认导出")
  await wait(()=>content("exports/backup.zip"))
  await click("删除")
  await wait(()=>dialog())
  await click("取消")
  check(!calls.includes("delete_backup"),"deleted without consent")
  await click("删除")
  await click("确认删除这份备份")
  await wait(()=>content("这个世界还没有备份"))
  check(calls.filter(x=>x==="copy_world").length===1,"restore after cancel")
  let repaired=false
  root.render(createElement(Diagnostics,{profile,actions:{mods:()=>{repaired=true}}}))
  await click("分析最新日志")
  await wait(()=>content("可能原因")&&content("missing dependency"))
  await click("检查模组与前置")
  check(repaired&&!calls.includes("export_game_diagnosis"),"unexpected action")
  await click("导出脱敏摘要")
  await wait(()=>content("已保存到启动器"))
}
run().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled,metrics:{calls}})
})
