use crate::{Mode, Package, copy_tree, required, run};
use anyhow::{Context, Result, ensure};
use plist::Value;
use std::{
    env, fs,
    path::Path,
    process::{Command, Stdio},
};

fn icon(work: &Path, source: &Path, dest: &Path) -> Result<()> {
    let image = work.join("icon.png");
    let mut data = b"icns\0\0\0\0".to_vec();
    for (kind, size) in [
        ("icp4", 16),
        ("icp5", 32),
        ("icp6", 64),
        ("ic07", 128),
        ("ic08", 256),
        ("ic09", 512),
        ("ic10", 1024),
    ] {
        run(Command::new("sips")
            .args(["-Z", &size.to_string()])
            .arg(source)
            .arg("--out")
            .arg(&image)
            .stdout(Stdio::null()))?;
        let png = fs::read(&image)?;
        data.extend(kind.as_bytes());
        data.extend(u32::try_from(png.len() + 8)?.to_be_bytes());
        data.extend(png);
    }
    let len = u32::try_from(data.len())?;
    data[4..8].copy_from_slice(&len.to_be_bytes());
    fs::write(dest, data)?;
    Ok(())
}

fn compile(root: &Path, work: &Path, binary: &Path, sources: &[std::path::PathBuf]) -> Result<()> {
    let headers = work.join("Headers");
    fs::create_dir(&headers)?;
    let library = work.join("libmseek.a");
    run(Command::new("go")
        .current_dir(root.join("core"))
        .env("CGO_ENABLED", "1")
        .env("GOWORK", "off")
        .env("MACOSX_DEPLOYMENT_TARGET", "26.0")
        .env("CGO_CFLAGS", "-O2 -g -mmacosx-version-min=26.0")
        .env("CGO_LDFLAGS", "-mmacosx-version-min=26.0")
        .args([
            "build",
            "-trimpath",
            "-tags",
            "with_gvisor",
            "-buildmode=c-archive",
            &format!(
                "-ldflags=-s -w -X github.com/ipevel/MSeek/core/internal/product.Version={}",
                product::version()
            ),
            "-o",
        ])
        .arg(&library)
        .arg("./apple"))?;
    fs::rename(library.with_extension("h"), headers.join("libmseek.h"))?;
    fs::copy(
        root.join("packaging/macos/module.modulemap"),
        headers.join("module.modulemap"),
    )?;
    let framework = work.join("MSeekCore.xcframework");
    run(Command::new("xcodebuild")
        .args(["-create-xcframework", "-library"])
        .arg(library)
        .arg("-headers")
        .arg(headers)
        .arg("-output")
        .arg(&framework))?;
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let slice = framework.join(format!("macos-{arch}"));
    run(Command::new("xcrun")
        .args([
            "swiftc",
            "-O",
            "-target",
            &format!("{arch}-apple-macosx26.0"),
            "-module-name",
            "MSeekTunnel",
            "-module-cache-path",
        ])
        .arg(work.join("modules"))
        .arg("-I")
        .arg(slice.join("Headers"))
        .args(sources)
        .arg(slice.join("libmseek.a"))
        .args([
            "-framework",
            "SystemConfiguration",
            "-framework",
            "Security",
            "-framework",
            "CoreFoundation",
            "-lresolv",
            "-o",
        ])
        .arg(binary))
}

/// The system extension's manager (`apple/Manager`) as the dylib the app loads: the business layer
/// opens `Contents/Frameworks/MSeekManager.dylib` and drives activation, the VPN configuration
/// and the tunnel through it (`app/src/host.rs`). Without it a packaged app has no service (D166).
fn manager(root: &Path, work: &Path, dylib: &Path) -> Result<()> {
    let folder = root.join("apple/Manager");
    let mut sources: Vec<_> = fs::read_dir(&folder)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "swift"))
        .collect();
    sources.sort();
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    fs::create_dir_all(dylib.parent().unwrap())?;
    run(Command::new("xcrun")
        .args([
            "swiftc",
            "-O",
            "-emit-library",
            "-target",
            &format!("{arch}-apple-macosx26.0"),
            "-module-name",
            "MSeekManager",
            "-module-cache-path",
        ])
        .arg(work.join("modules"))
        .arg("-I")
        .arg(&folder)
        .args(&sources)
        .args([
            "-framework",
            "SystemExtensions",
            "-framework",
            "NetworkExtension",
            "-framework",
            "CloudKit",
            "-framework",
            "Security",
            "-Xlinker",
            "-install_name",
            "-Xlinker",
            "@rpath/MSeekManager.dylib",
            "-o",
        ])
        .arg(dylib))
}

impl Package {
    pub fn macos(
        &self,
        root: &Path,
        work: &Path,
        metadata: &serde_json::Value,
        version: &str,
    ) -> Result<()> {
        let app = work
            .join("ui")
            .join(format!("{}.app", product::MACOS_DISPLAY_NAME));
        let contents = app.join("Contents");
        let bundle = product::MACOS_BUNDLE_ID;
        let tunnel_id = format!("{bundle}.tunnel.systemextension");
        let build = metadata["build"]
            .as_u64()
            .context("missing build number")?
            .to_string();
        let extension = contents.join(format!(
            "Library/SystemExtensions/{tunnel_id}.systemextension"
        ));
        let binary = extension.join("Contents/MacOS/MSeekTunnel");
        let resources = extension.join("Contents/Resources");
        fs::create_dir_all(binary.parent().unwrap())?;
        fs::create_dir(&resources)?;
        let tunnel = root.join("apple/Tunnel");
        let mut sources = Vec::new();
        for entry in fs::read_dir(&tunnel)? {
            let entry = entry?;
            match entry.path().extension().and_then(|ext| ext.to_str()) {
                Some("lproj") => copy_tree(&entry.path(), &resources.join(entry.file_name()))?,
                Some("swift") => sources.push(entry.path()),
                _ => (),
            }
        }
        sources.sort();
        let team = env::var("APPLE_TEAM_ID").unwrap_or_default();
        let expand = |template: &Path| -> Result<Value> {
            let mut text = fs::read_to_string(template)?;
            for (key, value) in [
                ("MSEEK_BUNDLE_ID", bundle),
                ("DEVELOPMENT_TEAM", &team),
                ("DEVELOPMENT_LANGUAGE", "en"),
                ("EXECUTABLE_NAME", "MSeekTunnel"),
                ("PRODUCT_MODULE_NAME", "MSeekTunnel"),
                ("PRODUCT_NAME", product::MACOS_DISPLAY_NAME),
                ("PRODUCT_BUNDLE_IDENTIFIER", &tunnel_id),
                ("PRODUCT_BUNDLE_PACKAGE_TYPE", "SYSX"),
                ("MARKETING_VERSION", version),
                ("CURRENT_PROJECT_VERSION", &build),
                ("MACOSX_DEPLOYMENT_TARGET", "26.0"),
            ] {
                text = text.replace(&format!("$({key})"), value);
            }
            ensure!(
                !text.contains("$("),
                "Unresolved setting in {}",
                template.display()
            );
            Ok(Value::from_reader_xml(text.as_bytes())?)
        };
        let info = expand(&tunnel.join("Info.plist"))?;
        info.to_file_xml(extension.join("Contents/Info.plist"))?;
        let host = contents.join("Info.plist");
        let mut properties = Value::from_file(&host)?;
        let dict = properties
            .as_dictionary_mut()
            .context("invalid host plist")?;
        dict.insert("LSMinimumSystemVersion".into(), "26.0".into());
        for key in ["CFBundleName", "CFBundleDisplayName"] {
            dict.insert(key.into(), product::MACOS_DISPLAY_NAME.into());
        }
        dict.insert("CFBundleIconFile".into(), "AppIcon.icns".into());
        let usage = "NSSystemExtensionUsageDescription";
        dict.insert(
            usage.into(),
            info.as_dictionary()
                .and_then(|dict| dict.get(usage))
                .context(usage)?
                .clone(),
        );
        properties.to_file_xml(host)?;
        icon(
            work,
            &root.join("app/icons/macos.png"),
            &contents.join("Resources/AppIcon.icns"),
        )?;
        compile(root, work, &binary, &sources)?;
        let dylib = contents.join("Frameworks/MSeekManager.dylib");
        manager(root, work, &dylib)?;
        let mode = self.signing.sign;
        if mode == Mode::Unsigned {
            run(Command::new("codesign")
                .arg("--remove-signature")
                .arg(&dylib))?;
        } else {
            let mut sign = Command::new("codesign");
            sign.args(["--force", "--sign"]);
            identity(&mut sign, mode)?;
            run(sign.arg(&dylib))?;
        }
        for (item, template, profile) in [
            (
                &extension,
                tunnel.join("MSeekTunnel.entitlements"),
                "TUNNEL_PROFILE",
            ),
            (
                &app,
                root.join("packaging/macos/MSeek.entitlements"),
                "APP_PROFILE",
            ),
        ] {
            let mut entitlements = expand(&template)?;
            if mode == Mode::Development {
                development_entitlements(&mut entitlements)?;
            }
            if matches!(mode, Mode::Release | Mode::Development) {
                fs::copy(
                    required(profile)?,
                    item.join("Contents/embedded.provisionprofile"),
                )?;
            } else {
                let dict = entitlements
                    .as_dictionary_mut()
                    .context("invalid entitlements")?;
                dict.remove("com.apple.application-identifier");
                dict.remove("keychain-access-groups");
                dict.remove("com.apple.developer.team-identifier");
                dict.remove("com.apple.developer.icloud-container-identifiers");
                dict.remove("com.apple.developer.icloud-services");
                dict.remove("com.apple.developer.icloud-container-environment");
            }
            if mode == Mode::Unsigned {
                run(Command::new("codesign").arg("--remove-signature").arg(item))?;
                continue;
            }
            let path = work.join(template.file_name().unwrap());
            entitlements.to_file_xml(&path)?;
            let mut sign = Command::new("codesign");
            sign.args(["--force", "--sign"]);
            identity(&mut sign, mode)?;
            run(sign.arg("--entitlements").arg(path).arg(item))?;
            run(Command::new("codesign")
                .args(["--verify", "--strict", "--verbose"])
                .arg(item))?;
        }
        if mode == Mode::Release {
            let submit = work.join("submit.zip");
            run(Command::new("ditto")
                .args(["-c", "-k", "--keepParent"])
                .arg(&app)
                .arg(&submit))?;
            notarize(&submit, &self.notary_profile()?)?;
            retry("stapler staple", 3, || {
                run(Command::new("xcrun").args(["stapler", "staple"]).arg(&app))
            })?;
            run(Command::new("xcrun")
                .args(["stapler", "validate"])
                .arg(&app))?;
        }
        Ok(())
    }
}

impl Package {
    /// The installer: a disk image holding the app beside a link to /Applications to drag it onto,
    /// signed, notarized and stapled as the app is. Updates keep using the `.tar.gz`.
    pub fn disk_image(&self, work: &Path, app: &Path, image: &Path) -> Result<()> {
        let stage = work.join("disk-image");
        fs::create_dir(&stage)?;
        run(Command::new("ditto")
            .arg(app)
            .arg(stage.join(app.file_name().context("app name")?)))?;
        run(Command::new("ln")
            .args(["-s", "/Applications"])
            .arg(stage.join("Applications")))?;
        // hdiutil on CI runners sometimes finds the new image busy; a retry gets it.
        retry("hdiutil create", 3, || {
            run(Command::new("hdiutil")
                .args([
                    "create", "-ov", "-fs", "HFS+", "-format", "ULMO", "-volname",
                ])
                .arg(product::MACOS_DISPLAY_NAME)
                .arg("-srcfolder")
                .arg(&stage)
                .arg(image))
        })?;
        let mode = self.signing.sign;
        if mode == Mode::Unsigned {
            return Ok(());
        }
        let mut sign = Command::new("codesign");
        sign.args(["--force", "--sign"]);
        match mode {
            Mode::Release => sign.arg(required("DEVELOPER_ID")?).arg("--timestamp"),
            Mode::Development => sign.arg(required("DEVELOPMENT_IDENTITY")?),
            _ => sign.arg("-"),
        };
        run(sign.arg(image))?;
        run(Command::new("codesign")
            .args(["--verify", "--strict", "--verbose"])
            .arg(image))?;
        if mode == Mode::Release {
            notarize(image, &self.notary_profile()?)?;
            retry("stapler staple", 3, || {
                run(Command::new("xcrun").args(["stapler", "staple"]).arg(image))
            })?;
            run(Command::new("xcrun")
                .args(["stapler", "validate"])
                .arg(image))?;
        }
        Ok(())
    }
}

fn retry<T>(label: &str, attempts: usize, mut action: impl FnMut() -> Result<T>) -> Result<T> {
    for attempt in 1..attempts {
        match action() {
            Ok(value) => return Ok(value),
            Err(error) => eprintln!("{label} ({attempt}/{attempts}): {error:#}, retrying in 30s"),
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
    action().with_context(|| format!("{label} failed after {attempts} attempts"))
}

fn notarytool(action: &str, target: impl AsRef<std::ffi::OsStr>, profile: &str) -> Command {
    let mut command = Command::new("xcrun");
    command
        .args(["notarytool", action])
        .arg(target)
        .args(["--keychain-profile", profile]);
    if let Some(keychain) = env::var_os("NOTARY_KEYCHAIN") {
        command.arg("--keychain").arg(keychain);
    }
    command
}

fn notary_field(mut command: Command, field: &str) -> Result<String> {
    let output = command
        .args(["--output-format", "json"])
        .stderr(Stdio::inherit())
        .output()
        .context("running notarytool")?;
    println!("{}", String::from_utf8_lossy(&output.stdout).trim_end());
    let response: serde_json::Value = serde_json::from_slice(&output.stdout)
        .with_context(|| format!("invalid notarytool response ({})", output.status))?;
    let value = response[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("missing {field} ({})", output.status))?;
    Ok(value.to_owned())
}

fn notarize(upload: &Path, profile: &str) -> Result<()> {
    let id = retry("notarytool submit", 3, || {
        notary_field(notarytool("submit", upload, profile), "id")
    })?;
    let status = retry(&format!("notarytool wait {id}"), 10, || {
        let status = notary_field(notarytool("wait", &id, profile), "status")?;
        ensure!(status != "In Progress", "still in progress");
        Ok(status)
    })?;
    if status != "Accepted" {
        if let Err(error) = run(&mut notarytool("log", &id, profile)) {
            eprintln!("Could not fetch notarization log for {id}: {error:#}");
        }
        anyhow::bail!("notarization {id}: {status}");
    }
    Ok(())
}

/// The identity `codesign` signs with: Developer ID for releases, the Apple Development identity
/// in `DEVELOPMENT_IDENTITY` for development builds, ad hoc otherwise.
fn identity(sign: &mut Command, mode: Mode) -> Result<()> {
    match mode {
        Mode::Release => {
            sign.arg(required("DEVELOPER_ID")?)
                .args(["--timestamp", "--options", "runtime"]);
        }
        Mode::Development => {
            sign.arg(required("DEVELOPMENT_IDENTITY")?)
                .args(["--options", "runtime"]);
        }
        _ => {
            sign.arg("-");
        }
    }
    Ok(())
}

/// Development profiles grant the Network Extension types without the `-systemextension`
/// suffix (only Developer ID profiles carry it), and CloudKit's development environment.
fn development_entitlements(entitlements: &mut Value) -> Result<()> {
    let dict = entitlements
        .as_dictionary_mut()
        .context("invalid entitlements")?;
    if let Some(Value::Array(types)) =
        dict.get_mut("com.apple.developer.networking.networkextension")
    {
        for kind in types.iter_mut() {
            if let Value::String(text) = kind
                && let Some(base) = text.strip_suffix("-systemextension")
            {
                *text = base.to_owned();
            }
        }
    }
    if dict.contains_key("com.apple.developer.icloud-container-environment") {
        dict.insert(
            "com.apple.developer.icloud-container-environment".into(),
            Value::String("Development".into()),
        );
    }
    Ok(())
}
