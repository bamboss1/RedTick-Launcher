import {unhandled} from "./layout.ipc"
import {events} from "./downloads.ipc"
import "../src/main.tsx"

const failures=[]
const get=(selector,index=0)=>document.querySelectorAll(selector)[index]
const visible=()=>get("dialog.drawer")?.textContent??""
const action=text=>[...document.querySelectorAll("dialog.drawer button")].find(b=>b.textContent===text)
function check(ok,label){if(!ok)throw Error(label)}
async function until(fn,label){
  const start=performance.now()
  while(!fn()){
    if(performance.now()-start>4200)throw Error(label)
    await new Promise(resolve=>requestAnimationFrame(resolve))
  }
}
async function scenario(){
  await until(()=>get(".pick-profile")&&get(".rail button",2),"profiles")
  get(".rail button",2).click()
  await until(()=>get(".sidebar .side-link",2),"settings")
  get(".sidebar .side-link",2).click()
  await until(()=>get(".setting-row button")?.textContent.includes("查看任务"),"network")
  get(".setting-row button").click()
  await until(()=>action("继续安装")&&action("重试校验"),"restored tasks")
  check(!events.length&&!get(".rt-download-indicator"),"automatic resume")
  check(visible().includes("预览已失效")&&visible().includes("26.2 Fabric 0.19.3"),"missing target or preview")
  const resume=action("继续安装")
  resume.click();resume.click()
  await until(()=>visible().includes("50%")&&visible().includes("待处理 50 KiB")&&get(".rt-download-indicator"),"real progress")
  check(action("重试校验").disabled,"concurrent job allowed")
  check(get("dialog.drawer").scrollWidth<=get("dialog.drawer").clientWidth,"drawer overflow")
  action("暂停").click()
  await until(()=>visible().includes("已暂停")&&!get(".rt-download-indicator"),"pause")
  action("继续安装").click()
  await until(()=>action("重试安装")&&visible().includes("模拟网络中断"),"retry after network loss")
  action("重试安装").click()
  await until(()=>visible().includes("已完成")&&!visible().includes("模拟网络中断"),"installation complete")
  action("重试校验").click()
  await until(()=>action("取消")&&visible().includes("50%"),"repair")
  action("取消").click()
  await until(()=>visible().includes("已取消")&&!get(".rt-download-indicator"),"cancel")
  check(!action("重试校验")&&!action("继续校验"),"cancelled repair offered again")
  action("移除记录").click()
  await until(()=>!visible().includes("中断的安装"),"forget")
  check(events.join(",")==="install,pause,install,install,repair,cancel,forget","sequence")
}
scenario().catch(error=>failures.push(String(error))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,
    failures,unhandled:[...unhandled],metrics:{events}})
})
