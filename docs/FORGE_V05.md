# V0.5 独立测试版的 Forge 与 NeoForge

本轮仅支持 Windows x64 的两个客户端组合。游戏版本和加载器必须同时匹配，不能用相似的版本号替代。该适配器不处理服务端、任意安装器、外部实例文件、整合包覆盖文件、模组兼容性判断或账号授权。

| 游戏 | 加载器 | 独立运行时 | 官方安装器 SHA-256 |
| --- | --- | --- | --- |
| 1.20.1 | Forge 47.4.28 | Temurin 17 | d615397a6b2f1e99d4b454e2db2b4ca2e94be91d5e0243c8c7e023d965db39e7 |
| 1.21.1 | NeoForge 21.1.268 | Temurin 21 | 6e9da1f350ab34b303ebdec2d446389bd176632d84b61f7ba52eb5a80086c8ff |

Forge 根据[官方推荐版本清单](https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json)和[下载页面](https://files.minecraftforge.net/net/minecraftforge/forge/index_1.20.1.html)选定。NeoForge 根据[官方 Maven 清单](https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml)选定。本地核对两个官方安装器与相应的 [Forge SHA-256](https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.28/forge-1.20.1-47.4.28-installer.jar.sha256) 和 [NeoForge SHA-256](https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.268/neoforge-21.1.268-installer.jar.sha256)，随后将两个摘要固定到源码。官方同源散列不能替代独立签名或对上游代码的信任。程序包不分发这些安装器、库、游戏或转换产物。

## 安装和启动

1. 完成原版安装后检查版本兼容性、独立 Java 和启动器拥有的目录。安装前先读取现有生成目录，所有必需目标仍然通过验证时直接复用。
2. 安装器在线下载到独立游戏根目录的 `loader-downloads`。先对完整文件验证大小和内置 SHA-256。只读取 `version.json`、`install_profile.json` 和 `data/client.lzma` 三项，并限制展开长度。不会运行安装器的图形界面和入口，也不扫描其他启动器。
3. 按官方固定清单校验每个依赖的路径、来源、大小和 SHA-1。优先复用已经通过验证的同内容原版库，其他文件按哈希缓存。Mojang 映射文件通过固定原版清单获取，跳过联网映射处理器。
4. 仅运行审核过的客户端工具主类。依次提取映射、合并、拆分、重命名和应用差异补丁。进程使用单独的临时目录、环境变量白名单、1 GiB 堆上限和三核可见上限，单步超时 240 秒。取消时停止本次转换子进程。模组和加载器本质上具有当前用户的执行权限，目录隔离不等同于操作系统沙箱。
5. 由处理器生成的 extra、slim、srg、patched 四份文件分别与源码内的 SHA-256 和大小比较。Forge 安装器中提供的三个 SHA-1 也在初次建档时独立人工比对。NeoForge 的四个输出摘要来自本机独立的两次同输入构建，不将其称为上游签名。不同 Java、时区、压缩实现等如导致结果变化，保持拒绝发布该代，需重新查证。
6. 在 `fg/随机编号/l` 内复制校验过的 Maven 命名文件，避免哈希文件名破坏模块解析。构建完整后才原子替换 `fg/forge` 或 `fg/neo` 中的编号。旧代不会在安装失败后被覆盖或递归删除。正常退出处理流程时仅清理此次工作目录内明确列出的临时文件，强制断电、磁盘占用等情况仍可能残留未引用的目录。不要把 `fg`、`loader-downloads` 当作普通网页缓存清理。
7. 启动时重新验证主类、版本、运行库、生成物和模块参数。两套组合都使用 `cpw.mods.bootstraplauncher.BootstrapLauncher`。Quick Play 未单独确认时不允许直达。长路径可能受 Windows 命令行上限影响，请优先选择较短的本地独立路径。

## 传输与测试

首次直接连接上游 Maven 仓库在本机出现超时。Windows 端仅对上述两个固定 Maven 主机的无参数 JAR/ZIP 请求启用 [WinHTTP 系统代理选择](https://learn.microsoft.com/en-us/windows/win32/api/winhttp/nf-winhttp-winhttpopen)，不放宽证书验证，关闭[自动认证、Cookie 和跳转](https://learn.microsoft.com/en-us/windows/win32/winhttp/option-flags)。仅接受 HTTP 200 与固定长度、固定摘要，校验完成后再提交。独立 JRE 下载复用同一传输封装的限定路径接口，最终主机仅限 release-assets.githubusercontent.com，不将临时签名查询参数写入日志。

- `forge::tests::live_installers` 在独立空目录使用程序实际网络代码下载并解析两个安装器。切换传输后成功，分别为 8,859,760 和 6,992,416 字节，合计 29.18 秒。仅代表本机当次网络。
- `forge::tests::isolated_forge_dry_runs` 依赖人工准备且独立校验的 `.tools/tmp/forge05` 测试夹具，其中 `forge` 和 `neo` 各包含对应版本清单、原版哈希 JAR，`java17` 和 `java21` 为解压后的固定 JRE。先前通过独立下载和校验准备加载器依赖后，两套均完成 Rust 原生安装，Java `--dry-run` 退出码均为 0。分别读取 93 和 106 个库。首次调试版安装加校验和 Java 主类预演分别为 61,776 和 82,082 毫秒。二次独立测试也通过。
- 更换联网实现后，保留已验证的独立 JRE 和原版，改用全新的加载器下载与生成目录。Rust 逐套从官方下载缺失文件、运行转换、核对输出、生成启动参数及执行 Java 主类预演。两个组合的退出码均为 0，完整测试耗时 216.26 秒。下表用时从独立 Java 树校验之后起算，包含网络、转换、运行库检查和 Java 预演。文件大小按生成结果统计，未包含已有原版及 JRE。

| 组合 | 加载器下载缓存 | 本代运行文件 | 调试版用时 | 工作目录 |
| --- | --- | --- | --- | --- |
| Forge | 64 个，32,395,580 字节 | 103 个，138,897,508 字节 | 100,997 毫秒 | 已清理 |
| NeoForge | 60 个，36,264,006 字节 | 112 个，155,743,334 字节 | 106,431 毫秒 | 已清理 |

3 个离线回归测试覆盖组合限制、路径、异常摘要、损坏的活动目录指针、保留未知文件、官方主机和下载边界。额外 2 个联网与安装测试单独运行。以上测试不传入账号，不进主菜单，不创建或加载存档。没有验证实际渲染、模组运行、联机、崩溃恢复或 FPS。不能据此声称所有 Forge 或 NeoForge 版本都可玩。

复测前在 app 下加载项目工具，使用隔离数据逐项运行。

```powershell
cargo test --locked --offline --features custom-protocol --manifest-path src-tauri/Cargo.toml -- forge:: --test-threads=1
cargo test --locked --offline --features custom-protocol --manifest-path src-tauri/Cargo.toml -- forge::tests::live_installers --ignored --nocapture --test-threads=1
cargo test --locked --offline --features custom-protocol --manifest-path src-tauri/Cargo.toml -- forge::tests::isolated_forge_dry_runs --ignored --nocapture --test-threads=1
```

`--offline` 仅约束 Cargo 拉取依赖。明确运行忽略测试后，加载器测试本身仍会访问官方网络。
