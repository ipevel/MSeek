use super::*;
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

fn locations(home: &Path, env: impl Fn(&str) -> Option<PathBuf>) -> (PathBuf, Vec<PathBuf>) {
    let base = |name, default: &str| {
        env(name)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(default))
    };
    let config = base("XDG_CONFIG_HOME", ".config").join("mimeapps.list");
    let mut dirs = vec![base("XDG_DATA_HOME", ".local/share")];
    let search = env("XDG_DATA_DIRS")
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(std::env::split_paths(&search).filter(|path| path.is_absolute()));
    dirs.extend([
        home.join(".local/share/flatpak/exports/share"),
        "/var/lib/flatpak/exports/share".into(),
        "/var/lib/snapd/desktop".into(),
    ]);
    (
        config,
        dirs.into_iter()
            .map(|path| path.join("applications"))
            .collect(),
    )
}

fn program_gone(text: &str) -> bool {
    let mut active = false;
    let mut exec = "";
    let mut try_exec = "";
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            active = line == "[Desktop Entry]"
        } else if active && let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "DBusActivatable" if value.trim().eq_ignore_ascii_case("true") => return false,
                "Exec" => exec = value.trim(),
                "TryExec" => try_exec = value.trim(),
                _ => {}
            }
        }
    }
    let Some(words) = shlex::split(exec) else {
        return false;
    };
    let Some(first) = words.first() else {
        return false;
    };
    let paths = [
        Path::new(first),
        Path::new(if try_exec.is_empty() {
            first.as_str()
        } else {
            try_exec
        }),
    ];
    paths.iter().all(|path| path.is_absolute())
        && paths
            .iter()
            .any(|path| matches!(path.try_exists(), Ok(false)))
}

fn entry_gone(id: &str, dirs: &[PathBuf]) -> bool {
    if !id.ends_with(".desktop") || id.contains(['/', '\0']) || dirs.is_empty() {
        return false;
    }
    let parts: Vec<_> = id.split('-').collect();
    if parts.len() > 7 {
        return false;
    }
    let variants = 1 << (parts.len() - 1);
    for directory in dirs {
        for mask in 0..variants {
            let mut relative = parts[0].to_owned();
            for (index, part) in parts[1..].iter().enumerate() {
                relative.push(if mask != 0 && mask & (1 << index) != 0 {
                    '/'
                } else {
                    '-'
                });
                relative.push_str(part)
            }
            if relative
                .split('/')
                .any(|part| matches!(part, "" | "." | ".."))
            {
                continue;
            }
            match fs::read_to_string(directory.join(relative)) {
                Ok(text) => return program_gone(&text),
                Err(reason) if reason.kind() == io::ErrorKind::NotFound => {}
                Err(_) => return false,
            }
        }
    }
    true
}

fn stale(line: &str, dirs: &[PathBuf]) -> Option<String> {
    let (key, value) = line.split_once('=')?;
    let key = key.trim().to_ascii_lowercase();
    let scheme = key.strip_prefix("x-scheme-handler/")?;
    if !product::URL_SCHEMES.contains(&scheme) {
        return None;
    }
    let mut ids = value
        .split(';')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .peekable();
    (ids.peek().is_some() && ids.all(|id| entry_gone(id, dirs))).then(|| scheme.to_owned())
}

fn clear(path: &Path, dirs: &[PathBuf]) -> Vec<SchemeOutcome> {
    let Ok(info) = path.symlink_metadata() else {
        return vec![];
    };
    if !info.is_file() {
        return vec![];
    }
    let Ok(text) = fs::read_to_string(path) else {
        return vec![];
    };
    let mut active = false;
    let mut kept = String::new();
    let mut removed = Vec::new();
    for line in text.split_inclusive('\n') {
        if line.trim().starts_with('[') {
            active = line.trim() == "[Default Applications]"
        } else if active && let Some(scheme) = stale(line, dirs) {
            removed.push(scheme);
            continue;
        }
        kept.push_str(line);
    }
    if removed.is_empty() {
        return vec![];
    }
    let save = || -> io::Result<()> {
        if info.permissions().readonly() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        file.write_all(kept.as_bytes())?;
        file.as_file().set_permissions(info.permissions())?;
        if !path.symlink_metadata()?.is_file() || fs::read_to_string(path)? != text {
            return Err(io::Error::other("mimeapps.list changed"));
        }
        file.persist(path)?;
        Ok(())
    };
    let result = save().map_err(|reason| PlatformError::Failed(reason.to_string()));
    removed
        .into_iter()
        .map(|scheme| SchemeOutcome {
            scheme,
            result: result.clone(),
        })
        .collect()
}
#[cfg(target_os = "linux")]
pub(super) fn clean() -> Vec<SchemeOutcome> {
    let Some(home) = std::env::home_dir() else {
        return vec![];
    };
    let (path, dirs) = locations(&home, |key| std::env::var_os(key).map(Into::into));
    clear(&path, &dirs)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (tempfile::TempDir, PathBuf, Vec<PathBuf>) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("mimeapps.list");
        let dirs = vec![root.path().to_owned()];
        fs::write(&path,"# keep\r\n[Default Applications]\r\nx-scheme-handler/Clash=a-b.desktop;\r\n[Added Associations]\r\nx-scheme-handler/clash=a-b.desktop;\r\n").unwrap();
        (root, path, dirs)
    }
    #[test]
    fn a_default_whose_program_is_gone_goes() {
        let (_root, path, dirs) = fixture();
        fs::write(
            dirs[0].join("a-b.desktop"),
            "[Desktop Entry]\nExec=/missing/client %u",
        )
        .unwrap();
        assert!(clear(&path, &dirs)[0].result.is_ok());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "# keep\r\n[Default Applications]\r\n[Added Associations]\r\nx-scheme-handler/clash=a-b.desktop;\r\n"
        );
        assert!(clear(&path, &dirs).is_empty())
    }
    #[test]
    fn a_default_whose_entry_is_gone_goes() {
        let (_root, path, dirs) = fixture();
        assert_eq!(clear(&path, &dirs)[0].scheme, "clash")
    }
    #[test]
    fn the_first_entry_that_is_there_opens_the_link() {
        let (_root, _, dirs) = fixture();
        fs::write(
            dirs[0].join("live.desktop"),
            "[Desktop Entry]\nExec=/bin/sh",
        )
        .unwrap();
        assert!(stale("x-scheme-handler/clash=gone.desktop;live.desktop;", &dirs).is_none())
    }
    #[test]
    fn which_program_an_entry_opens() {
        assert!(program_gone(
            "[Desktop Entry]\nExec=\"/missing/file name\" %u"
        ));
        assert!(program_gone(
            "[Desktop Entry]\nExec=/bin/sh\nTryExec=/missing/client"
        ))
    }
    #[test]
    fn a_default_it_cannot_judge_stays() {
        for entry in [
            "Exec=client",
            "Exec=\"/bad",
            "Exec=/missing/app\nDBusActivatable=true",
            "TryExec=/missing/app",
        ] {
            assert!(!program_gone(&format!("[Desktop Entry]\n{entry}")))
        }
    }
    #[test]
    fn an_entry_in_a_subdirectory_is_there() {
        let (root, path, dirs) = fixture();
        fs::create_dir(root.path().join("a")).unwrap();
        fs::write(
            root.path().join("a/b.desktop"),
            "[Desktop Entry]\nExec=/bin/sh",
        )
        .unwrap();
        assert!(clear(&path, &dirs).is_empty())
    }
    #[test]
    fn a_linked_file_is_left_alone() {
        let (root, path, dirs) = fixture();
        let link = root.path().join("link");
        std::os::unix::fs::symlink(path, &link).unwrap();
        assert!(clear(&link, &dirs).is_empty());
        assert!(link.is_symlink())
    }
    #[test]
    fn no_file_and_an_unreadable_file_are_nothing_to_do() {
        let (root, path, dirs) = fixture();
        assert!(clear(&root.path().join("missing"), &dirs).is_empty());
        fs::write(&path, [255]).unwrap();
        assert!(clear(&path, &dirs).is_empty())
    }
    #[test]
    fn a_file_it_cannot_write_stays() {
        let (_root, path, dirs) = fixture();
        let original = fs::read(&path).unwrap();
        let mut mode = fs::metadata(&path).unwrap().permissions();
        mode.set_readonly(true);
        fs::set_permissions(&path, mode).unwrap();
        assert!(clear(&path, &dirs)[0].result.is_err());
        assert_eq!(fs::read(path).unwrap(), original);
    }
    #[test]
    fn on_linux_only_the_installed_package_looks() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join(product::LINUX_UI_EXECUTABLE);
        assert!(!crate::installed_package(&exe));
        for (marker, expected) in [("deb", true), ("rpm", true), ("source", false)] {
            fs::write(root.path().join("package-format"), marker).unwrap();
            assert_eq!(crate::installed_package(&exe), expected);
        }
    }
    #[test]
    fn where_the_files_are() {
        let (path, dirs) = locations(Path::new("/home/user"), |_| Some("relative".into()));
        assert_eq!(path, Path::new("/home/user/.config/mimeapps.list"));
        assert_eq!(dirs[0], Path::new("/home/user/.local/share/applications"))
    }
}
