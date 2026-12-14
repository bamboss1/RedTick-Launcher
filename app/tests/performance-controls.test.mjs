import { after, before, test } from "node:test"
import assert from "node:assert/strict"
import { createServer } from "vite"
import { createElement } from "react"
import { renderToStaticMarkup } from "react-dom/server"

let server, controls
before(async () => {
  server = await createServer({
    configFile:false, appType:"custom", server:{middlewareMode:true, hmr:false, watch:null},
    optimizeDeps:{noDiscovery:true}
  })
  controls = await server.ssrLoadModule("/src/PerformanceControls.tsx")
})
after(async () => { await server?.close() })

const budget = {total:16384, available:10240, balanced:4096, light:2560}
const render = (key,props) => renderToStaticMarkup(createElement(controls[key],{
  onChange:()=>assert.fail("rendering settings must not write changes"), ...props
}))

test("heap preview uses measured capacity, the selected mode and a separate user ceiling",()=>{
  for (const [mode,limit,heap] of [
    ["balanced",null,4096], ["light",null,2560], ["light",4096,2560], ["light",2304,2304]
  ]) {
    const result = controls.memoryPreview(budget,mode,limit)
    assert.deepEqual(result,{total:16384,used:6144,heap,remaining:10240-heap})
  }
  const lower = {...budget,available:5632,balanced:2560}
  assert.equal(controls.memoryPreview(lower,"balanced",4096).heap,2560)
})

test("slider shows configured and effective limits independently, including automatic mode",()=>{
  const manual = render("MemoryControl",{budget,mode:"light",value:3584})
  assert.match(manual,/type="range"[^>]*min="2048" max="4096" step="256"/)
  assert.match(manual,/aria-valuetext="3\.5 GiB"/)
  for (const label of ["已用 6 GiB","游戏上限 2.5 GiB","预计剩余 7.5 GiB","共 16 GiB"]) assert.ok(manual.includes(label))
  const auto = render("MemoryControl",{budget,mode:"balanced",value:null,disabled:true})
  assert.match(auto,/type="checkbox"[^>]*disabled=""[^>]*checked=""/)
  assert.match(auto,/type="range"[^>]*disabled=""[^>]*aria-valuetext="自动 4 GiB"/)
  assert.match(auto,/游戏上限 4 GiB/)
})

test("unavailable and insufficient memory never invent an available heap",()=>{
  for (const missing of [null,undefined,{...budget,total:0},{...budget,available:20000}]) {
    const out = render("MemoryControl",{mode:"balanced",value:null,budget:missing})
    assert.doesNotMatch(out,/memory-meter|已用|游戏上限|预计剩余|内存不足/)
  }
  const low = render("MemoryControl",{mode:"balanced",value:null,budget:{...budget,available:1024,balanced:null,light:null}})
  assert.match(low,/当前内存不足/)
  assert.match(low,/当前可用 1 GiB/)
  assert.doesNotMatch(low,/游戏上限|预计剩余/)
})

test("fullscreen clears explicit dimensions and old non-preset window sizes remain usable",()=>{
  const choices = controls.windowChoices([1366,768])
  const fields = key => choices.find(item=>item.key===key).fields
  assert.deepEqual(fields("fullscreen"),{window:null,fullscreen:true})
  assert.deepEqual(fields("default"),{window:null,fullscreen:false})
  assert.deepEqual(fields("1366x768"),{window:[1366,768],fullscreen:false})
  assert.deepEqual(fields("1920x1080"),{window:[1920,1080],fullscreen:false})
  assert.equal(controls.windowChoices([1280,720]).length,controls.windowChoices(null).length)
  for(const [props,label] of [
    [{window:null},"游戏默认"], [{window:[1366,768]},"1366 × 768"],
    [{window:[854,480]},"854 × 480"], [{fullscreen:true,window:null},"全屏"]
  ]) {
    const out = render("WindowControl",props)
    assert.ok(out.includes('selected="">'+label+'<'))
    assert.equal(out.match(/selected=""/g)?.length,1)
  }
})
