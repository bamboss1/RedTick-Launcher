// Original, procedurally drawn charcoal work suit for redistributable builds.
function drawDefault(){
  const canvas=document.createElement("canvas")
  canvas.width=canvas.height=64
  const ctx=canvas.getContext("2d")!
  function box(x:number,y:number,w:number,h:number,d:number,color:string){
    ctx.fillStyle=color
    ctx.fillRect(x+d,y,w*2,d)
    ctx.fillRect(x,y+d,2*w+2*d,h)
  }
  box(0,0,8,8,8,"#51555b")
  box(16,16,8,12,4,"#ab393c")
  for(const [x,y] of [[40,16],[32,48],[0,16],[16,48]]){
    box(x,y,4,12,4,"#373a40")
    ctx.fillStyle=y===16&&x===40||x===32?"#ba4748":"#24252a"
    ctx.fillRect(x,y+12,16,3)
  }
  ctx.fillStyle="#272930"
  ctx.fillRect(8,10,8,4)
  ctx.fillStyle="#e6f6ff"
  ctx.fillRect(9,11,2,1)
  ctx.fillRect(13,11,2,1)
  ctx.fillRect(22,23,4,2)
  ctx.fillStyle="#272930"
  ctx.fillRect(16,29,24,2)
  return canvas.toDataURL()
}

// Server-side render tests have no canvas.
export default typeof document==="undefined"?"":drawDefault()
