# 账号与外置认证接入边界

2026-12-14，本地候选版。Microsoft Entra 已注册，Minecraft Services 准入与 LittleSkin 设备流白名单仍在等待审核。默认构建不开启上述两类登录。切换账号类型不会授予任何权限。账号授权成功、拥有游戏权益、启动 Java、进入世界是不同的验收项。

## Microsoft

- 构建时同时满足 RedTick 自有应用的 `REDTICK_CLIENT_ID` 与已核准的 `REDTICK_MINECRAFT_APPROVED=1` 才可开始登录。后者是维护者依据审核结果配置的开关，不能代替服务端权益判断。未获准时保持关闭。
- 个人账号使用 consumers 端点、系统浏览器、[授权码 + PKCE S256](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-auth-code-flow)，作用域为 `XboxLive.signin offline_access`。在 Entra 按桌面应用注册 `http://localhost`，参考 [localhost 回调端口规则](https://learn.microsoft.com/en-us/entra/identity-platform/reply-url#localhost-exceptions)。Rust 仅监听 IPv4 回环随机端口，校验 state，交换时复用同一回调。
- 未确认公共客户端流之前，保持 `REDTICK_MICROSOFT_DEVICE_FLOW` 关闭。核对配置后再以 `1` 单独启用[设备代码流](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code)。界面只显示用户短码，系统浏览器打开经核验的固定链接，授权设备码留在 Rust。取消、拒绝及到期会终止轮询，收到 slow_down 时延长轮询间隔。
- 通过 Xbox Live、XSTS、Minecraft Services、权益及档案检查后才创建 Microsoft 会话。支持多账号切换、退出、会话有效期内手动刷新，刷新重新检查 UUID。403 伴随 Invalid app registration 才提示可能的应用准入问题。其他 403 不推断具体原因。
- 当前仅从档案提取活动皮肤模型和披风摘要。官方皮肤上传、重置、选择披风均未启用。资源中的皮肤仍是本地预览。

## LittleSkin

- 不再使用旧应用。构建变量 `REDTICK_LITTLESKIN_DEVICE_MODE` 默认 pending，不读取旧 ID。新应用取得测试资格后才可设为 test，仅限应用创建者，运行时从本机 `LITTLESKIN_CLIENT_ID` 读取新 ID。按[设备授权说明](https://manual.littleskin.cn/advanced/oauth2/device-authorization-grant)完成本人验证并解除测试模式后，方可改为 approved。不得配置 Client Secret。
- 按[权限表](https://manual.littleskin.cn/advanced/oauth2/scopes)申请 `Yggdrasil.PlayerProfiles.Read`、`Yggdrasil.MinecraftToken.Create` 和 `offline_access`。通过[角色档案与令牌接口](https://manual.littleskin.cn/advanced/api)列出角色，由用户选定 UUID，再核对返回角色。未同时请求 Select，未申请服务端加入权限。
- 一次只保留一份 LittleSkin 授权。可切换角色，切换账号先退出再授权。刷新后需重新选择角色。与 Microsoft 会话完全分离，不参与当前游戏启动。

## 通用外置服务

用户手动输入公开 HTTPS 域名后，才发出只读服务探测，请求会向该服务显示客户端网络地址。依据 [ALI 规范](https://yushijinhun.github.io/authlib-injector/en/yggdrasil-server-technical-specification.html)读取 API 元数据及 `X-Authlib-Injector-API-Location`。仅允许 443 端口和一次同源发现，禁止代理、HTTP 重定向及内网目标。跨域时需自行核对并输入实际 API 地址。发现服务只说明元数据可读，不表示可信或已授权。

[Blessing Skin](https://github.com/bs-community/blessing-skin-server) 的实际认证能力取决于站点插件配置。[Ely.by](https://docs.ely.by/en/index.html) 的账号授权需单独核验。两者均未做真实登录测试。暂不接受外置密码、不执行第三方代理、不修改游戏启动参数。

## 验收与限制

- 无凭据的离线回归入口为 Rust 的 `auth::` 用例和 app 目录的 `node --test tests/auth-providers.test.mjs`。测试使用合成响应及角色，覆盖准入开关、过期、错误脱敏、权限互斥、轮询、外置地址约束、账号区隔离。测试结果见 [测试报告](TEST_REPORT.md)。
- 访问及刷新令牌仅保留在 Rust 进程内存，退出本地会话后释放。未启用 Windows 安全凭据持久化，重启后需重新登录。退出本地会话不注销浏览器登录或撤销远端授权。
- 本轮未登录、未申请账号、未使用其他启动器凭据、未上传皮肤、未测试真实设备代码或携带账号启动游戏。后续真实验收须先获得服务准入和用户授权，核对浏览器回调、设备验证、刷新、账号撤销、无权益及失败路径。禁止记录令牌、用户短码和原始认证响应。
