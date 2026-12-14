import test,{before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
let server,client
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  client=await server.ssrLoadModule("/src/sourceClient.ts")
})
after(async()=>{await server?.close()})
test("external repos are never queried by keyword fanout",()=>{
  assert.ok(!client.sources("all").includes("github"))
  assert.deepEqual(client.sources("github"),["github"])
  assert.deepEqual(client.sources("sites"),[])
  assert.ok(client.sources("datapack").includes("smithed"))
})
test("stable comparisons are numeric and cannot authorize an update",()=>{
  const check=(current,...names)=>client.releaseStatus(current,names.map(name=>({name})))
  assert.match(check("0.9.0-rc.2","v0.9.0"),/发现较新/)
  assert.match(check("0.9.0","0.9.0","0.10.0","0.9.1"),/0\.10\.0/)
  assert.match(check("1.1.0","1.0.0"),/未发现/)
  assert.match(check("1.0.0","1.1.0-rc.1","unrelated-name"),/暂无/)
  assert.match(client.releaseStatus("0.9.0",[{name:"1.0.0",preview:true}]),/暂无/)
})
