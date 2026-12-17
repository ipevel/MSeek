<div align="center">

<img src="app/icons/macos.png" width="112" alt="">

# MSeek

**One app for macOS, Windows, Linux and Android: a shared Rust core, with each platform's own native UI.**

English · [简体中文](README.zh-CN.md)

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
  <img src="docs/images/hero-light.webp" width="880" alt="MSeek on macOS and Android, connected in smart mode: the node list by region on the left and a map lighting up every exit in use">
</picture>

</div>

## Features

- **Smart, Global or Direct.** Smart mode routes by the active routing plan (built-in, custom or from a subscription) through several policy groups at once, and the map lights up every exit in use. Global sends everything through one node; Direct bypasses the proxy.
- **Nodes by region.** Filter by country, read latency at a glance, pick a node yourself or let Auto choose the fastest.
- **Any subscription.** Import from a link, a file or a deep link in any common format, read by [subconv](https://github.com/openweir/subconv), or sign in to your provider and choose its subscriptions.
- **Your account at a glance.** Usage and expiry for each plan, and links to your provider's own pages. There is nothing to buy in the app.
- **Activity.** Live connections in a sortable table with the details of each, the throughput graph and the core's log.
- **At home on each platform.** The macOS menu bar, the Windows notification area, the Linux tray, the Android Quick Settings tile and per-app proxy; light and dark; English and Chinese.
- **Backups and updates.** Back up to a file, or to iCloud on macOS; Google Drive on Windows and Linux needs a Google client ID in the build ([packaging](packaging/README.md#desktop-cloud-backup)). The desktop apps check signed releases for updates: the Mac app installs them itself, Windows and Linux open the new package's download.

## Download

Get the newest version from [Releases](https://github.com/ipevel/MSeek/releases/latest).

| Platform | Requires | Package |
| --- | --- | --- |
| macOS | macOS 26 or later, Apple silicon or Intel | `.dmg` with the signed, notarized app (the `.tar.gz` holds the same app, for updates) |
| Windows | Windows 10 1809 or later, x64 or Arm64 | `.msi` installer (the `.zip` holds the same MSI, for updates) |
| Linux | GTK 4.14 or later and systemd, x86-64 or arm64 | `.deb` or `.rpm` (the `.tar.gz` holds both with signed checksums, for updates) |
| Android | Android 8.0 or later | `.apk` (per-ABI `arm64-v8a` / `armeabi-v7a` / `x86_64`, or universal) |

The iOS app is maintained separately (closed source).

## A look around

<table>
  <tr>
    <th width="50%">Windows</th>
    <th width="50%">Linux (GNOME)</th>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/windows-dark.webp"><img src="docs/images/windows-light.webp" alt="The home page on Windows"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/linux-dark.webp"><img src="docs/images/linux-light.webp" alt="The home page on Linux"></picture></td>
  </tr>
  <tr>
    <th>Activity · connection details (macOS)</th>
    <th>Subscriptions (macOS)</th>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-activity-dark.webp"><img src="docs/images/macos-activity-light.webp" alt="Live connections with the details of one"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-subscriptions-dark.webp"><img src="docs/images/macos-subscriptions-light.webp" alt="Subscriptions grouped by provider"></picture></td>
  </tr>
  <tr>
    <th>Home · not connected (macOS)</th>
    <th>Settings · connection (macOS)</th>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-disconnected-dark.webp"><img src="docs/images/macos-disconnected-light.webp" alt="The home page before connecting: the map centred on where you are"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-settings-dark.webp"><img src="docs/images/macos-settings-light.webp" alt="Connection settings"></picture></td>
  </tr>
  <tr>
    <th colspan="2">Menu bar (macOS)</th>
  </tr>
  <tr>
    <td colspan="2"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/macos-menu-bar-dark.webp"><img src="docs/images/macos-menu-bar-light.webp" alt="The Connection menu and the menu bar icon's menu"></picture></td>
  </tr>
  <tr>
    <th colspan="2">Android · home, nodes, settings</th>
  </tr>
  <tr>
    <td colspan="2" align="center"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/android-dark.webp"><img src="docs/images/android-light.webp" width="720" alt="Three Android screens: home, the node list and settings"></picture></td>
  </tr>
</table>

## How it works

```mermaid
flowchart LR
  ui["Native UI<br>TSX on NSH<br><code>app/</code>"] --> rust["Business layer<br>Rust<br><code>crates/</code>"]
  rust -- "control.proto" --> host["Host<br>Go<br><code>core/</code>"]
  host --> core["mihomo core"]
```

Every platform draws its own UI with [NSH](https://nsh.dev) (AppKit, Win32 and Direct2D, GTK 4, Android views) on one Rust business layer. The UI talks to the core only through `control.proto`. The tunnel runs apart from the app: in a system extension on macOS, a Windows service, a systemd service on Linux and a `VpnService` on Android. The core is the [enhanced mihomo](https://github.com/openweir/mihomo).

<details>
<summary><b>Repository layout</b></summary>

| Path | Contents |
| --- | --- |
| `app/ui/` | Components NSH Elements lacks, plus per-platform style presets in `skins/` |
| `app/shared/` | Page content and UI state shared by every platform |
| `app/macos/`, `app/windows/`, `app/linux/`, `app/android/` | Each platform's navigation shell and layout |
| `crates/` | Rust business layer: product, protocol, client, net, store, accounts, profiles, backup, i18n, platform, app, nsh-bindings, ffi; testkit for tests and the xtask packager |
| `core/` | Go host layer around the core: engine, admission, control dispatcher, Windows and Linux services, the Apple extension and Android entry points |
| `proto/` | `control.proto`, the only control channel between the UI and the core |
| `apple/` | macOS system extension and its manager |
| `android/` | Gradle host app and the `:vpn` VpnService |
| `packaging/` | macOS bundle and notarization, Windows installer, Linux deb/rpm, updater manifest |
| `resources/` | Bundled default routing template and attribution |
| `docs/` | [Architecture](docs/architecture.md), [licensing](docs/licensing.md) |

</details>

## Build from source

[mise](https://mise.jdx.dev) installs every pinned toolchain (Rust, Go, Java, protoc, the NSH CLI and the Android command-line tools) from `mise.toml`:

```sh
mise install
cd app/macos               # or app/windows, app/linux, app/android
mise exec -- nsh run       # the UI with hot reload
mise exec -- nsh test      # the app's tests
```

Connecting needs the packaged app with its system extension, service or `VpnService`; see [packaging/README.md](packaging/README.md) for desktop packages and [android/README.md](android/README.md) for building and running the Android host.

## Contributing

Outside pull requests are welcome for views, packaging and documentation. The shared code (`crates/`, `app/ui/`, `app/shared/`, `core/`, `proto/`) is changed by the maintainers only; see [licensing](docs/licensing.md).

## License

[GPL-3.0-only](LICENSE).
