# 游戏版本来源与验证范围

2026-12-14　RedTick Launcher 0.9.0-rc.3　Windows x64

## RC3 安装清单维护

1. 在独立临时目录保存 [Mojang 的版本清单](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) 为 mojang.json。只从清单限定的官方 HTTPS 路径取 release 和 snapshot 描述文件，按 SHA-1 十六进制名加 .json 保存。此次为 871 份。
2. 项目工具环境中运行 `node scripts/Check-VersionPins.mjs <目录>` 检查 URL、ID、时间、类型、摘要及受支持模板，比较 additional.tsv。开发者可用 `--propose` 查看候选，逐项复核后才可纳入。原表 122 项及 Fabric 映射另行核对。按日期推定的快照系列只用于浏览。
3. 将上述离线数据放在忽略目录 `.tools/tmp/rc3-source`，运行 Rust 忽略用例 `versions::tests::all_descriptors`，不设置测试实例环境变量。核对全部安装计划和参数展开。运行与下载另在隔离实例抽测。不得因新版清单变动自动覆盖旧摘要。
4. [Fabric Meta](https://meta.fabricmc.net/v2/versions/loader/1.21.8/0.20.1/profile/json) 需逐版核继承、主类、参数和依赖。映射从 [Fabric Maven](https://maven.fabricmc.net/net/fabricmc/intermediary/) 读取，独立比对 SHA-1、SHA-256、大小与内容。27 个正式版共用 7 个已锁定库，各自使用独立映射。

## 操作

在「资源 → 游戏下载」选择已有安装配置，也可以打开「官方目录」。后者才会联网读取 Mojang 的完整清单。搜索支持原始版本号、空格和特殊版本名。预发布与候选版从官方快照类型中按名称拆分，未知类型保留原文。返回本地列表无需网络。

选择版本时，后端查回本次清单中的 ID 和摘要，核对版本 JSON 的 SHA-1、版本号、类型。详情列出客户端大小、依赖库声明数量、资源索引、日志配置和 Java 要求。选择「检查主文件」才会向 Mojang 请求客户端文件头，检查 HTTP 200 和文件长度。文件头不能证明完整下载、文件哈希或游戏运行成功。

- 「匹配安装清单」指 ID 和 JSON 摘要都与本地审查记录相同。点击后再次核对 SHA-256、客户端地址及本地支持清单。真正安装仍需确认实例配置，继续走既有依赖下载、文件校验和运行时准备流程。
- 「已收录」表示能检索元数据。尚未适配的版本不会进入安装或运行流程。已检测到本地文件也不等于已成功进入世界。实机记录另见 [兼容矩阵](COMPATIBILITY_MATRIX.md)。
- 「Prism 补充目录」另行查询历史快照和实验版本。剔除与官方同名的记录，按组件版本号和 SHA-256 去重，标注实验索引对应项。选择「核对组件」按需校验组件 JSON 的 SHA-256、类型、发布日期和版本，显示声明的客户端 SHA-1。不同组件可能引用同一游戏文件，不能将两份索引条数相加当作独立游戏数量。
- 选择加载器或 Java 来源后需点击「查询」。优先选中与本地安装清单精确匹配的加载器。Fabric 可单独读取 profile，检查继承的游戏和加载器坐标。只有已支持的组合能进入安装配置，其余仅供核对。

## 数据来源

| 来源 | 使用范围 |
| --- | --- |
| [Mojang v2](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) | 版本 JSON 仅接受 piston-meta.mojang.com 固定摘要路径。主文件检查仅接受 piston-data.mojang.com 或 launcher.mojang.com 的指定 SHA-1 路径。 |
| [Prism 组件](https://meta.prismlauncher.org/v1/net.minecraft/index.json) 和 [实验版本清单](https://github.com/PrismLauncher/meta/blob/main/meta/common/mojang-minecraft-experiments.json) | 只读公开索引及组件描述。实验清单不可用时仍可查看组件。无第三方归档访问、补丁应用或游戏文件再分发。 |
| [Fabric](https://meta.fabricmc.net/) 和 [Quilt](https://meta.quiltmc.org/) | 按游戏版本请求各自 v2、v3 的加载器接口。Quilt 暂未接入安装。 |
| [Forge Maven](https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml) | 全部构建，失败时读取 [官方 JSON](https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json)。[推荐列表](https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json)只为存在的构建加标。 |
| [NeoForge](https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml) 及 [历史分支](https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml) | 依据[版本规则](https://docs.neoforged.net/docs/gettingstarted/versioning/)匹配游戏版本。1.20.1 单独查旧分支。 |
| [Legacy Fabric](https://meta.legacyfabric.net/) 及 [Ornithe](https://meta.ornithemc.net/) | 分别使用 v2 loader 和 v3 fabric-loader，只读构建目录。 |
| [Mojang Runtime](https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json)、[Temurin](https://api.adoptium.net/)、[Zulu CA](https://api.azul.com/metadata/v1/zulu/packages/)、[Foojay](https://api.foojay.io/disco/v3.0/packages)、[Liberica](https://api.bell-sw.com/v1/liberica/releases) | 按版本描述要求读取 Windows x64 运行时元数据。第三方 ZIP 名称仅供对照。未更改独立 Java 安装、来源、许可证处理和本机 Java 设置。 |

跨进程接口只接收版本、来源枚举、摘要等参数。清单上限 4 MiB，版本 JSON 上限 1 MiB。固定 HTTPS 来源，禁用重定向。NeoForge 与现有加载器下载复用 WinHTTP，只有两份固定 XML 允许变长，二进制文件仍校验精确长度。XML 不处理实体和 DTD。全量清单在内存中缓存十分钟，官方目录手动刷新间隔至少十秒。不会导入其他启动器数据或执行源提供的命令。

## 本次运行使用 BMCLAPI 备用源

在「设置 → 下载与网络」手动打开「BMCLAPI 备用源」。默认关闭，退出启动器后丢弃。游戏文件任务运行期间锁定开关。当前会话会显示请求次数、通过校验的文件数和最近请求的对象 SHA-1。不与全局配置一起导入或导出。

根据 [BMCLAPI 使用协议与 Assets 路径](https://bmclapidoc.bangbang93.com/)，启动器在界面中标明来源。文件权利归原站。镜像只能看到请求的公开资源摘要和连接所需的网络信息。没有账号数据、目录路径或认证信息。

1. 本地有效缓存优先，随后按设置尝试 Mojang 官方下载及重试。只有最后一次报告网络错误才考虑一次镜像请求。磁盘错误、暂停和校验失败不会直接触发备用源。
2. 仅接受官方资源索引中已有 SHA-1 和大小的对象。严格匹配 resources.download.minecraft.net 下的两位前缀和完整摘要。只请求固定 HTTPS 域名 bmclapi2.bangbang93.com 下的 /assets/ 对应路径。客户端、运行库、Java、资源索引、加载器和社区资源不经过该镜像。
3. 只接收 HTTP 200，拒绝所有重定向，包括开放分发节点。写入独立临时文件后核对长度与官方 SHA-1，校验成功才替换。镜像不能修改预期摘要。

2026-12-14 直接请求[官方索引 32](https://piston-meta.mojang.com/v1/packages/01550f5f67c1c7235a2b6659661e3442854c49fa/32.json)中的 136 字节样本。BMCLAPI 返回 HTTP 302，未跟随，也未取得该文件。当前网络不能据此确认镜像直传成功。可选联网用例为 assets::mirror::tests::live_bmclapi_policy，区分直传校验成功与拒绝跳转。

## 实测边界

- Mojang 清单 932 条，正式版 104、快照 767、早期 Beta 26、早期 Alpha 35，932 个不同版本 JSON 摘要，其中 803 条匹配 RC3 安装记录。抽查 26.4、26.4.1-rc-1、1.20.1、1.12.2、1.7.10、b1.7.3、c0.30_01c 和 3D Shareware v1.34 的描述文件。使用 PowerShell 逐项检查上述八个主文件头，均返回 200 且长度吻合。
- 直接请求 Prism 组件目录共 1,038 条，排除同名官方版本后还有 106 条，其中 75 条历史快照、31 条与实验索引对应。抽查 13w12~ 和 1.21.11_unobfuscated 的组件 SHA-256 符合索引。未请求其游戏文件。上述八个 Mojang 文件头、Prism 两份描述和 31 个实验项也通过了 Rust 联网用例。
- Rust 联网专项得到 1.20.1 的 Fabric 255 条、Quilt 310 条、Forge 138 条、NeoForge 旧分支 62 条。1.21.1 的 NeoForge 263 条，1.8.9 的 Legacy Fabric 76 条，1.7.10 的 Ornithe 16 条。首轮 NeoForge 两个源失败，切换既有 WinHTTP 后复测通过。Fabric 0.20.1 profile 对应 1.20.1。
- Java 17 元数据匹配数量依次为 Mojang 3、Temurin 1、Zulu 4、Foojay 6、Liberica 2，来源间未合并去重。
- 数量随上游变化。本组测试不安装或执行 Java、游戏、第三方加载器，不把未验证组合计为已运行。全量安装、历史版本运行、Quilt 安装和跨来源客户端内容去重仍需单独验证。

离线用例位于 `app/src-tauri/src/game_catalogue` 与 `app/tests/install.test.mjs`。联网专项需显式执行 `cargo test --release game_catalogue::tests::live_ -- --ignored --test-threads=1 --nocapture`。实测汇总见 [测试记录](TEST_REPORT.md)。
