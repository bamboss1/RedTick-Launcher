// Optional Windows-only offline check: node tests/layout.mjs [--smoke]
// Use a fresh, isolated Edge profile with a loopback-only fixture and no real IPC.
import {spawn} from "node:child_process"
import {existsSync} from "node:fs"
import {createServer} from "node:http"
import {randomUUID} from "node:crypto"
import {setTimeout as sleep} from "node:timers/promises"
import {mkdir, mkdtemp, writeFile, readFile} from "node:fs/promises"
import {join, resolve, basename} from "node:path"
import {build} from "vite"

const app = resolve(import.meta.dirname, "..")
const tools = resolve(app, "../.tools")
const edge = ["ProgramFiles(x86)", "ProgramFiles"].map(key => process.env[key])
  .filter(Boolean).map(dir => join(dir, "Microsoft/Edge/Application/msedge.exe")).find(existsSync)
if (!edge) throw Error("Microsoft Edge is required")
await mkdir(join(tools, "tmp"), {recursive:true})
const tmp = await mkdtemp(join(tools, "tmp/layout-"))
const out = join(tools, "logs/ui1", basename(tmp))
await mkdir(out, {recursive:true})
console.log("Reports:", out)
const stress = process.argv.includes("--stress")
const recovery = process.argv.includes("--recovery")
const isolated = ["downloads","updates","history","play","schematics","skins","stats","journeys","polish","sources","modrinth","favorites","versions","appearance"].find(name=>process.argv.includes("--"+name))
const fixture = isolated || (recovery?"recovery":stress?"stress":"layout")
const portable = process.argv.includes("--portable")
const outputs = await build({
  mode:portable?"distribution":"production",
  configFile:false, root:app, publicDir:false, logLevel:"error", cacheDir:join(tmp, "vite"),
  define:{"process.env.NODE_ENV":JSON.stringify("production")},
  resolve:{alias:{"@tauri-apps/api/core":join(app,"tests/"+(isolated||"layout")+".ipc.ts")}},
  build:{write:false, lib:{entry:join(app, "tests/"+fixture+".fixture.js"), name:"Layout", formats:["iife"]}}
})
const files = [outputs].flat().flatMap(o => o.output)
const script = files.find(f => f.type === "chunk").code
const css = files.find(f => f.fileName.endsWith(".css")).source
const child = '<!doctype html><html lang="zh-CN"><meta charset="utf-8"><style>' + css +
  '</style><body><div id="root"></div><script>' + script + '</script></body></html>'
const shot=process.argv.find(a=>a.startsWith("--shot="))?.slice(7)
if(shot&&!["fresh","profile","wardrobe","about","manager","identity","settings","mods","tasks"].includes(shot))throw Error("Unknown page")
const scenarios = shot?["shot-"+shot]:isolated?[isolated]:recovery?["recovery"]:stress ? ["stress"] : process.argv.includes("--preview") ? ["empty"] : process.argv.includes("--controls") ?
  ["rename","library","newgame","editor"] : process.argv.includes("--resources") ? ["bookmarks","datapacks","worlds","savedempty"] : process.argv.includes("--details") ?
  ["skin","performance","data","community","files","about","network","check"] :
  ["quick", "instance", "game", "settings", "mods", "server", "empty", "transfer"]
function html(w, h) {
  return `<!doctype html><meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'self'; frame-src 'self' about:">
    <style>body{margin:0;display:grid;grid-template-columns:repeat(2,${w}px);background:#232426}iframe{border:none}</style>
    <body><script>
    const results = []
    window.report = row => {
      results.push(row)
      if (results.length === ${scenarios.length}) fetch(location.href, {method:"POST", body:JSON.stringify(results)})
    }
    const html = ${JSON.stringify(child).replaceAll("<", "\\u003c")}
    for (const name of ${JSON.stringify(scenarios)}) {
      const frame = document.createElement("iframe")
      frame.width = ${w}; frame.height = ${h}; frame.name = name
      document.body.append(frame)
      const doc = frame.contentDocument
      doc.open()
      doc.write(html)
      doc.close()
    }
    document.currentScript.remove()
    </script>`
}

async function headless(width, height, scale, screenshot) {
  const dir = await mkdtemp(join(tmp, "profile-"))
  const path = "/" + randomUUID()
  let rows, pendingPage
  const server = createServer((req, res) => {
    if (req.url !== path) return res.writeHead(404).end()
    if (req.method === "GET") {
      res.writeHead(200, {"Content-Type":"text/html; charset=utf-8"})
      res.write(html(width,height))
      // Hold the load event until each frame has actually drawn and measured.
      // Virtual timers can elapse before compositor frames in headless Edge.
      pendingPage=res
      return
    }
    if (req.method !== "POST") return res.writeHead(405).end()
    let data = ""
    req.setEncoding("utf8").on("data", chunk => {
      data += chunk
      if (data.length > 100000) req.destroy()
    }).on("end", () => {
      try { rows = JSON.parse(data); res.writeHead(204).end(); pendingPage?.end() }
      catch { res.writeHead(400).end() }
    })
  })
  await new Promise((yes,no) => server.on("error", no).listen(0,"127.0.0.1",yes))
  const url = "http://127.0.0.1:" + server.address().port + path
  const single = scenarios.length===1
  const flags = ["--headless", "--disable-background-networking", "--disable-component-update",
    "--disable-sync", "--disable-default-apps", "--disable-extensions", "--no-default-browser-check",
    "--no-first-run", "--disable-gpu", "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
    "--user-data-dir=" + dir, "--force-device-scale-factor=" + scale,
    "--window-size=" + (single ? width : width * 2) + "," + (single ? height : height * Math.ceil(scenarios.length/2) + 100),
    "--screenshot=" + screenshot, url]
  try {
    await new Promise((yes, no) => {
      const proc = spawn(edge, flags, {cwd:tmp, windowsHide:true, timeout:40000,
        env:{...process.env, TMP:dir, TEMP:dir, LOCALAPPDATA:dir, APPDATA:dir}})
      let log = ""
      proc.stderr.setEncoding("utf8").on("data", data => log += data)
      proc.on("error", no)
      proc.on("close", code => code === 0 ? yes() : no(Error(code + " " + log.slice(-900))))
    })
    // Edge's bootstrapper can exit before the renderer writes its screenshot.
    for (let i=0; i<100; i++) {
      await sleep(200)
      if (rows && existsSync(screenshot)) {
        const png = await readFile(screenshot)
        if (png.toString("ascii", -8 + png.length, png.length - 4) === "IEND") return {rows, png}
      }
    }
    throw Error("Timeout " + screenshot)
  } finally {
    server.close()
    server.closeAllConnections()
  }
}
const smoke = shot||isolated||recovery||stress || process.argv.includes("--smoke")
const sizes=process.argv.includes("--wide")?[[1366,768],[1920,1080]]:
  smoke?[process.argv.includes("--default")?[1120,720]:[1000,640]]:[[1000,640],[1120,720]]
for (const [width, height] of sizes) {
  for (const scale of (smoke ? [1] : [1,1.25,1.5])) {
    const key = width + "x" + height + "-" + scale * 100
    const screenshot = join(out, key + ".png")
    const {rows, png} = await headless(width, height, scale, screenshot)
    const pixels = [png.readUInt32BE(16), png.readUInt32BE(20)]
    if (scenarios.some(s => !rows.find(r => r.scenario === s))) throw Error("Missing measurements " + key)
    for (const r of rows) {
      if (r.viewport.join(",") !== [width,height].join(",") || r.scale !== scale) r.failures.push("wrong viewport or scale")
      if (r.failures.length || r.unhandled.length) {
        console.error(key, r.scenario, r.failures, r.unhandled)
        process.exitCode = 1
      }
    }
    await writeFile(join(out, key + ".json"), JSON.stringify({pixels, rows}, null, 2))
    console.log(key, pixels, rows.length, "pages")
    if(stress||recovery||isolated)console.log(rows[0].metrics)
  }
}
