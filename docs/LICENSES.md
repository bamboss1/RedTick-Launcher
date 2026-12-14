# 直接依赖许可记录

## 0.9.0-rc.1 本地验收

候选包内的 RedTick Launcher 及自制图标、程序化默认角色仅供本次本地验收，未获准公开分发。没有加入新的生产依赖。已核对 7 个 npm 运行包和 Windows 目标的 227 个 Rust 包，包含 19 个直接 Rust 依赖。检查了 158 份许可文本，生成器报告缺项为零。详见 [第三方声明](THIRD_PARTY.md)。自动清单不代替发布前的人工许可复核。

RedTick Launcher 是独立项目，非 Minecraft 官方产品，未经 Mojang 或 Microsoft 批准或认可。发布前应再次核对 [Minecraft 使用指南](https://www.minecraft.net/en-us/usage-guidelines) 和各依赖的许可义务。下文按版本记录技术参考，PARITY.md 仅在开发仓库中提供。

## 0.6.0-alpha.2 设计参考

感谢龙腾猫跃与社区贡献者公开 [Plain Craft Launcher 源码](https://github.com/Meloong-Git/PCL/tree/baba30dbb64a36e6e737b351e6444c3b6c7696d4)。参照其公开的下载异常分类、Java 选择、资源和客户端整合包处理思路，使用本项目原有架构独立实现。没有引入 PCL 源码、二进制、资源或品牌素材。RedTick Launcher 与 PCL 无隶属或官方合作关系。[上游使用指南](https://github.com/Meloong-Git/PCL/blob/baba30dbb64a36e6e737b351e6444c3b6c7696d4/LICENCE)和开发仓库中的审查范围可供复核。

## V0.6 本机测试版

模组读取直接使用已锁定的 toml 1.2.3+spec-1.1.0，只启用解析、Serde 和标准库功能。许可为 MIT 或 Apache-2.0。Windows Rust 普通依赖仍为 227 项，其中直接依赖 19 项。更新并校验了[第三方清单](THIRD_PARTY.md)。无新增 npm 生产依赖。第三方项目、图标、截图和整合包不随程序分发。

## V0.5 独立测试版

本包未捆绑游戏、Java、Forge、NeoForge、Fabric 映射、第三方模组或账号。运行时由用户确认安装，从各自的官方来源按固定构建下载，保留相应许可文件。来源记录见 [Temurin](https://adoptium.net/temurin/)、[Fabric](https://fabricmc.net/)、[Forge 项目](https://github.com/MinecraftForge/MinecraftForge)、[NeoForge 项目](https://github.com/neoforged/NeoForge)、[Apache Log4j](https://logging.apache.org/log4j/2.x/) 和 [Minecraft](https://www.minecraft.net/eula)。第三方程序与资源仍受各自许可约束。公开分发前仍需复核 WebView2 静态加载器等已有事项。

本次扩展已有 windows-sys 的字符编码与 WinHTTP 功能，没有新增 npm 或 Cargo 包。自动清单复核见 THIRD_PARTY.md。

当前默认预览使用原版史蒂夫（app/src/steve.png），与 README 的实机截图一致。Minecraft 相关角色及纹理的权利归原权利人，项目版权声明不适用于这些素材。历史截图可能展示早期测试用的程序化角色。依赖明细见 [第三方声明](THIRD_PARTY.md)。安装器由 NSIS 生成，程序依赖 WebView2 Runtime。没有打包 Java、Minecraft、第三方模组或开发工具。

0.4.0-preview.1 新增 png 0.18.1 和 time 0.3.55。两者本机 Cargo.toml 均标注 MIT OR Apache-2.0。红色方块、空列表插画及默认皮肤预览由本项目绘制。未引入 PCL 源码或品牌资产，参考范围见 开发仓库中的功能对照。远程资源的封面和介绍由用户浏览时按需获取，逐项遵守原项目许可，不随程序分发。

此前新增 zip 9.9.0，许可为 MIT。新增 flate2 1.1.11、base64 0.23.1、getrandom 0.4.4、url 2.5.9，可按 MIT 或 Apache-2.0 使用。版本与许可经本机 crate 元数据核对。构建期使用独立 Temurin JDK 25.0.5.1+2。只嵌入本项目自行编写的 RedTickBootstrap.class，不包含 JDK、JRE、Minecraft 客户端或第三方模组。开发机器上的独立工具和下载缓存不随 Git 分发。

前端依赖的版本与许可见 app/package-lock.json。Rust 版本见 app/src-tauri/Cargo.lock，许可依据本机下载的 crate 元数据。

- Tauri、tauri-build、@tauri-apps/api、@tauri-apps/cli、serde 和 serde_json 可按 MIT 或 Apache-2.0 使用。
- rfd、React、React DOM、@types/react、@types/react-dom 和 Vite 采用 MIT。
- TypeScript 采用 Apache-2.0。lucide-react 采用 ISC，含源自 Feather 的 MIT 图标，分发时保留相应许可与版权声明。
- 历史版本像素风景和字母图标由本项目绘制。未使用游戏贴图及其他启动器源码。
- sha2 0.11.3、windows-core 0.62.2、windows-sys 0.61.2 采用 MIT 或 Apache-2.0。webview2-com 0.39.1 采用 MIT。
- 本地独立检查使用 Temurin 25.0.5.1+2 和 Mojang 官方原版 26.2 客户端及其依赖。Java 法律声明保留在运行时 legal 目录。以上测试文件均未提交，不随启动器分发。
- ureq 3.6.0、sha1 0.11.0 采用 MIT 或 Apache-2.0。rustls 0.23.49 采用 Apache-2.0、ISC 或 MIT。
- 资源文件仅从 Mojang 官方源获取。Fabric 文件来源为 Fabric Meta 与 Fabric Maven。模组清单锁定 Modrinth 对应版本的 CDN 链接、大小和校验值，文件不提交到 Git。各项目沿用原许可，公开分发前需单独核查。

| 项目 | 收录版本 |
| --- | --- |
| [Sodium](https://modrinth.com/mod/sodium/version/ptevCkYt) | mc26.2-0.9.4-fabric |
| [Lithium](https://modrinth.com/mod/lithium/version/f7vZ0VWU) | mc26.2-0.25.3-fabric |
| [FerriteCore](https://modrinth.com/mod/ferrite-core/version/d5ddUdiB) | 9.0.0-fabric |
| [Dynamic FPS](https://modrinth.com/mod/dynamic-fps/version/Sv2umZQf) | 3.11.11 |
| [Entity Culling](https://modrinth.com/mod/entityculling/version/Ninn8CgH) | 1.12.3 |
| [ImmediatelyFast](https://modrinth.com/mod/immediatelyfast/version/pMWERcSu) | 1.16.5+26.2-fabric |
| [Fabric API](https://modrinth.com/mod/fabric-api/version/DObWGuFb) | 0.161.2+26.2 |

正式分发前需复核所有直接和传递依赖、归集完整许可文本和署名，并审查品牌使用。
