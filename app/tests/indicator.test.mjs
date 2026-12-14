import test, {after,before} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement as h} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,summary,Indicator,JobList
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  ;({DownloadIndicator:Indicator,downloadSummary:summary}=await server.ssrLoadModule("/src/DownloadIndicator.tsx"))
  ;({JobList}=await server.ssrLoadModule("/src/Tasks.tsx"))
})
after(async()=>{await server?.close()})

const transfer=(task={},busy="")=>({task:{phase:"idle",...task},runtime:{busy}})
const market={id:"resource-a",phase:"running",name:"示例模组",done:3,total:4}
const game={phase:"running",stage:"game",version:"26.2",done:25,total:100}
const draw=(active=[],work=transfer())=>renderToStaticMarkup(h(Indicator,{active,transfer:work,open:()=>{}}))

test("no interactive titlebar entry for idle, interrupted or settled work",()=>{
  assert.equal(draw(),"")
  for(const phase of ["complete","failed","cancelled","paused"]){
    assert.equal(draw([],transfer({...game,phase})),"")
  }
  assert.equal(draw([{...market,phase:"complete"}]),"")
})

test("community notices persist display fields only, never credentials or runnable tickets",async()=>{
  const {pending,resourceNotices,readNotices}=await server.ssrLoadModule("/src/Tasks.tsx")
  const full={...market,target:"目标一",id:"resource-privateTicket",message:"source/token",retry:()=>{}}
  const saved=resourceNotices([full,{...full,phase:"paused"},{...full,id:"install-only-native"}])
  assert.doesNotMatch(saved,/privateTicket|source|token|retry|install-only-native/)
  const events=readNotices(saved)
  assert.equal(events.length,2)
  assert.equal(draw(events),"")
  for(const row of events){
    assert.equal(row.phase,"interrupted")
    assert.equal(row.target,"目标一")
    assert.equal(pending(row),false)
    assert.equal(row.retry,undefined)
    assert.match(row.message,/重新预览/)
  }
  assert.throws(()=>readNotices("invalid"))
  assert.throws(()=>readNotices('[{"name":"a","target":"b","phase":"running"}]'))
})

test("single repair uses real named progress including zero and no visible label or badge",()=>{
  const html=draw([],transfer(game))
  assert.match(html,/class="rt-download-indicator"/)
  assert.match(html,/aria-label="下载任务，[^"]+25%"/)
  assert.match(html,/title="下载任务，[^"]+25%"/)
  assert.match(html,/stroke-dashoffset="75"/)
  assert.match(html,/lucide-download/)
  assert.doesNotMatch(html,/<span|>下载|is-pending/)
  assert.equal(summary([],transfer({...game,done:0})).ratio,0)
  assert.match(draw([],transfer({...game,done:0})),/stroke-dashoffset="100"/)
})

test("Java installation and verification never reuse paused repair progress",()=>{
  for(const busy of ["check","install"]){
    const work=transfer({...game,phase:"paused"},busy)
    const state=summary([],work)
    assert.equal(state.count,1)
    assert.equal(state.ratio,undefined)
    assert.match(draw([],work),/Java 25/)
    assert.match(draw([],work),/is-pending/)
    assert.doesNotMatch(draw([],work),/%|stroke-dashoffset/)
  }
})

test("install mirror counted once across Java, game, pack, publication and completion",()=>{
  const active=[{...market,id:"install-i",done:49,total:50}]
  const work=(stage,phase="running")=>transfer({...game,id:"i",stage,phase})
  assert.equal(summary(active,work("java")).ratio,undefined)
  assert.equal(summary(active,work("game")).count,1)
  assert.equal(summary(active,work("game")).ratio,0.25)
  const next=transfer({...game,id:"i",stage:"pack",done:1,total:7})
  assert.equal(summary(active,next).ratio,1/7)
  assert.match(draw(active,next),/整合包资源/)
  assert.equal(summary(active,work("publish")).ratio,undefined)
  assert.equal(draw(active,work("publish","complete")),"")
  assert.equal(summary([],work("game")).count,1)
})

test("concurrent jobs use mean stage ratios and any unknown job keeps the ring indeterminate",()=>{
  const work=transfer(game)
  assert.equal(summary([market,market],work).count,2)
  assert.equal(summary([market],work).ratio,0.5)
  assert.match(draw([market],work),/当前阶段平均进度 50%/)
  assert.equal(summary([market],transfer()).ratio,0.75)
  for(const patch of [{total:0},{done:-1},{done:5},{done:NaN},{total:Infinity},{total:undefined},
    {done:undefined},{done:0.2},{phase:"queued"},{phase:"installing",done:4}]){
    const jobs=[{...market,...patch}]
    const state=summary(jobs,work)
    assert.equal(state.count,2)
    assert.equal(state.ratio,undefined)
    assert.match(draw(jobs,work),/is-pending/)
    assert.doesNotMatch(renderToStaticMarkup(h(JobList,{jobs})),/value=|NaN|Infinity/)
  }
})
