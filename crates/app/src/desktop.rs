use super::*;

pub struct DesktopService {
    tunnel: TunnelService,
    available: watch::Sender<bool>,
}

fn menu(state: &TunnelState, zh: bool) -> TrayModel {
    use platform::tray::TrayAction;
    let toggle = match state.phase {
        Phase::Connected | Phase::Recovering => Some(TrayAction::Disconnect),
        Phase::Idle | Phase::RecoveryFailed => Some(TrayAction::Connect),
        _ => None,
    };
    TrayModel::new(state.phase == Phase::Connected, toggle, zh)
}
impl DesktopService {
    pub async fn service(&self, action: String) -> Result<bool, AppError> {
        let shared = &self.tunnel._shared;
        let backend = shared.backend.clone();
        let platform = shared.config.platform;
        shared
            .run(async move {
                if platform == ClientPlatform::MacOs {
                    return match action.as_str() {
                        "status" | "enable" => {
                            Ok(backend.extension_active(action == "enable").await?)
                        }
                        "disable" | "uninstall" => {
                            backend
                                .deactivate_extension(std::time::Duration::from_secs(60))
                                .await?;
                            Ok(false)
                        }
                        _ => Err(AppError::new(
                            "unsupported_method",
                            "Unsupported extension action",
                            false,
                        )),
                    };
                }
                if !matches!(platform, ClientPlatform::Windows | ClientPlatform::Linux)
                    || std::env::var_os("MSEEK_DEV_SOCKET")
                        .is_some_and(|value| !value.is_empty())
                {
                    return Err(AppError::new(
                        "unsupported_method",
                        "No installed service",
                        false,
                    ));
                }
                tokio::task::spawn_blocking(move || platform::elevation::service(&action))
                    .await
                    .map_err(|_| AppError::new("internal_error", "Service worker failed", false))?
                    .map_err(Into::into)
            })
            .await
    }
    pub(super) fn new(tunnel: TunnelService, available: watch::Sender<bool>) -> Self {
        Self { tunnel, available }
    }
    pub fn set_tray_available(&self, available: bool) {
        self.available
            .send_if_modified(|old| std::mem::replace(old, available) != available);
    }
    pub fn tray(&self) -> watch::Receiver<TrayModel> {
        let shared = &self.tunnel._shared;
        let mut state = self.tunnel.state();
        let mut settings = shared._settings.subscribe();
        let system_zh = i18n::resolve(
            i18n::LanguagePref::System,
            std::env::var("MSEEK_LANG").ok().as_deref(),
            &shared.config.ui_languages,
        ) == i18n::Lang::Zh;
        let chinese = move |value: &str| value == "zh" || value == "system" && system_zh;
        let (sender, receiver) =
            watch::channel(menu(&state.borrow(), chinese(&settings.borrow().language)));
        shared.handle.spawn(async move {
            loop {
                let changed = tokio::select! {
                    _ = sender.closed() => return,
                    change = state.changed() => change,
                    change = settings.changed() => change,
                };
                if changed.is_err() {
                    return;
                }
                let next = menu(&state.borrow(), chinese(&settings.borrow().language));
                sender.send_if_modified(|current| std::mem::replace(current, next) != *current);
            }
        });
        receiver
    }
    pub fn close_requested(&self) -> CloseAction {
        if *self.available.borrow()
            && self.tunnel._shared._settings.current().close_action == "tray"
        {
            CloseAction::Hide
        } else {
            CloseAction::Quit
        }
    }
    pub fn launched_at_login(&self) -> bool {
        self.tunnel._shared.config.launched_at_login
    }
}

#[tokio::test]
async fn closing_the_window() {
    let (_dir, _host, app) = tunnel::tests::fixture().await;
    assert!(app.desktop.launched_at_login());
    for (tray, action, expected) in [
        (true, "tray", CloseAction::Hide),
        (true, "quit", CloseAction::Quit),
        (false, "tray", CloseAction::Quit),
    ] {
        app.desktop.set_tray_available(tray);
        app.shared
            ._settings
            .update(store::SettingsPatch {
                close_action: Some(action.into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(app.desktop.close_requested(), expected);
    }
    let mut tray = app.desktop.tray();
    app.tunnel.connect().await.unwrap();
    let connected = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tray.wait_for(|model| model.connected),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(connected.items[1].label, "Disconnect");
}
