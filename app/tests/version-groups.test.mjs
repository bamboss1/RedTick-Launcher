import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement as h} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server, ui, matchingVersions
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  ui=await server.ssrLoadModule("/src/VersionGroups.tsx")
  ;({matchingVersions}=await server.ssrLoadModule("/src/Versions.tsx"))
})
after(async()=>{await server?.close()})
const ids=items=>items.map(v=>v.id)
const records=[
  {id:"26.4-snapshot-10",snapshot:true,date:"2026-11-17"},
  {id:"26.4.1-rc-1",snapshot:true,date:"2026-12-10"},
  {id:"26.4-pre-3",snapshot:true,date:"2026-12-01"},
  {id:"26.4",snapshot:false,date:"2026-12-08"},
  {id:"1.20.1",snapshot:false,date:"2023-06-12"},
  {id:"24w03a",snapshot:true,date:"2024-01-17",series:"1.20"},
  {id:"1.14 Pre-Release 4",snapshot:true,date:"2019-04-17"},
  {id:"1.18-pre4",snapshot:true,date:"2021-11-17"},
  {id:"1.18-rc1",snapshot:true,date:"2021-11-25"},
  {id:"1.16 Release Candidate 1",snapshot:true,date:"2020-06-18"}
]

test("pinned previews never displace the newest real snapshot, and rows occur exactly once",()=>{
  const groups=ui.groupVersions(records,"")
  assert.deepEqual(groups.map(g=>g.title),["最新版本","26.x","1.2x","1.1x"])
  assert.deepEqual(ids(groups[0].items),["26.4","26.4-snapshot-10","26.4.1-rc-1"])
  assert.deepEqual(ids(groups[2].items),["24w03a","1.20.1"])
  assert.deepEqual(groups.flatMap(g=>ids(g.items)).sort(),ids(records).sort())
  const release={id:"26.4.1",snapshot:false,date:"2026-12-11"}
  assert.deepEqual(ids(ui.groupVersions([...records,release],"")[0].items),["26.4.1","26.4-snapshot-10"])
})

test("numeric families respect boundaries, use known weekly targets, and keep unknowns visible",()=>{
  for(const [id,title] of [["1.9.4","1.0 – 1.9"],["1.2.5","1.0 – 1.9"],["1.10","1.1x"],["1.19.4","1.1x"],
    ["1.20","1.2x"],["1.21.11","1.2x"],["1.30","1.3x"],["26.4.1-rc-1","26.x"],["27.1-snapshot-2","27.x"],
    ["mystery","其他版本"]])assert.equal(ui.family({id,snapshot:false}),title)
  assert.equal(ui.family({id:"26w14a",date:"2026-04-01",snapshot:true}),"2026 年快照")
  assert.equal(ui.family({id:"26w14a",series:"26.2",snapshot:true}),"26.x")
  assert.equal(ui.family({id:"3D Shareware v1.34",type:"snapshot",releaseTime:"2019-04-01T00:00:00Z"}),"2019 年快照")
  assert.equal(ui.family({id:"b1.7.3",type:"old_beta"}),"早期 Beta")
  assert.equal(ui.family({id:"a1.2",type:"old_alpha"}),"早期 Alpha")
})

test("historic pre and RC spellings stay out of the snapshot filter, search spans categories",()=>{
  assert.deepEqual(ids(matchingVersions(records,"快照版","")),["26.4-snapshot-10","24w03a"])
  assert.equal(matchingVersions(records,"预发布","").length,6)
  assert.equal(matchingVersions(records,"全部","").length,records.length)
  assert.deepEqual(ids(matchingVersions(records,"正式版","PRE-RELEASE 4")),["1.14 Pre-Release 4"])
  assert.deepEqual(ids(matchingVersions(records,"正式版","24W03A")),["24w03a"])
  assert.equal(ui.category({id:"1.RV-Pre1",type:"snapshot"}),"快照版")
})

test("Mojang latest snapshot can point to a candidate or a stable version",()=>{
  const official=records.map(v=>({id:v.id,type:v.snapshot?"snapshot":"release",releaseTime:v.date+"T00:00:00Z"}))
  for(const snapshot of ["26.4.1-rc-1","26.4"]){
    const groups=ui.groupVersions(official,"",{release:"26.4",snapshot})
    assert.deepEqual(ids(groups[0].items),["26.4","26.4-snapshot-10","26.4.1-rc-1"])
  }
})

test("collapsed groups avoid mounting hundreds of rows, search opens paged results without latest labels",()=>{
  const items=Array.from({length:300},(_,n)=>({id:"1.20."+n,snapshot:false,date:"2024-01-01"}))
  const html=query=>renderToStaticMarkup(h(ui.VersionGroups,{items,query,
    row:(v,latest)=>h("output",{key:v.id},latest?"latest":v.id)}))
  const initial=html("")
  assert.equal(initial.match(/<output>/g).length,1)
  assert.match(initial,/aria-expanded="false"/)
  const search=html("1.20")
  assert.equal(search.match(/<output>/g).length,20)
  assert.doesNotMatch(search,/最新版本|latest|aria-expanded="false"/)
  assert.match(search,/还有 280 个/)
  assert.match(html("1.20.299"),/<output>1.20.299<\/output>/)
})
