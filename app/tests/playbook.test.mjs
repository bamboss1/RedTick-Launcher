import { after, before, test } from "node:test"
import assert from "node:assert/strict"
import { createServer } from "vite"

let vite, play, tasks
before(async () => {
  vite = await createServer({
    configFile: false, appType: "custom",
    server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }
  })
  play = await vite.ssrLoadModule("/src/Playbook.ts")
  tasks = await vite.ssrLoadModule("/src/Tasks.tsx")
})
after(async () => { await vite?.close() })

const profiles = [{id:"a"}, {id:"b"}]
const world = {folder:"same", name:"红石", version:"26.2", icon:null}
const local = {kind:"world", instance:"a", key:"same", name:"红石"}
const host = {id:"same", instance:"a", address:"example.invalid", name:"红石"}
const caps = {singleplayer:true, multiplayer:true, reason:null, worlds:[world]}
test("indexed mixed rows match single-target resolution and ignore stale webview metadata",()=>{
  const book={...play.emptyBook(),servers:[host],stars:[
    {...local,icon:"untrusted",address:"untrusted"}, {...local,instance:"b",icon:"untrusted"},
    {...local,instance:"archived",icon:"untrusted"}, {...play.serverItem(host),address:"stale"},
    {...play.serverItem(host),instance:"b",address:"stale"}
  ]}
  const items=play.quickItems(book,{a:caps},profiles)
  assert.deepEqual(items,book.stars.map(t=>play.resolveItem(t,book,{a:caps},profiles)))
  assert.doesNotMatch(JSON.stringify(items),/untrusted|stale/)
  assert.equal(items[3].address,host.address)
  assert.equal(items[4].missing,true)
})

test("the first world scan waits for cross-instance favorites, including storage failure fallback", () => {
  const other = {...local,instance:"b"}
  const book = {ready:false,error:"",data:{...play.emptyBook(),recent:other,stars:[
    local,other,{...local,instance:"archived"},play.serverItem({...host,instance:"c"})
  ]}}
  const visible = [...profiles,{id:"c"}]
  assert.deepEqual(play.targetIds("a",true,visible,book),[])
  assert.deepEqual(play.targetIds("a",true,visible,{...book,ready:true}),["a","b"])
  assert.deepEqual(play.targetIds("a",false,visible,{...book,ready:true}),["a"])
  assert.deepEqual(play.targetIds("a",true,visible,{ready:false,error:"读取失败",data:play.emptyBook()}),["a"])
})

test("concurrent scans share IPC and retain icons only for the visible instance set", async () => {
  const calls = []
  const reader = play.targetReader(async id=>{
    calls.push(id)
    return {...caps,worlds:[{...world,icon:"image-"+id}]}
  })
  reader.retain(["a","b"],1)
  const a = reader.read("a")
  reader.retain(["a","b","c"],1)
  assert.equal(reader.read("a"),a)
  await Promise.all([a,reader.read("b")])
  assert.equal(await reader.read("a"),await a)
  assert.deepEqual(calls,["a","b"])
  const kept = reader.retain(["b"],1)
  assert.deepEqual(Object.keys(kept),["b"])
  assert.equal(kept.b.worlds[0].icon,"image-b")
  assert.deepEqual(Object.keys(reader.retain(["a","b"],1)),["b"])
  assert.deepEqual(reader.retain([],1),{})
})

test("refresh and game exit discard old responses even if the previous IPC finishes late", async () => {
  const requests = []
  const reader = play.targetReader(()=>new Promise((resolve,reject)=>requests.push({resolve,reject})))
  reader.retain(["a"],1)
  const old = reader.read("a")
  assert.deepEqual(reader.retain(["a"],2),{})
  const current = reader.read("a")
  assert.notEqual(old,current)
  requests[1].resolve(caps)
  await current
  requests[0].resolve({...caps,worlds:[]})
  await old
  assert.equal(reader.retain(["a"],2).a,caps)
  reader.retain([],2)
  assert.deepEqual(reader.retain(["a"],3),{})
  const failed = reader.read("a")
  requests[2].reject(Error("读取失败"))
  await assert.rejects(failed,/读取失败/)
  assert.deepEqual(reader.retain(["a"],3),{})
  const retry = reader.read("a")
  requests[3].resolve(caps)
  assert.equal(await retry,caps)
})

test("type, instance and folder distinguish identical names, even after a world rename", () => {
  const second = {...local, instance:"b"}
  const stars = [local, second, play.serverItem(host)]
  const book = {...play.emptyBook(), stars, servers:[host], recent:second}
  const targets = {a:caps, b:{...caps, worlds:[{...world, name:"红石新版"}]}}
  const rows = play.quickItems(book, targets, profiles)
  assert.deepEqual(rows.map(t => [t.kind,t.instance,t.name]), [
    ["world","b","红石新版"], ["world","a","红石"], ["server","a","红石"]
  ])
  assert.equal(new Set(rows.map(play.keyOf)).size, 3)
  assert.deepEqual(play.toggleStar(book, rows[0]).stars, [local, stars[2]])
  assert.deepEqual(play.removeHost(book, host.id).stars, [local, second])
  assert.equal(play.removeHost(book, host.id).recent, second)
})

test("pending, unreadable, missing and wrong-instance targets never enable direct launch", () => {
  const book = play.emptyBook()
  const stale = {...caps, worlds:[{...world, folder:"different"}]}
  const locked = {...caps, worlds:[{...world, reason:"存档已锁定"}]}
  const pending = play.resolveItem(local, book, {b:caps}, profiles)
  assert.ok(pending.reason && !pending.missing)
  for (const [features, active] of [[stale,profiles], [caps,[profiles[1]]], [locked,profiles]]) {
    const item = play.resolveItem(local, book, {a:features,b:caps}, active)
    assert.ok(item.reason)
    const plan = play.destination(profiles[0], item, features, true, true)
    assert.ok(!plan.enabled && plan.reason)
    assert.equal(plan.direct, null)
  }
  assert.equal(play.destination(profiles[1], local, caps, true, true).direct, null)
  assert.equal(play.destination(profiles[0], pending, caps, false, true).direct, null)
})

test("menu-only launches change the last instance without replacing a confirmed world", () => {
  const original = {...play.emptyBook(), recent:local, last:"a"}
  const menu = play.afterExit(original, "b", {code:0, recent:null}, caps)
  assert.equal(menu.last, "b")
  assert.deepEqual(menu.recent, local)
  assert.equal(menu.unconfirmed,true)
  const resumed = play.afterExit(menu,"a",{code:0,recent:{kind:"world",key:world.folder}},caps)
  assert.equal(resumed.unconfirmed,false)
  assert.equal(original.last, "a")
  assert.deepEqual(play.afterExit(menu, "a", {code:7, recent:{kind:"world",key:"oops"}}, caps), menu)
})

test("a session can confirm another instance's world or a world created after launch", () => {
  const prior = {...play.emptyBook(), recent:local, last:"a"}
  const actual = play.afterExit(prior, "b", {code:0, recent:{kind:"world",key:"same"}}, caps)
  assert.deepEqual(actual.recent, {...local, instance:"b"})
  const created = play.afterExit(actual, "b", {code:0, recent:{kind:"world",key:"new",name:"新世界"}}, caps)
  assert.equal(created.recent.name, "新世界")
  assert.equal(created.recent.key, "new")
  assert.deepEqual(created.stars, [])
})

test("history uses only verified timestamps and never copies the imported world date, icon or address", () => {
  const original = play.updateHost(play.emptyBook(),{...host,group:"好友服"},true)
  const data = {...caps,worlds:[{...world,played:123,icon:"not persisted"}]}
  const end = (book,kind,key,played_ms,code=0) => play.afterExit(book,"a",{code,played_ms,recent:{kind,key}},data)
  const old = end(original,"world",world.folder,undefined)
  assert.equal(old.visits,undefined)
  assert.equal(end(old,"world",world.folder,5000,1).visits,undefined)
  assert.equal(end(old,"server","unknown.invalid",5000).visits,undefined)
  const entered = end(original,"world",world.folder,5100)
  const joined = end(entered,"server",host.address,6200)
  const newest = end(joined,"world",world.folder,7300)
  assert.deepEqual(newest.visits.map(x=>[x.kind,x.played_ms]),[["world",7300],["server",6200]])
  assert.doesNotMatch(JSON.stringify(newest.visits),/example.invalid|not persisted|123/)
  assert.deepEqual(play.afterExit(newest,"a",{code:0,played_ms:8400},data).visits,newest.visits)
  const renamed = play.updateHost(newest,{...host,name:"新名字",group:"测试"},true)
  assert.equal(renamed.visits[1].name,"新名字")
  assert.equal(renamed.visits[1].played_ms,6200)
  for(const b of [play.removeHost(renamed,host.id),play.updateHost(renamed,{...host,address:"test.invalid"},true),
    play.updateHost(renamed,{...host,instance:"b"},true)])assert.deepEqual(b.visits,[newest.visits[0]])
  const cleared = play.forgetVisit(renamed,renamed.recent)
  assert.deepEqual(cleared.visits,[renamed.visits[1]])
  assert.equal(cleared.recent,null)
  assert.deepEqual(cleared.stars,renamed.stars)
  let many = original
  for(let i=0;i<40;i++)many=end(many,"world","w"+i,20000+i)
  assert.equal(many.visits.length,32)
  assert.equal(many.visits.at(-1).key,"w8")
})

test("server groups and version hints never imply authorisation or complete compatibility",()=>{
  const hosts = ["","红石","测试","红石"].map(group=>({...host,group}))
  assert.deepEqual(play.hostGroups(hosts),["红石","测试"])
  assert.equal(play.validGroup("测试"),true)
  assert.equal(play.validGroup("有\n换行"),false)
  const profile={...profiles[0],version:"26.2"}
  const ping={version:"26.2",protocol:20}
  assert.match(play.serverCompatibility(profile,{...caps,protocol:20},ping),/一致.*核对/)
  assert.match(play.serverCompatibility(profile,{...caps,protocol:21},ping),/不同/)
  assert.match(play.serverCompatibility(profile,caps,ping),/未确认/)
  assert.match(play.serverCompatibility(profile,caps,{version:"未公开"}),/缺少/)
  const selected=play.serverItem(host)
  assert.equal(play.destination(profile,selected,caps,false,true).direct,null)
  const unsupported=play.destination(profile,local,{...caps,singleplayer:false},false,true)
  assert.equal(unsupported.direct,null)
  assert.match(unsupported.reason,/主菜单/)
  const stale=play.destination(profile,local,{...caps,worlds:[{...world,reason:"存档已锁定"}]},false,true)
  assert.equal(stale.direct,null)
  assert.match(stale.reason,/锁定/)
})

test("server resolution uses the bound instance, host and port including bracketed IPv6", () => {
  const servers = [host,
    {...host,id:"custom",address:"example.invalid:25566"},
    {...host,id:"v6",address:"[2001:db8::1]:25565"}
  ]
  const book = {...play.emptyBook(), servers}
  const joined = (key,id="a") => play.afterExit(book,id,{code:0,recent:{kind:"server",key}},caps)
  assert.equal(joined("example.invalid:25566").recent.key, "custom")
  assert.equal(joined("[2001:DB8::1]").recent.key, "v6")
  assert.equal(joined("example.invalid:25565").recent.key, host.id)
  assert.notEqual(joined("example.invalid:25567").recent?.key, host.id)
  assert.notEqual(joined("example.invalid","b").recent?.key, host.id)
  const item = play.serverItem(servers[1])
  const rebound = play.updateHost(book,{...servers[1],instance:"b"},true)
  assert.ok(play.resolveItem(item, rebound, {}, profiles).missing)
  const next = play.resolveItem(rebound.stars[0], rebound, {}, profiles)
  assert.equal(next.instance, "b")
  assert.equal(play.destination(profiles[1], next, caps, true, true).direct.address, "example.invalid:25566")
  assert.equal(play.destination(profiles[1], {...next,address:""}, caps, true, true).direct, null)
})

test("changing the endpoint never transfers a confirmed visit to the new server", () => {
  const book = play.updateHost(play.emptyBook(),host,true)
  const joined = play.afterExit(book,"a",{code:0,recent:{kind:"server",key:host.address}},caps)
  const edited = play.updateHost(joined,{...host,address:"example.invalid:25566"},true)
  assert.equal(edited.recent,null)
  assert.equal(play.updateHost(joined,{...host,instance:"b"},true).recent,null)
  assert.equal(edited.servers.length,1)
  assert.equal(edited.stars.length,1)
  const removed = play.removeHost(joined,host.id)
  assert.equal(removed.recent,null)
  assert.deepEqual(removed.servers,[])
  assert.deepEqual(removed.stars,[])
  assert.equal(joined.servers[0].address,host.address)
})

test("renaming or unstarring a visited server preserves the confirmed row and updates its title", () => {
  const book = play.updateHost(play.emptyBook(),host,true)
  const joined = play.afterExit(book,"a",{code:0,recent:{kind:"server",key:host.address}},caps)
  const updated = {...host, name:"新备注"}
  const renamed = play.updateHost(joined,updated,true)
  assert.deepEqual(renamed.recent,{...joined.recent,name:updated.name})
  assert.deepEqual(renamed.stars,[renamed.recent])
  const plain = play.updateHost(renamed,updated,false)
  assert.deepEqual(plain.stars,[])
  assert.deepEqual(plain.recent,renamed.recent)
  assert.deepEqual(play.quickItems(plain,{},profiles),[play.serverItem(updated)])
  assert.deepEqual(play.toggleStar(renamed,renamed.recent),plain)
  assert.equal(joined.recent.name, host.name)
})

test("damaged records cannot silently revert to a legacy server list or write storage", () => {
  const prior = Object.getOwnPropertyDescriptor(globalThis,"localStorage")
  const writes = []
  let raw
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{
    getItem:key => key==="rt.playbook.v1" ? raw : JSON.stringify([host]),
    setItem:(...args) => writes.push(args)
  }})
  try {
    const invalid = [
      {last:42}, {order:["a",null]}, {servers:[{...host,instance:""}]},
      {servers:[{...host,group:"a".repeat(21)}]}, {visits:[{...local,played_ms:-1}]},
      {visits:[{...local,played_ms:100},{...local,played_ms:200}]}, {visits:42},
      {stars:[{...local,kind:"realm"}]}, {recent:{...local,key:""}},
      {recent:{...local,name:"x".repeat(513)}}, {unconfirmed:"false"},
      {servers:[host,{...host,address:"another.invalid",instance:"b"}]},
      {stars:[local,{...local,name:"different title"}]}
    ]
    for (const value of ["","{","null",...invalid.map(x=>JSON.stringify({...play.emptyBook(),...x}))]) {
      raw = value
      assert.throws(()=>play.readBook("a"))
    }
    const valid = {...play.emptyBook(),servers:[host],stars:[local,{...local,instance:"b"},play.serverItem(host)]}
    raw = JSON.stringify(valid)
    assert.deepEqual(play.readBook("a"),valid)
    assert.deepEqual(writes, [])
  } finally {
    if (prior) Object.defineProperty(globalThis,"localStorage",prior)
    else delete globalThis.localStorage
  }
})

test("task history keeps every live task and only the twelve newest terminal results", () => {
  const {pending,mergeTask} = tasks
  const task = (id,phase) => ({id,phase,name:"同名任务",target:"实例"})
  const phases = ["queued","running","verifying","installing"]
  const active = Array.from({length:16},(_,i)=>task("live"+i,phases[i%4]))
  let jobs = active
  for(let i=0;i<30;i++)jobs=mergeTask(jobs,task("done"+i,["failed","complete","cancelled"][i%3]))
  assert.deepEqual(jobs.filter(pending), active)
  assert.deepEqual(jobs.filter(x=>!pending(x)).map(x=>x.id), Array.from({length:12},(_,i)=>"done"+(29-i)))
  const finished = mergeTask(jobs,task("live1","failed"))
  assert.equal(finished.filter(pending).length,15)
  assert.equal(finished.filter(x=>x.id==="live1").length,1)
  assert.equal(finished.length,27)
  const retry = mergeTask(finished,task("live1","running"))
  assert.equal(retry.filter(pending).length,16)
  assert.equal(retry[0].phase,"running")
  assert.equal(new Set(retry.map(x=>x.id)).size,retry.length)
  assert.equal(active[1].phase,"running")
})
