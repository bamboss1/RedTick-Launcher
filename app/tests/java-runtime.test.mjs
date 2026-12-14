import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"
import {createServer} from "vite"

let server,components
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,watch:null,hmr:false},optimizeDeps:{noDiscovery:true}})
  components=await server.ssrLoadModule("/src/JavaRuntime.tsx")
})
after(async()=>{await server?.close()})

test("old profiles stay automatic and only pinned Java majors can be selected",()=>{
  for(const value of [undefined,null,8,17,21,25]){
    const html=renderToStaticMarkup(createElement(components.JavaChoice,{value,disabled:true,onChange(){throw Error("unexpected save")}}))
    assert.match(html,/disabled=""/)
    const options=[...html.matchAll(/<option value="(\d*)"([^>]*)>/g)]
    assert.deepEqual(options.map(x=>x[1]),["","8","17","21","25"])
    assert.deepEqual(options.filter(x=>x[2].includes("selected")).map(x=>x[1]),[String(value??"")])
  }
})

test("runtime manager starts collapsed without claiming installation or validation",()=>{
  const html=renderToStaticMarkup(createElement(components.JavaManager))
  assert.match(html,/<summary>管理独立 Java<\/summary>/)
  assert.match(html,/Windows x64 JRE ZIP/)
  assert.doesNotMatch(html,/open=""|校验通过|已检测到|已安装|正在下载/)
})
