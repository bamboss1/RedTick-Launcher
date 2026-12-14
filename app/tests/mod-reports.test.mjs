import {after,before,test} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,lib,ui
const p={id:"fixture",name:"独立实例",version:"26.2",loader:"fabric201"}
const inv={active:{},entries:[],curated:[],external:[]}
const base={key:"a",name:"工具 2",file:"library.jar",number:"2.0",project:"Project1",release:"Version1",
  source:"modrinth",loader:"Fabric",size:20000,id:"library",state:"enabled",issues:[],relations:[]}
const other={...base,key:"b",name:"工具 12",file:"client.jar",project:"Project2",release:"Version2",number:"10.0",
  id:"client",source:"external",size:44000,issues:[{code:"missing"}],relations:[{kind:"required",id:"library",provider:"a"},{kind:"embedded",id:"submod"}]}
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  lib=await server.ssrLoadModule("/src/modReports.ts")
  ui=await server.ssrLoadModule("/src/ManagedMods.tsx")
})
after(async()=>{await server?.close()})

test("manager starts with local tools, no premature actions or remote media",()=>{
  const html=renderToStaticMarkup(createElement(ui.ManagedMods,{profile:p,inv,locked:false}))
  assert.match(html,/搜索已安装模组/)
  assert.match(html,/筛选模组/)
  assert.match(html,/模组排序/)
  assert.match(html,/读取模组与依赖/)
  assert.doesNotMatch(html,/https?:\/\/cdn|删除/)
})
test("search includes dependency names, sorts naturally and keeps removed files separate",()=>{
  const rows=[other,base,{...other,key:"gone",state:"removed"}]
  const select=(scope,query="",order="name")=>lib.present(rows,scope,query,order,new Map([["a",{}]])).map(r=>r.key)
  assert.deepEqual(select("all"),["a","b"])
  assert.deepEqual(select("all","library CLIENT"),["b"])
  for(const filter of ["missing","embedded","local","issues"])assert.deepEqual(select(filter),["b"])
  assert.deepEqual(select("updates"),["a"])
  assert.deepEqual(select("removed"),["gone"])
  for(const order of ["issues","size","number"])assert.deepEqual(select("all","",order),["b","a"])
  assert.equal(rows[0],other)
})
test("reverse users are deduplicated across managed IDs and local aliases, inactive users do not block",()=>{
  const list={active:{Project1:"Version1"},entries:[{item:{version:"Version2",deps:[
    {dependency_type:"required",project_id:"Project1"},{dependency_type:"required",project_id:"Project3"}]}}]}
  const graph=lib.dependencyGraph([base,other,{...other,key:"inactive",state:"disabled"}],list)
  assert.deepEqual([...graph.usedBy.get("a")],[other])
  assert.ok(graph.missing.has("b"))
})
test("checks compare publish dates and loader, skip reuploads, unknown releases never show latest",()=>{
  for(const loader of ["fabric","forge","neoforge"]){
    const target={...p,loader:loader==="fabric"?p.loader:loader}
    const release={id:base.release,date:"2024-02-01",hash:"current",games:[p.version],size:3000,loaders:[loader]}
    const project={id:base.project,kind:"mod",versions:[
      {...release,id:"later",hash:"new",date:"2025-01-01"},
      {...release,id:"early",hash:"old",date:"2023-01-01"},
      {...release,id:"reupload",date:"2026-01-01"},
      {...release,id:"wrong",date:"2026-02-01",hash:"wrong",loaders:["quilt"]},
      {...release,id:"wrongGame",date:"2026-03-01",hash:"game",games:["1.0"]},
      release]}
    assert.equal(lib.updateFor(target,base,project).id,"later")
    assert.equal(lib.updateFor(target,base,{...project,versions:project.versions.slice(1)}),null)
    assert.throws(()=>lib.updateFor(target,base,{...project,versions:[]}))
    assert.throws(()=>lib.updateFor(target,{...base,source:"external"},project))
  }
})
