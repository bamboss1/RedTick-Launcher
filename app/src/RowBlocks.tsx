import {tr} from "./locale"
import {useLayoutEffect, useRef, useState, type ReactNode} from "react"

// Keep variable-height rows together. The spacer remembers the measured block
// height so collapsing offscreen content never loses an expanded row's space.
const blockSize = 16
const handlers = new WeakMap<Element,(visible:boolean)=>void>()
let observer: IntersectionObserver | undefined
function observe(node: Element, show: (visible:boolean)=>void) {
  observer ??= new IntersectionObserver(entries=>{
    for(const entry of entries) handlers.get(entry.target)?.(entry.isIntersecting)
  }, {rootMargin:"400px 0px"})
  handlers.set(node,show)
  observer.observe(node)
  return ()=>{observer?.unobserve(node); handlers.delete(node)}
}

type Props<T> = {
  rows: readonly T[]
  itemHeight:number
  pinned?: number
  children:(row:T,index:number)=>ReactNode
}
function Block<T>({rows,itemHeight,pinned,children,start}:Props<T>&{start:number}) {
  const [near,show]=useState(start===0)
  const [focused,focus]=useState(false)
  const ref=useRef<HTMLDivElement>(null)
  const last=useRef<{count:number;size:number}|null>(null)
  const count=Math.min(blockSize,rows.length-start)
  const active=near||focused||(pinned!==undefined&&pinned>=start&&pinned<start+count)
  useLayoutEffect(()=>observe(ref.current!,show),[])
  useLayoutEffect(()=>{
    const node=ref.current!
    if(!active)return
    const measure=new ResizeObserver(()=>{
      if(node.offsetHeight)last.current={count,size:node.offsetHeight}
    })
    measure.observe(node)
    return ()=>measure.disconnect()
  },[active,count])
  const height=last.current?.count===count?last.current.size:count*itemHeight
  return <div ref={ref} className="rt-row-block" data-start={start} data-count={count}
    onFocus={()=>focus(true)}
    onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget))focus(false)}}>
    {active?rows.slice(start,start+count).map((row,index)=>children(row,start+index)):
      <div style={{height}} tabIndex={0} role="group" aria-label={tr("第 ")+(start+1)+tr(" 到 ")+(start+count)+tr(" 项")}
        onFocus={e=>{
          const container=e.currentTarget.parentElement
          requestAnimationFrame(()=>container?.querySelector<HTMLElement>("button:enabled,input:enabled")?.focus())
        }}/>}
  </div>
}

export function RowBlocks<T>(props:Props<T>) {
  if(props.rows.length<=64||typeof IntersectionObserver==="undefined")return <>{props.rows.map(props.children)}</>
  return <div className="rt-row-blocks" data-total={props.rows.length}>
    {Array.from({length:Math.ceil(props.rows.length/blockSize)},(_,i)=>
      <Block {...props} key={i} start={i*blockSize}/>)}
  </div>
}
