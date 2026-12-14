import {useLayoutEffect, useRef, useState} from "react"
import {createPortal} from "react-dom"
import type { ReactNode } from "react"

// Mount a single description only while it is needed. Inside a modal, keep
// the overlay in that dialog's top layer rather than behind the backdrop.
export function Hint({text,children}:{text:string;children:ReactNode}){
  const anchor=useRef<HTMLSpanElement>(null)
  const bubble=useRef<HTMLSpanElement>(null)
  const [shown,show]=useState(false)
  useLayoutEffect(()=>{
    const source=anchor.current,box=bubble.current
    if(!shown||!source||!box)return
    const position=()=>{
      const a=source.getBoundingClientRect()
      const w=box.offsetWidth,h=box.offsetHeight
      const x=Math.max(10,Math.min(innerWidth-w-10,a.left+(a.width-w)/2))
      const y=a.bottom+h+18<innerHeight?a.bottom+7:a.top-h-7
      box.style.left=x+"px"
      box.style.top=Math.max(10,y)+"px"
    }
    const hide=()=>show(false)
    const escape=(e:KeyboardEvent)=>{
      if(e.key==="Escape"){e.preventDefault();e.stopPropagation();hide()}
    }
    position()
    window.addEventListener("resize",hide)
    window.addEventListener("scroll",hide,true)
    window.addEventListener("keydown",escape,true)
    return ()=>{
      window.removeEventListener("resize",hide)
      window.removeEventListener("scroll",hide,true)
      window.removeEventListener("keydown",escape,true)
    }
  },[shown,text])
  return <><span tabIndex={0} className="rt-hint" ref={anchor} aria-description={text}
    onMouseEnter={()=>show(true)} onMouseLeave={()=>show(false)}
    onFocus={()=>show(true)} onBlur={()=>show(false)}
    >{children}</span>
    {shown&&createPortal(<span role="tooltip" className="rt-tooltip" ref={bubble}>{text}</span>,
        anchor.current?.closest("dialog")??document.body)}</>
}
