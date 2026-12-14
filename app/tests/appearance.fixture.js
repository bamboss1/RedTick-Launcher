// Real app and local settings store with in-memory WebView storage and mock IPC.
import {calls,unhandled} from "./layout.ipc"
import "../src/main.tsx"

const failures=[],metrics={},all=s=>[...document.querySelectorAll(s)],one=s=>document.querySelector(s)
const frame=()=>new Promise(done=>requestAnimationFrame(done))
async function ready(check,label){
  const end=performance.now()+5000
  while(!check()){if(performance.now()>end)throw Error(label);await frame()}
  await frame()
}
function check(value,message){if(!value)failures.push(message)}
const select=(node,value)=>{node.value=value;node.dispatchEvent(new Event("change",{bubbles:true}))}
const rail=i=>all(".rail button")[i].click()
const side=i=>all(".sidebar .side-link")[i].click()
async function inspect(page){
  await frame();await frame()
  const root=one("#root")
  check(root.scrollWidth<=innerWidth+1,page+" horizontal scroll")
  const leaks=[...new Set(document.body.innerText.split(/\n/).filter(t=>/[\u3400-\u9fff]/u.test(t)&&!t.includes("极寒群岛")&&!/(统计测试世界|云杉河谷|联机服务器|原版探索|生存建造|红石实验室)/.test(t)&&!t.includes("设置")&&!/^(简体中文|示例作者)$/.test(t)).map(t=>t.slice(0,45)))]
  const clipped=all("button").filter(el=>el.clientWidth>0&&el.scrollWidth>el.clientWidth+2&&!el.querySelector(".ellipsis")).map(el=>el.textContent.slice(0,28))
  check(leaks.length===0,page+" untranslated: "+leaks.slice(0,3))
  check(clipped.length===0,page+" clipped: "+clipped.slice(0,3))
  metrics[page]=[...leaks.slice(0,8),...clipped.slice(0,8).map(t=>"overflow "+t)]
}
async function measure(){
  await ready(()=>one(".pick-profile"),"home")
  const root=document.documentElement
  check(root.lang==="zh-CN"&&root.dataset.theme==="dark","defaults")
  rail(2)
  await ready(()=>one(".language-choice"),"settings")
  select(one(".language-choice"),"en")
  await ready(()=>root.lang==="en"&&one(".rail button").textContent==="Play","English rail")
  one(".theme-choice button").click()
  await ready(()=>root.dataset.theme==="light","light")
  check(getComputedStyle(root).colorScheme==="light","native controls")
  const prefs=()=>JSON.parse(localStorage.getItem("rt.display.v1"))
  check(prefs().language==="en"&&prefs().theme==="light","saved")
  for(let i=0;i<6;i++){
    side(i)
    await inspect("settings"+i)
  }
  rail(1)
  await ready(()=>one(".resource-manager"),"resources")
  for(const id of ["game","favorites","mod","world","skins"]){
    one('[data-topic="'+id+'"]').click()
    if(id==="game")await ready(()=>one(".rt-version-option b"),"versions")
    await inspect(id)
    if(id==="mod")check(one(".rb-search input")?.placeholder==="Name or Modrinth URL","resource placeholder")
    if(id==="skins"){
      const sort=one(".filters select")
      check(sort?.options[1].textContent==="Name","localized sort label")
      if(sort){select(sort,"名称");await frame();check(sort.value==="名称","stable sort value")}
    }
  }
  rail(0)
  await ready(()=>one(".pick-profile"),"home")
  check(one(".pick-profile b").textContent==="设置","profile name was translated")
  await inspect("home")
  rail(2)
  await ready(()=>one(".language-choice"),"general")
  select(one(".language-choice"),"zh-CN")
  await ready(()=>one(".rail button").textContent==="启动","switch back")
  all(".theme-choice button")[1].click()
  await ready(()=>root.dataset.theme==="dark","dark")
  check(prefs().language==="zh-CN"&&prefs().theme==="dark","restored")
  select(one(".language-choice"),"en")
  await frame()
  one(".theme-choice button").click()
  await frame()
  // Optional isolated captures use the same interaction path and fixture IDs.
  if(window.name==="shot-profile"){
    rail(0)
    await ready(()=>one(".launch"),"play screenshot")
  }else if(window.name==="shot-mods"||window.name==="shot-manager"){
    rail(1)
    const selector=window.name==="shot-mods"?'[data-topic="mod"]':'[data-topic="game"]'
    await ready(()=>one(selector),"resource screenshot")
    one(selector).click()
    await ready(()=>one(".rt-version-option b")||one(".rb-author"),"resource results")
  }
  check(!calls.has("login")&&!calls.has("play_local")&&!calls.has("save_profile"),"unexpected side effect")
}
measure().catch(e=>failures.push(String(e))).finally(()=>{
  parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,
    unhandled:[...unhandled],metrics})
})
