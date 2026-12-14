import {tr} from "./locale"
import {Component,type ReactNode} from "react"
import {invoke} from "@tauri-apps/api/core"

type Props={children:ReactNode;area:"app"|"workspace"|"launch";view?:string}
type State={failed:boolean;view?:string}
const codes={app:"UI-01",workspace:"UI-02",launch:"UI-03"}

// Remount the failed view only. Do not replay commands, wipe browser data or
// reload the WebView while a native installation or game may still be running.
export class Recovery extends Component<Props,State>{
  state:State={failed:false,view:this.props.view}
  static getDerivedStateFromProps(props:Props,state:State){
    return props.view===state.view?null:{failed:false,view:props.view}
  }
  static getDerivedStateFromError(){return {failed:true}}
  componentDidCatch(){
    // Do not pass exception text, component props, paths or a stack trace.
    void invoke("ui_failure").catch(()=>{/* The local fallback works even if IPC is unavailable. */})
  }
  render(){
    if(!this.state.failed)return this.props.children
    const area=this.props.area
    return <section role="alert" className={"recovery recovery-"+area}>
      <h2>{tr("暂时无法显示")}{area==="launch"?tr("启动区"):tr("此页面")}</h2>
      <p>{tr("请先重试。若问题持续，请记录错误编号")} {tr(codes[area])} {tr("并检查启动器日志。已提交的任务可能仍在运行，请勿重复提交。")}</p>
      <div className="actions">
        <button onClick={()=>this.setState({failed:false})}>{tr("重新加载界面")}</button>
        {area==="app"&&<button onClick={()=>void invoke("window_action",{action:"close"})
          .catch(()=>window.alert("无法关闭窗口。请先确认游戏和下载任务已结束，再使用 Alt+F4。"))}>{tr("关闭窗口")}</button>}
      </div>
    </section>
  }
}
