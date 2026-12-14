// Node 26. Uses installed, locked sources. No compilation or network access.
import {execFileSync} from "node:child_process"
import {createHash} from "node:crypto"
import {dirname,resolve,join} from "node:path"
import {readFileSync,readdirSync,writeFileSync} from "node:fs"

const app = resolve(import.meta.dirname,"../app")
const src = join(app,"src-tauri")
const read = path => readFileSync(path,"utf8")
const json = path => JSON.parse(read(path).replace(/^\uFEFF/,""))
const target = "x86_64-pc-windows-msvc"
const cargo = args => execFileSync("cargo",[...args,"--features","custom-protocol","--locked","--offline"],{
  cwd:src,encoding:"utf8",windowsHide:true,maxBuffer:32*1024*1024
})
const meta = JSON.parse(cargo(["metadata","--filter-platform",target,"--format-version","1"]))
const packages = new Map(meta.packages.map(p=>[p.name+"@"+p.version,p]))
function tree(...args){
  const lines = cargo(["tree","--prefix","none","--edges","normal","--target",target,"--format","{p}",...args]).trim().split(/\r?\n/)
  return new Set(lines.slice(1).map(line=>{
    const m = /^([a-zA-Z0-9_-]+) v([^ ]+)/.exec(line)
    if(!m)throw Error("Unknown cargo tree record")
    return m[1]+"@"+m[2]
  }))
}
const rust=tree()
const direct=tree("--depth","1")
const npmLock=json(join(app,"package-lock.json")).packages
const entries=[], texts=new Map(), gaps=[]
const slug = s=>s.replace(/\b(MIT|Unlicense|BSD-3-Clause)\s*\/\s*(Apache-2.0|MIT)\b/g,"$1 OR $2")
const local = name=>join(import.meta.dirname,"licenses",name)
const registryPath = key=>dirname(packages.get(key).manifest_path)
const sort = (a,b)=>a < b ? -1 : a > b ? 1 : 0
function findTexts(dir){
  const out=[]
  for(const child of readdirSync(dir,{withFileTypes:true})){
    const file=join(dir,child.name)
    if(child.isDirectory() && child.name!=="node_modules")out.push(...findTexts(file))
    if(child.isFile()&& /^(licen[cs]e|copying|copyright|notice|third[-_]party[-_]notices)([-_. ]|$)/i.test(child.name))out.push(file)
  }
  return out.sort(sort)
}
function notice(file){
  const body=read(file).replace(/\r\n?/g,"\n").replace(/^\uFEFF/,"").replace(/[ \t]+$/gm,"").replace(/\t/g,"    ").trimEnd()
  if(!body || /[\x00\uFFFD]/.test(body) || body.includes("~~~~"))throw Error("Manual license review needed: "+file)
  const id=createHash("sha256").update(body).digest("hex").slice(0,12)
  if(texts.has(id)&&texts.get(id)!==body)throw Error("Notice hash collision")
  texts.set(id,body)
  return "[文本 "+id+"](#notice-"+id+")"
}
function add(system,name,version,kind,license,url,files){
  if(!license || !files.length || /SEE LICEN|UNLICENSED|LicenseRef-|unknown/i.test(license))gaps.push(name+" "+version)
  const refs=[...new Set(files.map(notice))].join(" ")
  entries.push("| "+[system,"["+name+"]("+url+")",version,kind,slug(license||"待核实"),refs||"缺少文本"].join(" | ")+" |")
}
for(const key of Object.keys(npmLock).sort(sort)){
  const item=npmLock[key]
  if(!key||item.dev)continue
  const name=key.split("node_modules/").at(-1)
  if(!/^(@[\w.-]+\/)?[\w.-]+$/.test(name))throw Error("Unexpected package name")
  const dir=join(app,key)
  const pkg=json(join(dir,"package.json"))
  if(pkg.version!==item.version||pkg.name!==name)throw Error("Reinstall locked packages: "+name)
  add("npm",name,item.version,npmLock[""].dependencies[name]?"直接":"间接",item.license,
      "https://www.npmjs.com/package/"+name+"/v/"+item.version,findTexts(dir))
}
const npmCount=entries.length
for(const key of [...rust].sort(sort)){
  const p=packages.get(key)
  if(!p?.source?.startsWith("registry+https://github.com/rust-lang/crates.io-index"))throw Error("Review non-registry package "+key)
  const dir=registryPath(key)
  const files=findTexts(dir)
  if(key==="alloc-stdlib@0.3.0")files.push(join(registryPath("alloc-no-stdlib@3.0.0"),"LICENSE"))
  if(key==="selectors@0.41.0")files.push(join(registryPath("cssparser@0.38.0"),"LICENSE"))
  if(["webview2-com@0.39.1","webview2-com-sys@0.39.1","webview2-com-macros@0.8.1"].includes(key)){
    files.push(local("webview2-rs.txt"))
  }
  add("Rust",p.name,p.version,direct.has(key)?"直接":"间接",p.license,
    "https://crates.io/api/v1/crates/"+p.name+"/"+p.version+"/download",files)
}
add("安装器","NSIS","3.13","外壳","Zlib","https://github.com/tauri-apps/binary-releases/releases/tag/nsis-3.13",[local("NSIS-3.13.txt")])
const lines=[
  "# RedTick Launcher 第三方软件声明",
  "",
  "本地核对清单，由 scripts/notices.mjs 生成。公开分发前须人工核对最终链接内容和再分发条款。项目根目录的许可不改变以下依赖的许可证。",
  "",
  "- npm 生产锁文件共 "+npmCount+" 个包，含可能未打入程序的类型声明。Windows x64 的 Rust 普通依赖图含 "+rust.size+" 个包，其中直接依赖 "+direct.size+" 个，含过程宏。仅构建和测试阶段使用的其他工具按对应锁文件管理。",
  "- 表中给出包声明的许可证表达式，旧式双许可斜杠按 OR 展示。相同文本去重。Rust 包名链接到对应版本的源代码包，当前未应用本地补丁。使用 MPL-2.0 的组件须在发布前核对源代码可获取性及相应通知，参见 [MPL 说明](https://www.mozilla.org/en-US/MPL/2.0/FAQ/)。",
  "- 补充文本依据 [alloc-stdlib 对应仓库](https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE)、[webview2-rs](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE) 及 [宏仓库版本](https://github.com/wravery/webview2-rs/blob/dffa41a8a46d3f5565eefbff2de57d38d399f158/LICENSE)。selectors 源码头指定 MPL 2.0，附同版 cssparser 包中的标准条款。",
  "- NSIS 仅用 zlib 压缩，包含工具分发版 COPYING 以说明各模块许可。额外条款不表示使用了其他压缩模块。",
  "- **公开分发阻塞项**：webview2-com-sys 在 MSVC 下链接 WebView2LoaderStatic。请核对 [Microsoft WebView2 SDK 1.0.3800.47](https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47) 的独立许可、再分发文件和通知要求。下表的 MIT 仅指 Rust 绑定。系统 WebView2 运行时未打包。需另核对 Rust 标准库及编译器运行库的最终链接内容。未完成前请勿发布。",
  "- 未匹配包许可证或文本的条目共 "+gaps.length+" 个。"+(gaps.length?"请先处理 "+gaps.join("、")+"。":"此项只核对清单完整性。"),
  "",
  "| 来源 | 名称及对应版本源码 | 版本 | 关系 | SPDX 或包声明 | 许可和通知 |",
  "| --- | --- | --- | --- | --- | --- |",
  ...entries,
  "",
  "## 授权及版权文本",
  ""
]
for(const [id,body] of [...texts].sort(([a],[b])=>sort(a,b))){
  lines.push("### Notice "+id,"","~~~~text",body,"~~~~","")
}
const result=lines.join("\n")
const out=resolve(import.meta.dirname,"../docs/THIRD_PARTY.md")
if(process.argv.includes("--check")){
  if(read(out).replace(/\r\n/g,"\n")!==result)throw Error("Refresh docs/THIRD_PARTY.md and review license changes.")
}else writeFileSync(out,result)
console.log({npmCount,rustCount:rust.size,direct:direct.size,texts:texts.size,gaps})
if(gaps.length)process.exitCode=1
