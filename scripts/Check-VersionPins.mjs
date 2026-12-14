// Offline release engineering only. Never trust a user URL or rewrite a shipped pin.
// Input: official version_manifest_v2.json saved as mojang.json + <sha1>.json files.
import {readFileSync} from "node:fs"
import {createHash} from "node:crypto"
import {join} from "node:path"
import assert from "node:assert/strict"
const dir = process.argv[2]
assert(dir, "Pass the local directory of official descriptors")
const source = new URL("../app/src-tauri/src/", import.meta.url)
const read = name => readFileSync(new URL(name,source),"utf8")
const historical = read("historical.txt") + "\n" + read("versions.rs")
const rows = JSON.parse(readFileSync(join(dir,"mojang.json"))).versions
const output = []
const seen = new Set()
let family
for (const {id,type,sha1,releaseTime,url} of rows) {
  if (!["release","snapshot"].includes(type)) continue
  assert(/^[a-f0-9]{40}$/.test(sha1))
  assert(/^[a-zA-Z0-9][a-zA-Z0-9._ -]{0,63}$/.test(id) && !id.includes("..") && !/[. ]$/.test(id))
  assert(!seen.has(id))
  seen.add(id)
  assert.equal(url,`https://piston-meta.mojang.com/v1/packages/${sha1}/${encodeURIComponent(id)}.json`)
  const bytes = readFileSync(join(dir,sha1+".json"))
  const hash = algorithm => createHash(algorithm).update(bytes).digest("hex")
  assert.equal(hash("sha1"),sha1)
  const doc = JSON.parse(bytes)
  assert.equal(doc.id,id)
  assert.equal(doc.type,type)
  assert.equal(doc.releaseTime,releaseTime)
  if(type==="release") family=id.split(".").slice(0,2).join(".")
  if(historical.includes(sha1+" "+hash("sha256"))) continue
  if (doc.mainClass!=="net.minecraft.client.main.Main" || !doc.arguments && !doc.minecraftArguments?.includes("--assetIndex ")) continue
  const java = doc.javaVersion.majorVersion
  assert([8,16,17,21,25].includes(java))
  // These weekly trains ran alongside point releases of the previous family.
  // The series is a browsing aid only and never selects dependencies.
  const train = /^14w/.test(id) ? "1.8" : /^15w/.test(id) ? "1.9" : family
  const series = /^(?:1|26)\.\d+/.exec(id)?.[0] ?? train
  assert(series)
  output.push([id,releaseTime.slice(0,10),sha1,hash("sha256"),java,type,series].join("\t"))
}
const proposal = output.join("\n")+"\n"
if(process.argv.includes("--propose")) process.stdout.write(proposal)
else {
  assert.equal(proposal,read("additional.tsv").replaceAll("\r\n","\n"),"Official descriptors differ from reviewed locks")
  console.log("Verified additional versions",output.length)
}
