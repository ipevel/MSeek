use std::sync::Arc;
mod adapters;
mod cloud;
#[cfg(all(test, feature = "foreign"))]
mod tests;
mod values;
uniffi::setup_scaffolding!();
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{detail}")]
    Failed {
        code: String,
        detail: String,
        retryable: bool,
        retry_after_s: Option<f64>,
    },
    #[error("Operation cancelled")]
    Cancelled,
    #[error("Operation timed out")]
    Timeout,
    #[error("Tunnel not configured")]
    NotConfigured,
    #[error("Tunnel disconnected")]
    NotConnected,
}
impl FfiError {
    pub fn code(&self) -> &str {
        match self {
            Self::Failed { code, .. } => code,
            Self::Cancelled => "cancelled",
            Self::Timeout => "timeout",
            Self::NotConfigured => "not_configured",
            Self::NotConnected => "not_connected",
        }
    }
}

#[derive(Clone, uniffi::Enum)]
pub enum Platform {
    MacOs,
    Windows,
    Linux,
    Android,
    Ios,
}
#[derive(Clone, uniffi::Enum)]
pub enum Mode {
    Rule,
    Global,
    Direct,
}
#[derive(Clone, uniffi::Enum)]
pub enum Takeover {
    Settings,
    Tun,
    None,
}
#[derive(Clone, uniffi::Enum)]
pub enum Phase {
    Idle,
    Connecting,
    Connected,
    Disconnecting,
    Recovering,
    RecoveryFailed,
    OtherUser,
    Unavailable,
    NeedsApproval,
    NeedsReboot,
}
#[derive(Clone, uniffi::Enum)]
pub enum TunnelStatus {
    NotConfigured,
    Invalid,
    Disconnected,
    Connecting,
    Connected,
    Reasserting,
    Disconnecting,
}
#[derive(Clone, uniffi::Enum)]
pub enum PerAppProxy {
    Include { packages: Vec<String> },
    Exclude { packages: Vec<String> },
}
#[derive(Clone, uniffi::Enum)]
pub enum LinkActionFfi {
    Ignored,
    Install { handle: String, name: String },
    Provider { origin: String },
}
#[derive(Clone, uniffi::Enum)]
pub enum AppEventFfi {
    LinkReceived { action: LinkActionFfi },
    ShowWindow,
    SystemProxyUnavailable,
    RestoreCompleted,
}
#[derive(Clone, uniffi::Record)]
pub struct PlatformTunnelOptions {
    pub include_all_networks: bool,
    pub per_app: Option<PerAppProxy>,
}

#[derive(Clone, uniffi::Record)]
pub struct Traffic {
    pub up: u64,
    pub down: u64,
    pub up_total: u64,
    pub down_total: u64,
}

#[derive(Clone, uniffi::Record)]
pub struct History {
    pub up: Vec<u64>,
    pub down: Vec<u64>,
}

#[derive(Clone, uniffi::Record)]
pub struct TunnelState {
    pub phase: Phase,
    pub mode: Mode,
    pub started_at_ms: u64,
    pub tun_enabled: bool,
    pub system_proxy_enabled: bool,
    pub takeover: Takeover,
    pub can_take_over: bool,
    pub core_available: bool,
    pub traffic: Traffic,
    pub history: History,
    pub last_error: Option<String>,
}

#[derive(Clone, uniffi::Record)]
pub struct CloudEntry {
    pub id: String,
    pub created_at: f64,
    pub device: String,
    pub app_version: String,
    pub profiles: u64,
    pub plans: u64,
    pub size: u64,
}

#[derive(Clone, uniffi::Record)]
pub struct PlatformBridge {
    pub tunnel: Option<Arc<dyn ForeignTunnelController>>,
    pub transport: Option<Arc<dyn ForeignMessageTransport>>,
    pub credentials: Option<Arc<dyn ForeignCredentialStore>>,
    pub icloud: Option<Arc<dyn ForeignICloud>>,
    pub oauth: Option<Arc<dyn ForeignOAuthRedirect>>,
    pub ui_languages: Vec<String>,
}

#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ForeignTunnelController: Send + Sync {
    async fn activate(&self, timeout_ms: u32) -> Result<(), FfiError>;
    async fn start(&self, timeout_ms: u32, options: PlatformTunnelOptions) -> Result<(), FfiError>;
    async fn stop(&self, timeout_ms: u32) -> Result<(), FfiError>;
    async fn status(&self) -> Result<TunnelStatus, FfiError>;
    async fn deactivate(&self, timeout_ms: u32) -> Result<(), FfiError>;
}

#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ForeignMessageTransport: Send + Sync {
    async fn send(&self, req: Vec<u8>, timeout_ms: u32) -> Result<Vec<u8>, FfiError>;
}

#[uniffi::export(with_foreign)]
pub trait ForeignCredentialStore: Send + Sync {
    fn read(&self, key: String) -> Result<Option<String>, FfiError>;
    fn write(&self, key: String, value: String) -> Result<(), FfiError>;
    fn delete(&self, key: String) -> Result<(), FfiError>;
}

#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ForeignOAuthRedirect: Send + Sync {
    async fn authorize(&self, url: String, state: String) -> Result<String, FfiError>;
}

#[uniffi::export(with_foreign)]
#[async_trait::async_trait]
pub trait ForeignICloud: Send + Sync {
    async fn status(&self) -> Result<Option<String>, FfiError>;
    async fn save(&self, data: Vec<u8>) -> Result<String, FfiError>;
    async fn list(&self) -> Result<Vec<CloudEntry>, FfiError>;
    async fn download(&self, id: String) -> Result<Vec<u8>, FfiError>;
    async fn delete(&self, id: String) -> Result<(), FfiError>;
}

#[uniffi::export(with_foreign)]
pub trait StateObserver: Send + Sync {
    fn tunnel(&self, state: TunnelState);
    fn event(&self, event: AppEventFfi);
}

#[derive(uniffi::Object)]
pub struct MSeekApp {
    app: Arc<app::App>,
}
#[derive(uniffi::Object)]
pub struct Observation {
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Observation {
    fn drop(&mut self) {
        self.task.abort();
    }
}
#[uniffi::export]
pub fn open_app(
    data_dir: String,
    platform: Platform,
    bridge: PlatformBridge,
) -> Result<Arc<MSeekApp>, FfiError> {
    static OPEN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = OPEN.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(app) = app::App::try_global() {
        return Ok(Arc::new(MSeekApp { app }));
    }
    let app = app::App::open(app::AppConfig {
        data_dir: data_dir.into(),
        platform: platform.into(),
        backend: bridge.backend()?,
        credentials: bridge.vault(),
        login_item: platform::autostart::system().into(),
        icloud: bridge.icloud_library(),
        oauth: bridge.oauth_redirect("mseek:/oauth2redirect".into()),
        ui_languages: bridge.ui_languages,
        launched_at_login: false,
        elevated_helper: None,
    })?;
    app::App::install_global(app);
    Ok(Arc::new(MSeekApp {
        app: app::App::global(),
    }))
}
#[uniffi::export]
impl MSeekApp {
    pub fn tunnel_state(&self) -> TunnelState {
        self.app.tunnel.state().borrow().clone().into()
    }

    pub async fn connect(&self) -> Result<(), FfiError> {
        Ok(self.app.tunnel.connect().await?)
    }

    pub async fn disconnect(&self) -> Result<(), FfiError> {
        Ok(self.app.tunnel.disconnect().await?)
    }

    pub async fn toggle(&self) -> Result<(), FfiError> {
        Ok(self.app.tunnel.toggle().await?)
    }

    pub async fn set_mode(&self, mode: Mode) -> Result<(), FfiError> {
        Ok(self.app.tunnel.set_mode(mode.into()).await?)
    }

    pub fn observe(&self, observer: Arc<dyn StateObserver>) -> Arc<Observation> {
        use tokio::sync::broadcast::error::RecvError;
        let mut state = self.app.tunnel.state();
        let mut events = self.app.events();
        let task = self.app.binding_handles().0.spawn(async move {
            let initial = state.borrow_and_update().clone();
            observer.tunnel(initial.into());
            loop {
                tokio::select! {
                    changed = state.changed() => {
                        if changed.is_err() { break; }
                        let next = state.borrow_and_update().clone();
                        observer.tunnel(next.into());
                    }
                    event = events.recv() => match event {
                        Ok(event) => observer.event(event.into()),
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    }
                }
            }
        });
        Arc::new(Observation { task })
    }

    pub fn handle_link(&self, url: String) -> LinkActionFfi {
        self.app.handle_link(&url).into()
    }

    pub fn set_foreground(&self, visible: bool) {
        self.app.set_foreground(visible)
    }
}
