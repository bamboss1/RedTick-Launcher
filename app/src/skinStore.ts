import defaultTexture from "./steve.png"
import { readRole, readSetting, validRole } from "./LocalPlay"
import { isSlim, playerRenderer } from "./skinRenderer"

export const defaultName="史蒂夫"
export const localOnly="仅在 RedTick Launcher 本地预览，不会改变游戏内皮肤。"
export type Entry={id:string; name:string; slim:boolean; favorite:boolean; added:number}
export type Draft={image:ImageData;url:string;entry:Entry}
type Visit={id:string;at:number}
type Owner={name:string;active:string;history:Visit[]}
export type Shelf={revision:number;rows:Entry[];owners:Owner[]}
export const original:Entry={id:"default",name:defaultName,slim:false,favorite:false,added:0}
const legacyKey="rt.skin.preview",prefix="data:image/png;base64,"
const error="本地皮肤库不可用，请检查存储空间并重新打开。"
function pngHeader(b:DataView){
  return b.byteLength===24&&b.getUint32(0)===0x89504e47&&b.getUint32(4)===0x0d0a1a0a&&
    b.getUint32(8)===13&&b.getUint32(12)===0x49484452&&b.getUint32(16)===64&&[32,64].includes(b.getUint32(20))
}
function validURL(url:unknown):url is string{
  if(typeof url!=="string"||url.length>=66000||!url.startsWith(prefix))return false
  try{return pngHeader(new DataView(Uint8Array.from(atob(url.slice(prefix.length,prefix.length+32)),c=>c.charCodeAt(0)).buffer))}
  catch{return false}
}
function legacy(){
  try{
    const s=JSON.parse(readSetting(legacyKey)||"null")
    if(validURL(s?.url))return {url:String(s.url),slim:!!s.slim&&atob(s.url.slice(prefix.length,prefix.length+32)).charCodeAt(23)===64}
  }catch{}
}
function pixels(source:HTMLImageElement|ImageBitmap){
  if(source.width!==64||(source.height!==32&&source.height!==64))throw Error("请选择 64 × 64 或 64 × 32 的皮肤。")
  const canvas=document.createElement("canvas")
  canvas.width=64;canvas.height=source.height
  const ctx=canvas.getContext("2d")!
  ctx.drawImage(source,0,0)
  return {canvas,image:ctx.getImageData(0,0,64,canvas.height)}
}
async function decode(url:string){
  const image=new Image()
  image.src=url
  await image.decode()
  return pixels(image).image
}
async function fingerprint(image:ImageData){
  const hash=await crypto.subtle.digest("SHA-256",new Uint8Array(image.data))
  return Array.from(new Uint8Array(hash),x=>x.toString(16).padStart(2,"0")).join("")
}
export async function parseFile(file:File):Promise<Draft>{
  if(file.size>512*1024||(file.type&&file.type!=="image/png")||!file.name.toLowerCase().endsWith(".png"))throw Error("请选择不超过 512 KiB 的 PNG。")
  if(!pngHeader(new DataView(await file.slice(0,24).arrayBuffer())))throw Error("请选择 64 × 64 或 64 × 32 的 PNG 皮肤。")
  const bitmap=await createImageBitmap(file).catch(()=>{throw Error("无法读取图片，请检查 PNG 文件。")})
  try{
    const {canvas,image}=pixels(bitmap)
    if(!image.data.some((a,i)=>i%4===3&&a))throw Error("皮肤完全透明，请换一张。")
    const url=canvas.toDataURL("image/png")
    if(!validURL(url))throw Error("无法保存这张皮肤，请检查图片。")
    const id=await fingerprint(image)
    const name=file.name.slice(0,-4).trim().slice(0,32)||"新皮肤"
    return {image,url,entry:{id,name,slim:isSlim(image),favorite:false,added:Date.now()}}
  }finally{bitmap.close()}
}

// Catalogue and PNGs share a single transaction in RedTick's own WebView profile.
// Opening the launcher only reads one catalogue and the selected texture.
let db:Promise<IDBDatabase>|undefined
function database(){
  return db??=new Promise<IDBDatabase>((resolve,reject)=>{
    const request=indexedDB.open("redtick-skins",1)
    request.onupgradeneeded=()=>request.result.createObjectStore("library")
    request.onsuccess=()=>resolve(request.result)
    request.onerror=()=>{db=undefined;reject(Error(error))}
  })
}
async function read(key:string):Promise<unknown>{
  const d=await database()
  return new Promise((resolve,reject)=>{
    const get=d.transaction("library").objectStore("library").get(key)
    get.onsuccess=()=>resolve(get.result)
    get.onerror=()=>reject(Error(error))
  })
}
const hash=/^[a-f0-9]{64}$/
function validEntry(r:Entry){
  return (r.id==="default"||r.id==="legacy"||hash.test(r.id))&&typeof r.name==="string"&&r.name.trim()&&r.name.length<=32&&
    typeof r.favorite==="boolean"&&typeof r.slim==="boolean"&&Number.isSafeInteger(r.added)
}
export async function loadShelf():Promise<Shelf>{
  const saved=await read("index") as Shelf|undefined
  if(saved!==undefined){
    const ids=new Set(saved.rows.map(r=>r.id))
    if(!Number.isSafeInteger(saved.revision)||!ids.has("default")||ids.size!==saved.rows.length||
      !saved.rows.every(validEntry)||!saved.owners.every(o=>validRole(o.name)&&ids.has(o.active)&&Array.isArray(o.history)&&
        o.history.every(v=>ids.has(v.id)&&Number.isSafeInteger(v.at))))throw Error("皮肤目录异常，已停止写入。")
    return saved
  }
  const old=legacy()
  if(!old)return {revision:0,rows:[original],owners:[]}
  // Keep the old PNG where it is. Pin its owner once, without copying or replacing it.
  const key="rt.skin.legacy.owner",name=readSetting(key)
  const owner=validRole(name)?name:readRole()
  if(!name)try{localStorage.setItem(key,owner)}catch{}
  return {revision:0,rows:[original,{...original,id:"legacy",name:"原有皮肤",slim:old.slim}],owners:[{name:owner,active:"legacy",history:[]}]}
}
export function account(s:Shelf,name:string):Owner{
  return s.owners.find(o=>o.name===name)??{name,active:"default",history:[]}
}
export function useEntry(s:Shelf,name:string,id:string,at=Date.now()):Shelf{
  if(!validRole(name)||!s.rows.some(r=>r.id===id))throw Error("请选择有效角色及皮肤。")
  const owner=account(s,name)
  if(owner.active===id)return s
  const history=[{id,at},...owner.history].slice(0,100)
  return {...s,owners:[{name,active:id,history},...s.owners.filter(o=>o.name!==name)]}
}
export function withoutEntry(s:Shelf,id:string,at=Date.now()):Shelf{
  if(id==="default"||!s.rows.some(r=>r.id===id))throw Error("不能删除默认或未知皮肤。")
  return {...s,rows:s.rows.filter(r=>r.id!==id),owners:s.owners.map(o=>{
    const history=o.history.filter(v=>v.id!==id)
    return o.active===id?{...o,active:"default",history:[{id:"default",at},...history].slice(0,100)}:{...o,history}
  })}
}
export async function saveShelf(next:Shelf,add?:Draft,remove?:string):Promise<Shelf>{
  const d=await database()
  const saved={...next,revision:next.revision+1}
  return new Promise((resolve,reject)=>{
    const tx=d.transaction("library","readwrite")
    const store=tx.objectStore("library"),current=store.get("index")
    let message="保存失败，请检查可用空间。原皮肤已保留。"
    tx.onabort=()=>reject(Error(message))
    current.onsuccess=()=>{
      if((current.result?.revision??0)!==next.revision){
        message="皮肤库已更新，请重新打开后再试。"
        tx.abort();return
      }
      if(add)store.add(add.url,add.entry.id)
      if(remove&&hash.test(remove))store.delete(remove)
      store.put(saved,"index")
    }
    tx.oncomplete=()=>{
      if(remove){
        thumbs.delete(remove)
        if(remove==="legacy")try{localStorage.removeItem(legacyKey)}catch{}
      }
      resolve(saved)
    }
  })
}
export async function texture(id:string){
  if(id==="default")return decode(defaultTexture)
  const url=id==="legacy"?legacy()?.url:hash.test(id)?await read(id):null
  if(!validURL(url))throw Error(error)
  const image=await decode(url)
  if(id!=="legacy"&&id!==await fingerprint(image))throw Error("皮肤校验失败。")
  return image
}
export async function duplicate(s:Shelf,id:string){
  const match=s.rows.find(r=>r.id===id)
  if(match)return match
  for(const r of s.rows.filter(row=>row.id==="default"||row.id==="legacy")){
    if(await fingerprint(await texture(r.id))===id)return r
  }
}
// The gallery holds static thumbnails only. Eviction bounds memory on large libraries.
const thumbs=new Map<string,Promise<string>>()
export function thumbnail(row:Entry){
  let result=thumbs.get(row.id)
  if(!result){
    result=texture(row.id).then(image=>{
      const canvas=document.createElement("canvas")
      canvas.width=112;canvas.height=192
      const ctx=canvas.getContext("2d")!,frame=ctx.createImageData(canvas.width,canvas.height)
      playerRenderer(image,row.slim)(frame,-.43,.15)
      ctx.putImageData(frame,0,0)
      return canvas.toDataURL()
    })
    thumbs.set(row.id,result)
    if(thumbs.size>96)thumbs.delete(thumbs.keys().next().value!)
    result.catch(()=>thumbs.delete(row.id))
  }
  return result
}
