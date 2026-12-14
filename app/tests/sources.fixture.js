import {calls,unhandled} from "./layout.ipc"
import {queries,decisions} from "./sources.ipc"
import "../src/main.tsx"
const failures=[],one=s=>document.querySelector(s)
const find=(s,t)=>Array.from(document.querySelectorAll(s)).find(el=>el.textContent.trim()===t)
const button=t=>find("button",t)
function check(v,t){if(!v)throw Error(t)}
async function ready(f,t){
  const until=performance.now()+6000
  while(!f()){if(performance.now()>until)throw Error(t);await new Promise(r=>requestAnimationFrame(r))}
}
async function measure(){
  await ready(()=>one(".profile-line")&&one(".launch"),"no home")
  document.querySelectorAll(".rail button")[1].click()
  await ready(()=>button("多源搜索"),"no navigation")
  button("多源搜索").click()
  await ready(()=>one(".ex"),"no search")
  check(!queries.length&&!calls.has("resource_search"),"premature requests")
  one(".ex form button").click()
  await ready(()=>one(".ex").textContent.includes("离线测试")&&find(".ex h3","Smithed"),"no partial results")
  check(queries.length===5&&calls.get("resource_search")===5,"fanout")
  find(".ex button","重试").click()
  await ready(()=>!one(".ex").textContent.includes("离线测试"),"no retry")
  check(queries.length===6&&document.querySelectorAll(".ex-source").length===10,"retry isolation")
  const row=find(".ex h3","Smithed").closest("section")
  row.querySelector(".ex-entry button").click()
  for(const action of ["取消","确认保存"]){
    await ready(()=>button("下载并核对"),"pack unavailable")
    button("下载并核对").click()
    await ready(()=>one("dialog code"),"missing receipt")
    find("dialog button",action).click()
    await ready(()=>!one("dialog"),"not closed")
  }
  check(decisions.join()==="false,true","confirmation")
  check(!calls.has("play_local")&&!calls.has("switch_profile"),"unexpected game action")
  check(one(".ex").scrollWidth<=one(".ex").clientWidth+1,"overflow")
  find(".ex button","GitHub").click()
  await ready(()=>button("查看 RedTick 发行记录"),"github missing")
  button("查看 RedTick 发行记录").click()
  await ready(()=>one(".ex-entry b")?.textContent==="Release fixture","wrong provider")
  check(queries.length===7&&queries.at(-1)==="github","leaked URL")
}
measure().catch(e=>failures.push(String(e))).finally(()=>parent.report({scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled:[...unhandled],metrics:{queries,decisions}}))
