use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    let source = "../../product.json";
    println!("cargo:rerun-if-changed={source}");
    let data: serde_json::Value = serde_json::from_slice(&fs::read(source).unwrap()).unwrap();
    let get = |key: &str| {
        data.pointer(key)
            .and_then(|value| value.as_str())
            .unwrap_or_else(|| panic!("missing string {key}"))
    };
    let mut output = String::new();
    for (name, key) in [
        ("DISPLAY_NAME", "/displayName"),
        ("PRODUCT_ID", "/productId"),
        ("BUNDLE_ID", "/bundleId"),
        ("MACOS_BUNDLE_ID", "/macos/bundleId"),
        ("MACOS_DISPLAY_NAME", "/macos/displayName"),
        ("REPOSITORY", "/repository"),
        ("GOOGLE_DESKTOP_CLIENT_ID", "/googleDesktopClientId"),
        ("UPDATE_FEED_URL", "/updateFeedUrl"),
        ("SERVICE_NAME", "/windows/serviceName"),
        ("UI_EXECUTABLE", "/windows/uiExecutable"),
        ("SERVICE_EXECUTABLE", "/windows/serviceExecutable"),
        ("LINUX_INSTALL_DIR", "/linux/installDir"),
        ("LINUX_UI_EXECUTABLE", "/linux/uiExecutable"),
        ("LINUX_SERVICE_EXECUTABLE", "/linux/serviceExecutable"),
        ("LINUX_UNIT", "/linux/unit"),
        ("LINUX_SOCKET", "/linux/socket"),
        ("LINUX_STATE_DIR", "/linux/stateDir"),
        ("LINUX_DESKTOP_ID", "/linux/desktopId"),
        ("LINUX_TUN_DEVICE", "/linux/tunDevice"),
        ("WINDOWS_SIGNER", "/signing/windowsSigner"),
        ("WINDOWS_SIGNER_EKU", "/signing/windowsSignerEku"),
        ("LINUX_UPDATE_KEY", "/signing/linuxUpdateKey"),
        ("APPLE_TEAM_ID", "/signing/appleTeamId"),
    ] {
        writeln!(
            output,
            "/// Product identifier from `{key}`.\npub const {name}: &str = {:?};",
            get(key)
        )
        .unwrap();
    }
    for (name, key) in [
        ("LINUX_ROUTE_TABLE", "routeTable"),
        ("LINUX_RULE_INDEX", "ruleIndex"),
    ] {
        let value = data["linux"][key]
            .as_u64()
            .filter(|value| *value > 0)
            .unwrap();
        writeln!(
            output,
            "/// Linux policy routing `{key}`.\npub const {name}: u32 = {value};"
        )
        .unwrap();
    }
    let hosts = data["routingHosts"].as_array().unwrap();
    assert!((1..=6).contains(&hosts.len()));
    output.push_str("/// Rules branch bases, operators and hops.\npub const ROUTING_HOSTS: &[(&str, &str, u8)] = &[\n");
    for host in hosts {
        let base = host["base"].as_str().unwrap();
        assert!(base.starts_with("https://"));
        let operator = host["operator"].as_str().unwrap();
        let hops = host["hops"].as_u64().unwrap();
        writeln!(output, "({base:?}, {operator:?}, {hops}),").unwrap();
    }
    output.push_str("];\n");
    let schemes: [String; 4] = serde_json::from_value(data["urlSchemes"].clone()).unwrap();
    writeln!(
        output,
        "/// Registered deep-link schemes.\npub const URL_SCHEMES: [&str;4] = {schemes:?};"
    )
    .unwrap();
    for (name, value) in [
        (
            "PIPE_NAME",
            format!(
                r"\\.\pipe\ProtectedPrefix\Administrators\{}",
                get("/productId")
            ),
        ),
        (
            "LINUX_UI_PATH",
            format!(
                "{}/{}",
                get("/linux/installDir"),
                get("/linux/uiExecutable")
            ),
        ),
        (
            "LINUX_SERVICE_PATH",
            format!(
                "{}/{}",
                get("/linux/installDir"),
                get("/linux/serviceExecutable")
            ),
        ),
    ] {
        writeln!(
            output,
            "/// Absolute product path for `{name}`.\npub const {name}: &str = {value:?};"
        )
        .unwrap();
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("product.rs"),
        output,
    )
    .unwrap();
}
