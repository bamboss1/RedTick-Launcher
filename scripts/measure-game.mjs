// Offline analysis only. Never opens a game directory or launches a process.
// Pass two explicitly selected, sanitized frame-time traces from the same run plan.
import {readFile,realpath,lstat} from "node:fs/promises"
import {resolve,dirname} from "node:path"
import {pathToFileURL} from "node:url"

const conditions=["minecraft","java","loader","modsSha256","worldSha256","resolution","renderer","graphics","route","machine","durationSeconds"]
const positive=x=>Number.isFinite(x)&&x>0
const round=x=>Math.round(x*100)/100
function summarize({conditions:scenario,framesMs,loadMs}) {
  if(!scenario||!conditions.every(k=>k==="durationSeconds"?positive(scenario[k]):
    typeof scenario[k]==="string"&&scenario[k].trim().length>0&&scenario[k].length<=128))
    throw Error("缺少测试条件。")
  if(![scenario.modsSha256,scenario.worldSha256].every(s=>/^[a-f0-9]{64}$/i.test(s)))
    throw Error("请提供模组清单和同一起始世界的完整 SHA-256。")
  if(!Array.isArray(framesMs)||framesMs.length<100||framesMs.length>1000000||!framesMs.every(positive)||!positive(loadMs))
    throw Error("需要游戏加载用时和 100 至 1000000 帧的正数毫秒数据。")
  const sum=a=>a.reduce((t,n)=>t+n,0)
  const total=sum(framesMs)
  if(!positive(total)||Math.abs(total-1000*scenario.durationSeconds)>Math.max(100,10*scenario.durationSeconds))
    throw Error("采样总时长偏离预设窗口。")
  const slow=framesMs.toSorted((a,b)=>b-a).slice(0,Math.ceil(framesMs.length/100))
  // Average frame rate of the slowest one percent of frames, not the percentile threshold.
  return {loadMs,frames:framesMs.length,averageFps:round(1000*framesMs.length/total),low1PercentFps:round(1000*slow.length/sum(slow))}
}
export function compareGame(before,after){
  const baseline=summarize(before),candidate=summarize(after)
  for(const k of conditions)if(before.conditions[k]!==after.conditions[k])throw Error("测试条件不同，不能对比 "+k)
  return {baseline,candidate}
}

async function trace(name){
  const dir=resolve(import.meta.dirname,"../.tools/logs")
  if(!/^frames-[a-z0-9-]+\.json$/i.test(name))throw Error("只接受测试日志目录的 frames-*.json。")
  const file=resolve(dir,name),stat=await lstat(file)
  if(!stat.isFile()||stat.nlink!==1||stat.size>32*1024**2||dirname(await realpath(file))!==await realpath(dir))
    throw Error("无效的采样文件。")
  return JSON.parse(await readFile(file,"utf8"))
}
if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href){
  console.log(JSON.stringify(compareGame(await trace(process.argv[2]),await trace(process.argv[3])),null,2))
}
