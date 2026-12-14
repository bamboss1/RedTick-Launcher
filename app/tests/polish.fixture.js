// Real React UI, in-memory test data. Never use native APIs or contact a provider.
import {calls,unhandled} from "./layout.ipc"
import {searches} from "./polish.ipc"
import "../src/main.tsx"

const failures=[]
const one=selector=>document.querySelector(selector)
const buttons=selector=>Array.from(document.querySelectorAll(selector))
const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve))
function check(ok,title){if(!ok)throw Error(title)}
async function until(predicate,label){
  const limit=performance.now()+4000
  while(!predicate()){
    if(performance.now()>limit)throw Error(label)
    await frame()
  }
}
async function press(key,ctrlKey=false){
  document.activeElement.dispatchEvent(new KeyboardEvent("keydown",{key,ctrlKey,bubbles:true,cancelable:true}))
  await frame()
}
async function measure(){
  await until(()=>one(".profile-line .more")&&one(".launch"),"no launch panel")
  const trigger=one(".profile-line .more")
  trigger.focus()
  trigger.click()
  await until(()=>one(".flyout"),"menu missing")
  const options=buttons(".flyout button:enabled")
  await press("End")
  check(document.activeElement===options.at(-1),"end key")
  await press("Home")
  check(document.activeElement===options[0],"home key")
  await press("Escape")
  check(!one(".flyout")&&document.activeElement===trigger,"menu return focus")
  await press("F1")
  await until(()=>one("dialog[open] .help-body"),"help unavailable")
  await press("2",true)
  check(one(".launch"),"shortcut escaped modal")
  buttons(".help-body .tabs button").at(-1).click()
  await until(()=>one(".issue-template"),"no feedback")
  const field=one(".issue-template")
  field.focus()
  check(field.readOnly&&field.selectionEnd===field.value.length&&!field.value.includes("极寒群岛"),"feedback privacy")
  check(one("dialog").scrollWidth<=one("dialog").clientWidth+1,"help overflow")
  one("dialog button[aria-label=关闭]").click()
  await until(()=>!one("dialog")&&document.activeElement===trigger,"dialog focus restore")
  await press("3",true)
  await until(()=>one(".prefs"),"settings shortcut")
  buttons(".sidebar .side-link")[4].click()
  await until(()=>one(".about-links"),"about not found")
  buttons(".about-links button")[1].click()
  await until(()=>one(".help-body")?.textContent.includes("哪些信息"),"privacy missing")
  one("dialog button[aria-label=关闭]").click()
  await frame()
  await press("2",true)
  await until(()=>one(".resource-manager"),"library shortcut")
  one('[data-topic="mod"]').click()
  await until(()=>one(".main-scroll [role=alert]")?.textContent.includes("网络不可用"),"offline state")
  await press("f",true)
  check(document.activeElement===one(".rb-search input"),"find wrong input")
  one(".main-scroll [role=alert] button").click()
  await until(()=>one(".rb-result"),"retry failed")
  check(searches===2,"unexpected network requests")
  await press("1",true)
  await until(()=>one(".launch"),"start shortcut")
  buttons(".segments button")[1].click()
  await until(()=>one(".account-limit button"),"missing login explanation")
  one(".account-limit button").click()
  await until(()=>one(".help-body")?.textContent.includes("尚未开放正版登录"),"account help")
  check(!calls.has("login")&&!calls.has("play_local"),"unexpected login or launch")
}
measure().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,
    unhandled:[...unhandled],metrics:{searches}})
})
