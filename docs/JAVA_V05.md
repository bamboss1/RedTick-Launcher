# RedTick Launcher V0.5 独立 Java

## RC3 复测

已复现 UTF-8 系统代码页下 Java 8 从中文目录启动时找不到 zip 库。当前规则在该代码页预先拦截非 ASCII 路径，其他代码页仍检查无损往返。D 盘日常入口和默认独立目录使用英文路径。固定 Temurin 地址增加 Windows 系统网络路径，直接请求保留为后备。仅接收对应仓库和精确文件名的 HTTPS 跳转，不记录签名查询串。短英文目录的 Java 8 新下载与两款旧客户端主类检查通过。

2026-12-14 在 Windows x64 独立测试环境验证。本文只记录 Java 运行环境，具体游戏、加载器和版本的可用状态以各自测试为准。

## 使用方式

- 在「设置 → 游戏与性能 → 独立 Java」选择自动匹配或手动指定主版本。实例继承全局设置，取消继承后可以单独设置。旧配置缺少 Java 字段时沿用自动匹配。
- 安装游戏会准备对应的 JRE。只需补装 Java 时，展开同一页的「管理独立 Java」，点击所需版本的「安装」，也可以选择「导入 ZIP」。手动导入只接受下表完全匹配的官方 Windows x64 HotSpot JRE 包。无需解压。
- 现有运行环境会优先就地校验。缺失时先复用已核对 SHA-256 的本地包，再从官方源下载。手动导入出错会直接提示，不会转为联网下载。启动时不会自行更换手动指定的 Java，版本不兼容时会提示所需主版本。
- 发现目录异常时保留其中的文件并停止使用。确认游戏和启动器已退出后，先备份该独立环境，再移走表中对应目录并重新安装。勿改动其他启动器及系统 Java。
- 仅当 Windows 当前 ANSI 编码无法往返表示安装路径时，Java 8 会提前提示。便携测试版可在「设置 → 数据与资源管理 → 独立数据位置」选择仅包含英文和数字的空目录，重启后重新安装。切换后实例、设置和 Java 都使用新位置，旧数据原地保留。该操作不会修改系统语言或编码。

## 锁定的官方构建

来源为 [Eclipse Adoptium 发布页](https://adoptium.net/temurin/releases/?arch=x64&os=windows&package=jre) 和 [Adoptium 元数据 API](https://api.adoptium.net/)。完整文件名、ZIP 长度、ZIP SHA-256、解压后文件总大小与整棵文件树摘要位于 `app/src-tauri/src/runtime/pins.rs`。每行链接指向对应官方仓库的指定发布版本。

| Temurin JRE | 安装目录 | 本地缓存名 | ZIP 字节 | 文件数 | 解压字节 |
|---|---|---|---:|---:|---:|
| [8u514-b01](https://github.com/adoptium/temurin8-binaries/releases/tag/jdk8u514-b01) | redtick-jre-8 | temurin8.zip | 40,149,424 | 175 | 101,449,812 |
| [17.0.21.1+2](https://github.com/adoptium/temurin17-binaries/releases/tag/jdk-17.0.21.1%2B2) | redtick-jre-17 | temurin17.zip | 43,874,958 | 316 | 131,140,890 |
| [21.0.13.1+2](https://github.com/adoptium/temurin21-binaries/releases/tag/jdk-21.0.13.1%2B2) | redtick-jre-21 | temurin21.zip | 49,108,427 | 315 | 151,851,243 |
| [25.0.5.1+2](https://github.com/adoptium/temurin25-binaries/releases/tag/jdk-25.0.5.1%2B2) | redtick-jre | temurin25.zip | 58,599,439 | 320 | 188,142,724 |

## 工程边界

- 只信任程序内置的构建。前端不能指定下载网址、哈希或任意可执行文件。版本映射取自项目批准的游戏清单。标注 Java 16 的 1.17 系列按项目兼容策略选择 Java 17，需要分别评估具体加载器的兼容性。
- 安装先经 HTTPS 访问固定 Adoptium GitHub 发布地址。只接受指向 `release-assets.githubusercontent.com` 的单次 302，核对仓库编号、发布路径和 ZIP 文件名。首跳使用 rustls，第二跳与加载器共用 Windows HTTPS 下载封装，允许系统选用代理，禁用身份验证、自动登录、Cookie 和后续跳转。保留证书校验。临时签名链接不会写入日志或配置。网络故障按设置重试，散列或来源不匹配即停。
- ZIP 以 32 KiB 缓冲写入独占临时文件。关闭文件句柄时 Windows 删除未保留的下载。先核对完整长度和 SHA-256，再解压到随机暂存目录，限制展开大小、条目数量和路径。完成整树校验后同目录改名发布，禁止覆盖已有目录。中断解压可能留下非活动暂存目录。不会自动清理未知文件。
- 列表只检查路径、版本、架构和关键文件。启动前按相对路径排序，对每份文件独立计算 SHA-256，再按 `相对路径 + LF + 十六进制摘要 + LF` 汇总计算 SHA-256，路径分隔符统一为斜线。限 1024 个目录项、递归深度 14 和固定总字节数。拒绝重解析点和多链接文件。不会把「已检测到」当作校验成功。
- 本机 Java 检测只读取受限元数据并显示版本和来源，最多遍历 512 项，每个 `release` 限 64 KiB。不会执行检测到的程序。Java 8 路径预检使用 Windows [WideCharToMultiByte](https://learn.microsoft.com/en-us/windows/win32/api/stringapiset/nf-stringapiset-widechartomultibyte) 往返比较，无需切换系统设置。
- 独立 Java 管理面板按操作显示状态，无虚构进度。安装游戏时的 Java 下载支持响应暂停，已进入解压或校验时等待当前安全步骤完成。设置中单独启动的 Java 任务暂不支持暂停、跨会话续传或字节级断点恢复。

## 实测记录

- 四个锁定 ZIP 在同一新建目录按照正式导入流程依次安装。四份 `java.exe -version` 均返回预期版本、64 位及退出码 0。逐一改动测试副本的 `release` 文件后，自动匹配、手动选择复检及再次准备均拒绝受损安装，未自动覆盖。Java 25 复用本地缓存测试通过。
- 本机测试发现 Java 8 在当前系统编码无法表达的中文路径下报 `no zip in java.library.path`。相同构建在独立英文目录运行成功。代码页 1252、936 和 UTF-8 的往返测试通过。代码页测试不等同于各系统区域下的完整游戏实测。
- 界面组件测试 `node tests/java-runtime.test.mjs` 共 2 项通过，验证旧配置默认选择、四个版本选择与展开前状态。另用独立 Edge 环境和模拟 IPC 在 1000 × 640 检查展开、手选 17、安装、导入、取消与校验，行宽无溢出。这轮模拟未操作原生文件选择器。正式游戏、系统 Java、账号及其他启动器数据未用于测试。
- 旧下载实现直连 GitHub 发布存储域，Java 17 首次实测约 189 秒后断开，临时文件未发布。改用共享下载封装后，Java 17 从全新空目录自动下载、安装和再次校验通过，未优化测试共 71.60 秒。此耗时包含网络，不能用作 Java 检查、游戏加载或 FPS 指标。四个构建的官方跳转终点、仓库编号、文件名和大小均以 HEAD 请求另行核对。其他三个版本验证了本地官方 ZIP 导入，未逐一在启动器内实测从零自动下载。
- 最终常规 Rust 测试 `java::tests` 和 `runtime::tests` 共 7 项通过，包括错误架构、超长版本文件、路径编码、链接、无效压缩包、手动版本冲突和下载跳转校验。三个默认忽略的集成测试分别运行通过。默认特性下 `cargo clippy --offline --locked --all-targets -- -D warnings` 通过。

## 开发复测

从 `app` 目录加载 `tools.ps1`。集成测试需先在 `.tools/tmp/qa-seed-<编号>` 创建独立夹具，放入 `.fixture` 标记和表内四个经核验的 ZIP。将当前测试进程的 `REDTICK_TEST_SEED` 指向该目录名，`TEMP` 和 `TMP` 指向独立且兼容 Java 8 路径编码的临时目录。测试目标是随机生成的新目录，不以实际游戏环境作为夹具。

```powershell
node tests/java-runtime.test.mjs
cargo test --offline --locked --manifest-path src-tauri/Cargo.toml -- java::tests runtime::tests
cargo test --offline --locked --manifest-path src-tauri/Cargo.toml -- runtime::tests --ignored --test-threads=1 --nocapture
```

最后一条含一次真实 Java 17 官方下载。`--offline` 只约束 Cargo 获取依赖。升级锁定版本时要同步重新核对官方发布页、压缩包及解压文件树，重新执行并存、损坏、导入、安装和版本启动测试。
