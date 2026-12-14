import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement as h} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,Findings,Diagnostics
const noop=()=>{}
const actions={mods:noop,settings:noop,repair:noop,check:noop}
const hint={title:"模组前置",confidence:"possible",cause:"加载器未找到依赖。",evidence:"missing dependency",detail:"检查必需前置。",action:"mods"}
const report={source:"游戏崩溃报告",exitCode:-1,limited:false,hints:[hint]}
const render=(change={},locked=false)=>renderToStaticMarkup(h(Findings,{report:{...report,...change},actions,locked}))

before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  ;({Findings,Diagnostics}=await server.ssrLoadModule("/src/Diagnostics.tsx"))
})
after(async()=>{await server?.close()})

test("diagnosis distinguishes evidence, confidence, suggestions and exit status",()=>{
  const out=render({limited:true,hints:[hint,
    {...hint,title:"模组冲突",evidence:"conflicts with"},
    {...hint,title:"内存",confidence:"confirmed",action:"settings"}]})
  for(const part of ["进程异常退出","退出码 -1","可能原因","已确认","只分析了部分内容","加载器未找到依赖","missing dependency","建议","查看实例设置"]){
    assert.ok(out.includes(part),part)
  }
  assert.equal(out.match(/检查模组与前置/g)?.length,1)
  assert.doesNotMatch(out,/校验与修复/)
  assert.match(render({},true),/disabled=""/)
})

test("unknown and normal outcomes never assert a cause or initiate repair",()=>{
  const unknown=render({hints:[{...hint,confidence:"unknown",action:"check"}]})
  assert.match(unknown,/原因未知/)
  assert.match(unknown,/运行启动检查/)
  const normal=render({exitCode:0,hints:[]})
  assert.match(normal,/本次正常退出/)
  assert.doesNotMatch(normal,/异常退出|已确认|修复/)
  const missing=render({exitCode:null,hints:[],source:"暂无日志"})
  assert.match(missing,/没有可用的日志/)
  assert.doesNotMatch(missing,/退出码|异常退出/)
  const initial=renderToStaticMarkup(h(Diagnostics,{profile:{id:"one",name:"独立测试"}}))
  assert.match(initial,/分析最新日志/)
  assert.doesNotMatch(initial,/导出脱敏摘要/)
})
