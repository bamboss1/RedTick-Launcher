export const calls:string[]=[]
const info={name:"山海",version:"26.2",played:1700000000000}
const world={folder:"山海-1",info,modified:1700000000000,bytes:1234567}
const backup={world:world.folder,location:"instance",reason:"exit",integrity:"unchecked",note:"测试记录"}
const library={worlds:[world],backups:[
  {...world,folder:"b1",backup},
  {...world,folder:"b2",modified:world.modified+1000,backup:{...backup,world:"同名世界",note:"不可混淆"}}
],skipped:0,policy:{onExit:false,keep:5,limitMiB:10240,location:"instance"}}
export async function invoke(command:string,args:Record<string,unknown>={}){
  calls.push(command)
  if(args.id!=="managed")throw Error("wrong instance "+command)
  if(command==="list_worlds")return structuredClone(library)
  if(command==="plan_world_copy")return {info,ticket:"s",target:"山海副本",files:3,total:world.bytes,available:1024**3}
  if(command==="copy_world"&&args.ticket==="s"&&args.note==="远行前"&&args.reason==="upgrade")return
  if(command==="set_backup_policy"&&(args.policy as typeof library.policy).onExit){
    library.policy=args.policy as typeof library.policy
    return
  }
  if(command==="verify_backup"&&args.key==="b1")return
  if(command==="delete_backup"&&args.key==="b1"&&args.confirmed&&args.modified===world.modified){
    library.backups.shift()
    return
  }
  if(command==="export_backup"&&args.key==="b1")return "exports/backup.zip"
  if(command==="diagnose")return {key:"k",report:{source:"游戏崩溃报告",exitCode:-1,limited:false,hints:[{
    title:"缺少模组前置",confidence:"possible",cause:"前置可能缺失。",evidence:"missing dependency",detail:"核对依赖。",action:"mods"}]}}
  if(command==="export_game_diagnosis"&&args.key==="k")return
  throw Error("Unexpected command "+command)
}
