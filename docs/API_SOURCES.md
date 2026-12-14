# RedTick Launcher 外部来源与使用条件

2026-12-14　0.9.0-rc.3　Windows x64 本机候选版

搜索结果中的计数随上游改变。页面能打开、能下载文件、能安全装入独立实例、成功进入游戏分别记录。具体结果见[接口状态](API_STATUS.md)、[验收记录](TEST_REPORT.md)和[启动器对照](RESOURCE_COVERAGE.md)。本轮无付费服务、代理、公开发布或自行托管游戏文件。

## 游戏与运行环境

| 来源 | 读取与限制 |
| --- | --- |
| [Mojang 清单](https://piston-meta.mojang.com/mc/game/version_manifest_v2.json) | 核对版本 JSON、类型、摘要与版本号，主客户端可额外查文件头。只允许本地审查过的清单进入安装。官方元数据、客户端、资源对象和库各按原有来源与摘要校验。 |
| [Prism 组件](https://meta.prismlauncher.org/v1/net.minecraft/index.json) 与[实验索引](https://github.com/PrismLauncher/meta/blob/main/meta/common/mojang-minecraft-experiments.json) | 只取组件清单与按需核对的 JSON，校验 SHA-256。剔除同名官方记录，不能保证不同别名都指向不同文件。 |
| [Fabric](https://meta.fabricmc.net/)、[Quilt](https://meta.quiltmc.org/)、[Legacy Fabric](https://meta.legacyfabric.net/)、[Ornithe](https://meta.ornithemc.net/) | 按游戏版本查加载器。Fabric 另可核对 profile。详见[加载器与运行时](GAME_PROVIDERS.md)。 |
| [Forge Maven](https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml)、[Forge JSON](https://files.minecraftforge.net/net/minecraftforge/forge/maven-metadata.json)、[NeoForge](https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml)、[历史分支](https://maven.neoforged.net/releases/net/neoforged/forge/maven-metadata.xml) | 查完整元数据及推荐标记。二进制安装只接受[已审核的处理步骤](FORGE_V05.md)。 |
| [Mojang Java](https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json)、[Temurin](https://api.adoptium.net/q/swagger-ui/)、[Zulu CA](https://api.azul.com/metadata/v1/zulu/packages/)、[Foojay](https://api.foojay.io/disco/v3.0/)、[Liberica](https://docs.bell-sw.com/liberica-jdk/latest/api/usage/) | 只读可选版本，安装仍用 RedTick 固定摘要的 Windows x64 Temurin 8、17、21、25。校验本机独立 Java，拒绝不匹配和被修改的运行时。 |
| [BMCLAPI](https://bmclapidoc.bangbang93.com/) | 「设置 → 下载与网络」本次会话自愿开启，官方失败后仅请求严格匹配索引的 assets 对象。拒绝跨站分发跳转，不传凭据。不是新的资源条目。 |
| [BetaCraft](https://betacraft.uk/)、[Omniarchive](https://omniarchive.net/faq/)、[LegacyFix](https://github.com/betacraftuk/legacyfix)、[Babric](https://github.com/babric/prism-instance)、[Cleanroom](https://github.com/CleanroomMC/Cleanroom)、[OptiFine](https://www.optifine.net/copyright) | 提供原站资料入口，不重分发，不自动安装补丁或执行外部安装器。LiteLoader 镜像探测返回跳转，未纳入安装。 |

## 资源平台

「资源 → 多源搜索」输入名称，可先选整合包或数据包，再选平台。请求按来源独立收取。用户粘贴的 Modrinth 链接在本地解析，仓库查询仅发送到 GitHub。未取得作者互链或可信等同证据时，同名项目分列。图形组件和前置模组通过模组页获取，光影包单独管理。

| 来源 | 查询 | 获取、安装与限制 |
| --- | --- | --- |
| [Modrinth API v2](https://docs.modrinth.com/api/) | search、project、version、tag 系列，按上传端及兼容条件筛选。经确认才查 version_files 与 version_files/update。 | 公开客户端文件、依赖计划、可选项、更新与回退。按响应头限流，详见[Modrinth 说明](MODRINTH_API.md)。 |
| [FTB 政策](https://www.feed-the-beast.com/blog/p/ftb-api) | api.feed-the-beast.com/v1/modpacks/public/modpack 下的 all、search/100、项目及版本。使用自己的 User-Agent。每页最多 4 个项目，关键词首批最多 100 项。 | 读取公开项目、版本与目标、文件大小、可选标记和 SHA-1，排除仅服务端条目。作者分发许可与脚本未逐项审定，清单只读。 |
| [ATLauncher 公共 V1](https://wiki.atlauncher.com/api-docs/v1/public/packs/) | packs/full/public，二次限定 public，内存缓存 5 分钟，本机按名称筛选。 | 查看项目和公开版本，不自动执行安装脚本。 |
| [Technic Solder](https://docs.solder.io/api/) | 固定访问 [Technic 公开实例](https://solder.technicpack.net/api/modpack?include=full)，按公开项目及构建二次核对。识别平台安装链接及项目链接。 | 只读版本、推荐项、Minecraft 要求、文件与大小。没有把弱校验或第三方文件地址用作安装依据。 |
| [Smithed v2](https://docs.smithed.dev/api/routes/) | packs、packs/{id}、versions 及 download。显示支持版本、配套资源和依赖。 | 明确兼容、无其他依赖且不要求配套资源包的公开数据包才可下载预览。32 MiB 压缩上限。来源没有独立摘要，检查 ZIP 和 pack.mcmeta 后在内存中计算 SHA-512。确认票据五分钟有效且只能用一次。保存到对应实例的数据包库，应用时另建世界副本。 |
| [GitHub Releases](https://docs.github.com/en/rest/releases/releases) | 输入作者/仓库或公开项目链接，查公开发行版本与上传文件，可查看[本项目发行记录](https://github.com/bamboss1/RedTick-Launcher/releases)。 | 逐页比较可解析的正式版本号。发行说明、文件摘要和许可互相独立，未核验签名时不自动下载或执行更新。 |
| [CurseForge](https://docs.curseforge.com/rest-api/) | gameId 432，类别、搜索、项目、文件、下载许可和指纹接口模型。 | [授权与 CDN 边界](CURSEFORGE.md)。默认拒绝请求。无授权不请求密钥、猜测地址或缓存平台文件。 |
| [packwiz](https://packwiz.infra.link/reference/pack-format/pack-toml/) | 本地 pack.toml、[index.toml](https://packwiz.infra.link/reference/pack-format/index-toml/) 与[资源元数据](https://packwiz.infra.link/reference/pack-format/mod-toml/)。 | 1.1.0 子集，选中文件后校验引用链，索引最多 256 项，限制文件路径与文本配置，联网核对 Modrinth 文件，复用整合包计划。更新须重新选择新版清单并创建新实例。 |

## 账号与手动发现

- [账号实现](AUTH_PROVIDERS.md)按 Microsoft、Xbox、Minecraft Services、LittleSkin 和通用 ALI 分离。应用注册、服务许可及个人游戏权益分别核验。未使用其他启动器身份。示例模板见 [环境变量](../.env.example)，程序不会自动加载该文件。
- 皮肤入口包括 [NameMC](https://namemc.com/minecraft-skins/)、[Planet Minecraft](https://www.planetminecraft.com/skins/) 和 [LittleSkin](https://littleskin.cn/)。用本地 PNG 预览，未访问 Crafatar 或 MC-Heads。
- [地图](https://www.minecraftmaps.com/)、[Planet Minecraft](https://www.planetminecraft.com/projects/)、[Abfielder](https://www.abfielder.com/) 与 [Minecraft Schematics](https://www.minecraft-schematics.com/) 通过浏览器访问。现有本地入口接受符合约束的世界、ZIP、.litematic 等。未实现 Sponge 全格式解析。
- [MC 百科](https://www.mcmod.cn/)和 [CFPA](https://github.com/CFPAOrg/Minecraft-Mod-Language-Package)仅跳转。常用中文关键词采用本地别名。未抓取数据库，未启用 [MCIM](https://www.mcimirror.top/) 镜像或其翻译库。
- 服务器仍由本机按需查询，不向 mcstatus.io、mcsrvstat.us 代查。不接入 PaperMC、Hangar、Spigot 等服务端下载。崩溃诊断保留本地，未上传 mclo.gs。
