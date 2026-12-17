use crate::{Mode, Package, publish_dir, required, run};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    fmt::Write,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    process::Command,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const MODULE: &str = "github.com/ipevel/MSeek/core/internal/product";

fn check_machine(mut runner: impl Read + Seek, windows: bool, arch: &str) -> Result<()> {
    let arm = arch == "arm64";
    let expected = if windows {
        runner.seek(SeekFrom::Start(60))?;
        let mut offset = [0; 4];
        runner.read_exact(&mut offset)?;
        runner.seek(SeekFrom::Start(u64::from(u32::from_le_bytes(offset)) + 4))?;
        if arm { 0xaa64 } else { 0x8664 }
    } else {
        runner.seek(SeekFrom::Start(18))?;
        if arm { 183 } else { 62 }
    };
    let mut machine = [0; 2];
    runner.read_exact(&mut machine)?;
    ensure!(
        u16::from_le_bytes(machine) == expected,
        "Provide an NSH runner matching --arch {arch}"
    );
    Ok(())
}

impl Package {
    pub fn installer(
        &self,
        root: &Path,
        ui: &Path,
        output: &Path,
        version: &str,
        archive: &Path,
    ) -> Result<()> {
        let windows = self.target == "windows";
        let runner = ui.join(if windows {
            product::UI_EXECUTABLE
        } else {
            product::DISPLAY_NAME
        });
        check_machine(File::open(&runner)?, windows, &self.arch)?;
        let service = ui.join(if windows {
            product::SERVICE_EXECUTABLE
        } else {
            product::LINUX_SERVICE_EXECUTABLE
        });
        let release = self.signing.sign == Mode::Release;
        let mut flags = format!("-s -w -X {MODULE}.Version={version}");
        if windows && release {
            let signer = required("WINDOWS_SIGNER")?;
            let eku = required("WINDOWS_SIGNER_EKU")?;
            flags.push_str(&format!(" -X {MODULE}.SignedRelease=true -X \"{MODULE}.WindowsSigner={signer}\" -X {MODULE}.WindowsSignerEKU={eku}"));
        }
        if !windows && let Ok(key) = required("MSEEK_LINUX_UPDATE_KEY") {
            ensure!(
                STANDARD.decode(&key)?.len() == 32,
                "Expected a base64 Ed25519 public key"
            );
            flags.push_str(&format!(" -X {MODULE}.LinuxUpdateKey={key}"));
        }
        run(Command::new("go")
            .current_dir(root.join("core"))
            .env("GOOS", &self.target)
            .env("GOARCH", &self.arch)
            .env("CGO_ENABLED", "0")
            .env("GOWORK", "off")
            .args([
                "build",
                "-trimpath",
                "-tags",
                "with_gvisor",
                "-ldflags",
                &flags,
                "-o",
            ])
            .arg(&service)
            .arg("./service"))?;
        if windows {
            crate::imports::check(&runner)?;
            crate::imports::check(&service)?;
        }
        if !windows {
            return self.linux(root, ui, output, version, archive);
        }
        if release {
            sign_windows(&service)?;
            sign_windows(&runner)?;
        }
        publish_dir(ui, &output.join("payload"))?;
        fs::copy(
            root.join("packaging/windows/MSeek.wxs"),
            output.join("MSeek.wxs"),
        )?;
        if self.prepare {
            return Ok(());
        }
        let machine = self.machine();
        let name = format!("MSeek-{version}-windows-{machine}.msi");
        let installer = output.join(&name);
        run(Command::new("wix")
            .current_dir(output)
            .args([
                "build",
                "-arch",
                machine,
                "-d",
                &format!("Version={version}"),
                "MSeek.wxs",
                "-o",
            ])
            .arg(&installer))?;
        if release {
            sign_windows(&installer)?;
        }
        let mut zip = ZipWriter::new(File::create(archive)?);
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        io::copy(&mut File::open(installer)?, &mut zip)?;
        zip.finish()?;
        Ok(())
    }

    fn linux(
        &self,
        root: &Path,
        ui: &Path,
        output: &Path,
        version: &str,
        archive: &Path,
    ) -> Result<()> {
        let desktop = ui.join("org.mseek.app.desktop");
        let exec = "Exec=/opt/mseek/mseek-ui %U";
        let text = fs::read_to_string(&desktop)?.replace("Exec=MSeek %U", exec);
        ensure!(text.contains(exec), "Unexpected NSH desktop entry");
        fs::write(desktop, text)?;
        let linux = root.join("packaging/linux");
        let config = ui.with_file_name("nfpm.yaml");
        fs::write(
            &config,
            fs::read_to_string(linux.join("nfpm.yaml"))?
                .replace("${VERSION}", version)
                .replace("${ARCH}", &self.arch)
                .replace("${UI}", ui.to_str().context("non-UTF8 staging path")?),
        )?;
        let mut files = Vec::new();
        let mut sums = String::new();
        for kind in ["deb", "rpm"] {
            fs::write(ui.join("package-format"), format!("{kind}\n"))?;
            let name = format!("MSeek-{version}-linux-{}.{kind}", self.machine());
            let package = output.join(&name);
            run(Command::new("nfpm")
                .current_dir(&linux)
                .args(["package", "--config"])
                .arg(&config)
                .args(["--packager", kind, "--target"])
                .arg(&package))?;
            let digest = Sha256::digest(fs::read(package)?);
            for byte in digest {
                write!(sums, "{byte:02x}")?;
            }
            writeln!(sums, "  {name}")?;
            files.push(name);
        }
        fs::write(output.join("SHA256SUMS"), sums)?;
        files.push("SHA256SUMS".into());
        if self.signing.sign == Mode::Release {
            sign_linux(output)?;
            files.push("SHA256SUMS.sig".into());
        }
        run(Command::new("tar")
            .current_dir(output)
            .env("COPYFILE_DISABLE", "1")
            .arg("-czf")
            .arg(archive)
            .args(files))
    }
}

fn sign_windows(path: &Path) -> Result<()> {
    run(Command::new("signtool")
        .args([
            "sign",
            "/fd",
            "SHA256",
            "/tr",
            "http://timestamp.acs.microsoft.com",
            "/td",
            "SHA256",
            "/dlib",
        ])
        .arg(required("AZURE_SIGNING_DLIB")?)
        .arg("/dmdf")
        .arg(required("AZURE_SIGNING_METADATA")?)
        .arg(path))?;
    run(Command::new("signtool").args(["verify", "/pa"]).arg(path))
}

fn sign_linux(output: &Path) -> Result<()> {
    let private = required("LINUX_UPDATE_PRIVATE_KEY")?;
    let public = Command::new("openssl")
        .args(["pkey", "-in", &private, "-pubout", "-outform", "DER"])
        .output()?;
    let mut expected = b"\x30\x2a\x30\x05\x06\x03\x2b\x65\x70\x03\x21\x00".to_vec();
    expected.extend(STANDARD.decode(required("MSEEK_LINUX_UPDATE_KEY")?)?);
    ensure!(
        public.status.success() && public.stdout == expected,
        "Linux update key mismatch"
    );
    run(Command::new("openssl").current_dir(output).args([
        "pkeyutl",
        "-sign",
        "-rawin",
        "-inkey",
        &private,
        "-in",
        "SHA256SUMS",
        "-out",
        "SHA256SUMS.sig",
    ]))
}

#[cfg(test)]
mod tests {
    use super::check_machine;
    use std::io::Cursor;

    #[test]
    fn checks_elf_and_pe_machine_fields_before_packaging() {
        for (arch, other, elf, pe) in [
            ("amd64", "arm64", 62u16, 0x8664u16),
            ("arm64", "amd64", 183, 0xaa64),
        ] {
            let mut header = [0; 134];
            header[18..20].copy_from_slice(&elf.to_le_bytes());
            header[60..64].copy_from_slice(&128u32.to_le_bytes());
            header[132..134].copy_from_slice(&pe.to_le_bytes());
            for windows in [false, true] {
                check_machine(Cursor::new(header), windows, arch).unwrap();
                assert!(check_machine(Cursor::new(header), windows, other).is_err());
                assert!(check_machine(Cursor::new(&header[..16]), windows, arch).is_err());
            }
        }
    }
}
