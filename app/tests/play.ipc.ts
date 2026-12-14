export const calls:string[]=[]
export async function invoke(command:string,args:Record<string,unknown>={}){
  calls.push(command)
  if(command==="world_size"&&args.id==="one"&&args.key==="world")return 4*1024*1024
  if(command==="server_status"){
    if(args.value==="example.invalid")return {version:"Example 1.2",protocol:41,online:2,max:12,latency:49,motd:"测试服"}
    if(args.value==="timeout.invalid")throw Error("状态查询超时，无法确认服务器是否在线。")
  }
  if(command==="validate_server"&&args.value==="example.invalid")return
  throw Error("unexpected IPC "+command)
}
