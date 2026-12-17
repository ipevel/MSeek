#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayItem {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayModel {
    pub connected: bool,
    pub items: Vec<TrayItem>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Connect,
    Disconnect,
    Quit,
}
impl TrayModel {
    pub fn new(connected: bool, toggle: Option<TrayAction>, zh: bool) -> Self {
        let item = |id: &str, en: &str, chinese: &str, enabled, checked| TrayItem {
            id: id.into(),
            label: if zh { chinese } else { en }.into(),
            enabled,
            checked,
        };
        let toggle = match toggle {
            Some(TrayAction::Disconnect) => item("toggle", "Disconnect", "断开连接", true, true),
            _ => item(
                "toggle",
                "Connect",
                "连接",
                toggle == Some(TrayAction::Connect),
                false,
            ),
        };
        Self {
            connected,
            items: vec![
                item("show", "Open main window", "打开主窗口", true, false),
                toggle,
                item("quit", "Quit", "退出", true, false),
            ],
        }
    }
    pub fn action(&self, id: &str) -> Option<TrayAction> {
        let item = self
            .items
            .iter()
            .find(|item| item.id == id && item.enabled)?;
        match id {
            "show" => Some(TrayAction::Show),
            "quit" => Some(TrayAction::Quit),
            "toggle" if item.checked => Some(TrayAction::Disconnect),
            "toggle" => Some(TrayAction::Connect),
            _ => None,
        }
    }
}

#[test]
fn the_session_bus_is_where_libdbus_looks() {
    use crate::bus_address;
    let root = tempfile::tempdir().unwrap();
    let runtime = Some(root.path());
    assert_eq!(bus_address(None, runtime), None);
    let bus = root.path().join("bus");
    std::fs::write(&bus, []).unwrap();
    assert_eq!(
        bus_address(None, runtime),
        Some(format!("unix:path={}", bus.display()))
    );
    assert_eq!(
        bus_address(Some("unix:path=/x".into()), runtime).as_deref(),
        Some("unix:path=/x")
    );
}
#[test]
fn disabled_actions_are_not_dispatched() {
    assert_eq!(TrayModel::new(false, None, false).action("toggle"), None);
    assert_eq!(
        TrayModel::new(false, Some(TrayAction::Disconnect), true).action("toggle"),
        Some(TrayAction::Disconnect)
    )
}
