use super::*;
use std::{
    sync::{Mutex, OnceLock},
    time::SystemTime,
};
use store::{Clock, Database, SettingsStore};
use tokio::runtime::{Builder, Handle, Runtime};

pub(super) static GLOBAL: OnceLock<Arc<App>> = OnceLock::new();

struct WallClock;
impl Clock for WallClock {
    fn now(&self) -> f64 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64()
    }
}

pub(super) struct Shared {
    pub db: Arc<Database>,
    pub config: AppConfig,
    pub backend: Arc<dyn KernelBackend>,
    pub _library: Arc<profiles::Library>,
    pub views: profile_service::Views,
    pub directory: Arc<accounts::directory::ProviderDirectory>,
    pub clock: Arc<dyn Clock>,
    pub _settings: SettingsStore,
    pub events: broadcast::Sender<AppEvent>,
    pub foreground: watch::Sender<bool>,
    pub page: watch::Sender<Page>,
    pub handle: Handle,
    runtime: Mutex<Option<Runtime>>,
    closed: tokio::sync::OnceCell<()>,
}

impl Shared {
    pub fn open(
        config: AppConfig,
        api: Option<Arc<dyn accounts::ProviderApi>>,
    ) -> Result<Self, AppError> {
        let fetcher = Arc::new(profiles::subscription::UrlFetcher::new(
            net::HttpClient::new(),
            product::config_user_agent(config.platform),
        ));
        Self::open_with(config, Arc::new(WallClock), fetcher, api)
    }

    pub(super) fn open_with(
        mut config: AppConfig,
        clock: Arc<dyn Clock>,
        fetcher: Arc<dyn profiles::subscription::Fetcher>,
        api: Option<Arc<dyn accounts::ProviderApi>>,
    ) -> Result<Self, AppError> {
        let backend = match config.backend.take() {
            Some(backend) => backend,
            None => host::connect_default(&mut config)?,
        };
        let db = Arc::new(Database::open(&config.data_dir, clock.clone())?);
        let settings = SettingsStore::new(db.clone())?;
        settings.seed_new_install(config.platform);
        let preferences = settings.subscribe();
        let system_zh = config.ui_languages.first().is_some_and(|language| {
            language
                .split(['-', '_'])
                .next()
                .is_some_and(|tag| tag.eq_ignore_ascii_case("zh"))
        });
        let locale = Arc::new(move || match preferences.borrow().language.as_str() {
            "zh" => "zh",
            "system" if system_zh => "zh",
            _ => "en",
        });
        let library = profiles::Library::new(profiles::LibraryDeps {
            db: db.clone(),
            clock: clock.clone(),
            backend: backend.clone(),
            credentials: config.credentials.clone(),
            settings: settings.clone(),
            fetcher,
            plan_locale: locale.clone(),
            provider_api: api.unwrap_or_else(|| {
                Arc::new(accounts::HttpProviderApi::new(
                    net::HttpClient::new(),
                    config.platform,
                    Arc::new(move || locale().into()),
                ))
            }),
        })?;
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mseek-business")
            .enable_all()
            .build()
            .map_err(|_| AppError::new("runtime_failed", "Cannot start business runtime", false))?;
        Ok(Self {
            db,
            foreground: watch::Sender::new(!config.launched_at_login),
            page: watch::Sender::new(Page::Home),
            events: broadcast::Sender::new(64),
            directory: Arc::new(accounts::directory::ProviderDirectory::new(
                net::HttpClient::new(),
                config.data_dir.join("providers"),
            )),
            views: profile_service::Views::new(&library.state().borrow(), clock.now()),
            clock,
            config,
            backend,
            _library: Arc::new(library),
            _settings: settings,
            handle: runtime.handle().clone(),
            runtime: Mutex::new(Some(runtime)),
            closed: tokio::sync::OnceCell::new(),
        })
    }

    pub async fn run<Output: Send + 'static>(
        &self,
        command: impl Future<Output = Result<Output, AppError>> + Send + 'static,
    ) -> Result<Output, AppError> {
        self.handle.spawn(command).await.map_err(|error| {
            if error.is_cancelled() {
                AppError::new("cancelled", "Application is shutting down", false)
            } else {
                AppError::new("internal_error", "Business task failed", false)
            }
        })?
    }

    pub async fn quit(&self, reason: QuitReason, session: Arc<tunnel::Session>) -> QuitOutcome {
        let result = self
            .closed
            .get_or_try_init(|| async {
                let backend = self.backend.clone();
                self.run(async move {
                    let _guard = if reason == QuitReason::User {
                        Some(tunnel::disconnect_to_quit(&session).await?)
                    } else {
                        None
                    };
                    backend.close().await;
                    Ok(())
                })
                .await?;
                self.shutdown();
                Ok::<_, AppError>(())
            })
            .await;
        if result.is_ok() {
            QuitOutcome::Quit
        } else {
            QuitOutcome::Cancelled
        }
    }

    fn shutdown(&self) {
        if let Some(runtime) = self
            .runtime
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            runtime.shutdown_background();
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.shutdown();
    }
}
