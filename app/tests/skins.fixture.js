import {unhandled} from "./layout.ipc"
import {exportsMade} from "./skins.ipc"
import {loadShelf,saveShelf,texture,account,parseFile} from "../src/skinStore"
import "../src/main.tsx"
const failures=[],metrics={}
const get=s=>document.querySelector(s)
const all=s=>Array.from(document.querySelectorAll(s))
const tick=()=>new Promise(r=>setTimeout(r,32))
const assert=(ok,why)=>{if(!ok)throw Error(why)}
async function wait(fn,why){
  for(let n=0;n<100;n++){if(fn())return;await tick()}
  throw Error("timeout "+why)
}
async function click(s){
  await wait(()=>get(s)&&!get(s).disabled,s)
  get(s).click();await tick()
}
async function input(s,value){
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(get(s),value)
  get(s).dispatchEvent(new Event("input",{bubbles:true}));await tick()
}
function file(height=64,color=140,name="local.png",width=64){
  const canvas=document.createElement("canvas")
  canvas.width=width;canvas.height=height
  const ctx=canvas.getContext("2d")
  ctx.fillStyle="#a77249";ctx.fillRect(0,0,32,16)
  ctx.fillStyle="rgb("+color+",120,160)";ctx.fillRect(16,16,24,16)
  ctx.fillStyle="#bcc784";ctx.fillRect(40,16,14,16);ctx.fillRect(32,48,14,16)
  ctx.fillStyle="#342616";ctx.fillRect(0,16,16,16);ctx.fillRect(16,48,16,16)
  const bytes=Uint8Array.from(atob(canvas.toDataURL().split(",")[1]),x=>x.charCodeAt(0))
  return new File([bytes],name,{type:"image/png"})
}
async function upload(f,drop=false){
  const transfer=new DataTransfer()
  transfer.items.add(f)
  if(drop)get(".skin-gallery").dispatchEvent(new DragEvent("drop",{bubbles:true,cancelable:true,dataTransfer:transfer}))
  else{
    const el=get(".skin-gallery input[type=file]")
    el.files=transfer.files;el.dispatchEvent(new Event("change",{bubbles:true}))
  }
  await tick()
}
const manage=async()=>{await click(".skin-button");await click(".skin-picker>.full");await wait(()=>get(".skin-grid img"),"thumbnail")}
const model=()=>get(".player-model")?.toDataURL()
async function test(){
  await wait(()=>model(),"default")
  assert(!get(".local-name select")&&!get(".skin-pane input"),"obsolete controls")
  await manage()
  const start=performance.now()
  await upload(file(),true)
  await wait(()=>get(".skin-confirm")&&model(),"drop preview")
  metrics.previewMs=Math.round(performance.now()-start)
  assert(get(".skin-editor select").value==="slim","model guess")
  const before=model()
  get(".skin-editor select").value="wide"
  get(".skin-editor select").dispatchEvent(new Event("change",{bubbles:true}))
  await wait(()=>before!==model(),"shape change")
  await click(".skin-cancel")
  assert((await loadShelf()).rows.length===1,"cancel wrote data")
  for(const invalid of [file(64,20,"broken.png",63),new File([new Uint8Array(600000)],"huge.png"),new File(["bad"],"bad.png")]){
    await upload(invalid);await wait(()=>get("[role=alert]"),"invalid upload")
    assert(!get("dialog"),"invalid preview")
  }
  // Read an old single-preview entry without creating another copy of the PNG.
  const old=await parseFile(file(64,245))
  localStorage.setItem("rt.skin.preview",JSON.stringify({url:old.url,slim:true}))
  const previous=await loadShelf()
  assert(account(previous,"Player").active==="legacy"&&account(previous,"Other").active==="default","legacy preview role")
  assert((await texture("legacy")).height===64,"legacy decode")
  localStorage.removeItem("rt.skin.preview")
  const initial=await loadShelf()
  await upload(file())
  await wait(()=>get(".skin-editor input"),"name")
  await input(".skin-editor input","海蓝")
  await click(".skin-confirm")
  await wait(()=>!get("dialog"),"committed")
  const one=await loadShelf(),id=one.rows[1].id
  assert(one.rows.length===2&&one.rows[1].slim&&one.rows[1].name==="海蓝"&&account(one,"Player").active===id,"persist")
  assert((await texture(id)).height===64,"PNG read back")
  let stale=false
  try{await saveShelf(initial)}catch{stale=true}
  assert(stale,"stale writes")
  await upload(file(64,140,"renamed.png"))
  await wait(()=>get("dialog [role=status]"),"digest match")
  assert((await loadShelf()).rows.length===2,"duplicates")
  await click(".skin-editor button")
  assert(exportsMade.join()==="16384","export")
  await click(".wearing .skin-star")
  await click(".wearing .skin-more")
  await input(".skin-editor input","海风");await click(".skin-confirm")
  await input(".skin-gallery input[type=search]","海风")
  assert(all(".skin-grid article").length===1&&get(".wearing .skin-star[aria-pressed=true]"),"favorite rename search")
  await input(".skin-gallery input[type=search]","")
  await upload(file(32))
  await wait(()=>get(".skin-editor select"),"legacy upload")
  assert(get(".skin-editor select").disabled&&get(".skin-editor select").value==="wide","legacy model")
  await click(".skin-confirm")
  await wait(()=>!get("dialog"),"legacy committed")
  assert((await loadShelf()).rows.length===3,"legacy saved")
  await click(".rail button")
  await wait(()=>model(),"return")
  await click(".skin-button")
  await click(".skin-choices button:nth-child(2)")
  await wait(()=>!get("dialog"),"quick change")
  assert(account(await loadShelf(),"Player").active===id,"quick change not persisted")
  await input("#local-player","Player2")
  await click(".skin-button")
  assert(get(".skin-choices [aria-pressed=true] b").textContent!=="海风","role isolation")
  get(".skin-choices button:nth-child(2)").click();await wait(()=>!get("dialog"),"role change")
  const both=await loadShelf()
  assert(account(both,"Player2").active!==account(both,"Player").active,"shared current")
  await manage()
  await click(".skin-identity button")
  await wait(()=>get(".skin-identity button")===null,"restore default")
  assert(account(await loadShelf(),"Player2").active==="default","restore not persisted")
  await click(".skin-grid article:first-child .skin-pick")
  await click(".wearing .skin-more");await click("dialog .skin-danger")
  assert(get(".skin-delete [role=alert]")?.textContent.includes("Player2"),"deletion warning")
  await click(".skin-delete .skin-danger")
  await wait(()=>!get("dialog"),"deletion")
  const after=await loadShelf()
  assert(account(after,"Player2").active==="default"&&account(after,"Player").active===id,"delete fallback")
  assert(account(after,"Player").history[0].id===id,"history")
  const t=performance.now()
  for(let n=0;n<35;n++){
    const draft=await parseFile(file(64,n,"色样 "+n+".png"))
    after.rows.push(draft.entry);Object.assign(after,await saveShelf(after,draft))
  }
  metrics.seedMs=Math.round(performance.now()-t)
  await click(".rail button")
  await click(".skin-button")
  const t0=performance.now()
  await click(".skin-picker>.full")
  await wait(()=>all(".skin-grid article").length===37&&get(".skin-grid img"),"large gallery")
  metrics.openMs=Math.round(performance.now()-t0)
  await tick();await tick()
  metrics.static=all(".skin-grid img").length
  metrics.tiles=all(".skin-grid article").length
  metrics.live=all("canvas").length
  assert(!metrics.live&&metrics.static>0,"live gallery renderer")
  assert(get(".skin-gallery").scrollWidth<=get(".skin-gallery").clientWidth+1,"overflow")
}
test().catch(e=>failures.push(String(e))).finally(()=>parent.report({scenario:"skins",viewport:[innerWidth,innerHeight],
  scale:devicePixelRatio,metrics,failures,unhandled:[...unhandled]}))
