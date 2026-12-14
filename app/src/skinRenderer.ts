// Orthographic player model. Coordinates are in skin pixels, +Y down, +Z towards the viewer.
// The renderer owns no timers, WebGL context or external resources.
export type Texture = {data:Uint8ClampedArray; width:number; height:number}
type Point = {x:number; y:number; z:number}
type Face = {origin:Point; across:Point; down:Point; u:number; v:number; w:number; h:number;
  reverse:boolean; bottom:boolean; outer:boolean; shade:number}

export function isSlim(image:Texture){
  // Test the strips omitted by both three-pixel base arms, not the optional sleeves.
  if(image.height!==64)return false
  for(const [x,y] of [[54,20],[46,52]]){
    for(let j=0;j<12;j++)for(let i=0;i<2;i++){
      if(image.data[((y+j)*64+x+i)*4+3]!==0)return false
    }
  }
  return true
}
function opaqueLegacyHat(data:Uint8ClampedArray){
  for(let y=0;y<16;y++)for(let x=32;x<64;x++)if(data[(64*y+x)*4+3]<128)return false
  return true
}

function geometry(image:Texture,slim:boolean){
  const faces:Face[]=[]
  const old=image.height===32
  const arm=slim&&!old?3:4
  function box(cx:number,y:number,w:number,h:number,d:number,u:number,v:number,
               inflate=0,mirror=false,lean=0){
    const c=Math.cos(lean),s=Math.sin(lean)
    const point=(i:number,j:number,k:number):Point=>{
      const x=i*(w/2+inflate),dy=j*(h+2*inflate)-inflate
      return {x:cx+x*c+dy*s,y:y-16+dy*c-x*s,z:k*(d/2+inflate)}
    }
    const ltf=point(-1,0,1),rtf=point(1,0,1),ltb=point(-1,0,-1),rtb=point(1,0,-1)
    const lbf=point(-1,1,1),rbf=point(1,1,1),lbb=point(-1,1,-1),rbb=point(1,1,-1)
    function face(origin:Point,across:Point,down:Point,x:number,top:number,width:number,height:number,shade:number,bottom=false){
      faces.push({origin,across,down,u:u+x,v:v+top,w:width,h:height,shade,bottom,outer:inflate>0,reverse:mirror})
    }
    face(ltf,rtf,lbf,d,d,w,h,1)
    face(rtf,rtb,rbf,mirror?0:d+w,d,d,h,.82)
    face(rtb,ltb,rbb,2*d+w,d,w,h,.96)
    face(ltb,ltf,lbb,mirror?d+w:0,d,d,h,.87)
    face(ltb,rtb,ltf,d,0,w,d,1.05)
    face(lbb,rbb,lbf,d+w,0,w,d,.69,true)
  }
  box(0,0,8,8,8,0,0)
  if(!old||!opaqueLegacyHat(image.data))box(0,0,8,8,8,32,0,.5)
  box(0,8,8,12,4,16,16)
  if(!old)box(0,8,8,12,4,16,32,.25)
  for(const side of [-1,1]){
    const left=side>0,mirror=old&&left
    const cx=side*(4+arm/2),lean=side*.056
    box(cx,8,arm,12,4,left&&!old?32:40,left&&!old?48:16,0,mirror,lean)
    box(side*2,20,4,12,4,left&&!old?16:0,left&&!old?48:16,0,mirror)
    if(!old){
      box(cx,8,arm,12,4,left?48:40,left?48:32,.25,false,lean)
      box(side*2,20,4,12,4,0,left?48:32,.25)
    }
  }
  return faces.sort((a,b)=>Number(a.outer)-Number(b.outer))
}

// Rasterize textured planes at device resolution. Resolve occlusion per pixel, so even
// thin arms and transparent hat/sleeve layers stay on the correct side while turning.
export function playerRenderer(texture:Texture,slim:boolean){
  const faces=geometry(texture,slim),src=texture.data
  let depth=new Float32Array(0)
  return (target:Texture,yaw:number,pitch:number)=>{
    const {width,height,data}=target
    const size=width*height
    if(depth.length!==size)depth=new Float32Array(size)
    depth.fill(-Infinity)
    data.fill(0)
    const scale=Math.min(height/36,width/21)
    const cy=Math.cos(yaw),sy=Math.sin(yaw),cp=Math.cos(pitch),sp=Math.sin(pitch)
    function project(p:Point):Point{
      const z=p.z*cy-p.x*sy
      return {x:width/2+scale*(p.x*cy+p.z*sy),y:height/2+scale*(p.y*cp+z*sp),z:z*cp-p.y*sp}
    }
    for(const f of faces){
      const o=project(f.origin),a=project(f.across),b=project(f.down)
      const ax=a.x-o.x,ay=a.y-o.y,az=a.z-o.z,bx=b.x-o.x,by=b.y-o.y,bz=b.z-o.z
      const det=ax*by-ay*bx
      if((f.bottom?-det:det)<.0001)continue
      const x0=Math.max(0,Math.floor(o.x+Math.min(0,ax)+Math.min(0,bx)))
      const x1=Math.min(width,Math.ceil(o.x+Math.max(0,ax)+Math.max(0,bx)))
      const y0=Math.max(0,Math.floor(o.y+Math.min(0,ay)+Math.min(0,by)))
      const y1=Math.min(height,Math.ceil(o.y+Math.max(0,ay)+Math.max(0,by)))
      for(let y=y0;y<y1;y++){
        const dy=y+.5-o.y
        for(let x=x0;x<x1;x++){
          const dx=x+.5-o.x
          const u=(dx*by-dy*bx)/det,v=(dy*ax-dx*ay)/det
          if(u<0||u>=1||v<0||v>=1)continue
          const pixel=y*width+x,z=o.z+az*u+bz*v
          if(z<=depth[pixel])continue
          const col=Math.floor(f.w*u)
          const i=((f.v+Math.floor(f.h*v))*64+f.u+(f.reverse?f.w-1-col:col))*4
          const alpha=src[i+3]
          if(!alpha)continue
          depth[pixel]=z
          const dest=pixel*4,under=data[dest+3]*(1-alpha/255),out=alpha+under
          for(let k=0;k<3;k++)data[dest+k]=(src[i+k]*f.shade*alpha+data[dest+k]*under)/out
          data[dest+3]=out
        }
      }
    }
  }
}
