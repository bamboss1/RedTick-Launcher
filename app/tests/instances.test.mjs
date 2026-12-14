import test, { before, after } from "node:test"
import assert from "node:assert/strict"
import { createElement } from "react"
import { renderToStaticMarkup } from "react-dom/server"
import { createServer } from "vite"

let server, Instances, importConfig, Result, Editor, copyProfile, versionText, Mods, Downloads
before(async () => {
  server = await createServer({
    configFile: false, appType: "custom",
    server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }
  })
  ;({ Instances, importConfig } = await server.ssrLoadModule("/src/Instances.tsx"))
  ;({ Result } = await server.ssrLoadModule("/src/Preflight.tsx"))
  ;({ Editor, copyProfile, versionText } = await server.ssrLoadModule("/src/Profiles.tsx"))
  ;({ Mods } = await server.ssrLoadModule("/src/Mods.tsx"))
  ;({ Downloads } = await server.ssrLoadModule("/src/Downloads.tsx"))
})
after(async () => { await server?.close() })

test("existing instances retain their own loader and heap selection", () => {
  const current={id:"a",name:"我的实例",version:"26.2",loader:"fabric201",mode:"balanced",limit:2304,color:0}
  const editor=initial=>renderToStaticMarkup(createElement(Editor,{initial}))
  const page=editor(current)
  assert.match(page,/实例名称<input[^>]+value="我的实例"/)
  assert.match(page,/<output aria-label="游戏版本">26\.2 Fabric 0\.20\.1<\/output>/)
  assert.doesNotMatch(page,/加载器<select|游戏版本<select|iconpick|class="badge/)
  assert.match(page,/type="range"[^>]*aria-valuetext="2\.25 GiB"[^>]*value="2304"/)
  assert.doesNotMatch(page,/type="checkbox"[^>]*checked=""/)
  assert.doesNotMatch(page,/删除/)
  const other=editor({...current,id:"b",name:"副本",loader:"fabric193",limit:null})
  assert.match(other,/26\.2 Fabric 0\.19\.3<\/output>/)
  assert.match(other,/type="checkbox"[^>]*checked=""\/>自动分配/)
  assert.match(other,/type="range"[^>]*aria-valuetext="自动"/)
  assert.doesNotMatch(other,/2\.25 GiB/)
})

test("copy suggestions preserve immutable versions, settings and user punctuation without a badge",()=>{
  const source=Object.freeze({id:"a",name:"红石 · 世界",version:"26.3-snapshot-3",loader:"fabric193",
    mode:"light",limit:2560,color:4,inherit:false,fullscreen:true,window:null})
  const copy=copyProfile(source,[source,{name:"红石 · 世界 副本",archived:true}])
  assert.deepEqual(copy,{...source,id:"",name:"红石 · 世界 副本 (2)"})
  assert.equal(versionText(copy),"26.3-snapshot-3 Fabric 0.19.3")
  const html=renderToStaticMarkup(createElement(Editor,{initial:copy}))
  assert.match(html,/复制实例配置/)
  assert.match(html,/26\.3-snapshot-3 Fabric 0\.19\.3<\/output>/)
  assert.doesNotMatch(html,/iconpick|class="badge|加载器<select|游戏版本<select|<option[^>]*>Fabric/)
  const old={...source,name:"26.3-snapshot-3 Fabric 0.19.3"}
  assert.equal(copyProfile(old,[old]).name,"新实例 副本")
  assert.equal(old.name,"26.3-snapshot-3 Fabric 0.19.3")
  const long=copyProfile({...source,name:"长".repeat(36)},[])
  assert.equal(long.name.length,36)
  assert.ok(long.name.endsWith(" 副本"))
})

test("vanilla lets users browse, without mod installation",()=>{
  const page=renderToStaticMarkup(createElement(Mods,{profile:{loader:"vanilla",name:"原版"}}))
  assert.match(page,/Sodium/)
  assert.match(page,/新建 Fabric 实例/)
  assert.doesNotMatch(page,/安装并启用/)
})

test("preflight distinguishes class loading from game startup and failure", () => {
  const report = {heap:2560, libraries:88, java_ms:450, verification_ms:900, mode:"light", exit_code:0}
  const ok = renderToStaticMarkup(createElement(Result, {report}))
  assert.match(ok,/客户端主类加载通过/)
  assert.match(ok,/2.5 GiB/)
  assert.doesNotMatch(ok,/游戏已启动/)
  const failed = renderToStaticMarkup(createElement(Result, {report:{...report,exit_code:1}}))
  assert.match(failed,/Java 检查未通过/)
  assert.doesNotMatch(failed,/主类加载通过/)
})

const entry = {
  name: "中文模组", id: "中文模组", java: 25, loader: "Fabric", loader_version: "0.20.1",
  parent_issue: null, local_config: false, local_mods: 2, local_jar: true,
  base: "base", entry_point: "Main"
}

function render(entries) {
  const library = {entries, skipped: 0, runtimes: [{major:25,version:"25.0.1",source:"测试"}]}
  return renderToStaticMarkup(createElement(Instances, {library}))
}

test("four rows expose details, loader and same-major match without duplicate ID", () => {
  const text = render([entry, ...["A","B","C"].map(name=>({...entry,name,id:name}))])
  assert.equal(text.match(/<details>/g)?.length, 4)
  assert.equal(text.match(/中文模组/g)?.length, 1)
  for (const expected of ["Fabric 0.20.1","Java 版本匹配","25.0.1","2 个模组文件","Main","base"]) {
    assert.ok(text.includes(expected),expected)
  }
})

test("unmatched and unknown requirements do not claim a match", () => {
  const text = render([{...entry,java:17},{...entry,name:"unknown",java:null}])
  assert.doesNotMatch(text,/Java 版本匹配/)
  assert.match(text,/未找到匹配的 Java/)
  assert.match(text,/Java 要求未知/)
})

test("missing parent warning takes priority and names are escaped", () => {
  const text = render([{...entry, name:"<img>",parent_issue:"未找到父版本"}])
  assert.match(text,/未找到父版本/)
  assert.doesNotMatch(text,/Java 版本匹配|<img>/)
  assert.match(text,/&lt;img&gt;/)
})

test("metadata conflicts block both inherited values and plausible Fabric folder hints", () => {
  const ids=["26.2","26.3"]
  const candidate={...entry,name:"26.2-Fabric 0.20.1",base:null,matched_game:null}
  assert.equal(importConfig(candidate,ids).hint,true)
  for(const parent_issue of ["版本元数据冲突","元数据中的游戏版本不受支持"]){
    for(const matched_game of [null,"26.2"]){
      assert.equal(importConfig({...candidate,parent_issue,matched_game},ids),null)
    }
  }
  const absent={...candidate,parent_issue:"未找到父版本"}
  assert.equal(importConfig(absent,ids),null)
  const explicit=importConfig({...absent,base:"26.3",matched_game:"26.3"},ids)
  assert.equal(explicit.version,"26.3")
  assert.equal(explicit.hint,false)
  const library={entries:[{...candidate,parent_issue:"版本元数据冲突"}],runtimes:[],skipped:0}
  const text=renderToStaticMarkup(createElement(Instances,{library,ids,onImport:()=>{}}))
  assert.match(text,/版本元数据冲突/)
  assert.match(text,/无法导入此配置/)
  assert.doesNotMatch(text,/导入配置<\/button>|版本由目录名推断/)
})

test("empty directory", () => {
  const html=render([])
  assert.match(html,/没有找到可识别的版本/)
  assert.doesNotMatch(html,/<svg|<img/)
  assert.doesNotMatch(renderToStaticMarkup(createElement(Instances,{library:null})),/<svg|<img/)
})
