import test from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {readFile} from "node:fs/promises"
import {createElement as h} from "react"
import {renderToStaticMarkup as render} from "react-dom/server"

async function withDisplay(storage,run){
  const previous=Object.getOwnPropertyDescriptor(globalThis,"localStorage")
  const server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  try{
    Object.defineProperty(globalThis,"localStorage",{value:storage,configurable:true})
    const ui=await server.ssrLoadModule("/src/locale.ts")
    const state=()=>{let result;render(h(()=>{result=ui.useAppearance();return null}));return result}
    return await run(ui,state,server)
  }finally{
    if(previous)Object.defineProperty(globalThis,"localStorage",previous)
    else delete globalThis.localStorage
    await server.close()
  }
}
test("display preferences survive a fresh module load and leave game options alone",async()=>{
  const options=new Map([["rt.settings","keep"]])
  const storage={getItem:k=>options.get(k),setItem:(k,v)=>options.set(k,v)}
  await withDisplay(storage,({setAppearance,tr},state)=>{
    assert.deepEqual(state(),{language:"zh-CN",theme:"dark",unsaved:false})
    assert.equal(tr("启动"),"启动")
    setAppearance({language:"en"})
    setAppearance({theme:"light"})
    assert.deepEqual([...options.keys()],["rt.settings","rt.display.v1"])
    assert.equal(options.get("rt.settings"),"keep")
  })
  await withDisplay(storage,async({tr,latestLabel,setAppearance},state,server)=>{
    assert.deepEqual(state(),{language:"en",theme:"light",unsaved:false})
    assert.equal(tr(" 设置 ")," Settings ")
    assert.equal(tr("用户自选名称"),"用户自选名称")
    assert.equal(tr("constructor"),"constructor")
    assert.equal(tr(""),"")
    assert.equal(latestLabel("快照版"),"Latest Snapshot")
    const {duration}=await server.ssrLoadModule("/src/gameStats.ts")
    assert.equal(duration(3661000),"1 h 1 min 1 s")
    setAppearance({language:"zh-CN"})
    assert.equal(state().theme,"light")
    assert.equal(latestLabel("快照版"),"最新快照版")
    assert.equal(duration(3661000),"1 小时 1 分 1 秒")
  })
})
test("invalid or unavailable storage falls back without losing the live choice",async()=>{
  for(const getItem of [()=>"bad",()=>JSON.stringify({theme:"other",language:"zz"}),()=>{throw Error("blocked")}]){
    await withDisplay({getItem,setItem(){throw Error("denied")}},({setAppearance},state)=>{
      assert.deepEqual(state(),{language:"zh-CN",theme:"dark",unsaved:false})
      setAppearance({theme:"light"})
      assert.deepEqual(state(),{language:"zh-CN",theme:"light",unsaved:true})
    })
  }
})
test("light mode text and primary actions retain 4.5:1 contrast",async()=>{
  const css=await readFile(new URL("../src/appearance.css",import.meta.url),"utf8")
  const colors=Object.fromEntries([...css.matchAll(/--([\w-]+):#([a-f\d]{6})\b/gi)].map(([,k,v])=>[k,v]))
  function luminance(hex){
    const [r,g,b]=hex.match(/../g).map(v=>parseInt(v,16)/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4)
    return .2126*r+.7152*g+.0722*b+.05
  }
  for(const token of ["text-primary","text-secondary","accent-text","danger-text","warning","success"]){
    for(const bg of ["bg-main","bg-surface","bg-sidebar"]){
      assert.ok(luminance(colors[bg])/luminance(colors[token])>=4.5,token+" on "+bg)
    }
  }
  for(const token of ["accent","accent-hover","accent-down"]){
    assert.ok(luminance("ffffff")/luminance(colors[token])>=4.5,token)
  }
})
