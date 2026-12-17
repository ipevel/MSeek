use super::*;
use platform::{PlatformError, autostart::LoginItemStatus};
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};
use testkit::FakeKernel;
mod backups;
mod profile_accounts;

pub(super) struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "mseek-app-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("{error}"),
            }
        }
    }

    pub fn file(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct NoLogin;
impl LoginItem for NoLogin {
    fn available(&self) -> bool {
        false
    }
    fn status(&self) -> Result<LoginItemStatus, PlatformError> {
        Err(PlatformError::Unsupported)
    }
    fn set_enabled(&self, _on: bool) -> Result<LoginItemStatus, PlatformError> {
        self.status()
    }
    fn open_settings(&self) {}
}

fn config(dir: &TempDir, kernel: Arc<FakeKernel>) -> AppConfig {
    AppConfig {
        data_dir: dir.0.clone(),
        platform: ClientPlatform::Ios,
        backend: Some(kernel),
        credentials: Arc::new(store::secrets::MemoryCredentials::default()),
        login_item: Arc::new(NoLogin),
        icloud: None,
        oauth: None,
        ui_languages: vec!["en-US".into()],
        launched_at_login: true,
        elevated_helper: None,
    }
}

#[test]
fn injected_kernel_and_services_share_one_runtime() {
    let dir = TempDir::new();
    let kernel = Arc::new(FakeKernel::new());
    let caller = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    caller.block_on(async {
        let app = App::open(config(&dir, kernel.clone())).unwrap();
        assert!(Arc::ptr_eq(&app.tunnel._shared, &app.profiles._shared));
        assert!(app.desktop.launched_at_login());
        assert_eq!(app.shared.handle.metrics().num_workers(), 2);
        assert_ne!(
            app.shared.handle.id(),
            tokio::runtime::Handle::current().id()
        );
        assert!(
            app.shared
                ._library
                .state()
                .borrow()
                .list
                .profiles
                .is_empty()
        );
        assert!(kernel.recorder().calls().is_empty());
        assert_eq!(app.quit(QuitReason::Shutdown).await, QuitOutcome::Quit);
        assert_eq!(app.quit(QuitReason::User).await, QuitOutcome::Quit);
        assert_eq!(kernel.recorder().calls(), ["close"]);
        assert_eq!(
            app.shared.run(async { Ok(()) }).await.unwrap_err().code(),
            "cancelled"
        );
        drop(App::open(config(&dir, kernel)).unwrap());
    });
}

#[test]
fn library_import_uses_injected_kernel_and_persists() {
    let dir = TempDir::new();
    let kernel = Arc::new(FakeKernel::new());
    let open = || App::open(config(&dir, kernel.clone())).unwrap();
    let app = open();
    let path = dir.file(
        "work.yaml",
        "proxies: [{name: Tokyo, type: ss}]\nrules: ['MATCH,DIRECT']\n",
    );
    let shared = app.profiles._shared.clone();
    let caller = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    caller
        .block_on(app.shared.run(async move {
            shared._library.profiles.import_file(&path).await?;
            Ok(())
        }))
        .unwrap();
    assert!(
        kernel
            .recorder()
            .calls()
            .iter()
            .any(|call| call == "validate")
    );
    drop(app);
    assert_eq!(
        open().shared._library.state().borrow().list.profiles[0].name,
        "work"
    );
}

#[test]
fn preferences_survive_reopening() {
    let dir = TempDir::new();
    let open = || App::open(config(&dir, Arc::new(FakeKernel::new()))).unwrap();
    let app = open();
    assert!(!app.shared._settings.current().system_proxy);
    app.shared
        ._settings
        .update(store::SettingsPatch {
            system_proxy: Some(true),
            ..Default::default()
        })
        .unwrap();
    drop(app);
    assert!(open().shared._settings.current().system_proxy);
}

#[test]
fn events_fan_out_without_replay_and_pacing_retains_state() {
    let dir = TempDir::new();
    let app = App::open(config(&dir, Arc::new(FakeKernel::new()))).unwrap();
    let mut first = app.events();
    let mut second = app.events();
    let action = app.handle_link("invalid://secret");
    assert_eq!(action.kind, LinkKind::Ignored);
    assert!(!format!("{action:?}").contains("secret"));
    assert!(matches!(first.try_recv(), Ok(AppEvent::LinkReceived(value)) if value == action));
    assert!(matches!(second.try_recv(), Ok(AppEvent::LinkReceived(value)) if value == action));
    assert!(matches!(
        app.events().try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    ));
    app.set_page(Page::Activity);
    app.set_foreground(true);
    assert_eq!(*app.shared.page.subscribe().borrow(), Page::Activity);
    assert!(*app.shared.foreground.subscribe().borrow());
    drop(app);
    assert!(matches!(
        first.try_recv(),
        Err(broadcast::error::TryRecvError::Closed)
    ));
}

#[test]
fn first_install_wins() {
    let dir = TempDir::new();
    let open = || App::open(config(&dir, Arc::new(FakeKernel::new()))).unwrap();
    let first = open();
    App::install_global(first.clone());
    App::install_global(open());
    assert!(Arc::ptr_eq(&first, &App::global()));
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(first.quit(QuitReason::Logout));
}

#[test]
fn failures_keep_codes_and_retry_hints_without_storage_details() {
    let dir = TempDir::new();
    let mut options = config(&dir, Arc::new(FakeKernel::new()));
    options.data_dir = dir.file("sensitive-path", "");
    let error = App::open(options).err().unwrap();
    assert_eq!(error.code(), "settings_unwritable");
    assert!(!error.to_string().contains("sensitive-path"));
    let error = AppError::from(accounts::ProviderError {
        code: accounts::ProviderCode::RateLimited,
        message: "Slow down".into(),
        retry_after: Some(2.5),
    });
    assert_eq!(error.code(), "provider_rate_limited");
    assert!(error.retryable);
    assert_eq!(error.retry_after_s, Some(2.5));
    let mut options = config(&dir, Arc::new(FakeKernel::new()));
    options.backend = None;
    assert_eq!(
        App::open(options).err().unwrap().code(),
        "service_unavailable"
    );
}

#[test]
fn errors_and_formats_read_in_the_chosen_language() {
    let dir = TempDir::new();
    let app = App::open(config(&dir, Arc::new(FakeKernel::new()))).unwrap();
    let error = |code: &str, message: &str| AppError {
        code: code.into(),
        message: message.into(),
        retryable: false,
        retry_after_s: None,
    };
    assert_eq!(*app.i18n.language().borrow(), Language::En);
    assert_eq!(
        app.i18n
            .error_text(error("download_failed", "download_failed")),
        "Download failed"
    );
    app.shared
        ._settings
        .update(store::SettingsPatch {
            language: Some("zh".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(*app.i18n.language().borrow(), Language::Zh);
    assert_eq!(
        app.i18n
            .error_text(error("download_failed", "download_failed")),
        "下载失败"
    );
    assert_eq!(
        app.i18n.error_text(error(
            "invalid_config",
            "proxy 香港 01: password is required"
        )),
        "配置无效：proxy 香港 01: password is required"
    );
    assert_eq!(app.i18n.t("now".into(), None), "刚刚");
    assert_eq!(app.i18n.size(1536), "1.5 KB");
    assert_eq!(app.i18n.latency(Some(42)).text, "42 ms");
}
