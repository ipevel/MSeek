use super::*;
use std::{io, path::Path};

fn candidates(command: &str, env: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut expanded = String::new();
    let mut rest = command;
    while let Some((head, tail)) = rest.split_once('%') {
        expanded.push_str(head);
        if let Some((name, after)) = tail.split_once('%')
            && !name.contains('=')
            && let Some(value) = env(&name.to_ascii_uppercase())
        {
            expanded.push_str(&value);
            rest = after
        } else {
            expanded.push('%');
            rest = tail
        }
    }
    expanded.push_str(rest);
    let text = expanded.trim();
    let mut paths = vec![];
    let mut add = |path: &str| {
        if !matches!(path.as_bytes(),[drive,b':',b'\\'|b'/',..] if drive.is_ascii_alphabetic())
            || path[2..].contains(['"', '<', '>', '|', '*', '?', ':'])
            || (paths.is_empty() && path.contains('%'))
        {
            return false;
        }
        paths.push(path.to_owned());
        if Path::new(path.rsplit(['\\', '/']).next().unwrap())
            .extension()
            .is_none()
        {
            paths.push(format!("{path}.exe"))
        }
        true
    };
    if let Some(quoted) = text.strip_prefix('"') {
        if let Some((path, _)) = quoted.split_once('"') {
            add(path);
        }
    } else {
        for end in text
            .match_indices(' ')
            .map(|(index, _)| index)
            .chain([text.len()])
        {
            if !add(&text[..end]) {
                break;
            }
        }
    }
    paths
}
fn stale(paths: &[String], exists: impl Fn(&str) -> io::Result<bool>) -> io::Result<bool> {
    let Some(first) = paths.first() else {
        return Ok(false);
    };
    if !exists(&first[..3])? {
        return Ok(false);
    }
    for path in paths {
        if exists(path)? {
            return Ok(false);
        }
    }
    Ok(true)
}
fn clear(
    read: impl Fn(&str) -> io::Result<String>,
    delete: impl Fn(&str) -> io::Result<()>,
    exists: impl Fn(&str) -> io::Result<bool>,
) -> Vec<SchemeOutcome> {
    product::URL_SCHEMES
        .into_iter()
        .filter_map(|scheme| {
            let check = || -> io::Result<bool> {
                let command = match read(scheme) {
                    Err(reason) if reason.kind() == io::ErrorKind::NotFound => return Ok(false),
                    other => other?,
                };
                if !stale(
                    &candidates(&command, |key| std::env::var(key).ok()),
                    &exists,
                )? || read(scheme)? != command
                {
                    return Ok(false);
                }
                delete(scheme)?;
                Ok(true)
            };
            match check() {
                Ok(false) => None,
                result => Some(SchemeOutcome {
                    scheme: scheme.into(),
                    result: result
                        .map(drop)
                        .map_err(|reason| PlatformError::Failed(reason.to_string())),
                }),
            }
        })
        .collect()
}
#[cfg(windows)]
pub(super) fn clean() -> Vec<SchemeOutcome> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    clean_under(&root)
}
#[cfg(windows)]
fn clean_under(root: &winreg::RegKey) -> Vec<SchemeOutcome> {
    use winreg::enums::{REG_EXPAND_SZ, REG_SZ};
    clear(
        |scheme| {
            let raw = root
                .open_subkey(format!(r"Software\Classes\{scheme}\shell\open\command"))?
                .get_raw_value("")?;
            if !matches!(raw.vtype, REG_SZ | REG_EXPAND_SZ) || !raw.bytes.len().is_multiple_of(2) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let words: Vec<_> = raw
                .bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect();
            let command = String::from_utf16(&words).map_err(|_| io::ErrorKind::InvalidData)?;
            let command = command.trim_end_matches('\0');
            if command.contains(char::is_control) {
                return Err(io::ErrorKind::InvalidData.into());
            }
            Ok(command.into())
        },
        |scheme| root.delete_subkey_all(format!(r"Software\Classes\{scheme}")),
        |path| Path::new(path).try_exists(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file_system_answer() {
        let paths = candidates(r"C:\gone.exe", |_| None);
        assert!(stale(&paths, |_| Err(io::ErrorKind::PermissionDenied.into())).is_err());
        assert!(!stale(&paths, |_| Ok(true)).unwrap());
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    #[test]
    fn only_windows_own_platform_looks() {
        assert!(super::super::clean_up().is_empty());
    }
    #[cfg(windows)]
    #[test]
    fn the_registry_under_a_scratch_key() -> io::Result<()> {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let dir = tempfile::tempdir()?;
        let scratch = format!(
            r"Software\MSeekTest-{}",
            dir.path().file_name().unwrap().to_string_lossy()
        );
        let (key, _) = root.create_subkey(&scratch)?;
        let (command, _) = key.create_subkey(r"Software\Classes\clash\shell\open\command")?;
        command.set_value(
            "",
            &format!("\"{}\" \"%1\"", dir.path().join("gone.exe").display()),
        )?;
        drop(command);
        let outcomes = clean_under(&key);
        let removed = key.open_subkey(r"Software\Classes\clash").is_err();
        drop(key);
        root.delete_subkey_all(scratch)?;
        assert!(removed && outcomes.len() == 1 && outcomes[0].result.is_ok());
        Ok(())
    }
    #[test]
    fn where_the_program_may_be() {
        assert_eq!(
            candidates(r#""%Root%\Clash Party.exe" "%1""#, |key| (key == "ROOT")
                .then(|| r"C:\Apps".into())),
            [r"C:\Apps\Clash Party.exe"]
        );
        assert_eq!(
            candidates(r#"C:\Program Files\app.exe "%1""#, |_| None),
            [
                r"C:\Program",
                r"C:\Program.exe",
                r"C:\Program Files\app.exe"
            ]
        )
    }
    #[test]
    fn commands_that_name_no_certain_program() {
        for command in [
            "",
            "clash.exe",
            r"C:app.exe",
            r"\\server\share\app.exe",
            r"%UNSET%\app",
            r#""C:\no end"#,
        ] {
            assert!(candidates(command, |_| None).is_empty())
        }
    }
    #[test]
    fn whether_the_program_is_gone() {
        let paths = candidates(r"C:\app", |_| None);
        assert!(stale(&paths, |path| Ok(path.len() == 3)).unwrap());
        assert!(!stale(&paths, |_| Ok(false)).unwrap());
        assert!(!stale(&paths, |path| Ok(path.len() == 3 || path.ends_with(".exe"))).unwrap())
    }
    #[test]
    fn only_registrations_of_a_missing_program_go() {
        let result = clear(
            |scheme| Ok(format!(r"C:\{scheme}.exe")),
            |scheme| {
                assert_eq!(scheme, "clash");
                Ok(())
            },
            |path| Ok(path != r"C:\clash.exe"),
        );
        assert_eq!(result.len(), 1)
    }
    #[test]
    fn no_registration_of_its_own_is_nothing_to_do() {
        assert!(
            clear(
                |_| Err(io::ErrorKind::NotFound.into()),
                |_| panic!(),
                |_| panic!()
            )
            .is_empty()
        )
    }
    #[test]
    fn a_command_it_cannot_read_stays() {
        assert!(clear(|_| Ok(String::new()), |_| panic!(), |_| panic!()).is_empty())
    }
    #[test]
    fn failures_leave_that_scheme_and_go_on() {
        let results = clear(
            |_| Ok(r"C:\gone.exe".into()),
            |scheme| {
                if scheme == "mseek" {
                    Err(io::ErrorKind::PermissionDenied.into())
                } else {
                    Ok(())
                }
            },
            |path| Ok(path.len() == 3),
        );
        assert!(results[0].result.is_err());
        assert!(results[1].result.is_ok())
    }
}
