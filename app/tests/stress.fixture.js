// Headless Edge, production React, synthetic IPC only. Measurements include the
// UI transition and frame scheduling, not real game files, WebView2 or network.
import {unhandled,calls} from "./layout.ipc"
import "../src/main.tsx"

const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve))
const all=s=>document.querySelectorAll(s)
const first=s=>document.querySelector(s)
const metrics={},failures=[]
const ms=t=>Math.round(performance.now()-t)
const check=(ok,detail)=>{if(!ok)throw new Error(detail)}
async function step(name,run,ready){
  const start=performance.now()
  run()
  do{
    await frame()
    if(ms(start)>10000)throw new Error(name+" timeout")
  }while(!ready())
  await frame()
  metrics[name]=ms(start)
}
function readyList(root,selector,n){
  const container=first(root+" .rt-row-blocks")
  if(!container)return all(root+" "+selector).length===n
  const count=Array.from(container.children).reduce((sum,e)=>sum+Number(e.dataset.count),0)
  return count===n&&Number(container.dataset.total)===n&&!!container.querySelector(selector)
}
async function measure(){
  await step("quickMs",()=>{},()=>readyList(".play-rows",".play-item",1000)&&first(".play-item small.ellipsis")?.textContent.includes("26.3"))
  check(readyList(".profile-list",".profile-line",100),"instance count")
  const middle=()=>first('.select-item b[title="存档479"]')
  metrics.quickMounted=all(".play-item").length
  await step("scrollMs",()=>{first(".play-rows").scrollTop=479*70-170},middle)
  await step("selectMs",()=>middle().click(),()=>first(".chosen-target")?.textContent.includes("存档479"))
  await step("instanceMs",()=>first(".pick-profile").click(),()=>!first(".chosen-target")&&first(".filters")&&readyList(".play-rows",".play-item",1000))
  await step("filterServersMs",()=>all(".filters button")[2].click(),()=>readyList(".play-rows",".play-item",500))
  check(all(".ping").length===all(".play-item").length,"server filter")
  await step("lastServerMs",()=>{first(".play-rows").scrollTop=first(".play-rows").scrollHeight},()=>first('.select-item b[title="服务器499"]'))
  await step("settingsMs",()=>all(".rail button")[2].click(),()=>first(".setting-row"))
  await step("libraryMs",()=>all(".rail button")[1].click(),()=>first(".resource-manager"))
  await step("modsMs",()=>first(".resource-manager").click(),()=>readyList(".managed-mods",".rb-line",1000))
  metrics.modsMounted=all(".managed-mods .rb-line").length
  check(Array.from(all(".mod-item")).every(row=>!!row.querySelector(".rb-dependents")===(row.id!=="rt-mod-version999")),"dependents")
  await step("lastModMs",()=>first(".managed-mods .rt-row-block:last-child, #rt-mod-version999").scrollIntoView({block:"end"}),()=>first("#rt-mod-version999"))
  check(!first("#rt-mod-version999 .rb-dependents"),"last mod has no dependent")
  await step("modSearchMs",()=>{
    const input=first(".rb-installed-tools input")
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,"模组701")
    input.dispatchEvent(new Event("input",{bubbles:true}))
  },()=>all(".rb-line").length===1)
  check(first(".rb-line b").textContent==="压力模组701"&&first(".rb-dependents"),"search changed dependency status")
  await step("modDependenciesMs",()=>first(".mod-summary").click(),()=>first(".mod-users button"))
  check(first(".mod-users button").textContent==="压力模组702","missing reverse dependency")
  check(first(".mod-relations li button").textContent.includes("压力模组700"),"missing required dependency")
  await step("jumpMs",()=>first(".mod-users button").click(),()=>first("#rt-mod-version702 .mod-relations"))
  check(first("#rt-mod-version702 .mod-summary").getBoundingClientRect().top<innerHeight,"dependency jump offscreen")
  check(calls.get("mod_report")===1&&!calls.get("resource_project"),"local search should not rescan or fetch projects")
  metrics.calls=Object.fromEntries(calls)
}
measure().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled:[...unhandled],metrics})
})
