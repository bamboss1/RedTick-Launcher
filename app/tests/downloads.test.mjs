import test, {before,after} from "node:test"
import assert from "node:assert/strict"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"
import {createServer} from "vite"

let server,components
test("an active transfer polls more slowly in lightweight and hidden windows",()=>{
  const {pollDelay}=components
  assert.equal(pollDelay(false,false),450)
  assert.equal(pollDelay(true,false),900)
  assert.equal(pollDelay(true,true),2000)
  assert.equal(pollDelay(false,true),2000)
})
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,watch:null,hmr:false},optimizeDeps:{noDiscovery:true}})
  components=await server.ssrLoadModule("/src/Downloads.tsx")
})
after(async()=>{await server?.close()})

const task={phase:"idle",version:"26.2",done:0,total:0,downloaded:0,bytes:0,message:""}
const render=(name,transfer,version="26.2")=>renderToStaticMarkup(createElement(components[name],{transfer,version}))
const status=transfer=>render("TransferStatus",transfer)

test("repair and resume keep the selected loader separate even for identical game versions",()=>{
  const transfer={task:{...task,phase:"paused",loader:"fabric193"}}
  const renderFor=loader=>renderToStaticMarkup(createElement(components.Downloads,{transfer,loader}))
  assert.match(renderFor("fabric193"),/26\.2 Fabric 0\.19\.3 已暂停/)
  assert.doesNotMatch(renderFor("fabric193"),/校验修复/)
  assert.match(renderFor("fabric201"),/游戏文件 26\.2 Fabric 0\.20\.1/)
  assert.match(renderFor("vanilla"),/游戏文件 26\.2 原版/)
  assert.match(renderFor("vanilla"),/同时校验全部 Fabric/)
  assert.doesNotMatch(renderFor("vanilla"),/checked=""/)
})

test("the task page shows a live installation once and never offers new checks",()=>{
  for(const phase of ["idle","complete","cancelled","failed"]){
    const transfer={task:phase==="idle"?task:{...task,id:"new",target:"新实例",phase}}
    assert.equal(components.hasTransferStatus(transfer),false)
    assert.equal(status(transfer),"")
  }
  const previous={kind:"game",task:{...task,phase:"complete",version:"26.3"}}
  const transfer={lastCheck:previous,task:{...task,id:"new",target:"新实例",phase:"running"},
    history:[{key:"install-new",phase:"paused",profile:{id:"new",name:"新实例"}}]}
  assert.equal(components.hasTransferStatus(transfer),true)
  assert.match(status(transfer),/游戏文件 26\.3 校验通过/)
  assert.equal(status(transfer).match(/新实例/g).length,1)
  assert.doesNotMatch(status(transfer),/安装完成|校验修复|继续安装|移除记录/)
})

test("a running standalone repair exposes real progress, pause and cancellation",()=>{
  const transfer={running:true,task:{...task,phase:"running",stage:"game",done:4,total:10,downloaded:4096,remaining:2048}}
  const html=status(transfer)
  assert.match(html,/40%/)
  assert.match(html,/已下载 4 KiB/)
  assert.match(html,/待处理 2 KiB，含本地校验/)
  assert.match(html,/暂停/)
  assert.match(html,/取消/)
  assert.equal(html.match(/<button/g)?.length,2)
  assert.doesNotMatch(html,/校验 Java|校验修复|继续校验/)
  assert.match(status({...transfer,pausing:true}),/disabled=""[^>]*>[\s\S]*正在停止/)
})

test("only a pinned and resumable history record can install, blocked records remain inspectable",()=>{
  const base={key:"install-aa",profile:{name:"测试安装",id:"aa"},phase:"interrupted",loader:"fabric193",version:"26.2"}
  const history=[base,{...base,key:"install-ab",pack:true,profile:{name:"测试整合包",id:"ab"}},
    {...base,key:"install-ac",phase:"blocked",message:"目录已存在",profile:{name:"已冲突",id:"ac"}},
    {...base,key:"repair-26.2-vanilla",profile:null,phase:"failed",loader:"vanilla",message:"网络中断"}]
  const transfer={task,history,canResume:r=>!r.pack&&r.phase!=="blocked"}
  const html=status(transfer)
  assert.equal(html.match(/继续安装/g).length,1)
  assert.equal(html.match(/重试校验/g).length,1)
  for(const label of ["已中断","测试安装","26.2 Fabric 0.19.3","预览已失效","需核对","目录已存在","网络中断","移除记录"])assert.ok(html.includes(label))
  assert.match(status({...transfer,blocked:true}),/disabled="">继续安装/)
  assert.doesNotMatch(html,/校验修复|校验 Java/)
})

test("the repair dialog retains recovery actions and preserves the paused version",()=>{
  const transfer={task:{...task,phase:"failed",message:"网络连接中断"}}
  assert.match(status(transfer),/role="alert">网络连接中断/)
  assert.doesNotMatch(status(transfer),/<button/)
  assert.match(render("Downloads",transfer),/继续校验/)
  assert.doesNotMatch(render("Downloads",transfer),/校验修复/)
  const other=render("Downloads",transfer,"26.4")
  for(const label of ["26.2","继续校验","游戏文件 26.4","校验修复","校验 Java"])assert.ok(other.includes(label))
})

test("Java has no fabricated percentage, cancellation or stale success on error",()=>{
  const paused={...task,phase:"paused",done:2,total:4}
  const runtime={busy:"install",state:"missing",error:""}
  const transfer={running:true,task:paused,runtime}
  const html=status(transfer)
  assert.match(html,/正在安装 Java/)
  assert.match(html,/<progress aria-label="Java 任务进度"/)
  assert.doesNotMatch(html,/50%|暂停<\/button>|取消|<button|progress value=/)
  const missing={...transfer,running:false,runtime:{...runtime,busy:""}}
  assert.match(render("Downloads",missing),/安装 Java/)
  assert.match(render("Downloads",missing),/继续校验/)
  const failed={...transfer,running:false,runtime:{busy:"",state:"ready",error:"访问失败"}}
  assert.match(status(failed),/访问失败/)
  assert.doesNotMatch(status(failed),/通过完整性校验|<button/)
  assert.match(render("Downloads",failed),/重试校验 Java/)
})
