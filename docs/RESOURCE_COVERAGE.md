# 资源覆盖与启动器对照

2026-12-14 核对。Windows 11 家庭中文版 x64，系统构建 26300。RedTick Launcher 0.9.0-rc.3 使用独立测试目录和公开网络。其他启动器只查各自 GitHub 发布标签的文档与源码，未安装或运行其他启动器，也未访问本机 PCL2。表格中的日期取自 GitHub Release 的 UTC 发布日期。

**这次确认的主要差距是游戏安装范围和整合包格式。** RedTick 能检索到比目前允许安装更多的版本。Quilt 等额外加载器可以查目录，仍需分别验证安装和启动。其他平台的资源目录接入程度也各不相同。

## 游戏版本

同日直接读取 [Mojang 官方目录](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) 与 [Prism 组件目录](https://meta.prismlauncher.org/v1/net.minecraft/index.json)，对版本标识按大小写精确去重。Mojang 返回 932 项，含 104 个正式版、767 个快照类条目、35 个早期 Alpha、26 个早期 Beta。Prism 组件目录返回 1,038 个不同标识，覆盖上述 932 个，另有 31 个实验版本及 75 个旧快照。额外条目包含同一游戏版本的不同构建。公开目录随时可能更新。

| 产品、对照版本及日期 | 收录的游戏版本 | 完整资源可下载数 | 可安装数 | 本轮验证可运行数 |
| --- | --- | --- | --- | --- |
| RedTick Launcher 0.9.0-rc.3　2026-12-14 | 932 官方条目，另可查 106 个补充条目 | 803 项具备校验配置，已抽测 1.7.10、1.8.9、25w46a 和 1.21.8 等 | 803 项匹配安装清单，未逐项安装验收 | 0 项有本轮完整运行证据 |
| [PCL2 2.99.1.1](https://github.com/Meloong-Git/PCL/releases/tag/2.99.1.1)　2026-12-05 | 未测 | 未测 | 未测 | 未测 |
| [PCL CE 2.15.1](https://github.com/PCL-Community/PCL-CE/releases/tag/v2.15.1)　2026-10-20 | 未测 | 未测 | 未测 | 未测 |
| [HMCL 3.17.3](https://github.com/HMCL-dev/HMCL/releases/tag/v3.17.3)　2026-11-27 | 未测 | 未测 | 未测 | 未测 |
| [Prism Launcher 12.0.0](https://github.com/PrismLauncher/PrismLauncher/releases/tag/12.0.0)　2026-12-01 | 公开源 1,038 项，客户端可见数未测 | 未测 | 未测 | 未测 |

下载按客户端、库、原生组件和资源全部获取并通过校验计。安装还需写入独立实例和完成相应的加载器步骤。运行需有该构建真实启动游戏并到达主菜单或进入世界的证据。仅核验目录、版本 JSON、JAR 地址、JVM 主类或模拟启动不会计入真实运行。未测表示缺少可比结果。早期包样本和当前测试分别见[兼容矩阵](COMPATIBILITY_MATRIX.md)与[测试报告](TEST_REPORT.md)。

## 为什么能查到却不能下载

[PCL CE 2.15.1 版本来源](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModDownload.cs) 从 Mojang 或 BMCLAPI 读取版本列表，[下载页](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/PageDownloadInstall.xaml.cs) 将最新记录与分类列表分开。[收藏页](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/PageDownloadCompFavorites.xaml.cs) 按项目类型组织资源。RedTick 继续用独立的安装清单与校验流程，按用户偏好增加版本系列选择和收藏手动排序。对照限于公开源码，没有读取本机 PCL2 数据，也没有对比两款程序的下载速度。

RC2 仅有 122 条本地安装配置。RC3 核对并新增 681 条，保留 ID、摘要、主类和平台依赖限制。在 932 条记录中，129 条旧式客户端缺少适配的启动或资源准备流程。另有部分加载器只能查询，不能随意安装其代码。Fabric 0.20.1 在 1.18 至 1.21.11 的 27 个正式版已具备映射，具体实测见[测试报告](TEST_REPORT.md)。

## 资源与加载器

“独立来源”按公开源码能辨认出的社区项目或整合包目录计下限，一个平台只计一次。排除游戏本体、运行时、加载器 Maven、镜像、CDN、导入格式和本地文件。平台入口受网络、应用身份、编译开关及分发许可影响，表中的数量无法代表实际可下载来源数。加载器按安装入口计，排除原版、API 依赖、OptiFine 和只出现在搜索筛选中的标签。

| 启动器 | 独立社区资源来源 | 加载器安装入口 | 已核对的主要类别 |
| --- | --- | --- | --- |
| RedTick Launcher | [6 个可查询入口](../app/src-tauri/src/sources.rs)，Modrinth、FTB、ATLauncher、Technic Solder、Smithed、GitHub Releases。GitHub 按仓库查，CurseForge 待授权未计 | [3 种](../app/src-tauri/src/profiles.rs)，Fabric、Forge、NeoForge。另有 [6 种加载器目录](../app/src-tauri/src/game_catalogue/loaders.rs)，其中 3 种只查元数据 | 模组、整合包、资源包、光影包、数据包。另有本地世界、投影、皮肤。下载及安装范围见[接口状态](API_STATUS.md) |
| PCL2 | [至少 2 个](https://github.com/Meloong-Git/PCL/blob/2.99.1.1/Plain%20Craft%20Launcher%202/Modules/Resource/ResourceSearcher.vb)，CurseForge、Modrinth | [4 种](https://github.com/Meloong-Git/PCL/blob/2.99.1.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/PageDownloadInstall.xaml)，Forge、NeoForge、Fabric、LiteLoader | [模组、整合包、资源包、光影包、数据包](https://github.com/Meloong-Git/PCL/tree/2.99.1.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/Resource) |
| PCL CE | [至少 2 个](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModComp.cs)，CurseForge、Modrinth | [6 种](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/PageDownloadInstall.xaml)，上述 4 种及 Cleanroom、Legacy Fabric | [同类资源及世界地图](https://github.com/PCL-Community/PCL-CE/tree/v2.15.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/Comp) |
| HMCL | [至少 2 个](https://github.com/HMCL-dev/HMCL/tree/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/addon/repository)，CurseForge、Modrinth | [7 种](https://github.com/HMCL-dev/HMCL/tree/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/download)，Forge、NeoForge、Fabric、LiteLoader、Cleanroom、Legacy Fabric、Quilt | [模组、整合包、资源包、光影包、数据包](https://github.com/HMCL-dev/HMCL/blob/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/addon/repository/ModrinthRemoteAddonRepository.java)、[世界](https://github.com/HMCL-dev/HMCL/blob/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/addon/repository/CurseForgeRemoteAddonRepository.java) |
| Prism Launcher | [至少 5 个](https://github.com/PrismLauncher/PrismLauncher/blob/12.0.0/launcher/ui/dialogs/NewInstanceDialog.cpp)，CurseForge、Modrinth、ATLauncher、FTB、Technic，部分入口取决于构建 | [5 种](https://github.com/PrismLauncher/PrismLauncher/blob/12.0.0/launcher/ui/dialogs/InstallLoaderDialog.cpp)，Forge、NeoForge、Fabric、Quilt、LiteLoader | [模组、整合包、资源包、纹理包、光影包、数据包](https://github.com/PrismLauncher/PrismLauncher/tree/12.0.0/launcher/ui/pages/modplatform) |

## 依赖和整合包

| 启动器 | 依赖管理 | 有公开处理路径的整合包 |
| --- | --- | --- |
| RedTick Launcher | [Modrinth](MODRINTH_API.md) 必需前置、可选项、版本约束、已声明冲突、内嵌项、更新预览与回退。识别本地模组指纹需本人确认 | [受限 .mrpack](PACKS_V06.md) 和 [本地 packwiz 子集](../app/src-tauri/src/packs/packwiz.rs)。其他目录的查询或清单预览不计入可完整安装的包格式 |
| PCL2 | [解析必需前置并查关联项目](https://github.com/Meloong-Git/PCL/blob/2.99.1.1/Plain%20Craft%20Launcher%202/Modules/Resource/ResourceVersion.vb) | [CurseForge、HMCL、MultiMC、MCBBS、Modrinth](https://github.com/Meloong-Git/PCL/blob/2.99.1.1/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModModpack.vb) |
| PCL CE | [必需和可选前置、未解决项提示](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModCompDependency.cs)，本版[补充内嵌依赖识别](https://github.com/PCL-Community/PCL-CE/releases/tag/v2.15.1) | [CurseForge、HMCL、MultiMC、MCBBS、Modrinth](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModModpack.cs) |
| HMCL | [跨来源依赖抽象](https://github.com/HMCL-dev/HMCL/blob/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/addon/RemoteAddon.java)、[按平台加载关联项目](https://github.com/HMCL-dev/HMCL/blob/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/addon/repository/ModrinthRemoteAddonRepository.java) | [CurseForge、Modrinth、MCBBS、MultiMC、服务端包](https://github.com/HMCL-dev/HMCL/tree/v3.17.3/HMCLCore/src/main/java/org/jackhuang/hmcl/modpack)及 [HMCL 自有格式](https://github.com/HMCL-dev/HMCL/blob/v3.17.3/HMCL/src/main/java/org/jackhuang/hmcl/game/HMCLModpackProvider.java) |
| Prism Launcher | [递归解析必需前置、去重及处理 Fabric / Quilt 特定依赖](https://github.com/PrismLauncher/PrismLauncher/blob/12.0.0/launcher/minecraft/mod/tasks/GetModDependenciesTask.cpp) | [本地或链接导入](https://github.com/PrismLauncher/PrismLauncher/blob/12.0.0/launcher/ui/pages/modplatform/ImportPage.cpp)，另设 [Modrinth、CurseForge、FTB、ATLauncher、Technic 等安装任务](https://github.com/PrismLauncher/PrismLauncher/tree/12.0.0/launcher/modplatform) |

上表仅核对格式处理代码和入口。未逐个运行竞品或测试其完整依赖兼容性。尤其不能用相同的入口个数推断同一资源能下载、导入或运行。

## 可借鉴的结构与许可

- PCL 分离本地文件、资源项目和版本，PCL CE 进一步拆出依赖处理。PCL 使用[分发有限许可](https://github.com/Meloong-Git/PCL/blob/2.99.1.1/LICENCE)，[PCL CE 的许可说明](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/README.md)区分主程序自定义许可和其他目录的 Apache-2.0。
- HMCL 按下载源、组件、整合包提供方拆分任务，见 [GPLv3 及附加条款](https://github.com/HMCL-dev/HMCL/blob/v3.17.3/docs/README_zh_Hans.md)。Prism 的元数据、整合包和安装任务分离，[启动器代码 GPL-3.0-only，标志及相关素材 CC BY-SA 4.0](https://github.com/PrismLauncher/PrismLauncher/blob/12.0.0/README.md)。
- [XMCL 0.77.2](https://github.com/Voxelum/x-minecraft-launcher/releases/tag/v0.77.2) 区分[运行时服务](https://github.com/Voxelum/x-minecraft-launcher/tree/v0.77.2/xmcl-runtime/modpack)与[接口模型](https://github.com/Voxelum/x-minecraft-launcher/blob/v0.77.2/xmcl-runtime-api/src/services/ModpackService.ts)。[CmlLib.Core 4.0.4](https://github.com/CmlLib/CmlLib.Core/releases/tag/v4.0.4) 用[版本读取接口](https://github.com/CmlLib/CmlLib.Core/tree/v4.0.4/src/VersionLoader)区分本地和 Mojang 目录。二者根许可分别见 [XMCL MIT](https://github.com/Voxelum/x-minecraft-launcher/blob/v0.77.2/LICENSE) 和 [CmlLib MIT](https://github.com/CmlLib/CmlLib.Core/blob/v4.0.4/LICENSE)。
- 本次仅研究公开实现的功能分工，未复制第三方代码、素材、身份或配置。上游软件许可与具体资源的下载、再分发条款需分开核对。
