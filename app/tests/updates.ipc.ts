// Only the two history commands exist in this browser fixture.
const key="1".repeat(128)
const created=1760000000000
const file={kind:"mod",size:12288,title:"示例模组"}
const files=[
  {...file,number:"1.0",from:"disabled",to:"enabled",file:"redtick-mr-Project1-Release1.jar"},
  {...file,number:"2.0",from:"enabled",to:"disabled",file:"redtick-mr-Project1-Release2.jar"},
  {...file,title:"新增前置",number:"1.0",from:"enabled",to:"disabled",file:"redtick-mr-Project2-Library1.jar"}
]
export const metrics={listed:0,submitted:0}
export const unhandled:string[]=[]
export async function invoke(command:string,data:{id?:string;key?:string}){
  if(command==="resource_history"&&data.id==="managed"){
    metrics.listed++
    return {entries:[
      {key,created,files,rollback:false,available:true},
      {key:"2".repeat(128),created:created-60000,files,rollback:true,available:false}
    ],skipped:1}
  }
  if(command==="resource_rollback"&&data.id==="managed"&&data.key===key&&Object.keys(data).length===2){
    metrics.submitted++
    if(metrics.submitted===1)throw Error("文件已变化，已停止回退。")
    return
  }
  unhandled.push(command)
  throw Error("unexpected command or profile")
}
