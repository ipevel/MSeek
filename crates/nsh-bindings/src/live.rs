//! The application's own services behind the module once a host opened it (iOS through
//! `ffi::open_app`, the desktops through `Desktop.open`, D160), as TSX takes them: the
//! conversions, watches as signals, and an engine-side pump
//! that starts the tasks of synchronous calls (`App.onEvent`), which run outside the reactive
//! runtime where `spawn` panics ("no reactive runtime").
use super::*;

/// The process-wide application, when a host opened it (iOS through `ffi::open_app`).
pub(super) fn app() -> Option<Arc<app::App>> {
    app::App::try_global()
}

/// An application call's refusal as TSX receives it: the stable code.
pub(super) fn code(error: app::AppError) -> String {
    error.code
}

/// A watched value of the application as a TSX signal.
pub(super) fn watch<Input: 'static, Output: PartialEq + 'static>(
    source: tokio::sync::watch::Receiver<Input>,
    project: impl Fn(&Input) -> Output + 'static,
) -> Signal<Output> {
    bridge(source, project)
}

thread_local! {
    /// Work that has to start a task on the engine, waiting for the pump (engine thread only).
    static QUEUE: std::cell::RefCell<Vec<Box<dyn FnOnce()>>> = std::cell::RefCell::new(Vec::new());
    static PUMPING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
static WAKE: std::sync::LazyLock<tokio::sync::Notify> =
    std::sync::LazyLock::new(tokio::sync::Notify::new);

/// Starts `work` where engine tasks can be spawned: on the pump, itself a task.
pub(super) fn on_engine(work: impl FnOnce() + 'static) {
    QUEUE.with(|queue| queue.borrow_mut().push(Box::new(work)));
    WAKE.notify_one();
}

/// Starts the pump that runs `on_engine`'s work, once. Call it from an asynchronous module call
/// (a task): every entry's first one, `Tunnel.state` (and the desktops' `Desktop.open`), does.
pub(super) fn pump() {
    if PUMPING.with(|pumping| pumping.replace(true)) {
        return;
    }
    spawn(async {
        loop {
            for work in QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut())) {
                work();
            }
            WAKE.notified().await;
        }
    });
}

/// Posts each value of a watched value to `cb` (the current one first) until stopped. Safe from a
/// synchronous call: the forwarding task starts on the engine's pump.
pub(super) fn forward<Input: 'static, Output: nsh_core::element::CallbackArgs + 'static>(
    mut source: tokio::sync::watch::Receiver<Input>,
    cb: Callback<Output>,
    project: impl Fn(&Input) -> Output + 'static,
) -> Stop {
    let stopped = std::rc::Rc::new(std::cell::Cell::new(false));
    let stop = Arc::new(tokio::sync::Notify::new());
    let (running, wake) = (stopped.clone(), stop.clone());
    on_engine(move || {
        if running.get() {
            return;
        }
        spawn(async move {
            cb.post(project(&source.borrow_and_update()));
            loop {
                tokio::select! {
                    changed = source.changed() => if changed.is_err() { break },
                    _ = wake.notified() => break,
                }
                if running.get() {
                    break;
                }
                let next = project(&source.borrow_and_update());
                cb.post(next);
            }
        });
    });
    Stop::new(move || {
        stopped.set(true);
        stop.notify_one();
    })
}

/// Posts each one-shot event of the application to `cb` until stopped. Safe from a synchronous
/// call: the forwarding task starts on the pump.
pub(super) fn forward_events(cb: Callback<Event>) -> Stop {
    let Some(app) = app() else {
        return Stop::new(|| {});
    };
    let mut events = app.events();
    let stopped = std::rc::Rc::new(std::cell::Cell::new(false));
    let stop = Arc::new(tokio::sync::Notify::new());
    let (running, wake) = (stopped.clone(), stop.clone());
    on_engine(move || {
        spawn(async move {
            use tokio::sync::broadcast::error::RecvError;
            while !running.get() {
                tokio::select! {
                    event = events.recv() => match event {
                        Ok(event) => cb.post(event.into()),
                        Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => break,
                    },
                    _ = wake.notified() => break,
                }
            }
        });
    });
    Stop::new(move || {
        stopped.set(true);
        stop.notify_one();
    })
}

static VERSIONS: std::sync::Mutex<Option<Versions>> = std::sync::Mutex::new(None);

/// The versions read last (`read_versions`), if any.
pub(super) fn cached_versions() -> Option<Versions> {
    VERSIONS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// Reads the components' versions (the service's answer, at most a few seconds) on a blocking
/// thread, so the engine keeps drawing, and keeps them for `About.versions`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) async fn read_versions(app: Arc<app::App>) -> Versions {
    let read = nsh_core::prelude::blocking(move || app.about.versions()).await;
    let versions: Versions = match read {
        Ok(versions) => versions.into(),
        Err(_) => return cached_versions().unwrap_or_else(About::versions),
    };
    *VERSIONS.lock().unwrap_or_else(|error| error.into_inner()) = Some(versions.clone());
    versions
}

impl From<app::Versions> for Versions {
    fn from(value: app::Versions) -> Self {
        Self {
            app: value.app,
            core: value.core,
            service: value.service,
        }
    }
}

impl From<app::RegionInfo> for RegionInfo {
    fn from(value: app::RegionInfo) -> Self {
        Self {
            code: value.code,
            name: value.name,
            lon: value.lon,
            lat: value.lat,
        }
    }
}

impl From<&app::ConnectionRow> for ConnectionRow {
    fn from(row: &app::ConnectionRow) -> Self {
        Self {
            id: row.id.clone(),
            host: row.host.clone(),
            network: row.network.clone(),
            rule: row.rule.clone(),
            chains: row.chains.clone(),
            process: row.process.clone(),
            upload: row.upload as f64,
            download: row.download as f64,
            up: row.up as f64,
            down: row.down as f64,
            started_at_ms: row.started_at_ms as f64,
            source: row.source.clone(),
            destination: row.destination.clone(),
            rule_entry_id: row.rule_entry_id.clone(),
        }
    }
}

pub(super) fn log_level(level: LogLevel) -> app::LogLevel {
    match level {
        LogLevel::Debug => app::LogLevel::Debug,
        LogLevel::Info => app::LogLevel::Info,
        LogLevel::Warning => app::LogLevel::Warning,
        LogLevel::Error => app::LogLevel::Error,
    }
}

impl From<app::LogPage> for LogPage {
    fn from(page: app::LogPage) -> Self {
        Self {
            rows: page
                .rows
                .into_iter()
                .map(|row| LogRow {
                    seq: row.seq as f64,
                    level: match row.level {
                        app::LogLevel::Debug => LogLevel::Debug,
                        app::LogLevel::Info => LogLevel::Info,
                        app::LogLevel::Warning => LogLevel::Warning,
                        app::LogLevel::Error => LogLevel::Error,
                    },
                    message: row.message,
                    time_ms: row.time_ms as f64,
                })
                .collect(),
            next_seq: page.next_seq as f64,
            truncated: page.truncated,
        }
    }
}

impl From<&app::LogsCursor> for LogsCursor {
    fn from(cursor: &app::LogsCursor) -> Self {
        Self {
            seq: cursor.seq as f64,
            paused: cursor.paused,
        }
    }
}

impl From<&app::LoginItemStatus> for LoginItemStatus {
    fn from(status: &app::LoginItemStatus) -> Self {
        Self {
            enabled: status.enabled,
            needs_approval: status.needs_approval,
        }
    }
}

impl From<app::License> for License {
    fn from(value: app::License) -> Self {
        Self {
            name: value.name,
            version: value.version,
            license: value.license,
            text: value.text,
        }
    }
}

impl From<app::CrashReport> for CrashReport {
    fn from(value: app::CrashReport) -> Self {
        Self {
            id: value.id,
            created_at: value.created_at,
            summary: value.summary,
        }
    }
}

impl From<app::ListedProvider> for ListedProvider {
    fn from(value: app::ListedProvider) -> Self {
        Self {
            name: value.name,
            origin: value.origin,
            logo: value.logo,
        }
    }
}

fn usage(value: &app::Usage) -> Usage {
    Usage {
        upload: value.upload as f64,
        download: value.download as f64,
        total: value.total as f64,
        expire: value.expire,
    }
}

fn condition(value: app::Condition) -> Condition {
    match value {
        app::Condition::Active => Condition::Active,
        app::Condition::Expiring => Condition::Expiring,
        app::Condition::TrafficLow => Condition::TrafficLow,
        app::Condition::Expired => Condition::Expired,
        app::Condition::TrafficUsedUp => Condition::TrafficUsedUp,
        app::Condition::NotStarted => Condition::NotStarted,
        app::Condition::Disabled => Condition::Disabled,
        app::Condition::Unusable => Condition::Unusable,
    }
}

fn app_error(value: &app::AppError) -> AppError {
    AppError {
        code: value.code.clone(),
        message: value.message.clone(),
        retryable: value.retryable,
        retry_after_s: value.retry_after_s,
    }
}

impl From<&app::AccountRow> for AccountRow {
    fn from(row: &app::AccountRow) -> Self {
        Self {
            id: row.id.clone(),
            name: row.name.clone(),
            origin: row.origin.clone(),
            account: row.account.clone(),
            state: match row.state {
                app::ProviderState::SignedIn => ProviderState::SignedIn,
                app::ProviderState::SignInRequired => ProviderState::SignInRequired,
                app::ProviderState::AccountDisabled => ProviderState::AccountDisabled,
                app::ProviderState::CredentialsUnavailable => ProviderState::CredentialsUnavailable,
            },
            subscriptions: row
                .subscriptions
                .iter()
                .map(|item| Subscription {
                    id: item.id as f64,
                    plan_id: item.plan_id.clone(),
                    name: item.name.clone(),
                    status: item.status.clone(),
                    usable: item.usable,
                    condition: condition(item.condition),
                    usage: usage(&item.usage),
                    notice: item.notice.clone(),
                })
                .collect(),
            active: row.active.map(|id| id as f64),
            synced_at: row.synced_at,
            error: row.error.as_ref().map(app_error),
        }
    }
}

impl From<&app::ProfileRow> for ProfileRow {
    fn from(row: &app::ProfileRow) -> Self {
        Self {
            id: row.id.clone(),
            name: row.name.clone(),
            provider_id: row.provider_id.clone(),
            remote_id: row.remote_id,
            kind: match row.kind {
                app::ProfileKind::Link => ProfileKind::Link,
                app::ProfileKind::Manual => ProfileKind::Manual,
                app::ProfileKind::File => ProfileKind::File,
                app::ProfileKind::Provider => ProfileKind::Provider,
            },
            active: row.active,
            in_pool: row.in_pool,
            has_rules: row.has_rules,
            auto_update: row.auto_update,
            hours: row.hours,
            updated_at: row.updated_at,
            usage: row.usage.as_ref().map(usage),
            proxy_count: row.proxy_count.map(f64::from),
            dropped_edits: row.dropped_edits.map(f64::from),
            status: row.status.clone(),
            condition: row.condition.map(condition),
            notice: row.notice.clone(),
            update_failed: row.update_failed,
        }
    }
}

impl From<app::ProviderRemoval> for ProviderRemoval {
    fn from(value: app::ProviderRemoval) -> Self {
        Self {
            provider: (&value.provider).into(),
            profiles: value.profiles.iter().map(Into::into).collect(),
            active: value.active,
            successor: value.successor.as_ref().map(Into::into),
        }
    }
}

impl From<&app::BackupView> for BackupView {
    fn from(view: &app::BackupView) -> Self {
        Self {
            targets: view
                .targets
                .iter()
                .map(|target| BackupTarget {
                    id: target.id.clone(),
                    provider: target.provider.clone(),
                    account: target.account.clone(),
                    last_backup_at: target.last_backup_at,
                    last_error: target.last_error.clone(),
                })
                .collect(),
            busy: view.busy,
            icloud_available: view.icloud_available,
        }
    }
}

impl From<app::FileInfo> for FileInfo {
    fn from(info: app::FileInfo) -> Self {
        Self {
            legacy: info.legacy,
            created_at: info.created_at,
            device: info.device,
            app_version: info.app_version,
            profiles: f64::from(info.profiles),
            plans: f64::from(info.plans),
        }
    }
}

impl From<app::BackupEntry> for BackupEntry {
    fn from(entry: app::BackupEntry) -> Self {
        Self {
            id: entry.id,
            info: entry.info.into(),
            size: entry.size as f64,
        }
    }
}

pub(super) fn restore_mode(mode: RestoreMode) -> app::RestoreMode {
    match mode {
        RestoreMode::Replace => app::RestoreMode::Replace,
        RestoreMode::Merge => app::RestoreMode::Merge,
    }
}

/// The page's preference changes as the application applies them: to the running tunnel, the
/// login item and the system proxy first, then the store (the desktops, D160).
pub(super) fn settings_patch(patch: SettingsPatch) -> Result<app::SettingsPatch, String> {
    let port = match patch.mixed_port {
        Some(port) if port.fract() != 0.0 || !(1.0..=65535.0).contains(&port) => {
            return Err("invalid_settings".into());
        }
        port => port.map(|value| value as u16),
    };
    Ok(app::SettingsPatch {
        language: patch.language.map(|value| match value {
            LanguagePref::System => app::LanguagePref::System,
            LanguagePref::Zh => app::LanguagePref::Zh,
            LanguagePref::En => app::LanguagePref::En,
        }),
        appearance: patch.appearance.map(|value| match value {
            Appearance::System => app::Appearance::System,
            Appearance::Light => app::Appearance::Light,
            Appearance::Dark => app::Appearance::Dark,
        }),
        close_action: patch.close_action.map(|value| match value {
            CloseAction::Hide => app::CloseAction::Hide,
            CloseAction::Quit => app::CloseAction::Quit,
        }),
        launch_at_login: patch.launch_at_login,
        tun: patch.tun,
        system_proxy: patch.system_proxy,
        mixed_port: port,
        allow_lan: patch.allow_lan,
        tun_stack: patch.tun_stack.map(|value| match value {
            TunStack::Profile => app::TunStack::Profile,
            TunStack::System => app::TunStack::System,
            TunStack::Mips => app::TunStack::Mips,
            TunStack::Gvisor => app::TunStack::Gvisor,
            TunStack::Mixed => app::TunStack::Mixed,
        }),
        include_all_networks: patch.include_all_networks,
        warp_protocol: patch.warp_protocol,
        delay_test: patch.delay_test.map(|value| match value {
            DelayTest::Http => app::DelayTest::Http,
            DelayTest::Tcp => app::DelayTest::Tcp,
        }),
        per_app_mode: patch.per_app_mode.map(|value| match value {
            PerAppMode::Off => app::PerAppMode::Off,
            PerAppMode::Include => app::PerAppMode::Include,
            PerAppMode::Exclude => app::PerAppMode::Exclude,
        }),
        per_app_packages: patch.per_app_packages,
        notifications: patch.notifications,
        tunnel_settings: patch.tunnel_settings,
        network_settings: patch.network_settings,
        desktop_settings: patch.desktop_settings,
    })
}

/// Opens the application on a desktop (D160), once: its data in the platform's place (or
/// `MSEEK_DATA_DIR`), the system keychain, the login item, and the platform's default
/// backend: `MSEEK_DEV_SOCKET`'s development service, the Windows service's named pipe,
/// the installed Linux service's socket, or the macOS system extension through the bundled
/// manager. The host's languages (`localeSettings().languages`) resolve "system".
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(super) async fn open_desktop(ui_languages: Vec<String>) -> Result<(), String> {
    use std::sync::Mutex;
    pump();
    static OPEN: Mutex<()> = Mutex::new(());
    if app().is_some() {
        return Ok(());
    }
    let data_dir = desktop_data_dir().ok_or("unavailable")?;
    let task = nsh_core::prelude::blocking(move || {
        let _guard = OPEN.lock().unwrap_or_else(|error| error.into_inner());
        if app().is_some() {
            return Ok(());
        }
        std::fs::create_dir_all(&data_dir).map_err(|_| "storage_failed".to_owned())?;
        let args: Vec<String> = std::env::args().collect();
        let languages = if ui_languages.is_empty() {
            platform::system::ui_languages()
        } else {
            ui_languages
        };
        let opened = app::App::open(app::AppConfig {
            data_dir,
            platform: desktop_platform(),
            backend: None,
            credentials: Arc::new(platform::credentials::SystemCredentials),
            login_item: platform::autostart::system().into(),
            icloud: None,
            oauth: None,
            ui_languages: languages,
            launched_at_login: platform::autostart::launched_at_login(&args),
            elevated_helper: elevated_helper(),
        })
        .map_err(code)?;
        app::App::install_global(opened);
        Ok(())
    });
    task.await.map_err(|_| "internal_error".to_owned())?
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn desktop_platform() -> app::ClientPlatform {
    if cfg!(target_os = "macos") {
        app::ClientPlatform::MacOs
    } else if cfg!(windows) {
        app::ClientPlatform::Windows
    } else {
        app::ClientPlatform::Linux
    }
}

/// `MSEEK_DATA_DIR` first (development and review runs), then the directory NSH keeps for
/// this app (`process.dataDir`). Neither (a headless test, a host without one): no business
/// layer, so a test never opens the user's own data. Read on the engine thread, where NSH answers.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn desktop_data_dir() -> Option<std::path::PathBuf> {
    std::env::var_os(platform::system::DATA_DIR)
        .filter(|value| !value.is_empty())
        .map(Into::into)
        .or_else(nsh_core::data_dir)
}

#[cfg(windows)]
fn elevated_helper() -> Option<Arc<dyn client::ElevatedHelper>> {
    Some(Arc::new(platform::elevation::TakeOverHelper))
}

#[cfg(all(not(windows), not(any(target_os = "android", target_os = "ios"))))]
fn elevated_helper() -> Option<Arc<dyn client::ElevatedHelper>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_patch_keeps_only_what_the_page_changed() {
        let mut patch = SettingsPatch {
            language: None,
            appearance: Some(Appearance::Dark),
            close_action: Some(CloseAction::Quit),
            launch_at_login: None,
            tun: None,
            system_proxy: Some(false),
            mixed_port: Some(7890.0),
            allow_lan: None,
            tun_stack: Some(TunStack::Gvisor),
            include_all_networks: None,
            warp_protocol: None,
            delay_test: Some(DelayTest::Tcp),
            per_app_mode: None,
            per_app_packages: None,
            notifications: Some(false),
            tunnel_settings: Some("{}".into()),
            network_settings: None,
            desktop_settings: Some("{\"tray\":false}".into()),
        };
        let converted = settings_patch(patch.clone()).unwrap();
        assert_eq!(converted.appearance, Some(app::Appearance::Dark));
        assert_eq!(converted.close_action, Some(app::CloseAction::Quit));
        assert_eq!(converted.system_proxy, Some(false));
        assert_eq!(converted.mixed_port, Some(7890));
        assert_eq!(converted.tun_stack, Some(app::TunStack::Gvisor));
        assert_eq!(converted.delay_test, Some(app::DelayTest::Tcp));
        assert_eq!(converted.notifications, Some(false));
        assert_eq!(converted.language, None);
        assert_eq!(converted.tun, None);
        assert_eq!(converted.tunnel_settings.as_deref(), Some("{}"));
        for port in [0.5, 0.0, 70000.0, f64::NAN] {
            patch.mixed_port = Some(port);
            assert_eq!(
                settings_patch(patch.clone()).err().as_deref(),
                Some("invalid_settings")
            );
        }
    }

    #[test]
    fn the_panel_reads_delays_and_members_as_tsx_does() {
        let panel = app::HomePanel {
            source: app::PanelSource::Kernel,
            mode: app::Mode::Global,
            groups: vec![app::Group {
                name: "GLOBAL".into(),
                kind: "Selector".into(),
                now: "a".into(),
                selectable: true,
                auto_member: Some("auto".into()),
                regions: vec![app::Region {
                    code: "JP".into(),
                    nodes: vec![app::Node {
                        name: "a".into(),
                        kind: "Trojan".into(),
                        delay_ms: Some(42),
                        selected: true,
                    }],
                }],
                others: vec!["DIRECT".into()],
            }],
        };
        let view = HomePanel::from(&panel);
        assert_eq!(view.mode, Mode::Global);
        let group = &view.groups[0];
        assert_eq!(
            (group.name.as_str(), group.auto_member.as_deref()),
            ("GLOBAL", Some("auto"))
        );
        assert_eq!(group.regions[0].nodes[0].delay_ms, Some(42.0));
        assert_eq!(group.others, ["DIRECT"]);
    }

    #[test]
    fn connections_and_logs_cross_as_numbers() {
        let row = app::ConnectionRow {
            id: "1".into(),
            host: "example.com:443".into(),
            network: "tcp".into(),
            rule: "MATCH".into(),
            chains: vec!["node".into(), "Proxy".into()],
            process: "curl".into(),
            upload: 10,
            download: 20,
            up: 1,
            down: 2,
            started_at_ms: 1_700_000_000_000,
            source: "127.0.0.1:5000".into(),
            destination: "93.184.216.34:443".into(),
            rule_entry_id: String::new(),
        };
        let view = ConnectionRow::from(&row);
        assert_eq!(
            (view.download, view.started_at_ms),
            (20.0, 1_700_000_000_000.0)
        );
        let page = LogPage::from(app::LogPage {
            rows: vec![app::LogRow {
                seq: 7,
                level: app::LogLevel::Warning,
                message: "m".into(),
                time_ms: 9,
            }],
            next_seq: 8,
            truncated: true,
        });
        assert_eq!(
            (page.rows[0].level, page.next_seq, page.truncated),
            (LogLevel::Warning, 8.0, true)
        );
        assert_eq!(log_level(LogLevel::Error), app::LogLevel::Error);
    }
}
