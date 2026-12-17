use super::*;
use std::sync::OnceLock;
use tokio::{runtime::Handle, sync::watch};

/// Shared host handles for services not yet exposed by the application facade.
pub struct Services {
    pub runtime: Handle,
    pub library: Arc<profiles::Library>,
    pub backend: Arc<dyn client::KernelBackend>,
    pub settings: store::SettingsStore,
    pub db: Arc<store::Database>,
    pub provider: Arc<dyn accounts::ProviderApi>,
}

static SERVICES: OnceLock<Services> = OnceLock::new();
pub fn install_services(_services: Services) -> Result<(), String> {
    Ok(())
}
impl From<app::Mode> for Mode {
    fn from(mode: app::Mode) -> Self {
        match mode {
            app::Mode::Rule => Self::Rule,
            app::Mode::Global => Self::Global,
            app::Mode::Direct => Self::Direct,
        }
    }
}

impl From<Mode> for app::Mode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Rule => Self::Rule,
            Mode::Global => Self::Global,
            Mode::Direct => Self::Direct,
        }
    }
}

pub(super) fn services() -> Result<&'static Services, String> {
    let app = app::App::try_global().ok_or("unavailable")?;
    Ok(SERVICES.get_or_init(|| {
        let (runtime, library) = app.binding_handles();
        let deps = library.dependencies();
        Services {
            runtime,
            backend: deps.backend.clone(),
            db: deps.db.clone(),
            settings: deps.settings.clone(),
            provider: deps.provider_api.clone(),
            library,
        }
    }))
}

impl From<&app::TunnelState> for TunnelState {
    fn from(state: &app::TunnelState) -> Self {
        Self {
            phase: match state.phase {
                app::Phase::Idle => Phase::Idle,
                app::Phase::Connecting => Phase::Connecting,
                app::Phase::Connected => Phase::Connected,
                app::Phase::Disconnecting => Phase::Disconnecting,
                app::Phase::Recovering => Phase::Recovering,
                app::Phase::RecoveryFailed => Phase::RecoveryFailed,
                app::Phase::OtherUser => Phase::OtherUser,
                app::Phase::Unavailable => Phase::Unavailable,
                app::Phase::NeedsApproval => Phase::NeedsApproval,
                app::Phase::NeedsReboot => Phase::NeedsReboot,
            },
            mode: state.mode.into(),
            takeover: match state.takeover {
                app::Takeover::Settings => Takeover::Settings,
                app::Takeover::Tun => Takeover::Tun,
                app::Takeover::None => Takeover::None,
            },
            started_at_ms: state.started_at_ms as f64,
            tun_enabled: state.tun_enabled,
            system_proxy_enabled: state.system_proxy_enabled,
            can_take_over: state.can_take_over,
            core_available: state.core_available,
            traffic: Traffic {
                up: state.traffic.up as f64,
                down: state.traffic.down as f64,
                up_total: state.traffic.up_total as f64,
                down_total: state.traffic.down_total as f64,
            },
            history: History {
                up: state.history.up.map(|sample| sample as f64).into(),
                down: state.history.down.map(|sample| sample as f64).into(),
            },
            last_error: state.last_error.as_ref().map(|error| AppError {
                code: error.code.clone(),
                message: error.code.clone(),
                retryable: error.retryable,
                retry_after_s: error.retry_after_s,
            }),
        }
    }
}

pub(super) async fn run<
    Output: Send + 'static,
    Task: Future<Output = Result<Output, app::AppError>> + Send + 'static,
>(
    command: impl FnOnce(&'static Services) -> Task,
) -> Result<Output, String> {
    let host = services()?;
    host.runtime
        .spawn(command(host))
        .await
        .map_err(|error| {
            if error.is_cancelled() {
                "cancelled"
            } else {
                "internal_error"
            }
        })?
        .map_err(|error| error.code)
}

pub(super) fn bridge<Input: 'static, Output: PartialEq + 'static>(
    mut source: watch::Receiver<Input>,
    project: impl Fn(&Input) -> Output + 'static,
) -> Signal<Output> {
    let output = signal(project(&source.borrow_and_update()));
    spawn(async move {
        while source.changed().await.is_ok() {
            let next = project(&source.borrow_and_update());
            output.set(next);
        }
    });
    output
}

impl From<app::AppEvent> for Event {
    fn from(value: app::AppEvent) -> Self {
        let (kind, link) = match value {
            app::AppEvent::LinkReceived(action) => (EventKind::Link, Some(action.into())),
            app::AppEvent::ShowWindow => (EventKind::ShowWindow, None),
            app::AppEvent::SystemProxyUnavailable => (EventKind::SystemProxyUnavailable, None),
            app::AppEvent::RestoreCompleted => (EventKind::RestoreCompleted, None),
        };
        Self { kind, link }
    }
}

impl From<app::LinkAction> for LinkAction {
    fn from(action: app::LinkAction) -> Self {
        Self {
            kind: match action.kind {
                app::LinkKind::Install => LinkKind::Install,
                app::LinkKind::Provider => LinkKind::Provider,
                app::LinkKind::Ignored => LinkKind::Ignored,
            },
            origin: action.origin,
            name: action.name,
            handle: action.handle,
        }
    }
}

impl TunnelState {
    pub(super) fn unavailable() -> Self {
        Self {
            phase: Phase::Unavailable,
            mode: Mode::Rule,
            started_at_ms: 0.,
            tun_enabled: false,
            system_proxy_enabled: false,
            takeover: Takeover::None,
            can_take_over: false,
            core_available: false,
            traffic: Traffic {
                up: 0.,
                down: 0.,
                up_total: 0.,
                down_total: 0.,
            },
            history: History {
                up: vec![0.; 40],
                down: vec![0.; 40],
            },
            last_error: None,
        }
    }
}

pub(super) enum Command {
    Start,
    Stop,
    Toggle,
    Mode(Mode),
    Tun(bool),
    Proxy(bool),
    Deactivate,
    Refresh,
}

pub(super) async fn tunnel(command: Command) -> Result<(), String> {
    let app = live::app().ok_or("unavailable")?;
    let tunnel = &app.tunnel;
    match command {
        Command::Start => tunnel.connect().await,
        Command::Stop => tunnel.disconnect().await,
        Command::Toggle => tunnel.toggle().await,
        Command::Mode(mode) => tunnel.set_mode(mode.into()).await,
        Command::Tun(on) => tunnel.set_tun(on).await,
        Command::Proxy(on) => tunnel.set_system_proxy(on).await,
        Command::Deactivate => tunnel.deactivate_extension().await,
        Command::Refresh => tunnel.refresh().await,
    }
    .map_err(live::code)
}
