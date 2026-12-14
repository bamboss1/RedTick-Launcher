import {test} from "node:test"
import assert from "node:assert/strict"
import {readFileSync} from "node:fs"

const css=readFileSync(new URL("../src/style.css",import.meta.url),"utf8")
function luminance(token){
  const hex=css.match(new RegExp("--"+token+":#([0-9a-f]{6})","i"))?.[1]
  assert.ok(hex,token)
  return hex.match(/../g).map(v=>parseInt(v,16)/255)
    .map(n=>n<=.04045?n/12.92:((n+.055)/1.055)**2.4)
    .reduce((sum,n,i)=>sum+n*[.2126,.7152,.0722][i],0)
}
function contrast(fg,bg,min=4.5){
  const a=luminance(fg),b=luminance(bg)
  const value=(Math.max(a,b)+.05)/(Math.min(a,b)+.05)
  assert.ok(value>=min,fg+" on "+bg+" = "+value.toFixed(3))
}
test("text and selection tokens keep WCAG text contrast on their base surfaces",()=>{
  for(const bg of ["bg-shell","bg-sidebar","bg-main","bg-surface"]){
    for(const fg of ["text-primary","text-secondary","danger-text"])contrast(fg,bg)
    for(const fg of ["accent-icon","scroll"])contrast(fg,bg,3)
  }
  contrast("accent-text","accent-soft")
  contrast("text-primary","selection")
  for(const bg of ["accent","accent-hover","accent-down"])contrast("text-on-accent",bg)
})
