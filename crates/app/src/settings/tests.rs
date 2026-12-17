use super::*;
use crate::tests::TempDir;
use client::{
    Capabilities, CompositionReport, Connection, ErrorCode, HostInfo, HostStatus, KernelError,
    LogEntry, ProxyGroup, RunOptions, SourceInspection, TunnelConfig,
};
use platform::{PlatformError, autostart::LoginItemStatus as Registration};
use std::{
    sync::{
        Mutex as SyncMutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use testkit::FakeKernel;
use tokio::{sync::Notify, time::timeout};

const LIMIT: Duration = Duration::from_secs(5);
#[derive(Default)]
struct Host {
    inner: FakeKernel,
    applied: SyncMutex<Vec<RunOptions>>,
    failure: SyncMutex<Option<ErrorCode>>,
    no_version: AtomicBool,
}
impl Host {
    fn check(&self) -> Result<(), KernelError> {
        if let Some(code) = self.failure.lock().unwrap().take() {
            return Err(KernelError {
                code,
                message: "the desktop keeps no proxy settings MSeek can set".into(),
                retryable: false,
            });
        }
        Ok(())
    }
}
#[async_trait::async_trait]
impl KernelBackend for Host {
    fn capabilities(&self) -> Capabilities {
        self.inner.capabilities()
    }
    fn core_available(&self) -> bool {
        self.inner.core_available()
    }
    async fn get_status(&self) -> Result<HostStatus, KernelError> {
        self.inner.get_status().await
    }
    async fn stop(&self) -> Result<(), KernelError> {
        self.inner.stop().await
    }
    async fn set_system_proxy(&self, on: bool) -> Result<(), KernelError> {
        self.check()?;
        self.inner.set_system_proxy(on).await
    }
    async fn start(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>, KernelError> {
        let result = self.inner.start(config).await?;
        self.applied.lock().unwrap().push(config.options.clone());
        self.check()?;
        Ok(result)
    }
    async fn reload(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.check()?;
        self.applied.lock().unwrap().push(config.options.clone());
        self.inner.reload(config).await
    }
    async fn close(&self) {
        self.inner.close().await
    }
    async fn get_info(&self) -> Result<HostInfo, KernelError> {
        let mut info = self.inner.get_info().await?;
        if self.no_version.load(Ordering::Relaxed) {
            info.core_version.clear();
        }
        Ok(info)
    }
    async fn prepare_start(&self, options: &RunOptions) -> Result<(), KernelError> {
        self.inner.prepare_start(options).await
    }
    async fn validate(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.inner.validate(config).await
    }
    async fn set_mode(&self, mode: Mode) -> Result<(), KernelError> {
        self.inner.set_mode(mode).await
    }
    async fn inspect_source(
        &self,
        yaml: &str,
        info_filter: &str,
    ) -> Result<SourceInspection, KernelError> {
        self.inner.inspect_source(yaml, info_filter).await
    }
    async fn list_groups(&self) -> Result<Vec<ProxyGroup>, KernelError> {
        self.inner.list_groups().await
    }
    async fn select_proxy(&self, group: &str, proxy: &str) -> Result<(), KernelError> {
        self.inner.select_proxy(group, proxy).await
    }
    async fn health_check(&self, group: &str, test: client::DelayTest) -> Result<(), KernelError> {
        self.inner.health_check(group, test).await
    }
    async fn poll_traffic(&self) -> Result<Vec<client::TrafficSample>, KernelError> {
        self.inner.poll_traffic().await
    }
    async fn poll_connections(&self) -> Result<Vec<Connection>, KernelError> {
        self.inner.poll_connections().await
    }
    async fn close_connection(&self, id: &str) -> Result<(), KernelError> {
        self.inner.close_connection(id).await
    }
    async fn close_all_connections(&self) -> Result<(), KernelError> {
        self.inner.close_all_connections().await
    }
    async fn poll_logs(&self, level: LogLevel) -> Result<Vec<LogEntry>, KernelError> {
        self.inner.poll_logs(level).await
    }
}
#[derive(Default)]
struct Item {
    enabled: AtomicBool,
    approval: AtomicBool,
    fail: AtomicBool,
    opened: Notify,
}
impl LoginItem for Item {
    fn available(&self) -> bool {
        true
    }
    fn status(&self) -> Result<Registration, PlatformError> {
        let enabled = self.enabled.load(Ordering::Relaxed);
        Ok(Registration {
            enabled,
            needs_approval: enabled && self.approval.load(Ordering::Relaxed),
        })
    }
    fn set_enabled(&self, on: bool) -> Result<Registration, PlatformError> {
        if self.fail.load(Ordering::Relaxed) {
            return Err(PlatformError::Failed("access is denied".into()));
        }
        self.enabled.store(on, Ordering::Relaxed);
        self.status()
    }
    fn open_settings(&self) {
        self.opened.notify_one()
    }
}
async fn fixture(platform: ClientPlatform) -> (TempDir, Arc<Host>, Arc<Item>, Arc<App>) {
    let dir = TempDir::new();
    let host = Arc::new(Host::default());
    let item = Arc::new(Item::default());
    let app = App::open(AppConfig {
        data_dir: dir.0.clone(),
        platform,
        backend: Some(host.clone()),
        credentials: Arc::new(store::secrets::MemoryCredentials::default()),
        login_item: item.clone(),
        icloud: None,
        oauth: None,
        ui_languages: vec![],
        launched_at_login: false,
        elevated_helper: None,
    })
    .unwrap();
    let path = dir.file(
        "work.yaml",
        "proxies: [{name: Tokyo, type: ss}]\nrules: ['MATCH,Tokyo']\n",
    );
    app.shared
        ._library
        .profiles
        .import_file(&path)
        .await
        .unwrap();
    (dir, host, item, app)
}
fn database(dir: &TempDir, app: &App) -> Arc<store::Database> {
    Arc::new(store::Database::open(&dir.0, app.shared.clock.clone()).unwrap())
}
#[tokio::test]
async fn choices_are_stored() {
    let (dir, _host, app) = tunnel::tests::fixture().await;
    let mut settings = app.settings.settings();
    let patch = SettingsPatch {
        language: Some(LanguagePref::En),
        appearance: Some(Appearance::Dark),
        close_action: Some(CloseAction::Quit),
        delay_test: Some(DelayTest::Tcp),
        ..Default::default()
    };
    app.settings.update(patch.clone()).await.unwrap();
    timeout(
        LIMIT,
        settings.wait_for(|value| value.delay_test == DelayTest::Tcp),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(settings.borrow().appearance, Appearance::Dark);
    app.settings.update(patch).await.unwrap();
    assert!(!settings.has_changed().unwrap());
    let stored = store::SettingsStore::new(database(&dir, &app))
        .unwrap()
        .current();
    assert_eq!(
        (
            stored.language.as_str(),
            stored.appearance.as_str(),
            stored.close_action.as_str(),
            stored.delay_test.as_str()
        ),
        ("en", "dark", "quit", "tcp")
    );
}
#[tokio::test]
async fn the_page_follows_changes_made_elsewhere() {
    let (_dir, _host, app) = tunnel::tests::fixture().await;
    app.desktop.set_tray_available(true);
    let mut settings = app.settings.settings();
    assert_eq!(settings.borrow().close_action, CloseAction::Hide);
    app.shared
        ._settings
        .update(store::SettingsPatch {
            language: Some("en".into()),
            mixed_port: Some(7897),
            close_action: Some("quit".into()),
            ..Default::default()
        })
        .unwrap();
    timeout(LIMIT, settings.wait_for(|value| value.mixed_port == 7897))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(settings.borrow().language, LanguagePref::En);
    assert_eq!(settings.borrow().close_action, CloseAction::Quit);
    assert_eq!(app.desktop.close_requested(), CloseAction::Quit);
}
#[tokio::test]
async fn unwritable_settings_are_reported() {
    let (dir, _host, app) = tunnel::tests::fixture().await;
    let settings = app.settings.settings();
    database(&dir, &app)
        .transaction(|tx| {
            tx.execute_batch(
                "CREATE TRIGGER refuse BEFORE INSERT ON settings
            BEGIN SELECT RAISE(ABORT, 'refused'); END;",
            )
            .map_err(store::StoreError::Sqlite)
        })
        .unwrap();
    let error = app
        .settings
        .update(SettingsPatch {
            language: Some(LanguagePref::En),
            ..Default::default()
        })
        .await
        .unwrap_err();
    assert_eq!(error.code, "settings_unwritable");
    assert!(!settings.has_changed().unwrap());
}
#[tokio::test]
async fn port_while_stopped_is_only_stored() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Windows).await;
    app.settings
        .update(SettingsPatch {
            mixed_port: Some(7899),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(host.applied.lock().unwrap().is_empty());
    app.tunnel.connect().await.unwrap();
    assert_eq!(host.applied.lock().unwrap()[0].mixed_port, 7899);
}

#[tokio::test]
async fn capture_and_listener_changes_survive_the_same_patch() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Windows).await;
    app.tunnel.connect().await.unwrap();
    let tun = !app.shared._settings.current().tun;
    app.settings
        .update(SettingsPatch {
            mixed_port: Some(7899),
            allow_lan: Some(true),
            tun: Some(tun),
            ..Default::default()
        })
        .await
        .unwrap();
    let applied = host.applied.lock().unwrap();
    let last = applied.last().unwrap();
    assert_eq!(last.tun_enabled, tun);
    assert_eq!(last.mixed_port, 7899);
    assert!(last.allow_lan);
}

#[tokio::test]
async fn a_core_without_a_version_shows_a_dash() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Linux).await;
    assert_eq!(app.about.versions().core, "simulated");
    host.no_version.store(true, Ordering::Relaxed);
    assert_eq!(app.about.versions().core, "—");
}
#[tokio::test]
async fn launch_at_login() {
    let (_dir, _host, item, app) = fixture(ClientPlatform::Windows).await;
    let mut settings = app.settings.settings();
    app.settings.set_launch_at_login(true).await.unwrap();
    timeout(LIMIT, settings.wait_for(|value| value.launch_at_login))
        .await
        .unwrap()
        .unwrap();
    assert!(item.enabled.load(Ordering::Relaxed));
    assert!(app.shared._settings.current().launch_at_login);
    item.enabled.store(false, Ordering::Relaxed);
    app.settings.refresh_login_item().await.unwrap();
    assert!(!app.shared._settings.current().launch_at_login);
    item.fail.store(true, Ordering::Relaxed);
    let error = app.settings.set_launch_at_login(true).await.unwrap_err();
    assert_eq!(error.code, "login_item_failed");
    assert_eq!(error.message, "access is denied");
    assert!(!app.settings.login_item().borrow().enabled);
}
#[tokio::test]
async fn launch_at_login_awaiting_approval() {
    let (_dir, _host, item, app) = fixture(ClientPlatform::MacOs).await;
    item.approval.store(true, Ordering::Relaxed);
    app.settings.set_launch_at_login(true).await.unwrap();
    assert!(app.settings.login_item().borrow().needs_approval);
    assert!(app.shared._settings.current().launch_at_login);
    app.settings.open_login_settings();
    timeout(LIMIT, item.opened.notified()).await.unwrap();
}
fn stack(value: TunStack) -> SettingsPatch {
    SettingsPatch {
        tun_stack: Some(value),
        ..Default::default()
    }
}
fn include(on: bool) -> SettingsPatch {
    SettingsPatch {
        include_all_networks: Some(on),
        ..Default::default()
    }
}
#[tokio::test]
async fn the_tun_stack_reloads_the_running_tunnel() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Windows).await;
    app.tunnel.connect().await.unwrap();
    for value in [TunStack::Gvisor, TunStack::Gvisor, TunStack::Profile] {
        app.settings.update(stack(value)).await.unwrap();
        assert_eq!(app.settings.settings().borrow().tun_stack, value);
    }
    let applied = host.applied.lock().unwrap();
    assert_eq!(applied.len(), 3);
    assert_eq!(applied[1].tun_stack, client::TunStack::Gvisor);
    assert_eq!(applied[2].tun_stack, client::TunStack::Profile);
}
#[tokio::test]
async fn a_stack_the_core_refuses_is_not_kept() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Windows).await;
    app.tunnel.connect().await.unwrap();
    *host.failure.lock().unwrap() = Some(ErrorCode::InvalidConfig);
    assert!(app.settings.update(stack(TunStack::Mixed)).await.is_err());
    assert_eq!(app.shared._settings.current().tun_stack, "mips");
}
#[tokio::test]
async fn including_all_networks_rules_out_system_and_mixed() {
    for value in [TunStack::System, TunStack::Mixed] {
        let (_dir, host, _item, app) = fixture(ClientPlatform::MacOs).await;
        app.settings.update(stack(value)).await.unwrap();
        app.tunnel.connect().await.unwrap();
        app.settings.update(include(true)).await.unwrap();
        app.settings.update(stack(TunStack::Mixed)).await.unwrap();
        assert_eq!(app.shared._settings.current().tun_stack, "gvisor");
        app.settings.update(include(false)).await.unwrap();
        app.settings.update(stack(TunStack::Mips)).await.unwrap();
        app.settings.update(include(true)).await.unwrap();
        let applied = host.applied.lock().unwrap();
        assert_eq!(applied.len(), 3);
        assert_eq!(applied[1].tun_stack, client::TunStack::Gvisor);
        assert_eq!(applied[2].tun_stack, client::TunStack::Mips);
        assert!(app.shared._settings.current().include_all_networks);
    }
}
#[tokio::test]
async fn include_all_networks_is_only_on_macos() {
    let (_dir, _host, app) = tunnel::tests::fixture().await;
    app.settings.update(include(true)).await.unwrap();
    assert!(!app.shared._settings.current().include_all_networks);
    app.shared
        ._settings
        .update(store::SettingsPatch {
            include_all_networks: Some(true),
            ..Default::default()
        })
        .unwrap();
    app.settings.update(stack(TunStack::System)).await.unwrap();
    assert!(!app.settings.settings().borrow().include_all_networks);
    assert_eq!(app.shared._settings.current().tun_stack, "system");
}
async fn unavailable(app: &App) {
    let mut available = app.settings.system_proxy_available();
    timeout(LIMIT, available.wait_for(|value| !*value))
        .await
        .unwrap()
        .unwrap();
    assert!(!app.shared._settings.current().system_proxy);
}
#[tokio::test]
async fn a_desktop_without_a_system_proxy_turns_the_row_off() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Linux).await;
    app.tunnel.connect().await.unwrap();
    app.tunnel.set_system_proxy(false).await.unwrap();
    *host.failure.lock().unwrap() = Some(ErrorCode::SystemProxyUnavailable);
    assert!(app.tunnel.set_system_proxy(true).await.is_err());
    unavailable(&app).await;
}
#[tokio::test]
async fn connecting_on_such_a_desktop_turns_the_row_off() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Linux).await;
    app.shared
        ._settings
        .update(store::SettingsPatch {
            system_proxy: Some(true),
            ..Default::default()
        })
        .unwrap();
    *host.failure.lock().unwrap() = Some(ErrorCode::StartedWithoutSystemProxy);
    let _ = app.tunnel.connect().await;
    unavailable(&app).await;
}
#[tokio::test]
async fn other_system_proxy_failures_keep_the_row() {
    let (_dir, host, _item, app) = fixture(ClientPlatform::Linux).await;
    app.tunnel.connect().await.unwrap();
    *host.failure.lock().unwrap() = Some(ErrorCode::SystemProxyFailed);
    assert!(app.tunnel.set_system_proxy(false).await.is_err());
    assert!(*app.settings.system_proxy_available().borrow());
}
#[tokio::test]
async fn closing_without_a_tray_quits() {
    let (_dir, _host, app) = tunnel::tests::fixture().await;
    assert_eq!(app.shared._settings.current().close_action, "tray");
    assert_eq!(
        app.settings.settings().borrow().close_action,
        CloseAction::Quit
    );
    for action in [CloseAction::Quit, CloseAction::Hide] {
        app.settings
            .update(SettingsPatch {
                close_action: Some(action),
                ..Default::default()
            })
            .await
            .unwrap();
    }
    assert_eq!(app.shared._settings.current().close_action, "quit");
}
#[tokio::test]
async fn what_opening_at_login_does() {
    for platform in [
        ClientPlatform::Windows,
        ClientPlatform::Linux,
        ClientPlatform::MacOs,
    ] {
        let (_dir, _host, _item, app) = fixture(platform).await;
        assert_eq!(
            app.settings.connects_at_login(),
            platform != ClientPlatform::MacOs
        );
    }
}
