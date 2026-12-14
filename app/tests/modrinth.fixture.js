// Production React with simulated IPC. The fixture never sends a file fingerprint.
import {unhandled,calls} from "./layout.ipc"
import {queries} from "./modrinth.ipc"
import "../src/main.tsx"

const failures=[]
const first=s=>document.querySelector(s)
const all=s=>Array.from(document.querySelectorAll(s))
const action=label=>all("button").find(e=>e.textContent.trim()===label&&!e.closest("[hidden]"))
const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve))
function check(ok,title){if(!ok)throw Error(title)}
async function until(predicate,label){
  const end=performance.now()+5000
  while(!predicate()){
    if(performance.now()>end)throw Error(label)
    await frame()
  }
  await frame()
}
async function measure(){
  await until(()=>first(".profile-line")&&first(".launch"),"launch")
  all(".rail button")[1].click()
  await until(()=>first(".resource-manager"),"resources")
  first(".resource-manager").click()
  await until(()=>all(".mod-item").length===2,"mods")
  first(".mod-bulk input").click()
  await until(()=>action("识别来源"),"multi-select")
  action("识别来源").click()
  await until(()=>first("dialog")?.textContent.includes("SHA-512"),"consent")
  check(!queries.length,"automatic fingerprint")
  action("取消").click()
  await until(()=>!first("dialog"),"close")
  check(!queries.length,"cancel sent fingerprints")
  action("识别来源").click()
  await until(()=>action("确认查询"),"consent again")
  action("确认查询").click()
  await until(()=>action("重新查询")&&first("dialog")?.textContent.includes("测试网络中断"),"failure feedback")
  action("重新查询").click()
  await until(()=>action("查看版本")&&action("查看更新 1.0"),"result")
  check(first("dialog").textContent.includes("未找到可核实"),"unmatched result")
  check(first("dialog").scrollWidth<=first("dialog").clientWidth+1,"dialog overflow")
  action("查看版本").click()
  const history=()=>first('select[aria-label="选择资源版本"]')
  await until(()=>history()?.value==="00001249"&&first(".rb-notes")?.textContent==="00001249","exact match")
  check(history().options.length===51,"last page count")
  check(action("测试版仅可查看")?.disabled,"beta was actionable")
  check(first('button[aria-label="较早版本"]')?.disabled,"last page button")
  first('button[aria-label="较新版本"]').click()
  await until(()=>history()?.value==="00001140"&&first(".rb-notes")?.textContent==="00001140","newer page")
  check(history().options.length===60,"full page count")
  first('button[aria-label="较早版本"]').click()
  await until(()=>history()?.value==="00001200","older page")
  first(".rb-detail button").click()
  await until(()=>action("识别来源"),"return to selection")
  action("识别来源").click()
  await until(()=>action("确认查询"),"new confirmation")
  action("确认查询").click()
  await until(()=>action("查看更新 1.0"),"matched update")
  action("查看更新 1.0").click()
  await until(()=>history()?.value==="00000000"&&first(".rb-notes")?.textContent==="00000000","exact update")
  check(action("查看安装清单")&&!action("查看安装清单").disabled,"stable release preview")
  check(queries.length===3&&!calls.has("resource_install")&&!calls.has("resource_plan"),"unexpected write or IPC")
}
measure().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,
    failures,unhandled:[...unhandled],metrics:{confirmedQueries:queries.length}})
})
