use super::*;
use std::{io::Write, time::Duration};
const TIMEOUT: Duration = Duration::from_secs(30);
const NS: &str = "http://schemas.microsoft.com/windows/2004/02/mit/task";
type Output = Result<(bool, String), PlatformError>;

fn definition(command: &str, user: &str) -> String {
    let escape = |value: &str| {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let user = escape(user);
    let command = escape(command);
    let name = escape(product::DISPLAY_NAME);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="{NS}">
<RegistrationInfo><Description>Opens {name} when you sign in.</Description></RegistrationInfo>
<Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
<Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
<ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority><Enabled>true</Enabled></Settings>
<Actions Context="Author"><Exec><Command>{command}</Command><Arguments>{BACKGROUND}</Arguments></Exec></Actions>
</Task>"#
    )
}
fn enabled(xml: &str) -> Result<bool, PlatformError> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|error| PlatformError::Failed(format!("unexpected schtasks output: {error}")))?;
    Ok(doc
        .root_element()
        .children()
        .find(|node| node.has_tag_name((NS, "Settings")))
        .and_then(|settings| {
            settings
                .children()
                .find(|node| node.has_tag_name((NS, "Enabled")))
        })
        .and_then(|node| node.text())
        .is_none_or(|text| !text.trim().eq_ignore_ascii_case("false")))
}
fn failed(error: std::io::Error) -> PlatformError {
    PlatformError::Failed(error.to_string())
}
struct Task<Run> {
    command: String,
    user: String,
    run: Run,
}
impl<Run: Fn(&[&str], Duration) -> Output + Send + Sync> Task<Run> {
    fn invoke(&self, action: &str, extra: &[&str]) -> Output {
        let name = format!("{} ({})", product::DISPLAY_NAME, self.user)
            .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
        let mut args = vec![action, "/TN", &name];
        args.extend_from_slice(extra);
        (self.run)(&args, TIMEOUT)
    }
}
impl<Run: Fn(&[&str], Duration) -> Output + Send + Sync> LoginItem for Task<Run> {
    fn available(&self) -> bool {
        true
    }
    fn status(&self) -> Result<LoginItemStatus, PlatformError> {
        let (ok, xml) = self.invoke("/Query", &["/XML"])?;
        Ok(status(ok && enabled(&xml)?))
    }
    fn set_enabled(&self, on: bool) -> Result<LoginItemStatus, PlatformError> {
        let (ok, message) = if on {
            let mut file = tempfile::Builder::new()
                .suffix(".xml")
                .tempfile()
                .map_err(failed)?;
            let bytes: Vec<_> = std::iter::once(0xfeff)
                .chain(definition(&self.command, &self.user).encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect();
            file.write_all(&bytes).map_err(failed)?;
            let path = file.into_temp_path();
            self.invoke(
                "/Create",
                &[
                    "/XML",
                    path.to_str().ok_or(PlatformError::Unavailable)?,
                    "/F",
                ],
            )?
        } else if self.invoke("/Query", &[])?.0 {
            self.invoke("/Delete", &["/F"])?
        } else {
            return self.status();
        };
        if !ok {
            return Err(PlatformError::Failed(message));
        }
        self.status()
    }
    fn open_settings(&self) {}
}

#[cfg(windows)]
pub(super) fn installed(exe: &Path) -> Option<impl LoginItem + use<>> {
    if !exe
        .file_name()?
        .to_str()?
        .eq_ignore_ascii_case(product::UI_EXECUTABLE)
        || !exe.with_file_name(product::SERVICE_EXECUTABLE).is_file()
    {
        return None;
    }
    let mut user = std::env::var("USERNAME")
        .ok()
        .filter(|name| !name.is_empty())?;
    if let Ok(domain) = std::env::var("USERDOMAIN")
        && !domain.is_empty()
    {
        user = format!("{domain}\\{user}");
    }
    Some(Task {
        command: exe.to_str()?.into(),
        user,
        run: schtasks,
    })
}

#[cfg(windows)]
fn schtasks(args: &[&str], timeout: Duration) -> Output {
    use std::{
        io::{Read, Seek},
        os::windows::process::CommandExt,
        process::Command,
        time::Instant,
    };
    let mut output = tempfile::tempfile().map_err(failed)?;
    let mut child = Command::new("schtasks.exe")
        .args(args)
        .creation_flags(0x08000000)
        .stdout(output.try_clone().map_err(failed)?)
        .stderr(output.try_clone().map_err(failed)?)
        .spawn()
        .map_err(failed)?;
    let start = Instant::now();
    let result = loop {
        if let Some(exit) = child.try_wait().map_err(failed)? {
            break exit;
        }
        if start.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PlatformError::Failed(
                "schtasks did not finish within 30 s".into(),
            ));
        }
        std::thread::park_timeout(Duration::from_millis(20));
    };
    output.rewind().map_err(failed)?;
    let mut bytes = Vec::new();
    output.read_to_end(&mut bytes).map_err(failed)?;
    let text = if bytes.starts_with(&[255, 254]) || bytes.get(1) == Some(&0) {
        String::from_utf16_lossy(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    Ok((result.success(), text.trim().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    const COMMAND: &str = r"C:\Apps & Tools\MSeek.exe";
    const USER: &str = r"DESKTOP-1\ember & co";
    #[test]
    fn task_definition() {
        let xml = definition(COMMAND, USER);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        for (tag, text) in [
            ("UserId", USER),
            ("Command", COMMAND),
            ("LogonType", "InteractiveToken"),
            ("RunLevel", "LeastPrivilege"),
            ("Arguments", "--background"),
            ("ExecutionTimeLimit", "PT0S"),
        ] {
            assert!(
                doc.descendants()
                    .any(|node| node.has_tag_name((NS, tag)) && node.text() == Some(text))
            );
        }
        assert!(enabled(&xml).unwrap());
        assert!(
            !enabled(&xml.replace("true</Enabled></Settings>", "false</Enabled></Settings>"))
                .unwrap()
        );
        assert!(enabled("broken").is_err());
    }
    #[test]
    fn scheduled_task_round_trip() {
        let data = std::sync::Mutex::new(String::new());
        let run = |args: &[&str], _: Duration| {
            assert_eq!(args[2], "MSeek (DESKTOP-1_ember & co)");
            let mut xml = data.lock().unwrap();
            match args[0] {
                "/Query" => return Ok((!xml.is_empty(), xml.clone())),
                "/Create" => {
                    let bytes = std::fs::read(args[4]).unwrap();
                    assert_eq!(&bytes[..2], &[255, 254]);
                    *xml = String::from_utf16(
                        &bytes[2..]
                            .chunks_exact(2)
                            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                            .collect::<Vec<_>>(),
                    )
                    .unwrap();
                    assert_eq!(*xml, definition(COMMAND, USER));
                }
                "/Delete" => {
                    assert!(!xml.is_empty());
                    xml.clear();
                }
                _ => panic!(),
            }
            Ok((true, String::new()))
        };
        let item = Task {
            command: COMMAND.into(),
            user: USER.into(),
            run,
        };
        assert!(!item.status().unwrap().enabled);
        assert!(item.set_enabled(true).unwrap().enabled);
        for _ in 0..2 {
            assert!(!item.set_enabled(false).unwrap().enabled);
        }
        let denied = Task {
            run: |_: &[&str], _: Duration| Ok((false, "Access is denied".into())),
            user: item.user,
            command: item.command,
        };
        assert!(
            matches!(denied.set_enabled(true),Err(PlatformError::Failed(message)) if message=="Access is denied")
        );
    }
    #[test]
    fn schtasks_that_hangs_is_given_up() {
        let item = Task {
            command: COMMAND.into(),
            user: USER.into(),
            run: |_: &[&str], timeout: Duration| {
                assert_eq!(timeout, Duration::from_secs(30));
                Err(PlatformError::Failed("did not finish".into()))
            },
        };
        assert!(
            matches!(item.status(),Err(PlatformError::Failed(message)) if message.contains("did not finish"))
        );
    }
}
