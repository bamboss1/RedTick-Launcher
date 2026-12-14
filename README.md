# RedTick Launcher

**0.9.1-alpha.1** · Windows x64 · English / 简体中文 · [中文介绍](#中文介绍)

An independent desktop launcher for Minecraft: Java Edition. RedTick keeps each instance's worlds, mods and settings separate. It brings version selection, resource discovery, local backups and launch diagnostics into one desktop app.

[API review](#api-review) · [Privacy](docs/PRIVACY.md) · [Build from source](#build-from-source) · [Test coverage](docs/TEST_REPORT.md) · [Changelog](docs/CHANGELOG.md)

> This is an Alpha source snapshot. The repository contains launcher code, tests and documentation. It includes no Minecraft client, Java runtime, account credentials or game saves. No stable installer has been released.

## Screenshots

| Light mode | Dark mode |
| --- | --- |
| [![Instance view with the classic Steve preview](docs/screenshots/instance-light.png)](docs/screenshots/instance-light.png) | [![Quick play with a favorite world](docs/screenshots/quick-play-dark.png)](docs/screenshots/quick-play-dark.png) |
| **Instances** — choose a world or server for the selected game version. | **Quick play** — launch a favorite world with its linked instance. |
| [![Resource manager showing Sodium](docs/screenshots/resources-light.png)](docs/screenshots/resources-light.png) | [![About and help in RedTick Launcher 0.9.1-alpha.1](docs/screenshots/about-dark.png)](docs/screenshots/about-dark.png) |
| **Resources** — inspect installed mods and check for updates. | **About & help** — find privacy information, licenses and diagnostics. |

Select any screenshot to view it at full size. The default skin preview uses classic Steve. Changing the local preview does not update a Minecraft account.

## API review

The project uses a Rust backend for downloads, file checks and authentication. The React interface requests operations through Tauri commands. The table describes this snapshot. Access to a provider's public catalog does not imply authorization to distribute its files.

| Service | Intended use and current status | Implementation |
| --- | --- | --- |
| Microsoft, Xbox and Minecraft Services | Microsoft sign-in is **disabled pending approval**. The browser flow uses OAuth authorization code with PKCE. The session code checks Xbox Live, XSTS, Java Edition entitlements and the Minecraft profile. Live sign-in has not been verified. | [Authentication](app/src-tauri/src/auth.rs) · [Account controls](docs/AUTH_PROVIDERS.md) |
| Mojang | Browse official version metadata, prepare supported clients and verify downloaded files. Some historical entries are metadata only. | [Version support](docs/GAME_PROVIDERS.md) |
| Modrinth | Search public projects, review compatible versions and dependencies, then install into an explicitly selected instance. | [API usage](docs/MODRINTH_API.md) · [Requests](app/src-tauri/src/market/transport.rs) |
| CurseForge | **Disabled pending authorization.** The integration has mock tests. Live API and CDN access remain unverified. | [Integration status](docs/CURSEFORGE.md) · [Client](app/src-tauri/src/sources/curseforge.rs) |
| LittleSkin | **Disabled pending provider approval.** External identities do not grant Minecraft ownership. | [Provider code](app/src-tauri/src/auth/external.rs) |
| Other catalogs | Read-only browsing, metadata lookup or limited downloads depending on the provider. | [Provider inventory](docs/API_SOURCES.md) · [Verification results](docs/API_STATUS.md) |

### Privacy and account data

- Sign-in is designed to open the provider's authorization page in the system browser. RedTick does not ask for Microsoft passwords or import credentials from other launchers.
- The Microsoft flow requests `XboxLive.signin` and `offline_access` for Xbox sign-in and session refresh. The public build ships without application credentials. A local profile is not proof of ownership. The local skin gallery does not change an official Minecraft profile.
- Worlds, imported skins, favorites and play history stay on the device. Resource providers receive the requests needed for browsing and downloads. Identifying installed mods by file hash requires confirmation. Diagnostic exports are saved locally.
- See the [privacy notice](docs/PRIVACY.md), [security reporting guide](SECURITY.md) and [configuration template](.env.example). Never put tokens, passwords, private logs or personal worlds in issues.

## Features in this Alpha

- Browse releases and snapshots by version family. Manage selected Fabric, Forge and NeoForge builds and independent Java runtimes.
- Create and clone isolated instances, inspect local mods, preview dependency changes, and restore world backups as separate copies.
- Browse mods, resource packs, shaders, data packs and modpacks. Manage local skins and Litematica schematics.
- Switch between English and Simplified Chinese or between light and dark mode. Display preferences are saved locally.

[Compatibility matrix](docs/COMPATIBILITY_MATRIX.md) · [Architecture](docs/ARCHITECTURE.md) · [Roadmap](docs/ROADMAP.md)

## Build from source

Use Windows x64, PowerShell 7.3+, Node.js 26 with npm, Rust stable MSVC, Visual Studio C++ Build Tools with the Windows SDK, JDK 25 and WebView2. Set `JAVA_HOME` to the JDK directory for this shell. From the repository root, run the frontend checks and compile the desktop application.

```powershell
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$env:REDTICK_JAVAC = Join-Path $env:JAVA_HOME 'bin\javac.exe'
Set-Location app
npm.cmd ci --ignore-scripts
npm.cmd ci --prefix lint --ignore-scripts
npm.cmd run lint
npm.cmd test
npm.cmd run build:release
cargo test --locked --features custom-protocol --manifest-path src-tauri/Cargo.toml -- --test-threads=1
cargo build --release --locked --features custom-protocol --manifest-path src-tauri/Cargo.toml
```

The raw binary expects an isolated launcher directory. For a testable portable layout, see the [packaging guide](docs/RELEASE_GUIDE.md). Keep test runs away from existing game folders. Online integration tests require separate preparation and are skipped by default.

## 中文介绍

RedTick Launcher（红石刻）是一款面向 Windows x64 的独立 Minecraft Java 版启动器。当前公开的是 **0.9.1-alpha.1 源码快照**，包含前后端、依赖锁文件、测试、文档与示例截图。暂未发布正式安装包。

- **启动**　按实例管理游戏版本、Java 和内存。支持快捷游玩、本地皮肤预览和启动诊断。
- **资源**　按系列选择正式版与快照，查看可安装的加载器组合。管理模组、整合包、光影、资源包、数据包与投影。
- **存档**　查看备份历史，恢复时创建独立副本。建议在新建目录中测试。
- **设置**　在「常规」切换语言和明暗主题。界面选项自动保存。
- **授权**　Microsoft 游戏服务、LittleSkin 和 CurseForge 相关受限能力尚未开放。请勿提交账号、验证码、密钥或私人游戏文件。

[查看四张实机截图](#screenshots)　默认角色为原版史蒂夫，皮肤切换仅影响本地预览。

[使用帮助](docs/HELP.md) · [隐私说明](docs/PRIVACY.md) · [接口状态](docs/API_STATUS.md) · [测试报告](docs/TEST_REPORT.md) · [文档目录](docs/INDEX.md)

## Rights and attribution

RedTick Launcher is intended to be available free of charge. The project's original code and artwork remain **all rights reserved** under the existing [copyright notice](LICENSE). Minecraft, Steve and third-party assets shown in the screenshots belong to their respective owners. See the [third-party notices](docs/THIRD_PARTY.md).

RedTick Launcher is an independent project. It is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.
