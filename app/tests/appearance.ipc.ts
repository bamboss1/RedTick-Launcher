import {invoke as stats} from "./stats.ipc"
import {invoke as fixture} from "./versions.ipc"
export async function invoke(command:string,args?:Parameters<typeof fixture>[1]){
  if(command==="game_stats")return stats(command)
  const result=await fixture(command,args)
  if(command==="profiles"){
    const book=result as {entries:{name:string}[]}
    book.entries[0].name="设置"
    book.entries[1].name="Sky Island"
  }
  return result
}
