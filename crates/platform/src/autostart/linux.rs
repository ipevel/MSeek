use super::*;
use product::{DISPLAY_NAME, LINUX_DESKTOP_ID, LINUX_UI_PATH};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
};

pub(super) struct Entry(PathBuf);

fn directory(config: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    Some(
        config
            .filter(|path| path.is_absolute())
            .or_else(|| home.map(|path| path.join(".config")))?
            .join("autostart"),
    )
}

pub(super) fn installed(exe: &Path) -> Option<Entry> {
    if !crate::installed_package(exe) {
        return None;
    }
    Some(Entry(directory(
        std::env::var_os("XDG_CONFIG_HOME").map(Into::into),
        std::env::home_dir(),
    )?))
}

fn contents() -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName={DISPLAY_NAME}\nComment=Opens {DISPLAY_NAME} when you sign in.\nExec={LINUX_UI_PATH} {BACKGROUND}\nTryExec={LINUX_UI_PATH}\nIcon={LINUX_DESKTOP_ID}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    )
}

fn enabled(text: &str) -> bool {
    let mut main = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            main = line == "[Desktop Entry]";
        } else if main
            && let Some((key, value)) = line.split_once('=')
            && matches!(
                (key.trim(), value.trim().to_ascii_lowercase().as_str()),
                ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false")
            )
        {
            return false;
        }
    }
    true
}

impl Entry {
    fn path(&self) -> PathBuf {
        self.0.join(format!("{LINUX_DESKTOP_ID}.desktop"))
    }
    fn error(&self, error: io::Error) -> PlatformError {
        PlatformError::Failed(format!("{}: {error}", self.path().display()))
    }
    fn write(&self) -> io::Result<()> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.0)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.0)?;
        file.write_all(contents().as_bytes())?;
        file.persist(self.path())?;
        Ok(())
    }
}
impl LoginItem for Entry {
    fn available(&self) -> bool {
        true
    }
    fn status(&self) -> Result<LoginItemStatus, PlatformError> {
        match fs::read(self.path()) {
            Ok(data) => Ok(status(enabled(&String::from_utf8_lossy(&data)))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(status(false)),
            Err(error) => Err(self.error(error)),
        }
    }
    fn set_enabled(&self, on: bool) -> Result<LoginItemStatus, PlatformError> {
        if on {
            self.write().map_err(|error| self.error(error))?;
        } else if let Err(error) = fs::remove_file(self.path())
            && error.kind() != io::ErrorKind::NotFound
        {
            return Err(self.error(error));
        }
        self.status()
    }
    fn open_settings(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_entry_starts_the_installed_ui_in_the_background() {
        let root = tempfile::tempdir().unwrap();
        let item = Entry(root.path().join("config/autostart"));
        assert!(item.available() && !item.status().unwrap().enabled);
        for _ in 0..2 {
            assert!(item.set_enabled(true).unwrap().enabled);
        }
        assert_eq!(item.path(), item.0.join("org.mseek.app.desktop"));
        let text = fs::read_to_string(item.path()).unwrap();
        assert!(text.starts_with("[Desktop Entry]\nType=Application\n"));
        assert!(text.contains(&format!(
            "Exec={LINUX_UI_PATH} --background\nTryExec={LINUX_UI_PATH}\nIcon={LINUX_DESKTOP_ID}\n"
        )));
        assert!(text.contains("X-GNOME-Autostart-enabled=true"));
        assert_eq!(fs::read_dir(&item.0).unwrap().count(), 1);
        for _ in 0..2 {
            assert!(!item.set_enabled(false).unwrap().enabled);
        }
        assert!(!item.path().exists());
    }
    #[test]
    fn an_entry_the_user_turned_off() {
        for (line, on) in [
            ("", true),
            ("Hidden=true", false),
            ("Hidden=false", true),
            ("X-GNOME-Autostart-enabled=false", false),
        ] {
            assert_eq!(enabled(&format!("[Desktop Entry]\n{line}")), on);
        }
    }
    #[test]
    fn keys_of_other_groups_do_not_count() {
        assert!(enabled(
            &(contents() + "[Desktop Action quit]\nHidden=true")
        ));
    }
    #[test]
    fn an_entry_turned_off_elsewhere_reads_as_off() {
        let root = tempfile::tempdir().unwrap();
        let item = Entry(root.path().into());
        item.set_enabled(true).unwrap();
        fs::write(
            item.path(),
            contents().replace("enabled=true", "enabled=false"),
        )
        .unwrap();
        assert!(!item.status().unwrap().enabled);
        assert!(item.set_enabled(true).unwrap().enabled);
    }
    #[test]
    fn failures_are_login_item_errors() {
        let root = tempfile::tempdir().unwrap();
        let item = Entry(root.path().join("blocked"));
        fs::write(&item.0, "").unwrap();
        assert!(
            matches!(item.set_enabled(true),Err(PlatformError::Failed(message)) if message.contains("blocked"))
        );
        assert!(item.status().is_err());
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
    #[test]
    fn where_the_entries_are() {
        for config in [None, Some("cfg".into())] {
            assert_eq!(
                directory(config, Some("/home/me".into())).unwrap(),
                Path::new("/home/me/.config/autostart")
            );
        }
        assert_eq!(
            directory(Some("/srv/alice".into()), None).unwrap(),
            Path::new("/srv/alice/autostart")
        );
    }
    #[test]
    fn only_the_installed_package_opens_at_login() {
        let root = tempfile::tempdir().unwrap();
        let exe = root.path().join(product::LINUX_UI_EXECUTABLE);
        assert!(installed(&exe).is_none());
        for (marker, ok) in [("zip", false), ("rpm\n", true), ("deb", true)] {
            fs::write(root.path().join("package-format"), marker).unwrap();
            assert_eq!(installed(&exe).is_some(), ok);
        }
    }
}
