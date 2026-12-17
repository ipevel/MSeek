# Android host

Run from the repository root with the mise tools installed. The SDK needs platform 35,
build tools 35.0.1, platform-tools and NDK 28.2.13676358. The first build needs network access.

```sh
mise exec -- go -C core vet ./...
mise exec -- android/build-core.sh
(cd android && mise exec -- ./gradlew :app:assembleDebug)
mise exec -- adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

`core` is a separate Go module. With a Go workspace including it, `mise exec -- go vet ./core/...`
also works. Gradle runs the native build itself when needed. The standalone script emits
`app/build/core/<abi>/libmseek.so` under this directory and checks every ELF LOAD alignment.
It uses a temporary copy of the pinned mihomo module: skip the Android package manager for
an already supplied descriptor, since an ordinary app cannot read `/data/system/packages.xml`.
Do not use `cmfa`: it would also disable the engine's path sandbox. Neither the module cache
nor the repository's Go module files are patched.

Import a self-contained mihomo YAML profile without external geodata in the app, e.g.

```yaml
rules:
  - MATCH,DIRECT
```

This exercises the TUN without a proxy upstream. Select the imported profile.
Open the phone app and connect, approve Android's VPN dialog, and check DNS and traffic.
Add MSeek from Quick Settings edit mode. Close the UI, disconnect and reconnect from the
tile, then reopen the app. Check revocation in Android VPN settings too. Allow notifications
in Android settings to see revocation alerts on Android 13+.

## NSH

Gradle downloads and verifies the NSH 0.9.0 embedding archive (`nsh.aar` for release,
`nsh-dev.aar` for debug). Gradle keeps the Java classes and resources but replaces the stock
`libnsh.so` with `runtime/` for arm64-v8a, armeabi-v7a and x86_64. `build-runtime.sh` uses the
NDK directly. Keep the NSH revision in `runtime/Cargo.toml` in sync with the archive. The debug library includes NSH's `dev` feature regardless of which bundle is loaded;
release builds compile `runtime/` with the `dist` profile (thin LTO, single codegen unit,
symbol stripping, `--icf=safe`) and omit the unused desktop `editor` feature, while `build-core.sh`
packs Go dynamic relocations (`--pack-dyn-relocs=android`). Release builds also enable R8
shrinking (`proguard-rules.pro`) and omit `bundle.js` and `bundle.js.map` from assets (the
embedded runtime loads `bundle.nshc`).

Build Google Play bundles with `./gradlew :app:bundleRelease` (keeps native libraries uncompressed
for direct 16 KB page-aligned mapping) and direct-download APKs with
`./gradlew -PsplitApks=true :app:assembleRelease` (per-ABI and universal APKs with compressed
native libraries).
Both builds default to `NshView.loadAssetBundle("nsh")`, using the output of
`nsh build app/android/App.tsx --release` in generated assets.
For hot reload, keep the first command running and run the others in a second terminal:

```sh
mise exec -- nsh dev app/android/App.tsx --server-only --host 127.0.0.1 --port 8790
mise exec -- adb reverse tcp:8790 tcp:8790
(cd android && mise exec -- ./gradlew -PnshDev=true :app:installDebug)
```

Relaunch the app. Only this debug option connects to `ws://127.0.0.1:8790/ws`.
Reinstall without `-PnshDev=true` to return to the embedded bundle.

## Boundaries

- Before creating the view the UI process opens the Rust app once under `filesDir`, with
  Android Keystore credentials and the foreign backend, and registers `nsh/base` and
  `mseek`. The tile shares that app. Phone status posts supply notification metadata only.
- Only `:vpn` loads Go. The controller asks the activity for consent before the service
  establishes the TUN. A same-UID Messenger hands off one socket per call; length-prefixed
  protobuf requests and replies travel over the socket rather than in Binder transactions.
  The service serializes calls on a worker and owns the original descriptor until after Go
  detaches. The engine duplicates it. Mihomo's socket hook calls back through JNI to
  `VpnService.protect`; failure rejects the dial. The service does not auto-restart.
- On reconnect the host applies LAN exclusions, per-app proxy rules (`Builder.applyAppPolicy`),
  the include-all stack constraint, loopback mixed port, HTTP proxy compatibility mode
  (API 29+, not with Include All), keep-alive, UDP timeout, UDP port allowlist, direct UDP
  and QUIC blocking rules, and log level; the IPv4/IPv6 stack preference is applied by the
  Rust business layer in the kernel configuration while the TUN keeps dual-stack addresses and
  routes. Rules apply in rule mode. The memory guard uses Android low/critical callbacks to
  flush DNS and, at critical pressure, close connections. Disconnect alerts cover VPN revocation.
- Android lockdown belongs to system settings. Apple-specific exclusions, on-demand rules,
  sleep handling, proxy sharing/chaining, other transport options and mesh settings are not
  implemented here. FD mode pins the fake-IP range.
