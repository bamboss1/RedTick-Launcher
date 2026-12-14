import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"

let server,client
const target={version:"26.2",loader:"fabric201"}
const inventory={curated:[],entries:[],active:{},external:[]}
const release={size:1500,games:["26.2"],loaders:["fabric"],channel:"release",id:"latest"}
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  client=await server.ssrLoadModule("/src/marketClient.ts")
})
after(async()=>{await server?.close()})

test("long Modrinth history remains reachable while creating at most 60 options per page",()=>{
  const versions=Array.from({length:1251},(_,i)=>({...release,id:"record"+i}))
  const selected=client.initialRelease("mod",versions,target,"record1249")
  assert.equal(selected,versions[1249])
  let page=client.versionPage(versions,selected.id)
  assert.equal(page.total,21)
  assert.equal(page.next,undefined)
  assert.ok(page.rows.includes(selected))
  assert.equal(page.prev,"record1140")
  const seen=[]
  page=client.versionPage(versions,"")
  assert.equal(page.prev,undefined)
  while(true){
    assert.ok(page.rows.length<=60)
    seen.push(...page.rows)
    if(!page.next)break
    page=client.versionPage(versions,page.next)
  }
  assert.deepEqual(seen,versions)
})
test("explicit beta, archived or server-only links stay readable and cannot be recommended or installed",()=>{
  for(const record of [{channel:"beta"},{blocked:"已归档，仅可查看"},{blocked:"仅服务端可用"}]){
    const blocked={...release,...record,id:"linked"}
    const versions=[blocked,release]
    assert.equal(client.initialRelease("mod",versions,target),release)
    assert.equal(client.initialRelease("mod",versions,target,"linked"),blocked)
    assert.equal(client.supports("mod",blocked,target),false)
    assert.ok(client.versionReason("mod",blocked,target,inventory))
    assert.equal(client.supports("modpack",blocked,null),false)
    assert.ok(client.versionReason("modpack",blocked,null,inventory))
    assert.equal(client.versionReason("mod",release,target,inventory),"")
  }
})
