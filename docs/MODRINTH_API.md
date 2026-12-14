# Modrinth 资源查询与指纹识别

2026-12-14，RedTick Launcher 0.9.0-rc.2。使用 [Modrinth 公开 API v2](https://docs.modrinth.com/api/)，无需账号、密钥或 OAuth。仅查阅公开信息，下载仍需在 RedTick 确认安装清单。

## 操作

- 在「资源」选择模组、整合包、资源包、光影包或数据包。搜索支持项目名称、关键词、分类、游戏版本、加载器和排序，模组还可筛选仅客户端、双端、仅服务端。服务端条目供查看，不安装到客户端。
- 点进详情，先按筛选条件定位兼容正式版。点击「查看其他版本」放开版本和加载器限制，数据包保留对应类型。一次渲染最多 60 行，用箭头翻页。版本链接定位到指定 ID，缺失时请手选。归档、测试版及缺少可校验主文件的记录只读。超出大小限制、未公开、缺少文件、非 ZIP 数据包等记录可能不提供或不能安装。
- 在「资源管理 → 模组」展开一行或勾选多行，点「识别来源」。只在确认后查询所选文件。可查看原版本及推荐的更新，在详情重新预览依赖和安装清单。若识别到本地手动安装的模组，请先核对并停用同名旧文件。RedTick 不擅自接管、删除或覆盖旧文件。托管模组仍可通过更新历史和已停用的旧版本回退。
- 识别仅针对 RedTick 当前管理实例中已启用或已停用的模组，每次最多 16 项、单文件最多 128 MiB、合计最多 512 MiB。暂不涵盖内置优化清单、资源包、光影或其他目录。未识别可能源于非公开版本、重新打包、来源不同等，不能据此推断安全性或文件损坏。

## 查询与安全边界

| 请求 | 用途与校验 |
| --- | --- |
| `GET /search`、`/tag/category`、`/tag/loader`、`/tag/game_version`、`/tag/project_type` | 每页 12 个候选。按 API 标签构造筛选，收到结果后复核资源类型及运行端。候选总数来自平台，客户端过滤可能令某页不足 12 项。项目类型目录获取失败时保留已支持的分类。 |
| `GET /project/{id}`、`/project/{id}/members`、[项目历史](https://docs.modrinth.com/api/operations/getprojectversions/)、`/version/{id}`、`/projects` | 校验项目、公开状态、版本归属，按需读取作者、许可、变更及依赖名称。历史请求排除变更日志，移除原有 240 项截断。依赖和下载候选安装前再次检查。 |
| [POST /version_files](https://docs.modrinth.com/api/operations/versionsfromhashes/) | Rust 按实例锁和行标识重新枚举文件，拒绝链接、状态变化、异常大小及已知摘要不符。指纹相同的请求去重。按 SHA-512、大小、JAR 后缀、公开版本、项目归属核实结果。 |
| [POST /version_files/update](https://docs.modrinth.com/api/operations/getlatestversionsfromhashes/) | 查询相同游戏版本、加载器和正式发布渠道。只推荐更晚发布、不同摘要且通过项目及客户端下载校验的模组。查询失败仍保留已核实的来源，并提示未完成更新查询。 |

识别时发给 Modrinth 的业务数据限文件 SHA-512、相应的公开项目 ID、游戏版本、加载器、查询算法及渠道。指纹可能透露具体模组。网络服务照常可见连接 IP 与程序标识。文件内容、文件名、本地路径和玩家信息不会作为识别参数发送。无后台批量上传，不借用其他启动器缓存或授权。平台公开收录的插件和服务器条目不作为本地客户端模组安装。

实现见 [请求层](../app/src-tauri/src/market/transport.rs)、[历史与筛选](../app/src-tauri/src/market/browse.rs)、[识别](../app/src-tauri/src/market/manage/hashes.rs)。请求层指定 RedTick 名称、版本和项目地址，进程内初始预算每分钟 300 次，按剩余额度和重置时间收紧，遇 429 按重置时间及 Retry-After 秒数暂停。普通 JSON 上限 4 MiB，省略日志的项目版本列表上限 16 MiB。时间窗仅供本机控制请求，多个进程、共享出口及平台策略变化仍可能触发限流。

## 复核记录

- 2026-12-14 直接查询生产端公开目录，返回 7 种类型。Fabric API 项目 `P7dR8mSH` 在未限制版本时返回 1,251 条，其中正式版 636、Beta 611、Alpha 4。数字反映当次请求，不用作固定通过条件。
- 使用 Dynamic FPS 公开版本 `pC2JjFw1` 的官方 SHA-512 查询，映射到项目 `LQ3K71Q1`。26.2、Fabric、正式版筛选返回更新 `Sv2umZQf`。没有提交用户目录或真实用户模组指纹。
- Rust 联网专项 `market::browse::tests::live_full_history`、`market::manage::hashes::tests::public_hash_roundtrip` 均通过。前端独立运行 `market.test.mjs`、`mod-reports.test.mjs`、`modrinth-api.test.mjs` 合计 18 项通过，包括模拟 1,251 条翻页及只读版本保护。测试未据此认定任何第三方模组可在游戏中正常运行。
- 在 app 目录运行 `node tests/layout.mjs --modrinth --portable`，独立 Edge 1000×640、100% 缩放通过。生产 React、模拟 IPC。勾选两个模组，取消时无查询，确认后模拟断网并重试。核对 IPC 仅携带实例编号和两条行标识、未匹配提示、指定版本定位、只读 Beta、前后翻页、兼容更新定位及没有意外安装。真实网络与 UI 分开验证，未使用个人文件。
