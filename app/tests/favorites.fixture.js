import {unhandled} from "./layout.ipc"
import {actions,key} from "./favorites.ipc"
import "../src/main.tsx"

const failures=[]
const first=s=>document.querySelector(s)
const all=s=>Array.from(document.querySelectorAll(s))
const button=label=>all("button").find(e=>e.textContent.trim()===label&&!e.closest("[hidden]"))
const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve))
const saved=()=>JSON.parse(localStorage.getItem(key))
function check(ok,message){if(!ok)throw Error(message)}
async function until(predicate,label){
  const end=performance.now()+5000
  while(!predicate()){
    if(performance.now()>end)throw Error(label)
    await frame()
  }
  await frame()
}
async function run(){
  await until(()=>first(".launch")&&first(".profile-line"),"launch")
  all(".rail button")[1].click()
  await until(()=>button("收藏资源"),"resource tab")
  button("收藏资源").click()
  await until(()=>first(".saved-title img"),"loaded thumbnail")
  check(actions.media===1&&!actions.details&&all(".saved-title .rb-cover").length===3,"unexpected project lookup")
  check(all(".rb-result").every(row=>row.scrollWidth<=row.clientWidth+1),"long title overflows")
  button("调整顺序").click()
  await until(()=>button("完成排序"),"reorder mode")
  const filter=first('select[aria-label="收藏分类"]')
  filter.value="mod"
  filter.dispatchEvent(new Event("change",{bubbles:true}))
  await until(()=>all(".saved-title").length===2,"filter")
  first('[aria-label="下移 甲"]').click()
  await until(()=>first('[aria-label="上移 乙"]')?.disabled,"move")
  check(saved()[1].kind==="datapack"&&saved()[0].id==="project2","hidden position changed")
  button("完成排序").click()
  await until(()=>first('[aria-label="安装 乙"]'),"finish")
  first('[aria-label="安装 乙"]').click()
  await until(()=>first(".rb-notes")&&button("此版本与当前实例不匹配")?.disabled,"incompatible")
  check(!actions.plans&&!actions.installs,"incompatible release submitted")
  button("返回").click()
  await until(()=>first('[aria-label="安装 甲"]'),"back from mismatch")
  first('[aria-label="安装 甲"]').click()
  await until(()=>first("section.rb-detail")?.textContent.includes("test.jar"),"compatible preview")
  check(actions.plans===1&&!actions.installs,"unexpected installation")
  check(saved()[2].icon?.endsWith("project1/icon.png"),"old bookmark missing artwork")
  button("确认安装").click()
  await until(()=>first(".saved-title")&&actions.installs===1,"return to saved resources")
  check(all(".saved-title").length===2&&first(".saved-title b").textContent==="乙","filter or order lost")
  const records=saved()
  const update=list=>{
    localStorage.setItem(key,JSON.stringify(list))
    window.dispatchEvent(new Event("rt:resource-bookmarks"))
  }
  const many=Array.from({length:399},(_,i)=>({kind:"mod",id:String(i).padStart(8,"0"),title:"收藏项 "+i}))
  update([...many,records[2]])
  await until(()=>first('.rb .rt-row-blocks[data-total="400"]'),"large library")
  check(all(".saved-title").length<100,"all 400 mounted")
  const viewport=first(".main-scroll")
  viewport.scrollTop=viewport.scrollHeight
  await until(()=>first('[data-saved-row="399"] .saved-title'),"end of list")
  first('[data-saved-row="399"] .saved-title').click()
  await until(()=>button("返回")&&!viewport.scrollTop,"details scroll")
  button("返回").click()
  await until(()=>first('[data-saved-row="399"] .saved-title:focus')&&viewport.scrollTop>20000,"lost position")
  check(actions.plans===1&&actions.installs===1,"title initiated a plan")
  update(records)
  await until(()=>all(".saved-title").length===2,"restore test records")
  const write=localStorage.setItem
  localStorage.setItem=(k,v)=>{
    if(k===key)throw Error("模拟存储已满")
    write(k,v)
  }
  try{
    first('[aria-label="取消收藏 甲"]').click()
    await until(()=>first('.rb [role="alert"]')?.textContent.includes("收藏保存失败"),"storage error")
    check(saved().length===3&&all(".saved-title").length===2,"failed save lost favorites")
  }finally{localStorage.setItem=write}
  update(records)
  await until(()=>!first('.rb [role="alert"]'),"reload")
}
run().catch(e=>failures.push(String(e))).finally(()=>parent.report({
  scenario:window.name,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,failures,unhandled:[...unhandled],metrics:actions
}))
