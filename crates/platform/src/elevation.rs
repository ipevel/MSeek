use client::{ErrorCode, KernelError};
type Result = std::result::Result<(), KernelError>;
fn error(code: ErrorCode, message: impl ToString) -> KernelError {
    KernelError {
        code,
        message: message.to_string(),
        retryable: false,
    }
}

#[cfg(any(target_os = "linux", test))]
fn admin(groups: Option<&str>) -> bool {
    groups.is_some_and(|names| {
        names
            .split_whitespace()
            .any(|name| matches!(name, "sudo" | "wheel" | "admin"))
    })
}
#[cfg(any(target_os = "linux", all(test, unix)))]
fn user_groups() -> Option<String> {
    std::process::Command::new("/usr/bin/id")
        .arg("-Gn")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
}
pub fn is_administrator() -> bool {
    #[cfg(target_os = "linux")]
    return admin(user_groups().as_deref());
    #[cfg(windows)]
    return windows::admin();
    #[cfg(not(any(windows, target_os = "linux")))]
    false
}

pub struct TakeOverHelper;

pub fn service(action: &str) -> std::result::Result<bool, KernelError> {
    if !matches!(
        action,
        "status" | "enable" | "disable" | "restart" | "uninstall"
    ) {
        return Err(error(
            ErrorCode::UnsupportedMethod,
            "Unknown service action",
        ));
    }
    #[cfg(target_os = "linux")]
    return linux::service(action);
    #[cfg(windows)]
    return windows::service(action);
    #[cfg(not(any(windows, target_os = "linux")))]
    Err(error(ErrorCode::UnsupportedMethod, "No system service"))
}

#[cfg(any(target_os = "linux", test))]
fn systemctl(action: &str) -> Vec<String> {
    let socket = format!("{}.socket", product::LINUX_UNIT);
    let unit = format!("{}.service", product::LINUX_UNIT);
    match action {
        "enable" => vec!["enable".into(), "--now".into(), socket],
        "disable" => vec!["stop".into(), unit, socket],
        "restart" => vec!["restart".into(), unit, socket],
        "uninstall" => vec!["disable".into(), "--now".into(), socket],
        _ => vec!["is-active".into(), "--quiet".into(), socket, unit],
    }
}

#[test]
fn control_is_scoped_to_packaged_units() {
    assert_eq!(
        systemctl("disable"),
        ["stop", "mseek.service", "mseek.socket"]
    );
    assert_eq!(
        systemctl("uninstall"),
        ["disable", "--now", "mseek.socket"]
    );
    assert!(service("other").is_err());
}
#[cfg(any(windows, test))]
fn windows_service(exe: &std::path::Path) -> std::path::PathBuf {
    exe.with_file_name(product::SERVICE_EXECUTABLE)
}
#[cfg(not(any(windows, target_os = "linux")))]
fn unsupported() -> Result {
    Err(error(
        ErrorCode::UnsupportedMethod,
        "take-over is not supported",
    ))
}
#[async_trait::async_trait]
impl client::ElevatedHelper for TakeOverHelper {
    async fn run(&self) -> Result {
        #[cfg(windows)]
        let run = windows::run;
        #[cfg(target_os = "linux")]
        let run = linux::run;
        #[cfg(any(windows, target_os = "linux"))]
        return tokio::task::spawn_blocking(run)
            .await
            .map_err(|reason| error(ErrorCode::TakeOverFailed, reason))?;
        #[cfg(not(any(windows, target_os = "linux")))]
        unsupported()
    }
}

#[cfg(any(windows, target_os = "linux", test))]
fn outcome(status: u32, stderr: &str, polkit: bool) -> Result {
    let reason = stderr.trim().lines().next_back().map(str::trim);
    match status {
        0 => Ok(()),
        126 if polkit => Err(error(
            ErrorCode::Cancelled,
            "the authentication dialog was dismissed",
        )),
        127 if polkit => Err(error(
            ErrorCode::NotAuthorized,
            reason.unwrap_or("pkexec: not authorized"),
        )),
        _ => Err(error(
            ErrorCode::TakeOverFailed,
            reason
                .map(str::to_owned)
                .unwrap_or_else(|| format!("the take-over helper exited with status {status}")),
        )),
    }
}

#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux {
    #[cfg(target_os = "linux")]
    use super::*;
    use std::{
        io::{self, Read, Seek, SeekFrom},
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    fn execute(command: &mut Command, timeout: Duration) -> io::Result<(u32, String)> {
        let mut log = tempfile::tempfile()?;
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log.try_clone()?)
            .spawn()?;
        let start = Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                let length = log.metadata()?.len();
                log.seek(SeekFrom::Start(length.saturating_sub(4096)))?;
                let mut bytes = Vec::new();
                log.take(4096).read_to_end(&mut bytes)?;
                return Ok((
                    status.code().unwrap_or(-1) as u32,
                    String::from_utf8_lossy(&bytes).into_owned(),
                ));
            }
            if start.elapsed() >= timeout {
                let _ = child.kill();
                let _ = child.wait();
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    fn command() -> Command {
        let mut command = Command::new("/usr/bin/pkexec");
        command.args([product::LINUX_SERVICE_PATH, "-take-over"]);
        command
    }
    #[cfg(target_os = "linux")]
    pub(super) fn service(action: &str) -> std::result::Result<bool, KernelError> {
        let failed = |reason| error(ErrorCode::OperationFailed, reason);
        if action != "status" {
            let mut command = Command::new("/usr/bin/pkexec");
            command.arg("/usr/bin/systemctl").args(systemctl(action));
            let (status, stderr) =
                execute(&mut command, Duration::from_secs(300)).map_err(failed)?;
            outcome(status, &stderr, true).map_err(service_error)?;
        }
        let status = Command::new("/usr/bin/systemctl")
            .args(systemctl("status"))
            .status()
            .map_err(failed)?;
        match status.code() {
            Some(0) => Ok(true),
            Some(3 | 4) => Ok(false),
            _ => Err(error(ErrorCode::OperationFailed, "Cannot query systemd")),
        }
    }
    #[cfg(target_os = "linux")]
    pub(super) fn run() -> Result {
        let (status, stderr) = execute(&mut command(), Duration::from_secs(300))
            .map_err(|reason| error(ErrorCode::TakeOverFailed, reason))?;
        outcome(status, &stderr, true)
    }
    #[test]
    fn pkexec_runs_the_take_over_helper() {
        assert_eq!(
            command().get_args().collect::<Vec<_>>(),
            [product::LINUX_SERVICE_PATH, "-take-over"]
        )
    }
    #[test]
    fn the_real_runner_reads_the_exit_status_and_errors() {
        assert_eq!(
            execute(
                Command::new("/bin/sh").args(["-c", "echo failure >&2; exit 42"]),
                Duration::from_secs(2)
            )
            .unwrap(),
            (42, "failure\n".into())
        )
    }
    #[test]
    fn run_elevated_stops_waiting_for_a_helper_that_does_not_finish() {
        assert_eq!(
            execute(Command::new("/bin/sleep").arg("5"), Duration::ZERO)
                .unwrap_err()
                .kind(),
            io::ErrorKind::TimedOut
        )
    }
}

#[cfg(any(windows, target_os = "linux"))]
fn service_error(mut failure: KernelError) -> KernelError {
    if failure.code == ErrorCode::TakeOverFailed {
        failure = error(ErrorCode::OperationFailed, "Service control failed");
    }
    failure
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    use windows_sys::{
        Win32::{
            Foundation::*,
            Security::*,
            System::Threading::*,
            UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
        },
        core::w,
    };
    pub(super) fn admin() -> bool {
        unsafe {
            let mut token = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0 {
                let mut kind = 0i32;
                let mut length = 0;
                let success = GetTokenInformation(
                    token,
                    TokenElevationType,
                    (&raw mut kind).cast(),
                    size_of_val(&kind) as u32,
                    &mut length,
                );
                CloseHandle(token);
                if success != 0
                    && (kind == TokenElevationTypeFull || kind == TokenElevationTypeLimited)
                {
                    return true;
                }
            }
            IsUserAnAdmin() != 0
        }
    }
    pub(super) fn run() -> Result {
        let failed = |reason| error(ErrorCode::TakeOverFailed, reason);
        let service = windows_service(&std::env::current_exe().map_err(failed)?);
        elevate(&service, "-take-over")
    }
    pub(super) fn service(action: &str) -> std::result::Result<bool, KernelError> {
        use std::os::windows::ffi::OsStringExt;
        let mut buffer = [0u16; 32768];
        let length = unsafe {
            windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        } as usize;
        if length == 0 || length >= buffer.len() {
            return Err(error(
                ErrorCode::OperationFailed,
                "Missing system directory",
            ));
        }
        let system = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length]));
        let shell = system.join(r"WindowsPowerShell\v1.0\powershell.exe");
        let name = product::SERVICE_NAME;
        let command = match action {
            "enable" => "Start-Service $name",
            "restart" => "Restart-Service $name",
            "disable" => "Stop-Service $name",
            "uninstall" => "Stop-Service $name; & $sc delete $name; exit $LASTEXITCODE",
            _ => "",
        };
        if !command.is_empty() {
            let args = format!(
                r#"-NoProfile -NonInteractive -Command "$ErrorActionPreference='Stop'; $name='{name}'; $sc='{}'; {command}""#,
                system.join("sc.exe").display()
            );
            elevate(&shell, &args).map_err(service_error)?;
        }
        let status = std::process::Command::new(shell).args(["-NoProfile", "-NonInteractive", "-Command", &format!("if ((Get-Service -Name '{name}' -ErrorAction SilentlyContinue).Status -eq 'Running') {{ exit 0 }}; exit 3")]).status().map_err(|reason| error(ErrorCode::OperationFailed, reason))?;
        match status.code() {
            Some(0) => Ok(true),
            Some(3) => Ok(false),
            _ => Err(error(ErrorCode::OperationFailed, "Cannot query service")),
        }
    }
    fn elevate(service: &std::path::Path, arguments: &str) -> Result {
        let failed = |reason| error(ErrorCode::TakeOverFailed, reason);
        let parameters: Vec<_> = arguments.encode_utf16().chain([0]).collect();
        let path: Vec<_> = service.as_os_str().encode_wide().chain([0]).collect();
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: path.as_ptr(),
            lpParameters: parameters.as_ptr(),
            nShow: SW_HIDE,
            ..Default::default()
        };
        unsafe {
            if ShellExecuteExW(&mut info) == 0 {
                let reason = std::io::Error::last_os_error();
                return Err(if reason.raw_os_error() == Some(ERROR_CANCELLED as i32) {
                    error(
                        ErrorCode::Cancelled,
                        "the authentication dialog was dismissed",
                    )
                } else {
                    failed(reason)
                });
            }
            if info.hProcess.is_null() {
                return Err(error(ErrorCode::TakeOverFailed, "missing helper process"));
            }
            let mut status = 0;
            let result = match WaitForSingleObject(info.hProcess, 60000) {
                WAIT_OBJECT_0 if GetExitCodeProcess(info.hProcess, &mut status) != 0 => {
                    outcome(status, "", false)
                }
                WAIT_TIMEOUT => Err(error(
                    ErrorCode::TakeOverFailed,
                    "the take-over helper timed out",
                )),
                _ => Err(failed(std::io::Error::last_os_error())),
            };
            CloseHandle(info.hProcess);
            result
        }
    }
}
#[test]
fn the_helper_is_the_service() {
    let exe = std::env::current_exe().unwrap();
    assert_eq!(
        windows_service(&exe),
        exe.parent().unwrap().join("mseek-service.exe")
    );
    assert!(product::LINUX_SERVICE_PATH.ends_with(product::LINUX_SERVICE_EXECUTABLE));
}
#[cfg(not(any(windows, target_os = "linux")))]
#[test]
fn uac_needs_windows() {
    assert_eq!(
        unsupported().unwrap_err().code,
        ErrorCode::UnsupportedMethod
    );
}
#[cfg(unix)]
#[test]
fn the_users_own_groups() {
    let primary = std::process::Command::new("/usr/bin/id")
        .arg("-gn")
        .output()
        .unwrap();
    let name = String::from_utf8(primary.stdout).unwrap();
    assert!(
        user_groups()
            .unwrap()
            .split_whitespace()
            .any(|group| group == name.trim())
    );
}
#[cfg(windows)]
#[test]
fn an_elevated_user_is_an_administrator() {
    if unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0 {
        assert!(is_administrator());
    }
}
#[test]
fn who_polkit_asks_as_an_administrator() {
    for name in ["sudo", "wheel", "admin"] {
        assert!(admin(Some(name)))
    }
    assert!(!admin(Some("adm users lpadmin")))
}
#[test]
fn groups_that_cannot_be_read_make_no_administrator() {
    assert!(!admin(None))
}
#[cfg(target_os = "macos")]
#[test]
fn macos_has_no_take_over() {
    assert!(!is_administrator())
}
#[test]
fn pkexec_failures() {
    assert_eq!(
        outcome(126, "", true).unwrap_err().code,
        ErrorCode::Cancelled
    );
    assert_eq!(
        outcome(127, "", true).unwrap_err().code,
        ErrorCode::NotAuthorized
    );
    assert_eq!(
        outcome(1, "start\nfailed\n", true).unwrap_err().message,
        "failed"
    )
}
#[test]
fn run_elevated_returns_the_exit_status() {
    assert!(outcome(0, "", false).is_ok());
    assert_eq!(
        outcome(126, "", false).unwrap_err().code,
        ErrorCode::TakeOverFailed
    )
}
