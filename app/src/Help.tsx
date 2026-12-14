import {tr} from "./locale"
import {useState} from "react"
import {version} from "../package.json"
import {Modal} from "./Tasks"

const headings={start:"首次使用",account:"正版账号",privacy:"隐私与数据",feedback:"问题反馈"}
export type HelpPage=keyof typeof headings

export function Help({initial,close}:{initial:HelpPage;close:()=>void}){
  const [page,choose]=useState(initial)
  return <Modal title={tr("使用帮助")} close={close}>
    <div className="help-body">
      <div className="tabs" role="group" aria-label={tr("帮助主题")}>{(Object.keys(headings) as HelpPage[]).map(key=>
        <button key={key} aria-pressed={page===key} onClick={()=>choose(key)}>{tr(headings[key])}</button>)}</div>
      {page==="start"&&<>
        <h3>{tr("从下载到游玩")}</h3>
        <ol>
          <li>{tr("在「资源 → 游戏下载」选择游戏版本、加载器和实例名，核对下载内容后确认安装。")}</li>
          <li>{tr("回到「启动」选择实例，检查右侧的身份与启动去向。点击「启动游戏」默认进入主菜单。")}</li>
          <li>{tr("给存档或服务器加星后，可在「快捷游玩」选择目标。直达需要对应版本和账号支持。")}</li>
        </ol>
        <p>{tr("遇到启动问题，请在「设置 → 游戏与性能」选择对应实例，分析最新日志。备份和恢复位于「设置 → 数据与资源管理」。")}</p>
        <h3>{tr("查找资源")}</h3>
        <p>{tr("在「资源 → 多源搜索」按平台查找内容。FTB、ATLauncher 和 Technic 提供版本资料。Modrinth 项目可查看兼容版本和安装计划。Smithed 数据包保存后，前往「资源管理」应用到世界副本。")}</p>
        <h3>{tr("快捷键")}</h3>
        <dl><dt>Ctrl + 1 / 2 / 3</dt><dd>{tr("启动、资源、设置")}</dd><dt>Ctrl + F</dt><dd>{tr("定位本页搜索框")}</dd>
          <dt>F1 / Esc</dt><dd>{tr("打开帮助 / 关闭当前弹窗")}</dd><dt>← / →</dt><dd>{tr("聚焦皮肤后水平旋转")}</dd></dl>
      </>}
      {page==="account"&&<>
        <h3>{tr("本版本尚未开放正版登录")}</h3>
        <p>{tr("RedTick Launcher 的微软应用已注册，Minecraft 服务准入仍待审核。正版登录、正版皮肤同步和直达服务器暂不可用。请勿向任何人发送密码、登录代码或令牌。")}</p>
        <p>{tr("需要使用正版服务时，请使用官方启动器及拥有 Java 版授权的账号。本地角色名用于单人游戏。皮肤仅在启动器中预览，两者都不能替代正版账号。")}</p>
        <p>{tr("LittleSkin 设备授权仍待白名单审核。检查外置认证地址只读取你指定网站的公开信息，不能用外置身份登录正版服务。")}</p>
      </>}
      {page==="privacy"&&<>
        <h3>{tr("哪些信息保存在本机")}</h3>
        <p>{tr("本地角色、收藏、皮肤、服务器地址、进程时长及实例配置保存在独立目录。不上传游玩统计或本地皮肤。不要分享使用过的整个启动器目录。")}</p>
        <h3>{tr("何时访问网络")}</h3>
        <p>{tr("浏览、搜索、检查更新或安装资源时可能联系相应服务。手动检测服务器时会连接所选地址。对方可以看到网络地址和请求内容。使用「识别来源」并确认后，向 Modrinth 发送所选模组的文件哈希，不上传文件。")}</p>
        <p>{tr("诊断报告包含版本信息及限定的运行状态、事件或证据摘要，不附原始游戏日志。分享前请检查内容。")}</p>
      </>}
      {page==="feedback"&&<>
        <h3>{tr("准备问题说明")}</h3>
        <p>{tr("将下方内容复制给提供此版本的开发者。这里不会自动发送信息。需要更多线索时，在「设置 → 关于与帮助」导出脱敏报告。")}</p>
        <textarea className="issue-template" aria-label={tr("问题反馈模板")} readOnly rows={6} onFocus={e=>e.currentTarget.select()}
          value={["RedTick Launcher "+version+"  Windows x64","游戏版本和加载器","操作步骤","预期结果","实际结果","可复现频率"].map(tr).join("\n")}/>
        <p>{tr("请勿附账号、密钥、完整日志、服务器地址或私人存档。")}</p>
      </>}
      <small>{tr("独立开发的非官方产品，未经 Mojang 或 Microsoft 批准或认可。")}</small>
    </div>
  </Modal>
}
