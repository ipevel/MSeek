mod imports;
mod installers;
mod macos;
mod version;

use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, ValueEnum};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Parser)]
#[command(bin_name = "cargo xtask")]
enum Task {
    /// Stamp a stable release version into the local build tree.
    SetVersion { version: String },
    /// Build a desktop package and its update manifest.
    Package(Package),
    /// Fail when a Windows executable imports a DLL some supported Windows lacks.
    CheckImports {
        #[arg(required = true, num_args = 1..)]
        files: Vec<PathBuf>,
    },
    /// Combine final update archives into a single feed.
    UpdateManifest {
        #[arg(long, required = true, num_args = 1..)]
        archives: Vec<PathBuf>,
        #[command(flatten)]
        signing: Signing,
    },
}

#[derive(Args)]
struct Package {
    #[arg(long, value_parser = ["macos", "linux", "windows"])]
    target: String,
    #[arg(long, value_parser = ["amd64", "arm64"], default_value = host_arch())]
    arch: String,
    /// Stage Windows payload and WiX source without building the MSI.
    #[arg(long)]
    prepare: bool,
    /// Keychain profile for macOS release builds (defaults to NOTARY_PROFILE).
    #[arg(long, conflicts_with = "dry_run")]
    notarize: Option<String>,
    #[command(flatten)]
    signing: Signing,
}

#[derive(Args)]
struct Signing {
    #[arg(long, value_enum, default_value = "unsigned")]
    sign: Mode,
    /// Build real unsigned artifacts (the default).
    #[arg(long, conflicts_with = "sign")]
    dry_run: bool,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum Mode {
    Unsigned,
    Adhoc,
    /// macOS only: an Apple Development identity and development profiles, to run the system
    /// extension on a registered Mac (no notarization).
    Development,
    Release,
}

fn host_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    }
}

fn required(name: &str) -> Result<String> {
    env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .with_context(|| format!("Missing {name}"))
}

fn run(command: &mut Command) -> Result<()> {
    let tool = command.get_program().to_string_lossy().into_owned();
    let status = command
        .status()
        .with_context(|| format!("running {tool}"))?;
    ensure!(status.success(), "{tool} failed: {status}");
    Ok(())
}

fn copy_tree(source: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".nsh" || name == "target" {
            continue;
        }
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &dest.join(name))?;
        } else {
            fs::copy(entry.path(), dest.join(name))?;
        }
    }
    Ok(())
}

fn publish_dir(source: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    fs::rename(source, dest)?;
    Ok(())
}

fn manifest(
    entry: &Path,
    output: &Path,
    version: &str,
    mode: Mode,
    archives: &[PathBuf],
) -> Result<()> {
    if mode != Mode::Release {
        let path = entry.join("nsh.json");
        let mut metadata: Value = serde_json::from_slice(&fs::read(&path)?)?;
        metadata["updater"] = json!({"github": product::REPOSITORY});
        fs::write(path, serde_json::to_vec(&metadata)?)?;
    }
    let mut command = Command::new("nsh");
    command
        .args(["update-manifest", "--entry"])
        .arg(entry)
        .arg("--out")
        .arg(output)
        .arg("--base-url")
        .arg(format!(
            "https://github.com/{}/releases/download/v{version}",
            product::REPOSITORY
        ));
    if mode == Mode::Release {
        let secret = required("NSH_UPDATE_SECRET")?;
        ensure!(
            Path::new(&secret).is_file(),
            "NSH_UPDATE_SECRET must point to an existing .secret file"
        );
        command.arg("--key").arg(secret);
    }
    run(command.args(archives))
}

impl Package {
    fn validate(&self) -> Result<()> {
        let mac = self.target == "macos";
        ensure!(
            mac || !matches!(self.signing.sign, Mode::Adhoc | Mode::Development),
            "adhoc and development are macOS only"
        );
        ensure!(
            !mac || self.arch == host_arch(),
            "build macOS on the target architecture"
        );
        ensure!(
            !self.prepare || self.target == "windows",
            "--prepare is Windows only"
        );
        ensure!(
            self.notarize.is_none() || (mac && self.signing.sign == Mode::Release),
            "--notarize requires macos --sign release"
        );
        if self.signing.sign == Mode::Release {
            let keys: &[&str] = match self.target.as_str() {
                "macos" => &[
                    "DEVELOPER_ID",
                    "APPLE_TEAM_ID",
                    "APP_PROFILE",
                    "TUNNEL_PROFILE",
                ],
                "linux" => &["MSEEK_LINUX_UPDATE_KEY", "LINUX_UPDATE_PRIVATE_KEY"],
                _ => &[
                    "WINDOWS_SIGNER",
                    "WINDOWS_SIGNER_EKU",
                    "AZURE_SIGNING_METADATA",
                    "AZURE_SIGNING_DLIB",
                    "AZURE_CLIENT_ID",
                    "AZURE_TENANT_ID",
                    "AZURE_CLIENT_SECRET",
                ],
            };
            for key in keys {
                required(key)?;
            }
            if mac {
                self.notary_profile()?;
            }
        }
        if self.signing.sign == Mode::Development {
            for key in [
                "DEVELOPMENT_IDENTITY",
                "APPLE_TEAM_ID",
                "APP_PROFILE",
                "TUNNEL_PROFILE",
            ] {
                required(key)?;
            }
        }
        Ok(())
    }

    fn notary_profile(&self) -> Result<String> {
        match &self.notarize {
            Some(profile) => {
                ensure!(!profile.is_empty(), "empty notary profile");
                Ok(profile.clone())
            }
            None => required("NOTARY_PROFILE"),
        }
    }

    fn machine(&self) -> &'static str {
        if self.arch == "arm64" { "arm64" } else { "x64" }
    }
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let task = Task::parse();
    let (target, mode) = match &task {
        Task::SetVersion { version } => return version::stamp(root, version),
        Task::CheckImports { files } => {
            return files.iter().try_for_each(|file| imports::check(file));
        }
        Task::Package(args) => {
            args.validate()?;
            (args.target.as_str(), args.signing.sign)
        }
        Task::UpdateManifest { signing, .. } => {
            ensure!(signing.sign != Mode::Adhoc, "adhoc is macOS only");
            ("feed", signing.sign)
        }
    };
    if mode == Mode::Release {
        required("NSH_UPDATE_PUBLIC_KEY")?;
    }
    let mut output = root
        .join("target/desktop")
        .join(target)
        .join(mode.to_possible_value().unwrap().get_name());
    if let Task::Package(args) = &task {
        output.push(args.machine());
    }
    fs::create_dir_all(&output)?;
    let temp = tempfile::tempdir_in(&output)?;
    let work = temp.path();
    let platform = if target == "feed" { "macos" } else { target };
    let source = root.join("app");
    let entry = work.join("app").join(platform);
    if target == "feed" {
        fs::create_dir_all(&entry)?;
        fs::copy(source.join("macos/App.tsx"), entry.join("App.tsx"))?;
    } else {
        for dir in [target, "shared", "ui", "icons"] {
            copy_tree(&source.join(dir), &work.join("app").join(dir))?;
        }
        for desktop in ["macos", "windows", "linux"] {
            let folder = work.join("app").join(desktop);
            if !folder.join("nsh.json").exists() {
                fs::create_dir_all(&folder)?;
                fs::copy(
                    source.join(desktop).join("nsh.json"),
                    folder.join("nsh.json"),
                )?;
            }
        }
    }
    let mut metadata: Value =
        serde_json::from_slice(&fs::read(source.join(platform).join("nsh.json"))?)?;
    if target == "feed" {
        metadata["name"] = json!(product::DISPLAY_NAME);
        metadata["id"] = json!(product::BUNDLE_ID);
    }
    if let Some(dependencies) = metadata["dependencies"].as_object_mut() {
        for dependency in dependencies.values_mut() {
            if let Some(path) = dependency["path"].as_str() {
                let absolute = source.join(platform).join(path).canonicalize()?;
                dependency["path"] = json!(absolute.to_string_lossy());
            }
        }
    }
    ensure!(
        product::UPDATE_FEED_URL.starts_with("https://"),
        "updateFeedUrl must use HTTPS"
    );
    if mode == Mode::Release {
        metadata["updater"] = json!({"url": product::UPDATE_FEED_URL, "publicKey": required("NSH_UPDATE_PUBLIC_KEY")?});
    }
    if target == "macos" {
        metadata.as_object_mut().unwrap().remove("icon");
    }
    fs::write(entry.join("nsh.json"), serde_json::to_vec(&metadata)?)?;
    let version = metadata["version"]
        .as_str()
        .context("missing NSH version")?;
    let args = match task {
        Task::UpdateManifest { archives, .. } => {
            return manifest(&entry, &output, version, mode, &archives);
        }
        Task::Package(args) => args,
        Task::SetVersion { .. } | Task::CheckImports { .. } => unreachable!(),
    };
    let target = &args.target;
    let ui = work.join("ui");
    run(Command::new("nsh")
        .env("CARGO_PROFILE_RUNNER_BUILD_OVERRIDE_STRIP", "false")
        .env_remove("NSH_UPDATE_SECRET")
        .arg("package")
        .arg(&entry)
        .arg("--target")
        .arg(target)
        .arg("--out")
        .arg(&ui))?;
    let cpu = if args.arch == "arm64" {
        "aarch64"
    } else {
        "x86_64"
    };
    let ext = if target == "windows" { "zip" } else { "tar.gz" };
    let name = if target == "macos" {
        product::MACOS_DISPLAY_NAME
    } else {
        product::DISPLAY_NAME
    };
    let archive = output.join(format!("{name}-{version}-{target}-{cpu}.{ext}"));
    if target == "macos" {
        args.macos(root, work, &metadata, version)?;
        let app = format!("{name}.app");
        publish_dir(&ui.join(&app), &output.join(&app))?;
        run(Command::new("tar")
            .current_dir(&output)
            .env("COPYFILE_DISABLE", "1")
            .arg("-czf")
            .arg(&archive)
            .arg(&app))?;
        let image = format!(
            "{}-{version}-macos-{}.dmg",
            product::DISPLAY_NAME,
            args.machine()
        );
        args.disk_image(work, &output.join(&app), &output.join(image))?;
    } else {
        args.installer(root, &ui.join("MSeek"), &output, version, &archive)?;
        if args.prepare {
            return Ok(());
        }
    }
    manifest(&entry, &output, version, Mode::Unsigned, &[archive])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_excludes_signing_and_notarization() {
        for flag in [
            ["--sign", "release"],
            ["--sign", "adhoc"],
            ["--notarize", "profile"],
        ] {
            assert!(
                Task::try_parse_from(
                    ["xtask", "package", "--target", "macos", "--dry-run"]
                        .into_iter()
                        .chain(flag)
                )
                .is_err()
            );
        }
    }

    #[test]
    fn rejects_incompatible_platform_options() {
        for args in [
            &["linux", "--prepare"][..],
            &["windows", "--sign", "adhoc"],
            &["macos", "--notarize", "profile"],
        ] {
            let Task::Package(package) = Task::parse_from(
                ["xtask", "package", "--target"]
                    .into_iter()
                    .chain(args.iter().copied()),
            ) else {
                unreachable!()
            };
            assert!(package.validate().is_err());
        }
    }
}
