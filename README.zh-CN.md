<div align="center">

<img src="app/icons/macos.png" width="112" alt="">

# MSeek

**macOS、Windows、Linux、Android 同一个应用：共用一套 Rust 核心，界面在每个平台都是原生的。**

[English](README.md) · 简体中文

[![Release](https://img.shields.io/github/v/release/ipevel/MSeek?label=release&color=2563eb)](https://github.com/ipevel/MSeek/releases/latest)
[![CI](https://github.com/ipevel/MSeek/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/ipevel/MSeek/actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/ipevel/MSeek/total?color=16a34a)](https://github.com/ipevel/MSeek/releases)
[![License](https://img.shields.io/github/license/ipevel/MSeek?color=64748b)](LICENSE)
<br>
![macOS 26+](https://img.shields.io/badge/macOS-26%2B-6e6e73?logo=apple&logoColor=white)
![Windows 10 1809+](https://img.shields.io/badge/Windows-10%201809%2B-0078d4?logo=windows&logoColor=white)
![Linux GTK 4.14+](https://img.shields.io/badge/Linux-GTK%204.14%2B-f59e0b?logo=linux&logoColor=white)
![Android 8.0+](https://img.shields.io/badge/Android-8.0%2B-3ddc84?logo=android&logoColor=white)
[![Built with NSH](https://img.shields.io/badge/built%20with-NSH-7c3aed)](https://nsh.dev)

<br>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.webp">
  <img src="docs/images/hero-light.webp" width="880" alt="MSeek 在 macOS 和 Android 上以智能模式连接：左侧按地区列出节点，地图点亮每个在用的出口">
</picture>

</div>

## 功能

- **智能、全局、直连三种模式。** 智能模式按当前分流方案（内置默认、自建或订阅自带）的规则分流，多个策略组同时工作，地图会点亮每个在用的出口；全局让所有流量走同一个节点；直连不经过代理。
- **按地区看节点。** 按国家筛选，延迟一目了然；可以自己选节点，也可以交给「自动选择」挑最快的。
- **支持各种订阅。** 用链接、文件或深链导入常见格式的订阅（由 [subconv](https://github.com/openweir/subconv) 解析），也可以登录服务商直接选它的订阅。
- **账号状态一眼看清。** 每个套餐的已用流量和到期时间，以及服务商自己页面的链接。应用里没有任何购买入口。
- **活动。** 实时连接用可排序的表格展示，每条连接都能看详情，还有流量曲线和内核日志。
- **贴合各个平台。** macOS 菜单栏、Windows 通知区域、Linux 托盘，Android 快捷设置开关和分应用代理；浅色和深色；中文和英文。
- **备份与更新。** 可以备份到文件，macOS 上还能备份到 iCloud；Windows、Linux 上的 Google Drive 需要在构建时提供 Google 客户端 ID（见 [packaging](packaging/README.md#desktop-cloud-backup)）。桌面版会按签名的发布包检查更新：Mac 版自己安装，Windows 和 Linux 打开新安装包的下载。

## 下载

到 [Releases](https://github.com/ipevel/MSeek/releases/latest) 下载最新版本。

| 平台 | 系统要求 | 安装包 |
| --- | --- | --- |
| macOS | macOS 26 及以上，Apple 芯片或 Intel | `.dmg`，内含已签名并公证的应用（`.tar.gz` 里是同一个应用，供更新用） |
| Windows | Windows 10 1809 及以上，x64 或 Arm64 | `.msi` 安装程序（`.zip` 里是同一个 MSI，供更新用） |
| Linux | GTK 4.14 及以上和 systemd，x86-64 或 arm64 | `.deb` 或 `.rpm`（`.tar.gz` 里是这两个包和签名的校验和，供更新用） |
| Android | Android 8.0 及以上 | `.apk`（分架构 `arm64-v8a` / `armeabi-v7a` / `x86_64` 或通用包） |

iOS 版另行维护（闭源）。

## 界面一览

<table>
  <tr>
    <th width="50%">Windows</th>
    <th width="50%">Linux（GNOME）</th>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-dark.webp"><img src="docs/images/windows-light.webp" alt="Windows 上的首页"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/linux-dark.webp"><img src="docs/images/linux-light.webp" alt="Linux 上的首页"></picture></td>
  </tr>
  <tr>
    <th>活动 · 连接详情（macOS）</th>
    <th>订阅（macOS）</th>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-activity-dark.webp"><img src="docs/images/macos-activity-light.webp" alt="实时连接和其中一条的详情"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-subscriptions-dark.webp"><img src="docs/images/macos-subscriptions-light.webp" alt="按服务商分组的订阅"></picture></td>
  </tr>
  <tr>
    <th>首页 · 未连接（macOS）</th>
    <th>设置 · 连接（macOS）</th>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-disconnected-dark.webp"><img src="docs/images/macos-disconnected-light.webp" alt="连接前的首页：地图以本机所在地为中心"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-settings-dark.webp"><img src="docs/images/macos-settings-light.webp" alt="连接设置"></picture></td>
  </tr>
  <tr>
    <th colspan="2">菜单栏（macOS）</th>
  </tr>
  <tr>
    <td colspan="2"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-menu-bar-dark.webp"><img src="docs/images/macos-menu-bar-light.webp" alt="「连接」菜单和菜单栏图标的菜单"></picture></td>
  </tr>
  <tr>
    <th colspan="2">Android · 首页、节点、设置</th>
  </tr>
  <tr>
    <td colspan="2" align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/android-dark.webp"><img src="docs/images/android-light.webp" width="720" alt="Android 的三个页面：首页、节点列表和设置"></picture></td>
  </tr>
</table>

## 工作方式

```mermaid
flowchart LR
  ui["原生界面<br>NSH 上的 TSX<br><code>app/</code>"] --> rust["业务层<br>Rust<br><code>crates/</code>"]
  rust -- "control.proto" --> host["宿主层<br>Go<br><code>core/</code>"]
  host --> core["mihomo 内核"]
```

每个平台都用 [NSH](https://nsh.dev) 绘制自己的原生界面（AppKit、Win32 与 Direct2D、GTK 4、Android View），下面共用一套 Rust 业务层。界面和内核之间只通过 `control.proto` 通信。隧道和应用分开运行：macOS 上是系统扩展，Windows 上是系统服务，Linux 上是 systemd 服务，Android 上是 `VpnService`。内核是 [增强版 mihomo](https://github.com/openweir/mihomo)。

<details>
<summary><b>目录结构</b></summary>

| 路径 | 内容 |
| --- | --- |
| `app/ui/` | NSH Elements 缺少的组件，以及 `skins/` 下各平台的样式预设 |
| `app/shared/` | 各平台共用的页面内容和界面状态 |
| `app/macos/`、`app/windows/`、`app/linux/`、`app/android/` | 各平台的导航外壳和布局 |
| `crates/` | Rust 业务层：product、protocol、client、net、store、accounts、profiles、backup、i18n、platform、app、nsh-bindings、ffi；另有测试用的 testkit 和打包用的 xtask |
| `core/` | 包住内核的 Go 宿主层：engine、admission、控制分发、Windows 与 Linux 服务、Apple 扩展和 Android 的入口 |
| `proto/` | `control.proto`，界面和内核之间唯一的控制通道 |
| `apple/` | macOS 系统扩展及其管理库 |
| `android/` | Gradle 宿主应用和 `:vpn` VpnService |
| `packaging/` | macOS 打包与公证、Windows 安装程序、Linux deb/rpm、更新清单 |
| `resources/` | 内置默认路由模板及其版本与出处说明 |
| `docs/` | [架构](docs/architecture.md)、[许可](docs/licensing.md) |

</details>

## 从源码构建

[mise](https://mise.jdx.dev) 会按 `mise.toml` 安装所有固定版本的工具链（Rust、Go、Java、protoc、NSH CLI 和 Android 命令行工具）：

```sh
mise install
cd app/macos               # 或 app/windows、app/linux、app/android
mise exec -- nsh run       # 运行界面，支持热重载
mise exec -- nsh test      # 运行这个应用的测试
```

要真正连接，需要打包好的应用及其系统扩展、系统服务或 `VpnService`；桌面端安装包的构建和签名见 [packaging/README.md](packaging/README.md)，Android 宿主构建与热重载见 [android/README.md](android/README.md)。

## 参与贡献

欢迎外部 PR 修改视图、打包和文档。共享代码（`crates/`、`app/ui/`、`app/shared/`、`core/`、`proto/`）只由维护者修改，详见 [许可](docs/licensing.md)。

## 许可

[GPL-3.0-only](LICENSE)。
