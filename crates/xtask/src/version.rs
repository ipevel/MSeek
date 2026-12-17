use anyhow::{Context, Result, ensure};
use std::{fs, path::Path};
use toml_edit::{DocumentMut, value};

fn build_number(version: &str) -> Result<u32> {
    let parts = version
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()?;
    let [major, minor, patch]: [u32; 3] = parts
        .try_into()
        .ok()
        .context("expected major.minor.patch")?;
    ensure!(
        version == format!("{major}.{minor}.{patch}")
            && major <= 255
            && minor <= 255
            && patch < 1000
            && version != "0.0.0",
        "expected a canonical nonzero release version (max 255.255.999)"
    );
    Ok(major * 1_000_000 + minor * 1_000 + patch)
}

fn replace_line(text: &mut String, prefix: &str, replacement: String) -> Result<()> {
    let mut matches = text.lines().filter(|line| line.starts_with(prefix));
    let old = matches
        .next()
        .with_context(|| format!("missing {prefix}"))?;
    ensure!(matches.next().is_none(), "duplicate {prefix}");
    *text = text.replacen(old, &format!("{prefix}{replacement}"), 1);
    Ok(())
}

pub fn stamp(root: &Path, version: &str) -> Result<()> {
    let build = build_number(version)?;
    let mut edits = Vec::new();
    for folder in [root.to_owned(), root.join("android/runtime")] {
        let path = folder.join("Cargo.toml");
        let mut manifest = fs::read_to_string(&path)?.parse::<DocumentMut>()?;
        let scope = if folder == root {
            &mut manifest["workspace"]
        } else {
            manifest.as_item_mut()
        };
        scope["package"]["version"] = value(version);
        edits.push((path, manifest.to_string()));

        let path = folder.join("Cargo.lock");
        let mut lock = fs::read_to_string(&path)?.parse::<DocumentMut>()?;
        for package in lock["package"]
            .as_array_of_tables_mut()
            .context("missing lock packages")?
            .iter_mut()
        {
            if !package.contains_key("source") {
                package["version"] = value(version);
            }
        }
        edits.push((path, lock.to_string()));
    }
    for platform in ["android", "linux", "macos", "windows"] {
        let path = root.join("app").join(platform).join("nsh.json");
        let mut text = fs::read_to_string(&path)?;
        replace_line(&mut text, "  \"version\": ", format!("\"{version}\","))?;
        replace_line(&mut text, "  \"build\": ", format!("{build},"))?;
        serde_json::from_str::<serde_json::Value>(&text)?;
        edits.push((path, text));
    }
    let path = root.join("android/app/build.gradle");
    let mut text = fs::read_to_string(&path)?;
    replace_line(&mut text, "        versionCode ", build.to_string())?;
    replace_line(&mut text, "        versionName ", format!("'{version}'"))?;
    edits.push((path, text));
    for (path, text) in edits {
        fs::write(path, text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restamps_all_build_inputs() -> Result<()> {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            "android/runtime/Cargo.toml",
            "android/runtime/Cargo.lock",
            "android/app/build.gradle",
            "app/android/nsh.json",
            "app/linux/nsh.json",
            "app/macos/nsh.json",
            "app/windows/nsh.json",
        ] {
            let destination = root.join(file);
            fs::create_dir_all(destination.parent().unwrap())?;
            fs::copy(source.join(file), destination)?;
        }
        stamp(root, "1.0.0")?;
        stamp(root, "1.2.3")?;
        for platform in ["android", "linux", "macos", "windows"] {
            let manifest: serde_json::Value = serde_json::from_slice(&fs::read(
                root.join("app").join(platform).join("nsh.json"),
            )?)?;
            assert_eq!(manifest["version"], "1.2.3");
            assert_eq!(manifest["build"], 1_002_003);
        }
        let gradle = fs::read_to_string(root.join("android/app/build.gradle"))?;
        assert!(gradle.contains("versionName '1.2.3'"));
        assert!(gradle.contains("versionCode 1002003"));
        for folder in [root.to_owned(), root.join("android/runtime")] {
            assert!(fs::read_to_string(folder.join("Cargo.toml"))?.contains("version = \"1.2.3\""));
            assert!(
                fs::read_to_string(folder.join("Cargo.lock"))?
                    .contains("name = \"product\"\nversion = \"1.2.3\"")
            );
        }
        Ok(())
    }

    #[test]
    fn stable_versions_are_ordered() {
        let versions = ["0.1.0", "1.0.0", "1.0.999", "1.1.0", "1.255.999", "2.0.0"];
        assert!(
            versions
                .map(|version| build_number(version).unwrap())
                .windows(2)
                .all(|pair| pair[0] < pair[1])
        );
        assert_eq!(build_number("1.2.3").unwrap(), 1_002_003);
        for bad in [
            "0.0.0", "01.2.3", "1.2", "1.2.3-rc", "256.0.0", "1.256.0", "1.0.1000", "1.2.3.4",
        ] {
            assert!(build_number(bad).is_err());
        }
    }
}
