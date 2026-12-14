export const calls:string[]=[]
export const fixture={bad:false}
export async function invoke(command:string,args:Record<string,unknown>={}){
  calls.push(command)
  if(command==="game_stats"){
    if(fixture.bad)throw Error("游戏统计不可用，原记录未重置。")
    const now=Date.now()
    return {
      totals:{
        first:{launches:1,failed:0,elapsed_ms:3600000,preparation_ms:2500,played_ms:now-60000,world:["统计测试世界",now-60000]},
        second:{launches:1,failed:1,elapsed_ms:15000,preparation_ms:0,played_ms:null,world:null}
      },
      recent:[
        {id:"first",start_ms:now-3600000,elapsed_ms:3600000,failed:false},
        {id:"second",start_ms:now-86400000,elapsed_ms:15000,failed:true}
      ]
    }
  }
  if(command==="memory_budget")return {available:12000,total:32000,balanced:4096,light:2560}
  if(command==="runtime_required")return args.version==="26.2"?25:17
  if(command==="resource_project"){
    if(args.game!=="26.2"||args.loader!=="fabric"||Object.keys(args).sort().join(",")!=="game,loader,preferred,project,version")throw Error("unexpected scope")
    if(args.project==="gvQqBUqZ")throw Error("offline")
    return {id:args.project,kind:"mod",client:"required",versions:[{
      id:"test42",number:"fixture42",games:["26.2"],loaders:[args.project==="AANobbMI"?"fabric":"forge"],size:340
    }]}
  }
  throw Error("unexpected "+command)
}
