# Windows x64 发布与回退指南

> 此文档包含各阶段的历史验证和开发记录。早期本地提交编号、目录及实验版本仅供追溯，不是公开发行记录。公开快照不含私人素材、日常部署脚本或开发机历史。

## 0.9.1-alpha.1 源码快照

使用原版史蒂夫作为默认预览。构建时核对纹理摘要。采用单独的测试目录，勿混用原游戏目录、私人文件或外部启动器的账号。生成测试包不代表获得公开发行许可。

## 从源码生成本地测试包

在 Windows x64 上准备 PowerShell 7.3 或更高版本、Node.js 26 和 npm、Rust stable MSVC（含 rustfmt、Clippy）、Visual Studio C++ 构建工具、Windows SDK 及 JDK 25。使用项目内已有的工具目录，或按 [README](../README.md) 配置当前进程的 `REDTICK_JAVAC` 指向独立的 javac.exe。无需全局安装 NSIS。目标用户只需 [WebView2 Evergreen 运行时](https://developer.microsoft.com/microsoft-edge/webview2/) 和可写目录。

在干净的仓库根目录运行以下命令。

```powershell
pwsh -NoProfile -File .\scripts\release.ps1 -Tag v0.9.0-rc.1
```

脚本使用锁文件安装应用和独立 lint 依赖，执行 ESLint、严格类型检查、Vite distribution 构建、前端测试、Rust 格式检查、Clippy、Rust 默认测试、发行编译和许可清单核对。项目 Clippy 警告阻止出包。编译启用 `custom-protocol`，不依赖本机开发服务器。包内包含首次使用说明、[帮助](HELP.md)、[隐私说明](PRIVACY.md)、许可和 `RTL.portable` 标记。默认流程还包含手动更新助手。使用 Tauri 发布的 [NSIS 3.13](https://github.com/tauri-apps/binary-releases/releases/tag/nsis-3.13)，缓存于 `.tools/packaging`。解压前核对固定 SHA-256，使用 zlib 压缩。与 [Tauri 默认 Windows 打包](https://v2.tauri.app/distribute/windows-installer/) 分开处理，以便限制安装目标和卸载文件范围。

脚本核对 x64 PE、产品名、文件版本，解压读取 ZIP 所有条目，与暂存文件逐项比较 SHA-256。最终产物放在 `.tools/releases/v版本号/`。同版本目录已存在时会停止，请单独保存此前的版本。失败时暂存文件可能留在 `.tools/tmp/pack-编号`，不能用于发布。`.tools` 还有其他用途，不得整体清理。

- `RedTick-v版本号-Windows-x64-Portable.zip` 内含完整的 `RTL/`。请解压到空目录，不要直接在 ZIP 中运行。
- `RedTick-v版本号-Windows-x64-Setup.exe` 是用户级安装程序。NSIS 启动外壳为 x86 Unicode，仅接受原生 AMD64 Windows 10/11，内部程序是 x64。安装前按[微软文档](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)检查 WebView2 注册表信息，缺失时停止并提示官方下载地址。检测到版本号也不能保证运行时未损坏。安装目录固定为 `%LOCALAPPDATA%\Programs\RedTick Launcher`。创建当前用户开始菜单入口，登记 HKCU 卸载键。卸载按确切文件名移除程序、说明及快捷方式，保留标记、数据、游戏和日志。重新安装前先卸载。安装中断且无法卸载时保留目录，先用另一个空目录中的便携包排障。
- `SHA256SUMS.txt` 列出 ZIP、Setup 及便携包内 RedTick.exe 的三份摘要。当前未使用 Authenticode，Windows 可能显示未知发布者、拦截或要求确认。不要绕过 SmartScreen、Defender 或脚本执行策略。仅从可核实的来源获取软件。

`-PackageOnly` 仅供已经单独完成上述构建、测试及许可核对的本地维护者使用。必须使用 `npm.cmd run build:release` 的通用前端和对应发行程序，在完成编译时记录摘要。复用同一份二进制时，传入所记录的摘要。

```powershell
$digest = (Get-FileHash -LiteralPath 'app/src-tauri/target/release/redtick-launcher.exe').Hash
pwsh -NoProfile -File .\scripts\release.ps1 -PackageOnly -Tag v0.9.0-rc.1 -ExpectedSha256 $digest
```

两种流程都会检查发行资源是否包含本机纹理，核对程序内嵌的 Vite 入口文件名与当前构建的一致性，并校验暂存程序摘要，降低本机程序混入候选包的风险。以上检查不能证明二进制来源，也不能替代签名。禁止将日常程序、调试构建、普通前端构建、游戏客户端、JRE、用户皮肤和本地测试目录带入发布附件。

## 依赖与版本维护

- 相同主版本、次版本和修订号下，版本顺序为 `x.y.z-alpha.n`、`x.y.z-beta.n`、`x.y.z-rc.n`、`x.y.z`。序号按数值比较，禁用前导零。依次更新 `app/package.json`、npm 锁文件、`app/src-tauri/Cargo.toml`、Cargo 锁文件及 `tauri.conf.json`。保持内部应用标识不变。构建脚本在开始时核对版本，`-Tag v版本号` 额外检查标签。
- 依赖变更后，先在 app 目录执行锁定安装及 Rust 依赖准备，再加载 `. .\tools.ps1`、执行 `node ../scripts/notices.mjs` 并人工审核 [第三方清单](THIRD_PARTY.md) 的变更。`--check` 离线比对清单。构建工具不随程序发布。清单无缺项并不证明再分发合规。静态 WebView2 Loader、Rust 运行库、MPL 源码供应及素材许可仍需复核。项目自身的授权见 [LICENSE](../LICENSE)。
- 发布前审阅 [质量审查](QUALITY_AUDIT.md)、[兼容性](COMPATIBILITY_MATRIX.md)、[测试记录](TEST_REPORT.md)、[安全事项](SECURITY.md)。P0/P1 未清零时不可标记稳定版。未授权公开时，任何标签推送、源码上传和发布动作都应停止。

## GitHub 流程

[Windows 工作流](../.github/workflows/windows.yml) 的普通构建仅需仓库读取权限。PR、本地分支对应的 main/master 推送、v 开头的标签推送和手动调度均触发构建。CI 使用临时 Windows 运行器，另测模拟浏览器交互、更新助手和安装卸载。安装测试仅允许 GitHub 托管的临时 Windows 主机，拒绝已有安装，逐次检查全新安装、卸载保留模拟存档和再次安装。构建产物仅在手动运行时上传，保留七天。上传范围由三条明确的文件模式限定。

标签本身只生成候选产物。经明确同意后，在受保护的版本标签上手动运行工作流，在 `draft_tag` 再次输入相同标签才可进入草稿任务。请先为 `release` 环境配置[人工批准及标签保护](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)。若套餐不支持审批，保持手动流程，勿将受保护发布凭据提供给构建任务。草稿任务无源码执行，核对候选包摘要，仅使用临时写权限创建未公开草稿，测试版本标记为预发布。真正公开前需另行获得项目所有者同意，核对发行说明、签名、实机验收及附件来源。工作流不执行发布草稿操作。当前本机未运行 GitHub 远程验收。

## 本地复测范围

`pwsh -NoProfile -File .\scripts\test-update.ps1` 使用独立目录和模拟文件，覆盖版本顺序、降级保护、跨渠道确认、错误摘要、占用冲突、回退及保留模拟存档。Java 占用通过模拟进程列表验证。测试程序不启动游戏。

V0.9 的 NSIS 模板已用占位文件完成编译检查，未运行本机安装或卸载。此前隔离的解包测试未覆盖新版安装界面、注册表、快捷方式和卸载流程。断电、受限系统策略及完整旧版本数据迁移仍待验证。

## 现在如何更新

退出游戏、启动器和同目录工具。将整个 RTL 及自定义目录分别备份，保留旧包和旧校验值。不要把整个 ZIP 覆盖解压到使用中的目录。

1. 从独立可信渠道获得经核实的发布者身份和新程序 SHA-256。只和同一下载站提供的摘要比对只能排除传输损坏。缺少可信摘要、签名异常或来源可疑时停用更新助手。
2. 安装版从系统卸载旧程序，确认数据仍在，运行核验过的新版安装程序。便携版将新包解压到另一目录。仅在配置兼容且双方程序受信任时，从旧 RTL 目录运行下列命令。替换示例参数，保留交互确认。

```powershell
.\Update-RedTick.ps1 -File 'C:\Example\RTL\RedTick.exe' -TrustedSha256 '独立核实的新版程序摘要'
```

3. 助手拒绝同版和降级、非便携包、链接路径、程序目录锁定及检测到相关 Java 正在运行的情况。跨渠道需显式传 `-AllowChannelChange`。在独占锁内先复制、校验，再以同卷文件替换保存旧程序，最后验证两份摘要。只替换可执行文件，更新的许可及文档应随新版包保留。无法判断游戏状态或不支持安全替换的文件系统上，请改用全新便携目录，原目录保留。退出时仍须人工确认游戏已关闭。
4. 运行异常时，退出程序并核对新旧摘要。仅当原版本支持当前配置格式，才可使用更新时输出的确切备份路径和旧摘要回退。

```powershell
.\Update-RedTick.ps1 -Rollback -File '.\backups\program\原程序文件名.exe' -TrustedSha256 '原程序摘要'
```

备份目录中若出现 `.pending`，请勿运行它。断电或校验异常后先保留当前目录，用更新前的完整独立备份恢复到另一空目录。旧程序回退不会逆转游戏、模组、存档或配置格式变化。涉及数据结构变化的版本需单独审查迁移方案，经用户确认后仅操作副本，验证成功前保留原始数据。

## 自动更新启用条件

优先评估 [Tauri updater](https://v2.tauri.app/plugin/updater/)。安装版确认更新器签名公钥、保管在仓库之外的私钥、各渠道 HTTPS 元数据和撤回流程后，方可实现自动或手动检查、版本说明与用户选择。便携版需要独立验证同源签名和受信任的外部替换进程，禁止覆盖运行中的 EXE。还必须验证中断、断电、签名失败、锁冲突与回滚。当前没有配置更新服务或可信签名链，未启用自动更新。
