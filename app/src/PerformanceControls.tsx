import {tr} from "./locale"
import { useId, useRef, useState } from "react"
import type { Budget } from "./Preflight"
import type { Profile } from "./Profiles"
import "./performance-controls.css"

export const mem = (mib:number) => Number((mib / 1024).toFixed(2)) + " GiB"

const minimum = 2048, maximum = 4096, increment = 256
type MemoryProps = {
  value:number|null
  mode:Profile["mode"]
  budget?:Budget|null
  disabled?:boolean
  inheritOnAuto?:boolean
  onChange:(limit:number|null)=>void
}

// The backend takes a fresh measurement before launch. This is an estimate
// of the Java heap limit, not a measurement of a running game's memory.
export function memoryPreview(budget:Budget|null|undefined, mode:Profile["mode"], limit:number|null) {
  if (!budget) return null
  const {total, available} = budget
  const cap = budget[mode]
  if (!Number.isFinite(total) || !Number.isFinite(available) || total <= 0 || available < 0 || available > total) return null
  if (cap !== null && (!Number.isFinite(cap) || cap < minimum || cap > available)) return null
  const heap = cap === null ? null : Math.min(cap, limit ?? cap)
  return {total, used:total - available, heap, remaining:available - (heap ?? 0)}
}

const navigation = new Set(["ArrowLeft","ArrowRight","ArrowUp","ArrowDown","Home","End","PageUp","PageDown"])

export function MemoryControl({value, mode, budget, disabled, inheritOnAuto, onChange}:MemoryProps) {
  const id = useId()
  const [draft, preview] = useState<number|null>(null)
  const interaction = useRef<{limit:number|null}|null>(null)
  const limit = draft ?? value
  const automatic = limit === null
  const inherit = automatic && inheritOnAuto
  const estimate = inherit ? null : memoryPreview(budget, mode, limit)
  const position = limit ?? estimate?.heap ?? null
  const label = position === null ? "—" : mem(position)

  // Preview every move, but commit only once at the end of a drag or key
  // repeat. Assistive input can send a single change without a down event.
  function begin() {
    interaction.current ??= {limit:null}
  }
  function change(next:number) {
    if (disabled) return
    if (interaction.current) {
      interaction.current.limit = next
      preview(next)
    } else if (next !== value) onChange(next)
  }
  function finish(cancel = false) {
    const current = interaction.current
    if (!current) return
    interaction.current = null
    preview(null)
    if (!cancel && !disabled && current.limit !== null && current.limit !== value) onChange(current.limit)
  }

  return <div className="memory-control">
    <div className="row">
      <label htmlFor={id}>{tr("内存上限")}</label>
      <output htmlFor={id} className="grow">{tr(label)}</output>
      <label className="checkline"><input type="checkbox" checked={automatic} disabled={disabled}
        onChange={e=>onChange(e.currentTarget.checked ? null : budget?.[mode] ?? minimum)}/>{inheritOnAuto?tr("继承全局设置"):tr("自动分配")}</label>
    </div>
    <input id={id} type="range" aria-label={tr("内存上限")} min={minimum} max={maximum} step={increment} disabled={disabled}
      value={position ?? minimum} aria-valuetext={inherit?tr("继承全局设置"):automatic ? position === null ? tr("自动") : tr("自动 ")+label : label}
      aria-describedby={id+"-hint"} className={position === null ? "unmeasured" : undefined}
      onPointerDown={e=>{if(e.isPrimary && e.button===0){begin();e.currentTarget.setPointerCapture(e.pointerId)}}}
      onPointerUp={()=>finish()} onPointerCancel={()=>finish(true)} onLostPointerCapture={()=>finish()}
      onKeyDown={e=>{if(navigation.has(e.key))begin()}}
      onKeyUp={e=>{if(navigation.has(e.key))finish()}}
      onChange={e=>change(e.currentTarget.valueAsNumber)} onBlur={()=>finish()}/>
    <div className="memory-scale"><span>{mem(minimum)}</span><span>{mem(maximum)}</span></div>
    {estimate && <>
      <div className="memory-meter" aria-hidden="true">
        <span className="used" style={{flexGrow:estimate.used}}/>
        <span className="heap" style={{flexGrow:estimate.heap ?? 0}}/>
        <span className="remaining" style={{flexGrow:estimate.remaining}}/>
      </div>
      <div className="memory-labels">
        <span><i className="used"/>{tr("已用")} {mem(estimate.used)}</span>
        {estimate.heap !== null && <span><i className="heap"/>{tr("游戏上限")} {mem(estimate.heap)}</span>}
        <span><i className="remaining"/>{estimate.heap === null ? tr("当前可用") : tr("预计剩余")} {mem(estimate.remaining)}</span>
        <span>{tr("共")} {mem(estimate.total)}</span>
      </div>
    </>}
    <small id={id+"-hint"}>{estimate?.heap === null
      ? tr("当前内存不足，请关闭部分应用后再启动。")
      : inheritOnAuto ? tr("拖动后使用独立设置，采用均衡模式、默认窗口和所选上限。")
      : tr("拖动滑块可手动设置。启动时会按性能模式和可用内存限制 Java 堆大小。")}</small>
  </div>
}

type WindowFields = {window:[number,number]|null; fullscreen:boolean}
type WindowProps = Pick<Profile,"window"|"fullscreen"> & {
  disabled?:boolean
  onChange:(fields:WindowFields)=>void
}
const presets:[number,number][] = [[1280,720],[1920,1080]]

// A saved or imported custom size stays selectable even after simplifying the list.
export function windowChoices(saved:WindowProps["window"]) {
  const sizes = saved && !presets.some(([w,h])=>w===saved[0] && h===saved[1]) ? [saved,...presets] : presets
  return [
    {key:"default",label:tr("游戏默认"),fields:{window:null,fullscreen:false}},
    ...sizes.map(size=>({key:size.join("x"),label:size.join(" × "),fields:{window:size,fullscreen:false}})),
    {key:"fullscreen",label:tr("全屏"),fields:{window:null,fullscreen:true}}
  ]
}

export function WindowControl({window:size, fullscreen, disabled, onChange}:WindowProps) {
  const choices = windowChoices(size)
  const selected = fullscreen ? "fullscreen" : size?.join("x") ?? "default"
  return <label className="game-window-control">
    <span>{tr("游戏窗口")}</span>
    <select aria-label={tr("游戏窗口")} disabled={disabled} value={selected}
      onChange={e=>onChange(choices[e.currentTarget.selectedIndex].fields)}>
      {choices.map(({label,key})=><option key={key} value={key}>{tr(label)}</option>)}
    </select>
  </label>
}
