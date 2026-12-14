import {useSyncExternalStore} from "react"
import english from "./locales/en.json"

type Display={language:"zh-CN"|"en";theme:"light"|"dark"}
type State=Display&{unsaved:boolean}
const key="rt.display.v1"
const listeners=new Set<()=>void>()
function read():State{
  let prefs:Partial<Display>|undefined
  try{prefs=JSON.parse(localStorage.getItem(key)??"{}") as Partial<Display>}catch{/* storage can be disabled */}
  return {language:prefs?.language==="en"?"en":"zh-CN",theme:prefs?.theme==="light"?"light":"dark",unsaved:false}
}
let state=read()
function apply(){
  if(typeof document==="undefined"||!document.documentElement)return
  document.documentElement.lang=state.language
  document.documentElement.dataset.theme=state.theme
}
apply()
export function setAppearance(update:Partial<Display>){
  const language=update.language??state.language,theme=update.theme??state.theme
  let unsaved=false
  try{localStorage.setItem(key,JSON.stringify({language,theme}))}catch{unsaved=true}
  state={language,theme,unsaved}
  apply()
  for(const listener of listeners)listener()
}
function subscribe(listener:()=>void){
  listeners.add(listener)
  return ()=>{listeners.delete(listener)}
}
const snapshot=()=>state
export function useAppearance(){return useSyncExternalStore(subscribe,snapshot,snapshot)}
export function locale(){return state.language}

// Translate UI copy only. Profile names, file paths, remote descriptions and
// form values belong to the user or provider, and are never translation keys.
const messages:Readonly<Record<string,string>>=english
export function tr(value:string|null|undefined):string {
  if(value==null)return ""
  if(state.language!=="en")return value
  const key=value.trim()
  if(!Object.hasOwn(messages,key))return value
  const offset=value.indexOf(key)
  const label=messages[key]
  const leading=value.slice(0,offset), trailing=value.slice(offset+key.length)
  const text=leading?label.trimStart():label
  return leading+(trailing?text.trimEnd():text)+trailing
}

export function latestLabel(type:string){
  return tr("最新")+(locale()==="en"?" ":"")+tr(type)
}
