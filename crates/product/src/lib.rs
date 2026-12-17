include!(concat!(env!("OUT_DIR"), "/product.rs"));
pub const FRAME_MAGIC: [u8; 4] = *b"MSK\0";
pub const PROTOCOL_VERSION: u16 = 1;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientPlatform {
    Windows,
    MacOs,
    Linux,
    Android,
    Ios,
}
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
pub fn api_user_agent(platform: ClientPlatform) -> String {
    use ClientPlatform::*;
    let label = match platform {
        Windows => "Windows",
        MacOs => "macOS",
        Linux => "Linux",
        Android => "Android",
        Ios => "iOS",
    };
    format!("{DISPLAY_NAME}/{} ({label})", version())
}
pub fn config_user_agent(platform: ClientPlatform) -> String {
    format!("{} clash.meta", api_user_agent(platform))
}
pub fn client_header(platform: ClientPlatform) -> &'static str {
    use ClientPlatform::*;
    match platform {
        Windows => "windows",
        MacOs => "macos",
        Linux => "linux",
        Android => "android",
        Ios => "ios",
    }
}
