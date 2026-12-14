import {invoke as fixture} from "./layout.ipc"
export let searches=0
export async function invoke(command:string,args?:Parameters<typeof fixture>[1]){
  if(command==="resource_search"&&++searches===1)throw Error("网络不可用")
  return fixture(command,args)
}
