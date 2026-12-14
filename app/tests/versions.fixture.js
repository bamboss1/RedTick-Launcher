import {calls,unhandled} from "./layout.ipc"
import {queries} from "./versions.ipc"
import "../src/main.tsx"

const failures=[],metrics={queries}
const one=s=>document.querySelector(s)
const find=(selector,text)=>[...document.querySelectorAll(selector)].find(el=>el.textContent.trim()===text)
const heading=title=>[...document.querySelectorAll(".rt-version-heading")].find(el=>el.textContent.startsWith(title))
const ids=()=>[...document.querySelectorAll(".rt-version-option b")].map(el=>el.textContent).join()
const latest="26.4,26.4-snapshot-10,26.4.1-rc-1"
function search(value){
  const field=one(".rt-install-search input")
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(field,value)
  field.dispatchEvent(new Event("input",{bubbles:true}))
}
function check(ok,name){if(!ok)throw Error(name)}
async function ready(test,name){
  const end=performance.now()+5000
  while(!test()){if(performance.now()>end)throw Error(name);await new Promise(r=>requestAnimationFrame(r))}
}
async function measure(){
  await ready(()=>one(".launch"),"home")
  document.querySelectorAll(".rail button")[1].click()
  await ready(()=>find(".side-link","游戏下载"),"no game page")
  find(".side-link","游戏下载").click()
  await ready(()=>ids()===latest,"latest order")
  metrics.latest=ids()
  metrics.rows=[...document.querySelectorAll(".rt-version-heading small")].reduce((sum,el)=>sum+parseInt(el.textContent),0)
  check(metrics.rows===803,"incomplete historical index")
  for(const name of ["26.x","1.2x","1.1x","1.0 – 1.9"])
    check(heading(name)?.getAttribute("aria-expanded")==="false",name)
  heading("1.2x").click()
  await ready(()=>find(".rt-version-series button","1.20"),"missing series")
  find(".rt-version-series button","1.20").click()
  await ready(()=>ids().split(",").length===23&&!ids().includes("1.21."),"series selection")
  one(".rt-version-more").click()
  await ready(()=>ids().split(",").length===43,"series pagination")
  search("1.21.1")
  await ready(()=>one(".rt-version-option b")?.textContent==="1.21.1","exact id buried by 1.21.11")
  search("24W03A")
  await ready(()=>ids()==="24w03a","weekly snapshot")
  find(".rt-version-option b","24w03a").click()
  await ready(()=>one(".rt-profile-version")?.textContent.includes("24w03a"),"wrong draft")
  one(".rt-install-form button.ghost").click()
  await ready(()=>!one(".rt-install-form"),"return to list")
  find(".rt-versions-filter button","预发布").click()
  await ready(()=>heading("1.1x")&&heading("26.x")&&ids()==="26.4.1-rc-1","pre filter")
  heading("1.1x").click()
  await ready(()=>ids().includes("1.19")&&!ids().includes("26.4-snapshot-10"),"pre filter names")
  search("1.14 pre-release 4")
  await ready(()=>ids()==="1.14 Pre-Release 4","legacy pre-release")
  search("3d SHAREWARE")
  await ready(()=>ids()==="3D Shareware v1.34","search across filters")
  check(!queries.length,"premature online requests")
  find(".rt-versions button","官方目录").click()
  await ready(()=>ids()===latest&&heading("早期 Beta"),"online latest order")
  search("b1.7.3")
  await ready(()=>ids()==="b1.7.3"&&one(".rt-version-option small")?.textContent.includes("旧式客户端未适配"),"old beta")
  check(one(".rt-version-action").textContent.includes("仅看资料"),"unavailable action")
  one(".rt-version-option").click()
  await ready(()=>one(".official-detail dl"),"missing detail")
  check(!one(".official-detail button.primary")&&one(".official-detail dl").textContent.includes("旧式启动流程"),"unreviewed version reached installer or lacked an explanation")
  one(".official-detail button.ghost").click()
  await ready(()=>one(".rt-install-search input"),"return to catalogue")
  search("1.20.1")
  await ready(()=>one(".rt-version-option b")?.textContent==="1.20.1","available version")
  one(".rt-version-option").click()
  await ready(()=>find(".official-detail button","选择安装配置"),"missing install")
  find(".official-detail button","选择安装配置").click()
  await ready(()=>one(".rt-profile-version")?.textContent.includes("1.20.1"),"official draft")
  check(!calls.has("install_version")&&!calls.has("play_local"),"selection side effect")
  one(".rt-install-form button.ghost").click()
  await ready(()=>one(".official-detail button.ghost"),"back to details")
  one(".official-detail button.ghost").click()
  await ready(()=>find(".official-catalogue button","游戏下载"),"back to catalogue")
  find(".official-catalogue button","游戏下载").click()
  await ready(()=>find(".rt-versions-filter button","全部"),"back to local")
  find(".rt-versions-filter button","全部").click()
  await ready(()=>ids()===latest,"reset filter")
  await document.fonts.ready
  const area=one(".main-scroll")
  check(area.scrollWidth<=area.clientWidth+1,"horizontal overflow")
}
measure().catch(e=>failures.push(String(e))).finally(()=>parent.report({
  scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,
  failures,unhandled:[...unhandled],metrics
}))
