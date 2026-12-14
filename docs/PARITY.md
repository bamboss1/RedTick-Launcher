# RedTick 与 PCL2 功能和性能对照

## 2026-12-14　0.9.1-alpha.1 外观

RedTick 可独立切换简体中文、英文与浅色、深色。验证仅覆盖自有隔离界面，保留原有游戏名称与设置。没有运行其他启动器或做同机性能比较。

## 2026-12-14　RC3 版本选择与收藏

[PCL CE 2.15.1 版本来源](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModDownload.cs) 从 Mojang 或 BMCLAPI 读取版本列表，[下载页](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/PageDownloadInstall.xaml.cs) 将最新记录与分类列表分开。[收藏页](https://github.com/PCL-Community/PCL-CE/blob/v2.15.1/Plain%20Craft%20Launcher%202/Pages/PageDownload/PageDownloadCompFavorites.xaml.cs) 按项目类型组织资源。RedTick 继续用独立的安装清单与校验流程，按用户偏好增加版本系列选择和收藏手动排序。对照限于公开源码，没有读取本机 PCL2 数据，也没有对比两款程序的下载速度。

原有 932 个目录记录中仅 122 个可进入安装。新增校验后覆盖 803 个，仍有 129 条旧版仅供查阅。详见[资源覆盖](RESOURCE_COVERAGE.md)。

## 2026-12-14　RC2 外部来源

[四款启动器的版本化对照](RESOURCE_COVERAGE.md)记录了公开源码可确认的来源、加载器和整合包路径，未测项保留空缺说明。本轮未在相同条件运行竞品，不进行性能排名。

## 2026-12-14　V0.9 自身对照

比较对象为 V0.8 与 V0.9 的相同模拟任务及独立启动器进程树。已记录 [13 条流程](USABILITY_V09.md) 及 [实测数据](PERFORMANCE_REPORT.md)。本轮没有运行、读取凭据或改动 PCL2，无法据此给出跨启动器排名。正版服务、Windows 兼容范围和游戏实测仍有缺口。

## 2026-12-14　V0.8 自身验证

| 场景 | RedTick Launcher 的范围 | 暂未验证或不支持 |
| --- | --- | --- |
| 个人皮肤 | 本机图库、角色隔离、静态预览、PNG 导入导出 | 正版授权、跨设备同步与游戏内应用 |
| 快捷与服务器 | 可信访问、分组、按需状态和协议提示 | 真实公网进服、跨协议代理适配 |
| 投影 | 独立实例、校验复制、尺寸与非空气方块统计 | 所有格式与实际生存材料消耗 |
| 游玩统计与辅助 | 进程时长、准备耗时、版本与内存建议 | 世界时长、真实游戏帧率 |
| 下载缓存 | 校验后独立复制、按摘要确认清理 | 全部资源类型与全局离线安装 |

没有运行其他启动器。以上只记录本项目验证结果，不给不同产品的功能覆盖或速度排名。

## 2026-12-14　V0.7 核验范围

本次在 RedTick 独立环境验证历史备份、托管更新回退、故障诊断与列表效率。对照基线是同机 0.6.0-alpha.2。未使用其他启动器程序或游戏数据，不能据此比较 PCL2 的内存、启动速度、帧率或完整功能。见[性能记录](PERFORMANCE_REPORT.md)。

## 2026-12-14　V0.6.0-alpha.2 对照 PCL 公开源码

对照基线为 [龙腾猫跃与贡献者维护的 Plain Craft Launcher](https://github.com/Meloong-Git/PCL/tree/baba30dbb64a36e6e737b351e6444c3b6c7696d4)，固定提交 `baba30dbb64a36e6e737b351e6444c3b6c7696d4`。官方仓库说明公开的是大部分源码，发布时同步。未检查用户电脑上的 PCL2，无法据此确定本机具体版本的全部行为。参考范围限下列公开模块的设计与边界。RedTick Launcher 维持 Rust、Tauri 和 React 实现，未复制其代码、图标或可执行文件。参阅 [PCL 存储库使用指南](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/LICENCE)。

### 这次对照发现了什么

| 从官方源码检查的行为 | RedTick 原来可能出现的问题 | 修复或保留的选择 |
| --- | --- | --- |
| [下载错误分类](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Base/ModNet.vb#L1049-L1095)、[请求重试条件](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Base/ModNet.vb#L41-L69)和[磁盘预检](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Base/ModNet.vb#L913-L942) | 游戏文件有重试，社区资源中途断开会结束整批。原版 0.6.0-alpha.1 的联网测试曾出现连接失败。大包可能下载到一半才发现空间不够 | 单个社区文件按用户设置重试，保留同批已验证文件。校验错误、限流和不可用资源不自动重复请求。大包、批量资源先核对目标盘 |
| [实例 Java 选择](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModJava.vb#L280-L357)和[启动前处理](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModLaunch.vb#L1173-L1182) | 全局固定 Java 17，创建要求 Java 25 的 26.2 时有机会下载完成才发现无法启动 | 根据 RedTick 的版本矩阵，在安装页和后端校验实际继承值。任务恢复也检查。可选择修改全局或取消继承，不自动改配置 |
| [版本和前置项目信息](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Resource/ResourceVersion.vb#L225-L276)、[本地资源匹配](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Resource/LocalResourceLoaders.vb#L120-L195) | 详情读 240 条，安装只查前 80 条。点开旧版链接可能选错。两个模组依赖同一前置，一个精确指定版本时可能因勾选顺序不同误报冲突 | 安装按指定项目和版本查候选。历史页保留显式链接目标，缺失时要求手选。合并批次内条件，保留满足要求的已安装版本，矛盾时阻止提交。合并规则为本项目独立实现 |
| [整合包按客户端环境过滤](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModModpack.vb#L411-L441)和 [Modrinth 格式说明](https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack) | 客户端不安装的服务端条目也可能因目录不支持而挡住整个包。多个候选 URL 中首个无效时可能忽略后续可用地址 | 所有路径先检查安全，再跳过仅服务端项。只提取符合条件的 CDN 项目及版本 ID，从官方接口复核实际地址与两个摘要 |
| [版本隔离策略](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/Plain%20Craft%20Launcher%202/Modules/Minecraft/ModMinecraft.vb#L238-L271) | 自动推断共享目录与用户要求的强隔离存在差异 | 保持 RedTick 自有目录和实例锁，不探测本机 PCL2，不引入共享可写目录、硬链接或旧存档迁移 |

### 当前限制及优先级

- 仍须验证真实游戏、模组加载及世界兼容性。静态识别和文件校验不能保证运行时没有冲突。Java 版本选择保持项目现有的受支持组合，不自动扫描外部 Java。
- 现有游戏目录、整合包格式和资源来源的覆盖有限。未引入自动切换镜像、额外账号服务、CurseForge 或更多加载器版本。此类改动需结合来源许可、账号授权和用户确认再推进。
- 没有做两款启动器同机性能测试，不能比较 FPS、启动用时或总体资源占用。没有运行 PCL 程序、下载其成品或接触玩家资料。
- 本次结果只覆盖列出的路径。更多证据见[测试报告](TEST_REPORT.md)。

## 2026-12-14　V0.6 对照

按用户希望达到的能力逐项验证 RedTick。本轮没有检查 PCL2 的私有数据，也没有实机比较其他启动器。不能据此声称达到同等覆盖或更快。

| 能力 | RedTick 本次可验证 | 尚未覆盖 |
| --- | --- | --- |
| 社区检索 | Modrinth 多分类、作者与版本、筛选、收藏、兼容推荐、项目链接 | 完整汉化索引、在线地图、CurseForge 授权 |
| 模组管理 | 三种加载器元数据、已知冲突、前置、批量变更、托管版本回退 | 手放 JAR 自动匹配所有来源、未知依赖与运行时冲突 |
| 整合包 | 可核验的客户端 .mrpack、受限配置、独立更新和引用导出 | 全量合法格式兼容，其他启动器专用格式仅研究 |
| 实例 | 新建、克隆配置和三类资源、复制、归档恢复、清单与统计、继承和 JVM 初始堆 | 包含世界与私有配置的整机克隆、任意 JVM 脚本 |
| 性能 | 独立界面压力夹具和文件校验测试 | 真机同场景进服、加载和 FPS 对照 |

详见[测试记录](TEST_REPORT.md)和[功能手册](RESOURCES_V06.md)。

## 2026-12-14　V0.5 独立测试包对照

范围是公开项目与发布说明。没有打开其他启动器的账号、游戏配置或存档，也没有实测 PCL2 的进程、启动耗时或 FPS。公开记录可能与用户本机版本不同。

| 参考资料 | 用户价值 | 本轮取舍、后续成本与风险 |
| --- | --- | --- |
| [PCL 发布记录](https://github.com/Meloong-Git/PCL/releases) | 安装阶段减少错配，更新失败有退路 | 游戏和加载器由后端按明确组合校验。增量更新维护成本高，先保持独立目录回退，签名与可信分发未就绪前不做热更新 |
| [PCL CE 发布记录](https://github.com/PCL-Community/PCL-CE/releases) | 可控内存、识别内嵌依赖和整合包 | 保留实例内存上限和可用空间保护。递归读取模组包成本高，需限制解压量与深度，归入 V0.6 |
| [HMCL 官方说明](https://hmcl.huangyuhui.net/) 与 [开源项目](https://github.com/HMCL-dev/HMCL) | 同一路径选择加载器、创建多种整合包 | 先覆盖两套 Forge 系客户端处理流程和固定 Fabric 组合。其他导入格式需要逐项审查文件来源、覆盖清单及回退，成本高 |
| [Prism Java 文档](https://prismlauncher.org/wiki/getting-started/installing-java/) 与 [发布记录](https://github.com/PrismLauncher/PrismLauncher/releases) | 每个实例可选择兼容 Java | 本轮锁定四个主版本。维护成本中等，每次换版本要核对上游归档、架构、目录摘要和路径兼容性 |
| [Modrinth App 更新记录](https://modrinth.com/news/changelog/?filter=app) | 能识别实例继承和覆盖，故障时可定位 Java | 已显示全局和实例独立配置、支持任务原目标恢复。社区下载重启后重新预览。跨会话保留授权票据风险较高 |
| [Minecraft 官方启动器帮助](https://help.minecraft.net/hc/en-us/articles/23431742854413-Play-Button-Not-Appearing-for-Minecraft-in-the-Minecraft-Launcher) | 账号资格不匹配时给出原因 | 本版不注册、不授权。后续需用自己的获批应用做真实权限、过期和切换验收，成本受外部审批影响 |

### 其他兼容方案

- [Quilt 客户端安装指南](https://quiltmc.org/en/install/client/) 提供独立安装器。以后可在验证版本元数据、映射、加载器与模组依赖后单独接入，成本中等。不会把 Quilt 当作已验证的 Fabric 实例。
- [OptiFine 下载表](https://optifine.net/downloads) 按游戏与 Forge 版本提供对应构建。自动分发和补丁冲突风险高，先研究用户自选合法文件的校验，不镜像第三方包。
- [Cleanroom 兼容说明](https://cleanroommc.com/wiki/end-user-guide/preparing-your-modpack) 涉及 1.12.2 与现代 Java 环境、专属模组及替换关系。需新建专门的兼容用例，成本高，不对旧 Forge 实例原地切换。
- [当前矩阵](COMPATIBILITY_MATRIX.md) 逐项区分版本收录、处理器验证和实际进入游戏。以下是更早的对照记录。

**2026-12-13 · RedTick 0.4.0-preview.1 · Windows x64**

你日常用到的 26.2 单人游玩已经能从 RedTick 完成。切换到旧版游戏、管理多套 Java、更新已有加载器或导出整合包时，RedTick 的选择还明显少。没有同机同配置的 PCL2 数据，无法比较帧率和启动速度。

## 参考范围

本次核对 [PCL 公开仓库](https://github.com/Meloong-Git/PCL) 和 [GitHub Releases 标为 Latest 的 2.99.1.1](https://github.com/Meloong-Git/PCL/releases/tag/2.99.1.1)。只参考公开的交互与发布信息，未访问或运行用户安装的 PCL2。本机版本可能与公开标签不同。历史记录仅作相应版本的功能依据。未复制源码、贴图或品牌资产，见 [PCL 许可](https://github.com/Meloong-Git/PCL/blob/main/LICENCE)。

| 使用场景 | PCL 公开记录 | RedTick 目前的实际范围 |
| --- | --- | --- |
| 下载游戏、调整组件 | [官方更新记录中 2.99.0.0 一节](https://github.com/Meloong-Git/PCL/blob/main/Plain%20Craft%20Launcher%202/FormMain.xaml.vb#L2203-L2214) 记载移除 MC 下载、增加对已安装版本组件的修改。因此不能用老教程推断现版下载入口 | 独立安装锁定的 73 个 26.x 条目，含 6 个正式版。原版和 Fabric 0.19.3、0.20.1，同版本可建多个实例。暂不支持 1.x、Forge、NeoForge、Quilt 或原地更换加载器 |
| 选择 Java 和内存管理 | [PCL 2.13.0.0](https://github.com/Meloong-Git/PCL/discussions/8875) 涵盖 Java 优先级和版本范围，[2.12.4](https://github.com/Meloong-Git/PCL/discussions/8348) 涉及垃圾收集器选择 | 只执行自有校验通过的 Java 25。最大堆根据可用内存估算，轻量档上限 2560 MiB，均衡档 4096 MiB。可设实例上限，不暴露任意 JVM 参数。堆上限不能代表整个游戏进程占用 |
| 账号与启动 | [PCL 2.13.0.0 登录错误处理](https://github.com/Meloong-Git/PCL/discussions/8875) 和 [2.99.0.0 启动中取消](https://github.com/Meloong-Git/PCL/blob/main/Plain%20Craft%20Launcher%202/FormMain.xaml.vb#L2203-L2214) | 已实测本地角色、普通启动与单人直达。收藏世界与服务器混排。没有获准的 RedTick 微软应用，未完成正版登录、多人进服和皮肤上传。暂不支持在启动准备阶段按 Esc 取消 |
| 模组与资源 | [PCL 2.12.0](https://github.com/Meloong-Git/PCL/discussions/7858) 和 [2.13.0.0](https://github.com/Meloong-Git/PCL/discussions/8875) 记录了 CurseForge 与 Modrinth 两个来源的处理 | 当前只接 Modrinth。按目标实例选兼容文件，支持必要依赖合并、可选依赖选择、冲突拦截、启停、移除恢复和部分批量更新。一次检查当前筛选下前 16 个已启用的托管项目。第三方未识别文件不冒充已匹配项目。光影、资源包在游戏里启用 |
| 整合包 | [PCL 2.13.0.0](https://github.com/Meloong-Git/PCL/discussions/8875) 记录打包与导出选项，历史记录不保证新版本仍保留所有安装入口 | 在线与本地 .mrpack 仅支持可验证的 Modrinth v1 纯清单，创建新实例。拒绝含配置覆盖文件、普通 ZIP 和不匹配组件的包。未实现导出或无损原地更新 |
| 故障恢复 | [PCL 公开更新记录](https://github.com/Meloong-Git/PCL/blob/main/Plain%20Craft%20Launcher%202/FormMain.xaml.vb#L2180-L2225) 涉及启动日志复制与更新安全 | 实例校验、下载进度和重试、按已通过校验文件继续、临时目录提交、备份恢复为新副本、本机诊断。未接入自动更新、跨重启队列、字节级断点续传或镜像源 |

## 这台电脑上的实测

| 观测对象 | 结果 | 解释 |
| --- | --- | --- |
| 启动器和 6 个 WebView2 子进程 | 私有工作集 155.71–156.10 MiB，私有提交量 235.79–235.97 MiB | 正式入口打开后 4 次采样，未由我启动游戏。仅主进程的 4 MiB 会漏掉界面进程。两种内存口径不要相加 |
| 同一组进程的 CPU | 约 28 秒内累积增加 0.078 CPU 秒 | 短样本，未固定前后台和电源状态，不能用作长期平均 |
| 26.2 原版准备 | 3 次中位数 1.520 秒 | 校验 Java、游戏文件和启动参数，包含直达能力复核。未创建 JVM |
| 26.2 Fabric 0.20.1 准备 | 3 次中位数 2.042 秒 | 同一段代码、多检查 Fabric 文件，无第三方模组运行。样本量不能支持加载器速度排名 |
| 游戏内 FPS、卡顿与实际进世界时间 | 尚无同条件数据 | 没有在用户 PCL2 里运行基准，也没有为任何现有世界改画质 |

本次把重复的收藏扫描合并，限制图标缓存范围，复用同次启动已核验的清单与 Fabric 文件。游戏资源下载按哈希去重。当前 26.2 的索引含 5059 个不同资源对象，此版本没出现重复对象，不能声称去重加速了这次下载。详细条件、旧构建与新构建差别见 [测试记录](TEST_REPORT.md)。

## 建议优先级

1. 保持现有 UI，使用独立空白测试环境比较同版原版和纯 Fabric，再单独测试已确认的性能模组。记录分辨率、视距、模拟距离、帧率上限、世界和路线，分开测冷启动、复启动、稳定帧时间及内存。没有可比数据前不默认安装模组。
2. 如主要问题是模组包打不开，先确定所需游戏版本、加载器和整合包格式。多 Java、旧版游戏、整合包覆盖文件与替换加载器会改变当前隔离或兼容范围，先向用户说明方案并取得同意。
3. 继续保留 PCL2 原状。任何跨启动器基准只能使用获得许可的独立测试环境，不修改、复用或在原有游戏目录启动。
