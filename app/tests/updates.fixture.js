import {createElement} from "react"
import {createRoot} from "react-dom/client"
import {UpdateHistory} from "../src/UpdateHistory"
import {metrics,unhandled} from "./updates.ipc"
import "../src/style.css"
import "../src/market.css"
import "../src/managed-mods.css"

const profile={id:"managed",name:"管理实例",version:"26.2"}
const root=createRoot(document.getElementById("root"))
const failures=[]
const all=selector=>[...document.querySelectorAll(selector)]
const button=text=>all("button").find(el=>el.textContent===text)
const dialog=()=>document.querySelector("dialog[open]")
function check(value,error){if(!value)throw Error(error)}
async function until(test){
  const start=performance.now()
  do{
    await new Promise(resolve=>requestAnimationFrame(resolve))
    if(performance.now()-start>5000)throw Error("timeout "+test)
  }while(!test())
}
async function run(){
  let refreshed=0,message=""
  const render=disabled=>root.render(createElement(UpdateHistory,{
    disabled,profile,refresh(){refreshed++},report(text){message=text}
  }))
  render(true)
  await until(()=>button("更新历史")?.disabled)
  button("更新历史").click()
  check(metrics.listed===0,"locked profile")
  render(false)
  await until(()=>button("更新历史")&&!button("更新历史").disabled)
  button("更新历史").click()
  await until(()=>button("查看记录"))
  check(dialog().textContent.includes("已跳过"),"missing damaged record warning")
  button("查看记录").click()
  await until(()=>button("返回"))
  check(!button("确认回退"),"cannot apply stale batch")
  button("返回").click()
  await until(()=>button("预览回退"))
  button("预览回退").click()
  await until(()=>button("确认回退"))
  const preview=dialog().textContent
  check(preview.includes("备份")&&preview.includes("管理实例")&&preview.includes("新增前置")&&all(".update-history li").length===3,"incomplete preview")
  button("返回").click()
  await until(()=>button("预览回退"))
  check(metrics.submitted===0,"submitted without confirmation")
  button("预览回退").click()
  await until(()=>button("确认回退"))
  button("确认回退").click()
  await until(()=>dialog()?.textContent.includes("文件已变化"))
  check(refreshed===0&&metrics.submitted===1,"failure lost")
  button("确认回退").click()
  await until(()=>!dialog()&&refreshed===1)
  check(metrics.submitted===2&&message.includes("管理实例")&&message.includes("3 个文件"),"success missing")
  button("更新历史").click()
  await until(()=>button("预览回退"))
  button("预览回退").click()
  await until(()=>button("确认回退"))
  check(dialog().scrollWidth<=dialog().clientWidth,"horizontal overflow")
}
run().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled,metrics})
})
