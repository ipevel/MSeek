use product::*;
use std::collections::BTreeMap;

#[test]
fn only_macos_has_a_separate_desktop_identity() {
    assert_eq!(MACOS_BUNDLE_ID, "org.mseek.mac");
    assert_eq!(MACOS_DISPLAY_NAME, "MSeek for Mac");
    assert_eq!(BUNDLE_ID, "org.mseek.app");
    assert_eq!(DISPLAY_NAME, "MSeek");
    for (manifest, id, name) in [
        (
            include_str!("../../../app/macos/nsh.json"),
            MACOS_BUNDLE_ID,
            MACOS_DISPLAY_NAME,
        ),
        (
            include_str!("../../../app/windows/nsh.json"),
            BUNDLE_ID,
            DISPLAY_NAME,
        ),
        (
            include_str!("../../../app/linux/nsh.json"),
            BUNDLE_ID,
            DISPLAY_NAME,
        ),
        (
            include_str!("../../../app/android/nsh.json"),
            BUNDLE_ID,
            DISPLAY_NAME,
        ),
    ] {
        let metadata: serde_json::Value = serde_json::from_str(manifest).unwrap();
        assert_eq!(metadata["id"], id);
        assert_eq!(metadata["name"], name);
    }
}

#[test]
fn the_go_identifiers_are_generated_from_product_json() {
    let go = include_str!("../../../core/internal/product/product_gen.go");
    let actual: BTreeMap<_, _> = go
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with("//"))
        .filter_map(|line| line.trim_start_matches("var ").split_once('='))
        .map(|(key, value)| (key.trim(), value.trim().to_owned()))
        .collect();
    let mut expected = BTreeMap::from([
        ("PipeName", format!("`{PIPE_NAME}`")),
        ("LinuxRouteTable", LINUX_ROUTE_TABLE.to_string()),
        ("LinuxRuleIndex", LINUX_RULE_INDEX.to_string()),
    ]);
    for (name, value) in [
        ("DisplayName", DISPLAY_NAME),
        ("ServiceName", SERVICE_NAME),
        ("UIExecutable", UI_EXECUTABLE),
        ("LinuxInstallDir", LINUX_INSTALL_DIR),
        ("LinuxUIExecutable", LINUX_UI_EXECUTABLE),
        ("LinuxServiceExecutable", LINUX_SERVICE_EXECUTABLE),
        ("LinuxUIPath", LINUX_UI_PATH),
        ("LinuxServicePath", LINUX_SERVICE_PATH),
        ("LinuxUnit", LINUX_UNIT),
        ("LinuxSocket", LINUX_SOCKET),
        ("LinuxStateDir", LINUX_STATE_DIR),
        ("LinuxDesktopID", LINUX_DESKTOP_ID),
        ("LinuxTunDevice", LINUX_TUN_DEVICE),
        ("WindowsSigner", WINDOWS_SIGNER),
        ("WindowsSignerEKU", WINDOWS_SIGNER_EKU),
        ("LinuxUpdateKey", LINUX_UPDATE_KEY),
    ] {
        expected.insert(name, format!("{value:?}"));
    }
    assert_eq!(actual, expected);
}
