# RedTick Launcher 隐私说明

适用于 0.9.1-alpha.1，更新于 2026 年 12 月 14 日。

界面语言和外观保存在本机。英文界面使用程序自带的词表，切换时不会把实例名、存档名、日志或资源描述发给翻译服务。

RedTick Launcher 将角色、皮肤和游玩记录保存在本机。启动器不会自动向开发者发送使用统计、诊断报告或游戏日志，也不会上传你导入的皮肤。浏览在线资源、下载安装文件和检测服务器需要联网。

## Privacy summary for the Alpha

The launcher stores instance settings, worlds, local profiles, imported skins and activity history on the user's device. Language and theme changes use a built-in dictionary. No analytics or automatic diagnostic uploads are enabled. A user can export a diagnostic summary locally and should review it before sharing.

Browsing catalogs, checking for updates, downloading files and checking a server's status contact the selected services. They can receive the network address and request details, such as a search query, version, project ID or a file hash. Mod identification by hash requires confirmation. The launcher does not send the mod file for identification.

Microsoft sign-in is disabled in this snapshot pending approval. Its intended browser-based flow uses Xbox sign-in, session refresh and a Minecraft entitlement and profile check. RedTick does not collect Microsoft passwords or import other launchers' credentials. The local skin preview does not upload textures to an account.

Use the skin library to delete a local skin. Keep backups of worlds you want to retain before removing application data. See [account integration](AUTH_PROVIDERS.md) and [provider details](API_SOURCES.md).

## 本机保存了什么

以下路径以程序所在文件夹为起点。安装版默认位于 `%LOCALAPPDATA%\Programs\RedTick Launcher`，便携版位于你解压的文件夹。

| 内容 | 安装版和便携分发包的默认位置 | 本机独立布局的默认位置 |
| --- | --- | --- |
| 实例、设置、世界、备份、模组、游戏日志、进程时长和启动记录 | `data/.minecraft` | `.minecraft` |
| 本地角色、收藏、服务器地址、皮肤库及使用历史等界面数据 | `data/webview` | `RedTick/webview` |
| 启动器事件日志、手动导出的诊断摘要 | `logs` | `logs` |

如果你选择了外置独立位置，游戏数据和界面数据分别放在该位置下的 `.minecraft` 和 `webview`。切换位置后原文件仍会保留。能够读取这些目录的人也可能看到你的记录。请勿分享用过的整个启动器目录。

## 什么时候联网

- 查询官方与补充目录、加载器或 Java 时可能联系 Mojang、Prism、GitHub、加载器官方仓库及 Java 发行服务。启用本次会话 BMCLAPI 备用源后，官方资源失败可向镜像发送资源哈希路径。
- 「多源搜索」按选择向 Modrinth、FTB、Smithed 等发送名称、筛选条件或项目标识。ATLauncher 和 Technic 读取公开目录后本地匹配。GitHub 按仓库查询。确认识别模组后发送所选文件的哈希，不上传本地文件。打开网页入口会调用系统浏览器。
- 检查外置认证地址时会联系用户输入的公开服务，不会提交密码或游戏凭据。详情见[外部来源](API_SOURCES.md)。

- 安装或修复游戏时，启动器按需向 Mojang、Minecraft 资源服务和所选加载器的仓库（Fabric、Forge 或 NeoForge）请求对应版本的文件。安装独立 Java 时从 GitHub 的 Eclipse Adoptium 发布页及文件服务下载 Temurin。
- 打开社区资源列表、搜索、查看详情、检查更新、查询兼容模组或安装资源时，启动器可能向 Modrinth 及其文件服务发送关键词、筛选条件、游戏版本、加载器、项目或文件标识。请勿在搜索框输入密码等私人信息。
- 手动检测服务器时，启动器会向你选择的地址发送状态请求。检测无需登录，不在后台轮询。

接收请求的服务可以看到你的网络地址和请求内容。游戏、模组、操作系统及 WebView2 自身的联网行为由各自提供方管理。

## 账号和皮肤

RedTick Launcher 已注册微软应用，仍待 Minecraft 服务准入，未开放正版登录、正版皮肤同步或服务器直达。启动器不读取其他启动器的登录凭据。本地角色名会传给单人游戏，皮肤只在启动器里预览。请勿提供账号密码、验证码或令牌。

## 如何控制和分享数据

- 在「资源 → 本地资源 → 皮肤」可导出或删除导入的皮肤。删除图库条目不会删除你原来的 PNG 或已导出的文件。
- 在「设置 → 数据与资源管理」可查看独立实例目录、管理存档备份和切换独立数据位置。在「设置 → 下载与网络」可检查并确认清理社区下载缓存，皮肤和存档会保留。
- 在「设置 → 关于与帮助」可导出版本、时间、系统架构、目录模式、运行状态及限定的事件记录。在「设置 → 游戏与性能」可导出游戏诊断摘要，包含规则判断和可用的退出信息。两类报告都保存在本机，不附原始日志、账号、令牌或文件路径。报告不会自动发送，分享前请先自行检查。
- 原始日志、存档、备份和截图可能包含玩家名、服务器地址等个人信息。卸载程序或归档实例会保留游戏数据。如需彻底移除本地资料，请先退出游戏和启动器，备份需要保留的内容，再核对并清理由 RedTick Launcher 独立使用的目录、外置位置和另行导出的副本。
