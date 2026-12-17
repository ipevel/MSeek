use super::PlatformError;
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;
#[cfg(any(windows, test))]
mod windows;

#[derive(Clone, Debug)]
pub struct SchemeOutcome {
    pub scheme: String,
    pub result: Result<(), PlatformError>,
}

pub fn clean_up() -> Vec<SchemeOutcome> {
    #[cfg(windows)]
    return windows::clean();
    #[cfg(target_os = "linux")]
    if super::graphical()
        && let Ok(exe) = std::env::current_exe()
        && exe == std::path::Path::new(product::LINUX_UI_PATH)
        && super::installed_package(&exe)
    {
        return linux::clean();
    }
    #[cfg(not(windows))]
    Vec::new()
}
