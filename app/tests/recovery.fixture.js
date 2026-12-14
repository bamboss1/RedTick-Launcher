// This exercises the production React hierarchy against synthetic faults only.
// Neither a real game launch nor a real disk or network operation is performed.
import {calls,restoreBook,finishSession,unhandled} from "./layout.ipc"
import "../src/main.tsx"

const failures=[]
const get=(selector,i=0)=>document.querySelectorAll(selector)[i]
const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve))
const check=(ok,label)=>{if(!ok)throw Error(label)}
async function until(check,label){
  const start=performance.now()
  while(!check()){
    if(performance.now()-start>3500)throw Error(label)
    await frame()
  }
}
async function measure(){
  await until(()=>get(".feedback")?.textContent.includes("配置读取失败")&&get(".pick-profile"),"initial config error")
  check(get(".launch").disabled,"launch not locked after failed settings read")
  check(localStorage.getItem("rt.playbook.v1")==="{bad json","corrupt record overwritten")
  restoreBook()
  get(".feedback button").click()
  await until(()=>get(".select-item")&&!get(".feedback")&&!get(".launch").disabled,"preference and playbook retry")
  get(".select-item").click()
  await until(()=>get(".chosen-target")&&get(".checkline input")?.checked,"quick target unavailable")
  for(let i=0;i<30;i++){
    const launch=get(".launch")
    launch.click();launch.click()
    await until(()=>finishSession&&get(".launch").disabled,"missing session lock "+i)
    finishSession()
    await until(()=>calls.get("play_local")===i+1&&!get(".launch").disabled&&
      get(".feedback")?.textContent.includes("模拟启动失败"),"failed session lock "+i)
    await until(()=>get(".checkline input")?.checked,"wrong quick play state "+i)
  }
  get('button[aria-label="关闭提示"]').click()
  get(".rail button",2).click()
  await until(()=>get(".setting-row"),"settings")
  get(".sidebar .side-link",2).click()
  await until(()=>get(".setting-row button")?.textContent.includes("查看任务"),"network settings")
  get(".setting-row button",1).click()
  await until(()=>get(".rt-downloads")?.textContent.includes("上次任务中断"),"missing recovery notice")
  check(get(".rt-downloads").textContent.includes("继续校验")&&!calls.get("install_version"),"unexpected automatic retry")
  get("dialog .dialog-head button").click()
  get(".rail button").click()
  await until(()=>get(".feedback")?.textContent.includes("准备游戏文件"),"missing first-use guidance")
  get(".launch").click()
  await until(()=>get(".rt-downloads>.row>button"),"missing confirmation")
  check(!calls.get("install_version")&&calls.get("play_local")===30,"downloaded or started without confirmation")
  get(".rt-downloads>.row>button").click()
  await until(()=>calls.get("install_version")===1&&!get(".feedback")?.textContent.includes("准备游戏文件"),"repair failed")
  get("dialog .dialog-head button").click()
  get(".rail button",1).click()
  await until(()=>get(".resource-manager"),"resources after repair")
  get(".resource-manager").click()
  await until(()=>get(".recovery-workspace"),"workspace recovery")
  check(get(".rail")&&get(".titlebar")&&get(".recovery-workspace").textContent.includes("UI-02"),"lost navigation")
  check(calls.get("ui_failure")===1,"missing or repeated error log")
  get(".recovery-workspace button").click()
  await until(()=>get(".management-tabs")&&!get(".recovery-workspace"),"recovery action")
  await until(()=>get(".managed-mods .rb-empty"),"inventory retry")
  check(calls.get("resource_inventory")===2&&calls.get("mod_report")===1,"repeated inventory scan")
  check(calls.get("profiles")===1&&calls.get("preferences")===2,"root state reloaded")
  check(calls.get("play_local")===30,"replayed launch")
}
measure().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,
    unhandled:[...unhandled],metrics:{calls:Object.fromEntries(calls)}})
})
