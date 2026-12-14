import {tr} from "./locale"
import { ChevronRight, Plus, Blocks } from "lucide-react"
import { blank, type Profile } from "./Profiles"
import "./market.css"

// Keep the original recommendation IDs, but let the same project details and
// dependency planner handle all new installs, including suggested projects.
export const recommended:Record<string,[string,string,string]>={
  sodium:["Sodium","AANobbMI","区块渲染优化"],
  lithium:["Lithium","gvQqBUqZ","游戏逻辑优化，红石工程建议先用测试世界验证"],
  "ferrite-core":["FerriteCore","uXXizFIs","减少部分游戏数据的内存占用"],
  "dynamic-fps":["Dynamic FPS","LQ3K71Q1","游戏切到后台时降低渲染负载"],
  entityculling:["Entity Culling","NNAgCjsB","跳过被遮挡的部分实体渲染"],
  immediatelyfast:["ImmediatelyFast","5ZwdcRci","优化界面与粒子绘制"],
  "fabric-api":["Fabric API","P7dR8mSH","部分 Fabric 模组需要的基础依赖"]
}

export function Mods({profile,edit,inspect}:{profile:Profile;edit?:(v:Profile)=>void;inspect?:(project:string)=>void}){
  if(profile.version&&profile.version!=="26.2")return <p className="muted">{tr("此清单仅适配 26.2 Fabric，请按当前版本搜索模组。")}</p>
  return <div className="rb rb-recommend">
    {profile.loader==="vanilla"&&(edit
      ?<button type="button" onClick={()=>edit(blank)}><Plus/>{tr("新建 Fabric 实例")}</button>
      :<p className="muted">{tr("原版可浏览模组。请新建 Fabric 实例后再安装。")}</p>)}
    {Object.values(recommended).map(([title,id,text])=>
      <button type="button" key={id} className="rb-item" disabled={!inspect} onClick={()=>inspect?.(id)}>
        <Blocks/><span className="grow"><b>{tr(title)}</b><small>{tr(text)}</small></span><ChevronRight/>
      </button>
    )}
  </div>
}
