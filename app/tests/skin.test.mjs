import {test,before,after} from "node:test"
import assert from "node:assert/strict"
import {createServer} from "vite"
import {createElement} from "react"
import {renderToStaticMarkup} from "react-dom/server"

let server,render,isSlim,LaunchPanel
before(async()=>{
  server=await createServer({configFile:false,appType:"custom",server:{middlewareMode:true,hmr:false,watch:null},optimizeDeps:{noDiscovery:true}})
  ;({playerRenderer:render,isSlim}=await server.ssrLoadModule("/src/skinRenderer.ts"))
  ;({LaunchPanel}=await server.ssrLoadModule("/src/LaunchPanel.tsx"))
})
after(async()=>server?.close())

const blank=(width=64,height=64)=>({width,height,data:new Uint8ClampedArray(width*height*4)})
function rect(t,x,y,w,h,rgba){
  for(let j=y;j<y+h;j++)for(let i=x;i<x+w;i++)t.data.set(rgba,4*(j*t.width+i))
}
function pixel(t,x,y){
  const start=(y*t.width+x)*4
  return Array.from(t.data.slice(start,start+4))
}
const front=(texture,slim=false,yaw=0,pitch=0)=>{
  const result=blank(360,360)
  render(texture,slim)(result,yaw,pitch)
  return result
}

test("the renderer samples distinct head textures on all six faces",()=>{
  const t=blank()
  for(const [x,y,r] of [[0,8,50],[8,8,100],[16,8,150],[24,8,200],[8,0,70],[16,0,220]]){
    rect(t,x,y,8,8,[r,0,0,255])
  }
  for(const [yaw,expected] of [[0,100],[Math.PI/2,44],[-Math.PI/2,123],[Math.PI,192]]){
    assert.deepEqual(pixel(front(t,false,yaw),180,60),[expected,0,0,255])
  }
  assert.deepEqual(pixel(front(t,false,0,Math.PI/2),180,180),[74,0,0,255])
  assert.deepEqual(pixel(front(t,false,0,-Math.PI/2),180,210),[152,0,0,255])
})

test("transparent pixels leave the preview clear, including the base layer",()=>{
  const image=blank()
  rect(image,8,8,4,8,[70,140,210,128])
  const result=front(image)
  assert.deepEqual(pixel(result,160,60),[70,140,210,128])
  assert.deepEqual(pixel(result,200,60),[0,0,0,0])
})

test("changing a local preview only affects that role, and deleting it resets every owner",async()=>{
  const {useEntry,withoutEntry,account,original}=await server.ssrLoadModule("/src/skinStore.ts")
  const file={...original,id:"1".repeat(64)}
  const shelf={rows:[original,file],owners:[],revision:0}
  let s=useEntry(shelf,"__proto__",file.id,100)
  assert.equal(account(s,"Player").active,"default")
  s=useEntry(s,"Player",file.id,200)
  assert.equal(account(s,"__proto__").history[0].at,100)
  assert.throws(()=>withoutEntry(s,"default"))
  assert.throws(()=>useEntry(s,"Player","invalid"))
  const next=withoutEntry(s,file.id,300)
  assert.ok(next.owners.every(o=>o.active==="default"&&o.history.length===1&&o.history[0].at===300))
  assert.equal(shelf.owners.length,0)
})

test("local skin actions precede the player name and do not expose camera buttons",()=>{
  const prior=Object.getOwnPropertyDescriptor(globalThis,"localStorage")
  const store=new Map([["rt.singleplayer.name.v1","Local_1"]])
  Object.defineProperty(globalThis,"localStorage",{configurable:true,value:{getItem:key=>store.get(key)??null}})
  const panel=()=>renderToStaticMarkup(createElement(LaunchPanel,{
    skin:true, item:null, account:{state:{configured:false,players:[]}}, locked:false
  }))
  try{
    const page=panel()
    assert.match(page,/class="skin-button"/)
    assert.match(page,/切换皮肤/)
    assert.doesNotMatch(page,/type="file"|切换本地角色/)
    assert.match(page,/value="Local_1"/)
    assert.match(page,/RedTick Launcher/)
    const order=['class="skin-stage"','class="skin-tools"','id="local-player"','class="start-box"'].map(value=>page.indexOf(value))
    assert.ok(order.every((value,i)=>value>=0&&(!i||value>order[i-1])))
    assert.doesNotMatch(page,/skin-turn|重置视角|复位|skin-confirm|skin-restore/)
    for(const url of ["https://example.invalid/skin.png","data:image/png;base64,broken"]){
      const saved=JSON.stringify({url,slim:true})
      store.set("rt.skin.preview",saved)
      assert.doesNotMatch(panel(),/skin-restore|example.invalid/)
      assert.equal(store.get("rt.skin.preview"),saved)
    }
    store.set("rt.identity.mode","microsoft")
    assert.doesNotMatch(panel(),/skin-tools|local-player/)
  }finally{
    if(prior)Object.defineProperty(globalThis,"localStorage",prior)
    else delete globalThis.localStorage
  }
})

test("a semi-transparent hat blends with the head and empty sleeve texels preserve the arm",()=>{
  const t=blank()
  rect(t,8,8,8,8,[120,20,0,255])
  rect(t,40,8,4,8,[0,20,240,128])
  rect(t,44,20,4,12,[220,100,0,255])
  rect(t,44,36,4,6,[0,60,140,255])
  const result=front(t)
  assert.deepEqual(pixel(result,160,60),[60,20,120,255])
  assert.deepEqual(pixel(result,200,60),[120,20,0,255])
  assert.deepEqual(pixel(result,120,120),[0,60,140,255])
  assert.deepEqual(pixel(result,120,190),[220,100,0,255])
})

test("slim skins use three-pixel arms and the two arm maps are independent",()=>{
  const t=blank()
  rect(t,44,20,3,12,[120,0,0,255])
  rect(t,36,52,3,12,[0,120,0,255])
  assert.ok(isSlim(t))
  const result=front(t,true)
  assert.deepEqual(pixel(result,120,150),[120,0,0,255])
  assert.deepEqual(pixel(result,240,150),[0,120,0,255])
  assert.equal(pixel(result,103,150)[3],0)
  rect(t,54,20,2,12,[255,0,0,255])
  assert.equal(isSlim(t),false)
  assert.equal(pixel(front(t),103,150)[3],255)
})

test("legacy skins mirror limbs and ignore an opaque unused hat region",()=>{
  const t=blank(64,32)
  rect(t,0,0,64,32,[50,0,0,255])
  rect(t,8,8,8,8,[0,160,0,255])
  rect(t,44,20,2,12,[0,0,170,255])
  const result=front(t,true)
  assert.equal(isSlim(t),false)
  assert.deepEqual(pixel(result,175,60),[0,160,0,255])
  assert.deepEqual(pixel(result,110,150),[0,0,170,255])
  assert.deepEqual(pixel(result,249,150),[0,0,170,255])
})

test("depth and alpha reset on each turn, with no edge clipping at supported angles",()=>{
  const t=blank()
  rect(t,0,0,64,64,[155,180,200,255])
  const draw=render(t,false),target=blank(212,314)
  draw(target,0,0)
  const original=target.data.slice()
  for(let n=0;n<36;n++){
    draw(target,n*Math.PI/18,1.18*Math.sin(n))
    for(let x=0;x<target.width;x++){
      assert.equal(pixel(target,x,0)[3],0)
      assert.equal(pixel(target,x,target.height-1)[3],0)
    }
  }
  draw(target,0,0)
  assert.deepEqual(target.data,original)
})
