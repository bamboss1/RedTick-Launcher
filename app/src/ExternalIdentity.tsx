import {tr} from "./locale"
import {useState} from "react"
import {invoke} from "@tauri-apps/api/core"
import type {useAccount} from "./Online"
import {Modal} from "./Tasks"

type Account=ReturnType<typeof useAccount>
type Service={name:string;api:string}

function Discovery({close}:{close:()=>void}){
  const [address,input]=useState(""),[busy,lock]=useState(false)
  const [error,fail]=useState(""),[service,show]=useState<Service|null>(null)
  async function check(){
    if(busy||!address.trim())return
    lock(true);fail("");show(null)
    try{show(await invoke<Service>("discover_auth",{address:address.trim()}))}
    catch(e){fail(String(e))}
    finally{lock(false)}
  }
  return <Modal title={tr("检查外置认证地址")} close={close}>
    <form onSubmit={e=>{e.preventDefault();void check()}}>
      <p>{tr("输入可信的 HTTPS 网站或 Yggdrasil API 地址。检查会连接该网站并读取公开信息，对方可以看到你的网络地址。")}</p>
      <input className="full" autoFocus aria-label={tr("外置认证地址")} autoComplete="off" spellCheck={false} maxLength={512}
        value={address} disabled={busy} onChange={e=>{input(e.target.value);fail("");show(null)}} placeholder="https://example.org/api/yggdrasil/"/>
      <p>{tr("不会发送账号、密码或令牌。检测成功只表示发现服务，不验证服务所有者，也不启用游戏登录。")}</p>
      {error&&<p role="alert">{tr(error)}</p>}
      {service&&<div role="status"><bdi>{service.name}</bdi><p>{service.api}</p></div>}
      <div className="actions end"><button type="button" onClick={close}>{tr("关闭")}</button>
        <button className="primary" disabled={busy||!address.trim()}>{busy?tr("正在检查…"):tr("检查地址")}</button></div>
    </form>
  </Modal>
}

export function ExternalIdentity({account:a}:{account:Account}){
  const [checking,open]=useState(false)
  const state=a.state?.external
  const ready=state?.mode==="test"||state?.mode==="approved"
  return <div className="role grow" style={{minHeight:0,overflowY:"auto"}}>
    <h3>LittleSkin</h3>
    {ready?<>{state.mode==="test"&&<small>{tr("测试模式仅限应用创建者授权。")}</small>}
      {a.busy?<><button onClick={a.cancel}>{tr("取消")}</button><small>{tr("请在系统浏览器中确认。")}</small></>:
        state.roles.length?<><select aria-label={tr("切换外置角色")} value={state.selected??""} onChange={e=>a.external("select",e.target.value)}>
          <option value="" disabled>{tr("选择角色以申请外置令牌")}</option>
          {state.roles.map(r=><option key={r.id} value={r.id}>{r.name}</option>)}
        </select>
        <div className="actions">
          {state.renewable&&<button onClick={()=>a.external("renew")}>{tr("刷新授权")}</button>}
          <button onClick={()=>a.external("logout")}>{tr("退出外置账号")}</button>
        </div></>:<button disabled={a.playing} onClick={()=>a.device("littleskin")}>{tr("使用设备授权")}</button>}
    </>:<p>{state?.mode==="missing"?tr("此构建没有配置新版 LittleSkin 应用。"):tr("设备授权白名单待审核，暂时无法登录。")}</p>}
    <p>{tr("外置账号仅供对应服务使用，不授予 Minecraft 正版权益。此版本尚未开放外置账号启动游戏。")}</p>
    {a.error&&<small role="alert">{tr(a.error)}</small>}
    <div className="actions"><button disabled={a.busy||a.playing} onClick={()=>open(true)}>{tr("检查其他认证地址")}</button></div>
    {checking&&<Discovery close={()=>open(false)}/>}
  </div>
}
