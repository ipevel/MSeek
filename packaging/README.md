# Desktop packages

Run from the repository root. Install the pinned Rust, Go and NSH CLI with
`mise install rust go github:longbridge/nsh`. Activate mise in your shell or
prefix commands with `mise exec --`. Install only the extra tools needed for
the target:

- macOS: install full Xcode with the macOS 26 SDK or newer from the App Store,
  open it to finish setup and select its Command Line Tools in Settings →
  Locations. macOS provides `codesign`, `sips`, `ditto`, `hdiutil` and `tar`; check Xcode
  with `xcrun --find notarytool` and `xcrun --find stapler`.
- Linux: `mise install nfpm@2.49.2`, then prefix the package command with
  `mise exec nfpm@2.49.2 --`. Install `libgtk-4-dev`, `libwebkitgtk-6.0-dev`,
  `libsqlite3-dev`, `tar` and `gzip` (or your distribution's equivalent packages),
  and OpenSSL 3 for release signing.
- Windows: install static SQLite via vcpkg
  (`vcpkg install sqlite3:x64-windows-static` or `sqlite3:arm64-windows-static`)
  and set `VCPKG_ROOT`; install the .NET SDK, then run
  `dotnet tool install --global wix --version "5.*"` and check `wix --version`.
  `--prepare` needs neither .NET nor WiX. For releases install Microsoft’s
  `ArtifactSigningClientTools.msi` bundle and put its `signtool.exe` on PATH.

Use an NSH distribution containing the target runner. For cross-staging, place
the matching release's `runtime/linux/nsh-linux-app` or `runtime/windows/nsh-windows-app.exe`
alongside the CLI's `bin/` directory. `--arch` selects the Go architecture and
checks the runner; it does not translate a prebuilt runner. Prefer native release
builders, especially for Windows Explorer icon and version resources.

```sh
cargo xtask package --target macos --dry-run
cargo xtask package --target macos --sign adhoc
cargo xtask package --target windows --arch amd64 --prepare
cargo xtask package --target windows --arch amd64
mise exec nfpm@2.49.2 -- cargo xtask package --target linux --arch amd64
```

To run the packet tunnel on your own Mac before a Developer ID build exists, sign
for development. The system extension activates only from `/Applications`, after
you allow it in System Settings → General → Login Items & Extensions:

```sh
DEVELOPMENT_IDENTITY="<SHA-1 or name of your Apple Development identity>" \
APPLE_TEAM_ID=<team> \
APP_PROFILE=<macOS development profile for org.mseek.mac> \
TUNNEL_PROFILE=<macOS development profile for org.mseek.mac.tunnel.systemextension> \
cargo xtask package --target macos --sign development
```

Development profiles grant the Network Extension types without the
`-systemextension` suffix and CloudKit's development environment; the packager
writes the entitlements accordingly. Developer ID builds keep both as they are.

Outputs are in `target/desktop/<target>/<mode>/<x64|arm64>/`. Dry runs build
real unsigned packages (the default). `--arch` defaults to the host CPU.
`--prepare` stops before WiX with `MSeek.wxs` and
`payload/`, not an MSI or update. The service builds use `with_gvisor`, not
the optional Naive/Cronet runtime. Sources are staged; NSH's preliminary
archives and installer scripts are not the distribution artifacts.

## Releasing

Keep `main` as the default branch; daily work and PRs go to `develop`. Protect `main`
and release tags, restrict pushes to trusted maintainers, and allow the Actions
`GITHUB_TOKEN` to write contents and create `v*` tags and releases. Merge `develop` into `main` to release.

CI runs on pushes to `develop` and PRs into `develop` or `main`. Changes confined to Markdown,
`docs/` and root `LICENSE*` files skip automatic CI. New PR runs cancel older runs for the same PR;
branch push runs are not cancelled so the release gate can wait on a specific commit. CI can also
run manually.

A push to `main` or a manual release starts the release workflow. With Actions read access,
`GITHUB_TOKEN` looks up the latest push run of `ci.yml` for the exact SHA on any branch.
A successful run clears the gate immediately. Pending runs are polled every 30 seconds for up
to three hours. Failure or timeout blocks tagging. If the run was cancelled or no run exists (for example,
a docs-only tip or a new merge commit), the release calls CI and requires it to pass.

This repository versions independently
of iOS; releases started at `v1.0.0`.

Use English Conventional Commit subjects and breaking-change descriptions
(including squash titles): notes group them without translating them. `feat`
bumps minor, `fix` and `perf` bump patch, and `!` or a `BREAKING CHANGE:`
footer bumps major. Other commits alone do not release. Before tagging, the
release job runs `.github/release-preflight.sh`: every secret and variable
below must be present and usable (certificates open and are current, profiles
match their App IDs and the certificate, private keys match the public keys the
apps trust, the App Store Connect and Azure credentials sign in, the Android
keystore opens), or nothing is tagged or built. Anything that expires within 30
days is a warning. CI then installs semantic-release temporarily and publishes
the tag and English notes first. Without a new version, builds skip.

Each builder checks out the tag and runs `cargo xtask set-version 1.2.3`
(substituting the release version). Never commit these edits. It stamps both
Cargo manifests and locks, all four NSH manifests and Android Gradle. NSH
`build` and Android `versionCode` use `major * 1000000 + minor * 1000 + patch`.
Three digits per lower component prevent collisions across rollovers. Only
canonical nonzero stable versions are accepted; major and minor are limited
to 255 for MSI, patch to 999, keeping codes below Android's limit.

Native arm64 and x64 runners attach notarized macOS `.dmg` installers and app archives,
signed Windows MSIs and ZIPs, and Linux deb/rpm files and signed-checksum tarballs.
Android attaches signed per-ABI (`arm64-v8a`, `armeabi-v7a`, `x86_64`) and universal APKs plus an AAB. Only after all builds succeed
does CI download the six desktop archives from that release, sign the combined
feed and attach the signature followed by `latest.json`. For build or upload
failures, correct runner or credential settings and choose **Re-run failed jobs**
on the original run. Do not retag or rerun the versioning job. A source fix
requires a new releasable commit because retries build the same tag.

### One-time repository settings

In Settings → Secrets and variables → Actions, add these **secrets** (`.env.example` at the
repository root lists every secret and variable in one place). Use raw
file contents unless marked base64; never include surrounding shell quotes.

- `NSH_UPDATE_SECRET`: the `.secret` generated by `nsh keygen`.
- `MACOS_CERTIFICATE_P12` (base64, including private key), `MACOS_CERTIFICATE_PASSWORD`,
  `APP_PROFILE` and `TUNNEL_PROFILE` (both base64 Developer ID profiles; see macOS below).
- `ASC_KEY_P8` (raw App Store Connect API key), `ASC_KEY_ID`, `ASC_ISSUER_ID`
  for notarization. CI creates a temporary keychain and notary profile.
- `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_CLIENT_SECRET` for a service
  principal granted the Artifact Signing Certificate Profile Signer role on the profile.
- `LINUX_UPDATE_PRIVATE_KEY`: Ed25519 private PEM, separate from NSH.
- `ANDROID_KEYSTORE` (base64), `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`,
  `ANDROID_KEY_PASSWORD`. Back up the keystore and reuse it for upgrades.

Add these **variables**:

- `NSH_UPDATE_PUBLIC_KEY`: matching `.pub` contents.
- `DEVELOPER_ID`, `APPLE_TEAM_ID`: imported signing identity and profile team.
- `AZURE_SIGNING_METADATA`: JSON object with `Endpoint`, `CodeSigningAccountName`
  and `CertificateProfileName`. CI supplies the metadata file and signing DLL paths.
- `WINDOWS_SIGNER`, `WINDOWS_SIGNER_EKU`: signer display name and unique profile
  EKU injected into the service at link time.
- `MSEEK_LINUX_UPDATE_KEY`: base64 of the matching 32 raw public bytes.

## Release inputs

Use `--sign release` instead of `--dry-run`. Set `NSH_UPDATE_PUBLIC_KEY` to the
contents of the `.pub` from `nsh keygen`. Only for `update-manifest --sign release`,
set `NSH_UPDATE_SECRET` to the absolute path of its `.secret`. Keep keys, credentials and profiles outside the checkout.
Missing release inputs fail the build; other modes never submit or sign with
production identities. Use `cargo xtask set-version` in a disposable checkout
before packaging manually.

### macOS

Build natively. Release builds always notarize; pass the keychain profile with
`cargo xtask package --target macos --sign release --notarize "$NOTARY_PROFILE"`
or omit `--notarize` to read `NOTARY_PROFILE` from the environment. A static Go
XCFramework slice is linked into the Swift `apple/Tunnel` executable, not
shipped as a second runtime. The xtask embeds the system extension under
`Contents/Library/SystemExtensions` and `apple/Manager` as
`Contents/Frameworks/MSeekManager.dylib` (without it the app finds no
service), signs both before the host with hardened runtime and timestamps,
submits a ZIP with `notarytool submit` and waits on the submission ID (a
network error retries the wait; a rejection prints the notary log), then
staples and validates the app before archiving. The `.tar.gz` of the app is the update archive
the feed points to; the installer is `MSeek-<version>-macos-<arm64|x64>.dmg`, the same app beside
an `/Applications` link to drag it onto, signed with the Developer ID, notarized and stapled in
turn. Unsigned and ad-hoc builds test packaging, not OS approval (ad-hoc signs the image too).

- `DEVELOPER_ID`: Developer ID Application identity in the build keychain.
- `APPLE_TEAM_ID`, `APP_PROFILE`, `TUNNEL_PROFILE`: team ID and absolute paths
  to Developer ID profiles for `org.mseek.mac` and `org.mseek.mac.tunnel.systemextension`, respectively.
  Enable Network Extensions (`packet-tunnel-provider-systemextension`) on both.
  The app and its extension share the App Group `TEAMID.org.mseek.mac` (the
  extension's `NEMachServiceName` is `TEAMID.org.mseek.mac.tunnel`): a
  team-prefixed group needs no registration, whereas a `group.` one must be in
  the profile or macOS refuses to run the extension. On the host enable
  System Extension installation, Keychain Sharing (`TEAMID.org.mseek.mac`)
  and iCloud/CloudKit with the existing production container `iCloud.org.mseek.app`.
  Replace the base64 `APP_PROFILE` and `TUNNEL_PROFILE` release secrets.
- `NOTARY_PROFILE`: name of a keychain profile provisioned by CI with
  `xcrun notarytool store-credentials` using its secret environment inputs.

MSeek for Mac stores data in `~/Library/Application Support/org.mseek.mac`
without migration. The App Store's Designed for iPad version of MSeek can
coexist on Apple silicon Macs. Both list each other's iCloud snapshots and register
`mseek`, `clash`, `mihomo` and `clashmeta`; macOS chooses which app opens a link.

Check the release with `codesign --verify --deep --strict "MSeek for Mac.app"` and
`xcrun stapler validate` on the app and on the `.dmg`. Updating the host does not replace
an active provider in place. Disconnect before updating; the host must request
activation again through `apple/Manager` after relaunch. Its delegate requests
replacement; macOS controls approval and any required reboot.

### Windows

Use WiX 5 on Windows. MSI gives this per-machine install standard Windows
Installer service stop, registration, start, removal and rollback actions
without a separate elevated bootstrapper or MSIX service capability. Install
with `msiexec /i <package.msi>` and remove with `msiexec /x <package.msi>`.
Keep the UpgradeCode stable. Close the UI first. A major upgrade stops and
removes the old service inside the transaction, then starts the new automatic
LocalSystem service. Uninstall stops and deletes it and removes installed files
and the shortcut; it does not erase user data.

The runner links the C runtime in (`crt-static`, with vcpkg's `*-windows-static` SQLite) and
delay-loads Media Foundation (`.cargo/config.toml`): no Visual C++ Redistributable to install, and
N editions without the Media Feature Pack still start. Packaging fails when the runner or the
service imports `VCRUNTIME*`, `MSVCP*` or a Media Foundation DLL; `cargo xtask check-imports
<exe>...` runs the same check on any build.

The service, not MSI, creates `\\.\pipe\ProtectedPrefix\Administrators\mseek`
on each start with `product.PipeSDDL` (`D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)`).
SYSTEM and administrators have full access; interactive users get read/write.
The service also verifies the adjacent UI executable. Check `sc.exe qc MSeekService`
and `sc.exe query MSeekService` before and after upgrade and removal.

Release builds require Windows SDK SignTool, the Azure Artifact Signing client,
`AZURE_SIGNING_DLIB` (absolute DLL path), `AZURE_SIGNING_METADATA` (absolute JSON
path with Endpoint, CodeSigningAccountName and CertificateProfileName), and
`AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`. Set `WINDOWS_SIGNER`
to the certificate subject display name and `WINDOWS_SIGNER_EKU` to the profile's
unique EKU OID for the service's release peer check. SignTool signs and verifies
both executables before WiX builds the MSI, then signs and verifies the MSI.

### Linux

Install nFPM 2 (tested with 2.49.2). Install one output with `sudo apt install
./<package.deb>` or `sudo dnf install ./<package.rpm>`. The desktop entry comes
from the NSH file types and schemes; the package adjusts its executable to the
path the service authenticates. Installation enables `mseek.socket`; systemd
passes its descriptor to `mseek.service` on demand. Socket access alone does
not authorize a peer. The two administrative commands require polkit approval.
Upgrades reload units and restart a running service while leaving an idle
service socket-activated. Final removal stops both units and disables the socket.
Expect a tunnel interruption on service restart; reconnect the UI afterwards.

Release builds need OpenSSL 3, `LINUX_UPDATE_PRIVATE_KEY` (absolute Ed25519 PEM
path) and `MSEEK_LINUX_UPDATE_KEY` (base64 of the matching 32 raw public
bytes). This key signs `SHA256SUMS` separately from NSH. The installed helper
checks the signature, digest, package identity, format, architecture and version.
Test on a systemd host with `systemd-analyze verify mseek.service mseek.socket`,
`desktop-file-validate /usr/share/applications/org.mseek.app.desktop` and
`systemctl status mseek.socket` across installation, update and removal.

## Desktop cloud backup

Set `googleDesktopClientId` in `product.json` (empty until provisioned) to a
Google OAuth **Desktop app** client ID with Drive API enabled, or supply
`MSEEK_GOOGLE_CLIENT_ID` at build time or runtime (and
`MSEEK_GOOGLE_CLIENT_SECRET` at runtime if the OAuth client requires a
client secret). Windows and Linux use
the system browser, PKCE and a random port on `127.0.0.1`; tokens stay in the
system credential store. Do not put credentials in `product.json`. For macOS,
provision the signed host for the CloudKit container in `MSeek.entitlements`.

## Update feed

Release staging copies `product.json`'s HTTPS `updateFeedUrl` and the public
key into NSH's `updater.url` and `updater.publicKey`. Keep the private key
outside the checkout (e.g. `NSH_UPDATE_SECRET=$HOME/.keys/mseek.secret`).
The NSH CLI signs the entire `latest.json` with a detached `latest.json.sig`,
not individual entries. The JSON has `id`, `version` and a `platforms` map
keyed by OS and CPU (e.g. `linux-x86_64`), each with `url`, byte `size` and
hex `sha256`. Unsigned builds omit the runtime feed.

Each complete package includes an unsigned manifest for its final archive.
To sign the combined feed, collect only the new release archives into a clean directory:

```sh
cargo xtask update-manifest --sign release --archives dist/*.tar.gz dist/*.zip
```

For a local check use `--dry-run` instead; the unsigned manifest goes to
`target/desktop/feed/unsigned/latest.json`.

Upload `target/desktop/feed/release/latest.json` and `latest.json.sig` with all
those archives to `ipevel/MSeek` at `v<version>`. Do not overwrite the
combined feed with individual manifests. Native installers may also be offered
directly. Never publish dry runs or sign untrusted archives.

NSH 0.9 accepts `.tar.gz` and `.zip`, not `.deb`, `.rpm` or `.msi`, and has one
entry per OS/CPU. macOS gets the app; Windows gets a ZIP containing the MSI;
Linux gets both packages and their checksum files in one tarball per CPU.
**Do not use NSH's app-directory replacement on Windows or Linux.** After
verifying the feed and download, extract as a normal user and run the MSI or
select the installed `package-format` and run:

```sh
pkexec /opt/mseek/mseek-service -install-update "$absolute_package" "$absolute_sums" "$absolute_signature"
```

Settings hands off the archive URL to the browser on Windows and Linux;
verify the downloaded archive against the signed manifest before installing.
On macOS, NSH can download, verify, install and restart a supported app.
