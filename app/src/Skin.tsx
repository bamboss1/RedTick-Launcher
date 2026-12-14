import {tr} from "./locale"
import { useEffect, useRef, useState } from "react"
import { ArrowRight, Shirt } from "lucide-react"
import { Modal } from "./Tasks"
import { account, defaultName, loadShelf, localOnly, original, saveShelf, texture, thumbnail, useEntry, type Entry, type Shelf } from "./skinStore"
import "./skin.css"
import { playerRenderer } from "./skinRenderer"

const pitch=.15
const instructions="左右拖动或按左右方向键转动"
export function Player({image,slim,custom}:{image:ImageData;slim:boolean;custom:boolean}){
  const canvas=useRef<HTMLCanvasElement>(null)
  const yaw=useRef(-.43)
  const drag=useRef<{id:number;x:number}|null>(null)
  const redraw=useRef(()=>{})
  useEffect(()=>{
    const el=canvas.current!,ctx=el.getContext("2d")!
    const render=playerRenderer(image,slim)
    let frame:ImageData|undefined,request=0,renderedYaw=NaN
    function draw(){
      request=0
      const dpr=Math.min(2,window.devicePixelRatio)
      const width=Math.round(el.clientWidth*dpr),height=Math.round(el.clientHeight*dpr)
      if(!width||!height)return
      // ResizeObserver fires once on registration and also after unrelated
      // layout changes. Never repaint identical pixels on an idle canvas.
      if(frame?.width===width&&frame.height===height&&yaw.current===renderedYaw)return
      if(frame?.width!==width||frame.height!==height){
        el.width=width;el.height=height
        frame=ctx.createImageData(width,height)
      }
      render(frame,yaw.current,pitch)
      ctx.putImageData(frame,0,0)
      renderedYaw=yaw.current
    }
    const schedule=()=>{if(!request)request=requestAnimationFrame(draw)}
    redraw.current=schedule
    const observer=new ResizeObserver(schedule)
    observer.observe(el)
    window.addEventListener("resize",schedule)
    draw()
    return ()=>{observer.disconnect();window.removeEventListener("resize",schedule);cancelAnimationFrame(request)}
  },[image,slim])
  function turn(dx:number){
    if(!dx)return
    yaw.current=(yaw.current+dx)%(2*Math.PI)
    redraw.current()
  }
  return <div className="skin-stage">
    <canvas ref={canvas} className="player-model" tabIndex={0} role="img" title={tr(instructions)}
      aria-label={(custom?tr("本地皮肤"):tr(defaultName))+"，"+(slim?tr("细手臂"):tr("经典手臂"))+"，"+tr(instructions)}
      onPointerDown={e=>{
        if(!e.isPrimary||e.button!==0)return
        e.currentTarget.setPointerCapture(e.pointerId)
        drag.current={id:e.pointerId,x:e.clientX}
      }}
      onPointerMove={e=>{
        const d=drag.current
        if(!d||d.id!==e.pointerId)return
        turn((e.clientX-d.x)*.022)
        d.x=e.clientX
      }}
      onPointerCancel={()=>{drag.current=null}}
      onPointerUp={()=>{drag.current=null}}
      onLostPointerCapture={()=>{drag.current=null}}
      onKeyDown={e=>{
        if(e.key!=="ArrowLeft"&&e.key!=="ArrowRight")return
        e.preventDefault()
        turn((e.key==="ArrowLeft"?-1:1)*Math.PI/8)
      }}/>
  </div>
}


export function Model({entry}:{entry:Entry}){
  const [image,show]=useState<ImageData|null>(null)
  const [error,fail]=useState(false)
  useEffect(()=>{
    let live=true
    texture(entry.id).then(data=>{if(live)show(data)}).catch(()=>{if(live)fail(true)})
    return ()=>{live=false}
  },[entry.id])
  if(error)return <div className="skin-stage"><small role="alert">{tr("皮肤无法显示，请切换或重新导入。")}</small></div>
  return image?<Player image={image} slim={entry.slim} custom={entry.id!=="default"}/>:<div className="skin-stage"/>
}

export function Thumbnail({row}:{row:Entry}){
  const el=useRef<HTMLSpanElement>(null)
  const [url,set]=useState<string>()
  useEffect(()=>{
    let live=true
    const observer=new IntersectionObserver(items=>{
      if(!items.some(i=>i.isIntersecting))return
      observer.disconnect()
      thumbnail(row).then(value=>{if(live)set(value)}).catch(()=>{if(live)set("")})
    },{rootMargin:"100px"})
    observer.observe(el.current!)
    return ()=>{live=false;observer.disconnect()}
  },[row.id])
  return <span ref={el} className="skin-thumb">{url?<img alt="" src={url}/>:url===""?tr("无法预览"):null}</span>
}

export function useLibrary(role:string){
  const [shelf,update]=useState<Shelf>()
  const [busy,lock]=useState(false),[error,fail]=useState("")
  const pending=useRef(false)
  useEffect(()=>{
    let live=true
    loadShelf().then(value=>{if(live)update(value)}).catch(()=>{if(live)fail("皮肤库暂不可用，请重新打开。")})
    return ()=>{live=false}
  },[])
  const user=shelf?account(shelf,role):null
  const active=shelf?.rows.find(r=>r.id===user?.active)??original
  const recent=new Map<string,number>()
  for(const item of user?.history??[])if(!recent.has(item.id))recent.set(item.id,item.at)
  async function run(action:()=>Promise<void>){
    if(pending.current)return
    pending.current=true;lock(true);fail("")
    try{await action()}catch(e){fail(e instanceof Error?e.message:String(e))}
    finally{pending.current=false;lock(false)}
  }
  async function apply(row:Entry){
    if(!shelf||active.id===row.id)return
    await texture(row.id).catch(()=>{throw Error("皮肤校验失败，已保留当前选择。")})
    update(await saveShelf(useEntry(shelf,role,row.id)))
  }
  return {active,shelf,user,recent,update,apply,busy,run,error,fail}
}

export function SkinPreview({role,manage}:{role:string;manage:()=>void}){
  const [open,toggle]=useState(false)
  const {active,shelf,recent,apply,busy,run,error}=useLibrary(role)
  const [filter,pick]=useState("全部")
  const rows=shelf?.rows.filter(r=>filter==="全部"||r.id===active.id||(filter==="收藏"?r.favorite:recent.has(r.id)))
    .sort((a,b)=>Number(b.id===active.id)-Number(a.id===active.id)||(recent.get(b.id)??0)-(recent.get(a.id)??0)||b.added-a.added)
  return <section className="skin-pane" aria-label={tr("本地皮肤")} aria-description={tr(localOnly)}>
    {shelf||error?<Model key={active.id} entry={active}/>:<div className="skin-stage"/>}
    {error&&!open&&<small role="alert">{tr(error)}</small>}
    <div className="skin-tools"><button className="skin-button" title={(active.id==="default"?tr(active.name):active.name)+"　"+tr(localOnly)}
      onClick={()=>{pick("全部");toggle(true)}}><Shirt/>{tr("切换皮肤")}</button></div>
    {open&&<Modal title={tr("切换皮肤")} close={()=>{if(!busy)toggle(false)}}>
      <div className="skin-picker">
        <small>{role}　{tr("仅限启动器预览")}</small>
        <div className="actions filters">{["全部","收藏","最近使用"].map(f=>
          <button key={f} aria-pressed={f===filter} onClick={()=>pick(f)}>{tr(f)}</button>)}</div>
        <div className="skin-choices">
          {rows?.map(row=><button key={row.id} disabled={busy} aria-pressed={row.id===active.id}
            onClick={()=>run(async()=>{await apply(row);toggle(false)})}>
            <Thumbnail row={row}/><b className="ellipsis">{(row.id==="default"?tr(row.name):row.name)}</b>
            <small>{row.id===active.id?tr("使用中"):row.slim?tr("纤细"):tr("经典")}</small>
          </button>)}
        </div>
        {rows?.length===1&&<small>{filter==="全部"?tr("可在皮肤库上传本地 PNG。"):tr("这个分组还没有其他皮肤。")}</small>}
        {error&&<p role="alert">{tr(error)}</p>}
        <button className="full" disabled={busy} onClick={manage}>{tr("管理全部皮肤")}<ArrowRight/></button>
      </div>
    </Modal>}
  </section>
}
