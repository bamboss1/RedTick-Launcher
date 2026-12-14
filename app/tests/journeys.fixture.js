import {calls,state,unhandled} from "./journeys.ipc"
import {version} from "../package.json"
import "../src/main.tsx"

// Each timed path starts at a usable launch screen. Transitions to the next
// setup, including switching back from Microsoft to local mode, are untimed.
const metrics={},failures=[]
const baseline=version==="0.8.0-alpha.1"
const reportError=console.error
console.error=(info,...rest)=>{
  unhandled.push(String(info))
  reportError(info,...rest)
}
let count=0,task="setup"
const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve))
const visible=selector=>[...document.querySelectorAll(selector)].filter(e=>e.getClientRects().length)
const get=selector=>visible(selector)[0]
const has=(selector,part)=>visible(selector).some(e=>e.textContent.includes(part))
const check=(test,reason)=>{if(!test)throw Error(task+": "+reason)}
async function until(fn,label,timeout=2700){
  const start=performance.now()
  for(;;){
    const result=fn()
    if(result)return result
    check(performance.now()-start<timeout,label+" / "+document.body.innerText.slice(-420))
    await frame()
  }
}
async function click(selector,text=""){
  const button=await until(()=>{
    const node=visible(selector).find(e=>!e.disabled&&(!text||e.textContent.trim()===text))
    if(!node)return
    node.scrollIntoView({block:"nearest",inline:"nearest",behavior:"instant"})
    const rect=node.getBoundingClientRect()
    const hit=document.elementFromPoint(rect.x+rect.width/2,rect.y+rect.height/2)
    if(node.contains(hit))return node
  },"unavailable button "+selector+" "+text)
  count++
  button.click()
  await frame()
}
const press=(text,container)=>click(container+" button",text)
const home=async()=>{
  if(!get(".launch-column"))await press("启动",".rail")
  await until(()=>get(".launch-column")&&!get(".launch:disabled"),"launch screen")
}
async function journey(key,run){
  task=key
  count=0
  const start=performance.now()
  await run()
  metrics[key]={clicks:count,ms:Math.round(performance.now()-start)}
  task="setup after "+key
}
async function finishInstall(){
  await until(()=>get(".rt-install-form button[type=submit]:enabled"),"ready for confirmation")
  const previous=state.installs
  await click(".rt-install-form button[type=submit]")
  await until(()=>state.installs===previous+1&&get(".rt-install-complete"),"installed")
}
async function quick(){
  if(!get('.quick-link[aria-current="page"]'))await click(".quick-link")
  await until(()=>has(".select-item","上次游玩"),"recent world")
}
async function worlds(){
  await click(".profile-line.current .more")
  await press("存档与备份",".flyout")
}
async function modChange(update){
  await until(()=>has("section.rb-detail",update?"test-1.1.jar":"test-1.0.jar"),"change list")
  check(state.mod===(update?1:0),"applied before review")
  if(update)check(has("section.rb-detail","test-1.0.jar")&&has("section.rb-detail","备份"),"missing replacement or backup notice")
  await click("section.rb-detail .primary")
  await until(()=>state.mod===(update?2:1)&&!get("section.rb-detail"),"installation")
}
function fixturePng(){
  const canvas=document.createElement("canvas")
  canvas.width=canvas.height=64
  const context=canvas.getContext("2d")
  context.fillStyle="#5cbeaf"
  context.fillRect(0,0,64,64)
  const pixels=Uint8Array.from(atob(canvas.toDataURL().split(",")[1]),x=>x.charCodeAt(0))
  const transfer=new DataTransfer()
  transfer.items.add(new File([pixels],"测试.png",{type:"image/png"}))
  return transfer
}
async function run(){
  await until(()=>get(".launch-column")&&has(".profile-list","暂无实例"),"fresh launch")
  await journey("first",async()=>{
    if(!baseline)check(visible(".launch-column .launch, .empty-play button").length===1,"ambiguous first action")
    await click(".start-install",baseline?"先下载游戏":"下载游戏")
    await click(".rt-version-option")
    await press("Fabric",".rt-install-loaders")
    check(!state.installs,"installed before confirmation")
    await finishInstall()
    await click(".rt-install-complete .primary")
    await click(".launch")
    await until(()=>state.games===1&&has(".feedback","已正常退出"),"normal exit")
    check(!state.worldRequests,"unexpected direct launch")
  })
  // Only the old build needs a pause before the next independent task.
  if(baseline)await until(()=>!get(".toast"),"download notification dismissed",7000)
  else {
    const notice=get(".task-note")?.getBoundingClientRect()
    const tabs=visible(".identity button")
    check(notice&&tabs.length===(baseline?2:3)&&tabs.every(b=>b.getBoundingClientRect().top>=notice.bottom),
      "download notice must stay above account tabs")
  }
  await journey("auth",async()=>{
    await press("正版登录",".identity")
    await until(()=>has(".auth-box","无法登录"),"account unavailable")
    if(!baseline)check(has(".account-limit button","账号说明"),"missing account help")
    check(!get(".auth-box button.full:enabled")&&!get(".launch:enabled")&&!calls.includes("login"),"unexpected login prompt")
  })
  if(!baseline){
    await press("查看账号说明",".account-limit")
    await until(()=>has(".help-body","尚未开放正版登录"),"account help")
    await click(".dialog-head [aria-label=关闭]")
  }
  await press("离线登录",".identity")
  await quick()
  await journey("recent",async()=>{
    await click(".select-item:has(b[title=测试山谷])")
    await until(()=>get(".start-box .checkline input:checked"),"direct world")
    check(state.games===1,"single click launched game")
    await click(".launch")
    await until(()=>state.games===2&&state.worldRequests===1&&has(".feedback","已正常退出"),"world exit")
  })
  await quick()
  await journey("server",async()=>{
    await click(".select-item:has(b[title=测试服务器])")
    await until(()=>has(".start-box","正版登录")&&has("#launch-result","主菜单"),"offline restriction")
    check(state.games===2&&!calls.includes("server_status"),"unexpected server action")
  })
  await click(".quick-link")
  const dataTransfer=fixturePng()
  await journey("upload",async()=>{
    await click(".skin-button")
    await click(".skin-picker>.full")
    await until(()=>get(".skin-grid img"),"skin gallery ready")
    // Replace only the OS chooser. Exercise the visible button, hidden input,
    // image decode, preview, confirmation and actual local gallery update.
    const input=document.querySelector(".skin-gallery input[type=file]")
    input.addEventListener("click",e=>{
      e.preventDefault()
      input.files=dataTransfer.files
      input.dispatchEvent(new Event("change",{bubbles:true}))
    },{once:true})
    await click(".upload-skin",baseline?"上传皮肤":"导入皮肤")
    await until(()=>get(".skin-editor canvas"),"preview")
    await click(".skin-confirm")
    await until(()=>has(".skin-identity","测试")&&get(".skin-flag")&&!get(".skin-editor"),"local skin selected")
  })
  await home()
  await until(()=>get(".skin-button")?.title.includes("测试"),"custom skin")
  await journey("switch",async()=>{
    await click(".skin-button")
    await click(".skin-choices button[aria-pressed=false]")
    await until(()=>!get(".skin-picker")&&!get(".skin-button")?.title.includes("测试")&&get(".skin-pane canvas"),"default skin")
  })
  await journey("backup",async()=>{
    await worlds()
    await press("创建备份",".worlds")
    await until(()=>has(".world-confirm","不覆盖"),"backup preview")
    check(!state.backups,"backup before confirmation")
    await press("确认复制",".world-confirm")
    await until(()=>state.backups===1&&has(".worlds .ok","副本已校验")&&get(".backup-entry"),"backup history")
  })
  await home()
  await journey("restore",async()=>{
    await worlds()
    await press("历史",".worlds")
    await press("恢复为新副本",".backup-entry")
    await until(()=>has(".world-confirm","不覆盖"),"restore preview")
    check(!state.restores,"restore before confirmation")
    await press("确认复制",".world-confirm")
    await until(()=>state.restores===1&&has(".worlds .ok","副本已校验")&&has(".worlds","测试山谷副本"),"restored")
  })
  await home()
  await journey("mod",async()=>{
    await press("资源",".rail")
    await press("模组",".sidebar")
    await click(".rb-item")
    await click(".rb-summary .primary")
    await modChange(false)
  })
  await home()
  await journey("update",async()=>{
    await press("资源",".rail")
    await press("资源管理",".sidebar")
    await until(()=>has(".mod-summary","1.0"),"installed mod")
    await press("检查更新",".managed-mods")
    await press("预览更新",".mod-item")
    await modChange(true)
    await until(()=>has(".mod-summary","1.1"),"updated version")
  })
  await home()
  await click(".launch")
  await until(()=>state.games===3&&has(".feedback","退出码"),"failed exit")
  await journey("failure",async()=>{
    if(!baseline)await press("查看诊断",".feedback")
    else {
      await press("设置",".rail")
      await press("游戏与性能",".sidebar")
    }
    await click(".diagnosis button")
    await until(()=>state.diagnostics===1&&has(".diagnosis-findings","可能"),"tentative diagnosis")
    await click(".diagnosis-findings button")
    await until(()=>get(".managed-mods"),"mod review")
    check(state.mod===2&&state.games===3,"unexpected automatic action")
  })
  await home()
  await journey("pack",async()=>{
    await press("资源",".rail")
    await press("整合包",".sidebar")
    await click(".rb-item")
    await click(".rb-summary .primary")
    await until(()=>get(".rt-install-review")&&has(".rt-pack-summary","新建独立实例"),"pack review")
    check(!state.packInstalls,"pack installed before confirmation")
    await finishInstall()
    check(state.packInstalls===1,"missing pack")
  })
  await home()
  await journey("instance",async()=>{
    await click(".group-title button")
    await press("安装新游戏",".flyout")
    await click(".rt-version-option")
    await finishInstall()
    check(state.installs===3&&state.packInstalls===1,"independent profile missing")
  })
}
window.addEventListener("unhandledrejection",e=>unhandled.push(String(e.reason)))
window.addEventListener("error",e=>unhandled.push(e.message))
run().catch(e=>failures.push(String(e))).finally(()=>parent.report({
  scenario:window.name,version,viewport:[innerWidth,innerHeight],scale:devicePixelRatio,metrics,failures,unhandled
}))
