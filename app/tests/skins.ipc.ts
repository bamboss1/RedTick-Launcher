import {invoke as basic} from "./layout.ipc"
export const exportsMade:number[]=[]
export function invoke(command:string,args?:any){
  if(command==="export_skin"){
    exportsMade.push(args.rgba.length)
    return Promise.resolve("exports/skins/fixture.png")
  }
  return basic(command,args)
}
