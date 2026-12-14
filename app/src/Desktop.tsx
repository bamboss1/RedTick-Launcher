import {tr} from "./locale"
import { useRef, useLayoutEffect, useState, useEffect, type ReactNode, type MouseEvent } from "react"
import { createPortal } from "react-dom"
import { invoke } from "@tauri-apps/api/core"
import { Minus, Square, Copy, X, Play, Layers, Settings, Ellipsis } from "lucide-react"
import logo from "./redtick.svg"

export type Page="start"|"library"|"settings"
export function Rail({page,go}:{page:Page;go:(p:Page)=>void}){
  return <nav className="rail" aria-label={tr("主导航")}>{([["start","启动",Play],["library","资源",Layers],["settings","设置",Settings]] as const).map(([key,name,Icon],i)=>
    <button key={key} aria-keyshortcuts={"Control+"+(i+1)} aria-current={page===key?"page":undefined} onClick={()=>go(key)}><Icon/><span>{tr(name)}</span></button>)}</nav>
}
export function TitleBar({children,close}:{children:ReactNode;close:()=>void}){
  const [max,set]=useState(false)
  const action=(action:string)=>invoke<boolean>("window_action",{action}).then(set).catch(()=>{})
  useEffect(()=>{const sync=()=>action("status");window.addEventListener("resize",sync);return ()=>window.removeEventListener("resize",sync)},[])
  return <header className="titlebar">
    <div className="drag-zone" onMouseDown={e=>{if(e.button===0)void action(e.detail===2?"maximize":"drag")}}>
      <img alt="" src={logo} draggable={false}/><span>RedTick Launcher</span>
    </div>
    {children}
    <div className="sysbuttons"><button aria-label={tr("最小化")} onClick={()=>action("minimize")}><Minus/></button>
      <button aria-label={max?tr("还原"):tr("最大化")} onClick={()=>action("maximize")}>{max?<Copy/>:<Square/>}</button>
      <button aria-label={tr("关闭窗口")} onClick={close}><X/></button></div>
  </header>
}

export type Action={label:string;run:()=>void;icon?:typeof Ellipsis;disabled?:boolean;divider?:boolean}
type At={x:number;y:number;actions:Action[];source:HTMLElement}
export function useMenu(){
  const [at,set]=useState<At|null>(null)
  function open(e:MouseEvent<HTMLElement>,actions:Action[]){
    e.preventDefault();e.stopPropagation()
    const source=e.currentTarget,box=source.getBoundingClientRect(),right=e.type==="contextmenu"
    const focus=source.tabIndex>=0?source:source.querySelector<HTMLElement>("button.more:enabled,button:enabled")??source
    set({source:focus,actions,x:right?e.clientX:box.left,y:right?e.clientY:box.bottom+4})
  }
  return {open,menu:at&&<Flyout data={at} close={()=>set(null)}/>}
}
function Flyout({data,close}:{data:At;close:()=>void}){
  const ref=useRef<HTMLDivElement>(null)
  useLayoutEffect(()=>{
    const node=ref.current!
    node.style.left=Math.max(6,Math.min(data.x,window.innerWidth-node.offsetWidth-8))+"px"
    node.style.top=Math.max(6,Math.min(data.y,window.innerHeight-node.offsetHeight-8))+"px"
    node.querySelector("button:enabled")?.scrollIntoView({block:"nearest"})
    node.querySelector<HTMLButtonElement>("button:enabled")?.focus({preventScroll:true})
    const dismiss=(e:Event)=>{if(!node.contains(e.target as Node))close()}
    document.addEventListener("pointerdown",dismiss,true);window.addEventListener("resize",close)
    return ()=>{document.removeEventListener("pointerdown",dismiss,true);window.removeEventListener("resize",close)}
  },[data])
  return createPortal(<div className="flyout" role="menu" ref={ref}
    onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget))close()}}
    onKeyDown={e=>{
      if(e.key==="Escape"){close();data.source.focus()}
      if(["ArrowDown","ArrowUp","Home","End"].includes(e.key)){
        e.preventDefault()
        const options=Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>("button:enabled"))
        const next=(options.indexOf(document.activeElement as HTMLButtonElement)+(e.key==="ArrowDown"?1:-1)+options.length)%options.length
        options[e.key==="Home"?0:e.key==="End"?options.length-1:next]?.focus()
      }
    }}>
    {data.actions.map(({label,run,icon:Icon,disabled,divider})=><button role="menuitem" key={label} className={divider?"separate":""} disabled={disabled} onClick={()=>{close();data.source.focus();run()}}>{Icon&&<Icon/>}{tr(label)}</button>)}
  </div>,document.body)
}
