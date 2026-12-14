import {createElement} from "react"
import {createRoot} from "react-dom/client"
import {Preferences,defaults} from "../src/Preferences"
import {calls,fixture} from "./stats.ipc"
import "../src/style.css"

const failures=[],unhandled=[]
window.addEventListener("unhandledrejection",e=>unhandled.push(String(e.reason)))
const root=createRoot(document.querySelector("#root"))
const first={name:"红石实验",id:"first",inherit:true,mode:"balanced",version:"26.2",loader:"fabric201",limit:null}
const second={...first,id:"second",name:"很长的实例名".repeat(6),version:"1.20.1",loader:"vanilla",inherit:false}
const profiles=[first,second,{...second,id:"archive",name:"归档实例",archived:true}]
const body=()=>document.querySelector("#root").textContent
const button=title=>[...document.querySelectorAll("button")].find(el=>el.textContent.trim()===title)
const select=label=>document.querySelector('select[aria-label="'+label+'"]')
function choose(label,value){
  const el=select(label)
  el.value=value
  el.dispatchEvent(new Event("change",{bubbles:true}))
}
function check(ok,msg){if(!ok)throw Error(msg)}
async function wait(ready){
  const t=performance.now()
  while(!ready()){
    await new Promise(r=>requestAnimationFrame(r))
    check(performance.now()-t<4500,"timeout "+ready)
  }
}
async function run(){
  let edited=""
  const main={height:"100vh",width:Math.min(680,innerWidth-300),padding:20,overflow:"auto",background:"var(--bg-main)"}
  root.render(createElement("main",{style:main},createElement(Preferences,{
    settings:{value:{...defaults,java:8}},profiles,current:first,section:"stats",locked:false,
    edit:p=>{edited=p.id}
  })))
  await wait(()=>body().includes("统计测试世界")&&body().includes("版本不兼容"))
  check(document.querySelectorAll(".stats-bars [role=listitem]").length===7,"7 days")
  check(!calls.includes("resource_project"),"automatic network")
  check(!select("查看建议").textContent.includes("归档实例"),"archived advice")
  choose("统计范围","second")
  await wait(()=>body().includes("暂无游戏记录"))
  check(!body().includes("统计测试世界"),"scope leakage")
  check(select("查看建议").value==="first","changed advice")
  button("每周").click()
  await wait(()=>document.querySelectorAll(".stats-bars [role=listitem]").length===8)
  choose("查看建议","second")
  await wait(()=>body().includes("此版本使用 Java 17"))
  check(!button("查询兼容模组"),"vanilla recommendation")
  button("编辑实例").click()
  check(edited==="second","wrong edit")
  const pane=document.querySelector("main")
  check(pane.scrollWidth<=pane.clientWidth,"long name overflow")
  fixture.bad=true
  button("刷新").click()
  await wait(()=>body().includes("原记录未重置"))
  check(!body().includes("累计进程时长"),"stale totals")
  fixture.bad=false
  button("刷新").click()
  await wait(()=>body().includes("累计进程时长"))
  choose("统计范围","")
  choose("查看建议","first")
  await wait(()=>button("查询兼容模组"))
  button("查询兼容模组").click()
  await wait(()=>body().includes("Sodium fixture42")&&body().includes("查询失败"))
  check(!body().includes("FerriteCore fixture42"),"incompatible loader")
  check(body().includes("未找到匹配"),"absent release")
  check(calls.filter(c=>c==="resource_project").length===3,"request count")
  check(calls.every(c=>["runtime_required","memory_budget","game_stats","resource_project"].includes(c)),"unexpected IPC")
  check(pane.scrollWidth<=pane.clientWidth,"results overflow")
}
run().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled,metrics:{calls}})
})
