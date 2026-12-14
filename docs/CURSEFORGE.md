# CurseForge 接入与验收边界

2026-12-14，API 申请待审核。可用官方网页。RedTick 尚未获得密钥，未进行真实鉴权、下载或安装测试。

## 授权与网络

- 仅维护者在平台核准后才可为内部验证构建设置 `REDTICK_CURSEFORGE_APPROVED=1`。未获准时直接返回待审核提示，不读取密钥，不请求 API。
- 获准的内部构建只在 Rust 请求阶段从本机环境读取 `CURSEFORGE_API_KEY`。不把密钥放入源码、前端、参数、URL、安装包或日志。未配置、授权被拒和限流分别提示。平台返回 429 或额度耗尽时按 Retry-After 秒数暂停，缺少时暂停一分钟。
- 仅向 `https://api.curseforge.com/v1` 发送包含敏感标记的 `x-api-key` 请求头。禁用代理和跳转，每次请求最长 20 秒，响应上限 12 MiB，不持久化内容。
- 在正式分发前须按[第三方 API 条款](https://support.curseforge.com/support/solutions/articles/9000207405-curseforge-3rd-party-api-terms-and-conditions)与平台确认桌面端密钥方案。开发者密钥不可随应用共享。

## 已建模的请求

依据 [Core REST API](https://docs.curseforge.com/rest-api/) 建立以下七类请求。当前只有搜索连接到资源来源命令。其余为内部适配器及合成响应用例，不作为已上线功能。

| 方法与路径 | 边界 |
| --- | --- |
| GET /categories | 指定 Minecraft 的 gameId 432，从响应提取类别和父分类，未预设分类 ID |
| GET /mods/search | 编码中英文关键词、游戏版本及可选分类，解析项目、作者、分类、分发限制 |
| GET /mods/{modId} | 核对游戏和项目归属 |
| GET /mods/{modId}/files | 每页 50 项，保留依赖关系与版本标签，按平台上限访问前 10,000 条 |
| GET /mods/{modId}/files/{fileId} | 核对游戏、项目及文件，解析指纹、长度和时间 |
| GET /mods/{modId}/files/{fileId}/download-url | 仅判断是否提供 HTTPS 地址，地址不交给前端，不请求 CDN |
| POST /fingerprints/432 | 请求体只接收有界数值列表，检查精确匹配结果是否属于本次请求。当前不会上传用户文件或指纹 |

仅在响应明确禁止分发时标注作者限制，缺少下载地址时提示用户核对官方页面。参见[项目分发设置](https://support.curseforge.com/support/solutions/articles/9000207877-project-distribution-toggle)。后续下载必须按[官方 CDN 鉴权说明](https://blog.curseforge.com/introducing-api-key-authentication-for-curseforge-file-downloads/)单独核对目的主机及请求头，不根据编号拼接文件链接，不将 API 请求头透传到重定向目标。

## 待验证

Rust 测试筛选条件为 `sources::curseforge::tests`。仅覆盖本地请求构造、开关、响应解析和拒绝路径，未验证线上授权、类别展示、翻页完整性、真实指纹匹配、CDN 或手动补齐文件后的整合包续装。通过审核后应先用受控开发环境验证只读元数据，再另行核对下载与分发许可。
