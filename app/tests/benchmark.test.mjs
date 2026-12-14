import {test} from "node:test"
import assert from "node:assert/strict"
import {compareGame} from "../../scripts/measure-game.mjs"

const conditions={minecraft:"26.2",java:"25",loader:"vanilla",modsSha256:"1".repeat(64),worldSha256:"2".repeat(64),
  resolution:"1280x720",renderer:"test",graphics:"medium",route:"fixed",machine:"fixture",durationSeconds:1.01}
const trace={conditions,loadMs:2000,framesMs:[...Array(99).fill(10),20]}
test("synthetic frame traces use total time and the slowest 1% mean",()=>{
  const {baseline}=compareGame(trace,trace)
  assert.deepEqual(baseline,{frames:100,loadMs:2000,averageFps:99.01,low1PercentFps:50})
})
test("game comparison refuses different conditions, incomplete and invalid samples",()=>{
  for(const key of Object.keys(conditions)){
    const changed={...conditions,[key]:key==="durationSeconds"?1.02:key.endsWith("Sha256")?"a".repeat(64):"other"}
    assert.throws(()=>compareGame(trace,{...trace,conditions:changed}),/测试条件不同/)
  }
  for(const framesMs of [[],[0,...trace.framesMs],[Infinity,...trace.framesMs],Array(150).fill(20)])
    assert.throws(()=>compareGame(trace,{...trace,framesMs}))
})
