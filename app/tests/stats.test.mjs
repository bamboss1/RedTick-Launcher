import {before,after,test} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement as h} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,stats,views
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  stats=await server.ssrLoadModule("/src/gameStats.ts")
  views=await server.ssrLoadModule("/src/Stats.tsx")
})
after(async()=>{await server?.close()})

const now=new Date(2026,11,14,17)
const monday=new Date(2026,11,14).getTime()
const recent=[
  {id:"one",start_ms:monday-5_000,elapsed_ms:9_100,failed:false},
  {id:"two",start_ms:monday,elapsed_ms:8_000,failed:true},
  {id:"one",start_ms:monday-10_000,elapsed_ms:5_000,failed:false}
]
const totals={
  one:{launches:2,failed:0,elapsed_ms:14100,preparation_ms:820,played_ms:monday+20,world:["<Test>",monday+20]},
  two:{launches:1,failed:1,elapsed_ms:8000,preparation_ms:0,played_ms:null,world:null}
}
const profile={id:"one",name:"示例",version:"26.2",loader:"fabric201",mode:"balanced",limit:null,inherit:true}
const profiles=[profile,{...profile,id:"two",name:"示例二",archived:true}]
const data={totals,recent}
const render=(name,props)=>renderToStaticMarkup(h(views[name],props))

test("local midnight and weekly boundaries split time while counting each launch exactly once",()=>{
  for(const weekly of [false,true]){
    const rows=stats.periods(recent,"",weekly,now)
    assert.equal(rows[0].from,monday)
    assert.equal(rows[0].elapsed,12100)
    assert.equal(rows[0].launches,1)
    assert.equal(rows[0].failed,1)
    assert.equal(rows[1].elapsed,10000)
    assert.equal(rows[1].launches,2)
    assert.equal(rows.reduce((sum,r)=>sum+r.elapsed,0),22100)
    assert.equal(stats.periods(recent,"one",weekly,now)[0].elapsed,4100)
  }
  assert.equal(stats.duration(100),"不到 1 秒")
  assert.equal(stats.duration(0),"0 秒")
  assert.equal(stats.duration(3661000),"1 小时 1 分 1 秒")
})

test("rollups include archived instances without inventing world time or visits",()=>{
  const all=stats.summarize(totals,"")
  assert.deepEqual([all.launches,all.failed,all.elapsed,all.last],[3,1,22100,monday+20])
  assert.equal(all.world.id,"one")
  assert.equal(stats.summarize(totals,"two").world,null)
  const overview=render("Overview",{data,profiles,filter:"",weekly:true,now})
  assert.match(overview,/&lt;Test&gt;/)
  assert.match(overview,/累计进程时长/)
  assert.match(overview,/异常退出/)
  assert.doesNotMatch(overview,/世界时长|<Test>/)
  const filtered=render("Overview",{data,profiles,filter:"two",now})
  assert.match(filtered,/暂无游戏记录/)
  assert.doesNotMatch(filtered,/最近世界/)
  assert.match(render("Overview",{data,profiles,filter:"unseen",now}),/还没有已结束/)
})

test("preparation averages exclude failed exits and never stand in for FPS",()=>{
  const html=render("Comparison",{profiles,data})
  assert.match(html,/410 ms/)
  assert.doesNotMatch(html,/>0 ms</)
  assert.match(html,/已归档/)
  assert.match(html,/不能据此比较游戏帧率/)
})

test("recommendations follow inherited settings, live caps, and Java requirements",()=>{
  const defaults={java:8,limit:null,mode:"light"}
  const budget={available:12000,total:32000,light:2560,balanced:4096}
  const props={profile,defaults,budget,required:25}
  const inherited=render("Advice",props)
  assert.match(inherited,/已指定 Java 8/)
  assert.match(inherited,/版本不兼容/)
  assert.match(inherited,/2\.5 GiB/)
  assert.match(inherited,/4 GiB/)
  assert.match(inherited,/查询兼容模组/)
  const local=render("Advice",{...props,profile:{...profile,inherit:false,loader:"vanilla"}})
  assert.match(local,/Java 自动匹配/)
  assert.doesNotMatch(local,/不兼容|查询兼容模组/)
  assert.match(render("Advice",{...props,budget:{...budget,light:null}}),/预算不足/)
})

test("public lookup omits player, profile and usage data, and rejects incompatible releases",()=>{
  const project="AANobbMI"
  const args=stats.modArgs(profile,project)
  assert.deepEqual(args,{project,version:null,game:"26.2",loader:"fabric",preferred:null})
  const matching={size:50,games:["26.2"],loaders:["fabric"]}
  const info={id:project,kind:"mod",client:"required",versions:[{...matching,games:["1.20"]},matching]}
  assert.equal(stats.compatibleMod(profile,project,info),matching)
  for(const invalid of [{id:"invalid"},{kind:"shader"},{client:"unsupported"},{versions:[{...matching,size:0}]}]){
    assert.equal(stats.compatibleMod(profile,project,{...info,...invalid}),undefined)
  }
  for(const loader of ["forge","neoforge","vanilla"]){
    assert.equal(stats.compatibleMod({...profile,loader},project,info),undefined)
  }
})
