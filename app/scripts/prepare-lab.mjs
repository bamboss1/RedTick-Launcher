// Development only. Fetch the pinned official 26.2 client and Windows libraries.
// No assets, user profiles, credentials or existing game directories are involved.
import { createHash } from "node:crypto"
import { mkdir, readFile, writeFile, lstat, readdir } from "node:fs/promises"
import { fileURLToPath } from "node:url"
import { join } from "node:path"

const tools = fileURLToPath(new URL("../../.tools/", import.meta.url))
const lab = join(tools,"redtick-lab")
const hash = (algorithm,bytes)=> createHash(algorithm).update(bytes).digest("hex")
async function folder(path){
  try{await mkdir(path)}catch(e){if(e.code!=="EEXIST")throw e}
  const stat=await lstat(path)
  if(!stat.isDirectory()||stat.isSymbolicLink())throw Error("Expected local lab directory")
}
await folder(tools)
await folder(lab)
async function verified(file,url,expected,kind){
  const valid=bytes=>hash(kind,bytes)===expected
  try {
    if(!(await lstat(file)).isFile())throw Error("Not a regular file")
    const bytes=await readFile(file)
    if(!valid(bytes))throw Error("Existing lab file did not match: "+file)
    return bytes
  } catch(e){if(e.code!=="ENOENT")throw e}
  for(let i=0;i<4;i++){
    try {
      const response=await fetch(url,{signal:AbortSignal.timeout(120000),redirect:"error"})
      if(!response.ok)throw Error(String(response.status))
      const bytes=Buffer.from(await response.arrayBuffer())
      if(!valid(bytes))throw Error("Bad hash")
      await writeFile(file,bytes,{flag:"wx"})
      return bytes
    }catch(e){
      if(i===3)throw Error(url+" "+e.message)
      await new Promise(resolve=>setTimeout(resolve,1500*(i+1)))
    }
  }
}
const metadata=await verified(join(lab,"version.json"),
  "https://piston-meta.mojang.com/v1/packages/b8e468c898065999058a254550f4bfd8266ffa89/26.2.json",
  "260abe9a23f9a195842ec243df21bfa4af8b38cd2f6a82e957b962ffd0cc5282","sha256")
const v=JSON.parse(metadata)
const libs=v.libraries.filter(l=>!l.rules||l.rules.some(r=>r.action==="allow"&&r.os.name==="windows"))
const files=[...libs.map(l=>l.downloads.artifact),v.downloads.client]
let next=0
const digests=[]
await Promise.all(Array.from({length:6},async()=>{
  while(next<files.length){
    const n=next++
    const f=files[n]
    if(!/^https:\/\/(libraries\.minecraft\.net|piston-data\.mojang\.com)\//.test(f.url))throw Error("Invalid host")
    const bytes=await verified(join(lab,f.sha1+".jar"),f.url,f.sha1,"sha1")
    digests[n]=hash("sha256",bytes)
    if(n%15===0) console.log(n+1,"/",files.length)
  }
}))
async function tree(path,prefix=""){
  const items=[]
  for(const file of (await readdir(path)).sort()){
    const p=join(path,file)
    const stat=await lstat(p)
    if(stat.isDirectory())items.push(...await tree(p,prefix+file+"/"))
    else if(stat.isFile())items.push([prefix+file,hash("sha256",await readFile(p))])
    else throw Error("Unexpected runtime link")
  }
  return items
}
const jre=await tree(join(tools,"redtick-jre"))
jre.sort(([a],[b])=>a<b?-1:a>b?1:0)
const fingerprint=createHash("sha256")
for(const [path,digest] of jre)fingerprint.update(path+"\n"+digest+"\n")
console.log("runtime",jre.length,fingerprint.digest("hex"))
console.log("classpath",files.length,hash("sha256",digests.join("")))
