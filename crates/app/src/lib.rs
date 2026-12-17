pub use backup::RestoreMode;
use backup::{ICloudLibrary, OAuthRedirect};
use client::{ElevatedHelper, KernelBackend};
pub use client::{LogLevel, Mode, Takeover};
pub use platform::QuitReason;
use platform::autostart::LoginItem;
pub use product::ClientPlatform;
use std::{path::PathBuf, sync::Arc};
use store::secrets::CredentialStore;
use tokio::sync::{broadcast, watch};
mod account_service;
mod error;
mod host;
mod profile_service;
mod sign_in;
pub use sign_in::SignInFlow;
mod runtime;
use runtime::Shared;
#[cfg(test)]
mod tests;
#[derive(Debug, Clone, PartialEq, Eq, Copy)]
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

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Page {
    Home,
    Profiles,
    Accounts,
    Settings,
    Activity,
    Backup,
    About,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum QuitOutcome {
    Quit,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Language {
    Zh,
    En,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum LanguagePref {
    System,
    Zh,
    En,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum CloseAction {
    Hide,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum TunStack {
    Profile,
    System,
    Mips,
    Gvisor,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum DelayTest {
    Http,
    Tcp,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum PerAppMode {
    Off,
    Include,
    Exclude,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum LinkKind {
    Install,
    Provider,
    Ignored,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum ProfileKind {
    Link,
    Manual,
    File,
    Provider,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Condition {
    Active,
    Expiring,
    TrafficLow,
    Expired,
    TrafficUsedUp,
    NotStarted,
    Disabled,
    Unusable,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum ProviderState {
    SignedIn,
    SignInRequired,
    AccountDisabled,
    CredentialsUnavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum StepKind {
    TwoFactor,
    Confirm,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum LatencyLevel {
    Unknown,
    Good,
    Fair,
    Poor,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub retry_after_s: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Traffic {
    pub up: u64,
    pub down: u64,
    pub up_total: u64,
    pub down_total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub up: [u64; 40],
    pub down: [u64; 40],
}

#[derive(Clone, Debug, PartialEq)]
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
    pub last_error: Option<AppError>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkAction {
    pub kind: LinkKind,
    pub origin: Option<String>,
    pub name: Option<String>,
    pub handle: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub kind: String,
    pub delay_ms: Option<u32>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub code: String,
    pub nodes: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub kind: String,
    pub now: String,
    pub selectable: bool,
    pub auto_member: Option<String>,
    pub regions: Vec<Region>,
    pub others: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelSource {
    Kernel,
    Configuration,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HomePanel {
    pub source: PanelSource,
    pub mode: Mode,
    pub groups: Vec<Group>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DelayProgress {
    pub done: u32,
    pub total: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionInfo {
    pub code: String,
    pub name: String,
    pub lon: f64,
    pub lat: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expire: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileRow {
    pub id: String,
    pub name: String,
    pub kind: ProfileKind,
    pub provider_id: Option<String>,
    pub remote_id: Option<f64>,
    pub active: bool,
    pub in_pool: bool,
    pub has_rules: Option<bool>,
    pub auto_update: bool,
    pub hours: f64,
    pub updated_at: f64,
    pub usage: Option<Usage>,
    pub proxy_count: Option<u32>,
    pub dropped_edits: Option<u32>,
    pub nodes_left_out: u32,
    pub status: String,
    pub condition: Option<Condition>,
    pub notice: Option<String>,
    pub update_failed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProfilesView {
    pub rows: Vec<ProfileRow>,
    pub active: Option<String>,
    pub suggested: Option<String>,
}

#[derive(Clone, PartialEq)]
pub struct ProfileEdit {
    pub name: Option<String>,
    pub url: Option<String>,
    pub auto_update: Option<bool>,
    pub hours: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Removal {
    pub profile: ProfileRow,
    pub active: bool,
    pub successor: Option<ProfileRow>,
    pub pool_nodes: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListedProvider {
    pub name: String,
    pub origin: String,
    pub logo: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Subscription {
    pub id: i64,
    pub plan_id: String,
    pub name: String,
    pub status: String,
    pub usable: bool,
    pub condition: Condition,
    pub usage: Usage,
    pub notice: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountRow {
    pub id: String,
    pub name: String,
    pub origin: String,
    pub account: String,
    pub state: ProviderState,
    pub subscriptions: Vec<Subscription>,
    pub active: Option<i64>,
    pub synced_at: Option<f64>,
    pub error: Option<AppError>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountsView {
    pub rows: Vec<AccountRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProviderRemoval {
    pub provider: AccountRow,
    pub profiles: Vec<ProfileRow>,
    pub active: bool,
    pub successor: Option<ProfileRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    pub origin: String,
    pub name: String,
    pub methods: Vec<String>,
    pub captcha: Vec<String>,
    pub code_length: u32,
    pub provider_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub kind: StepKind,
    pub methods: Vec<String>,
    pub account: Option<String>,
    pub expires_at: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SignedIn {
    pub provider: AccountRow,
    pub profiles: ProfilesView,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsView {
    pub language: LanguagePref,
    pub appearance: Appearance,
    pub close_action: CloseAction,
    pub launch_at_login: bool,
    pub tun: bool,
    pub system_proxy: bool,
    pub mixed_port: u16,
    pub allow_lan: bool,
    pub tun_stack: TunStack,
    pub include_all_networks: bool,
    pub warp_protocol: String,
    pub delay_test: DelayTest,
    pub per_app_mode: PerAppMode,
    pub per_app_packages: Vec<String>,
    pub notifications: bool,
    pub tunnel_settings: String,
    pub network_settings: String,
    pub desktop_settings: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettingsPatch {
    pub language: Option<LanguagePref>,
    pub appearance: Option<Appearance>,
    pub close_action: Option<CloseAction>,
    pub launch_at_login: Option<bool>,
    pub tun: Option<bool>,
    pub system_proxy: Option<bool>,
    pub mixed_port: Option<u16>,
    pub allow_lan: Option<bool>,
    pub tun_stack: Option<TunStack>,
    pub include_all_networks: Option<bool>,
    pub warp_protocol: Option<String>,
    pub delay_test: Option<DelayTest>,
    pub per_app_mode: Option<PerAppMode>,
    pub per_app_packages: Option<Vec<String>>,
    pub notifications: Option<bool>,
    pub tunnel_settings: Option<String>,
    pub network_settings: Option<String>,
    pub desktop_settings: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoginItemStatus {
    pub enabled: bool,
    pub needs_approval: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectionRow {
    pub id: String,
    pub host: String,
    pub network: String,
    pub rule: String,
    pub chains: Vec<String>,
    pub process: String,
    pub upload: u64,
    pub download: u64,
    pub up: u64,
    pub down: u64,
    pub started_at_ms: u64,
    pub source: String,
    pub destination: String,
    pub rule_entry_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogRow {
    pub seq: u64,
    pub level: LogLevel,
    pub message: String,
    pub time_ms: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogPage {
    pub rows: Vec<LogRow>,
    pub next_seq: u64,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogsCursor {
    pub seq: u64,
    pub paused: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackupTarget {
    pub id: String,
    pub provider: String,
    pub account: String,
    pub last_backup_at: Option<f64>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackupView {
    pub targets: Vec<BackupTarget>,
    pub busy: bool,
    pub icloud_available: bool,
    pub google_available: bool,
    pub google_account: Option<String>,
    pub due_at: Option<f64>,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileInfo {
    pub legacy: bool,
    pub created_at: f64,
    pub device: String,
    pub app_version: String,
    pub profiles: u32,
    pub plans: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BackupEntry {
    pub id: String,
    pub info: FileInfo,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Versions {
    pub app: String,
    pub core: String,
    pub service: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct License {
    pub name: String,
    pub version: String,
    pub license: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CrashReport {
    pub id: String,
    pub created_at: f64,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Latency {
    pub text: String,
    pub level: LatencyLevel,
}

pub use platform::tray::{TrayItem, TrayModel};
impl AppError {
    pub fn code(&self) -> &str {
        &self.code
    }
}

pub struct AppConfig {
    pub data_dir: PathBuf,
    pub platform: ClientPlatform,
    pub backend: Option<Arc<dyn KernelBackend>>,
    pub credentials: Arc<dyn CredentialStore>,
    pub login_item: Arc<dyn LoginItem>,
    pub icloud: Option<Arc<dyn ICloudLibrary>>,
    pub oauth: Option<Arc<dyn OAuthRedirect>>,
    pub ui_languages: Vec<String>,
    pub launched_at_login: bool,
    pub elevated_helper: Option<Arc<dyn ElevatedHelper>>,
}

pub struct App {
    shared: Arc<Shared>,
    pub tunnel: TunnelService,
    pub home: HomeService,
    pub profiles: ProfilesService,
    pub accounts: AccountsService,
    pub settings: SettingsService,
    pub activity: ActivityService,
    pub backup: BackupService,
    pub about: AboutService,
    pub desktop: DesktopService,
    pub i18n: I18nService,
}

#[derive(Clone)]
pub enum AppEvent {
    LinkReceived(LinkAction),
    ShowWindow,
    SystemProxyUnavailable,
    RestoreCompleted,
}
impl App {
    pub fn binding_handles(&self) -> (tokio::runtime::Handle, Arc<profiles::Library>) {
        (self.shared.handle.clone(), self.shared._library.clone())
    }

    pub fn open(config: AppConfig) -> Result<Arc<App>, AppError> {
        Self::open_with_provider(config, None)
    }

    pub fn open_with_provider(
        config: AppConfig,
        api: Option<Arc<dyn accounts::ProviderApi>>,
    ) -> Result<Arc<App>, AppError> {
        Ok(Self::from_shared(Arc::new(Shared::open(config, api)?)))
    }

    fn from_shared(shared: Arc<Shared>) -> Arc<Self> {
        shared.start_profile_tasks();
        let tunnel = TunnelService::new(shared.clone());
        let tray = watch::Sender::new(false);
        Arc::new(Self {
            home: HomeService::new(tunnel.clone()),
            settings: SettingsService::new(tunnel.clone(), tray.subscribe()),
            desktop: DesktopService::new(tunnel.clone(), tray),
            activity: ActivityService::new(shared.clone(), tunnel.session.subscribe_state()),
            tunnel,
            profiles: ProfilesService {
                _shared: shared.clone(),
            },
            accounts: AccountsService {
                _shared: shared.clone(),
            },
            backup: BackupService::new(shared.clone()),
            about: AboutService::new(shared.clone()),
            i18n: I18nService {
                shared: shared.clone(),
            },
            shared,
        })
    }

    pub fn install_global(app: Arc<App>) {
        if runtime::GLOBAL.set(app.clone()).is_ok() && !cfg!(test) {
            #[cfg(any(windows, target_os = "linux"))]
            app.shared
                .handle
                .spawn_blocking(platform::associations::clean_up);
        }
    }

    pub fn try_global() -> Option<Arc<App>> {
        runtime::GLOBAL.get().cloned()
    }

    pub fn global() -> Arc<App> {
        Self::try_global().expect("install_global must precede global")
    }

    pub fn set_foreground(&self, visible: bool) {
        self.shared
            .foreground
            .send_if_modified(|current| std::mem::replace(current, visible) != visible);
    }

    pub fn set_page(&self, page: Page) {
        self.shared
            .page
            .send_if_modified(|current| std::mem::replace(current, page) != page);
    }

    pub fn events(&self) -> broadcast::Receiver<AppEvent> {
        self.shared.events.subscribe()
    }

    pub async fn quit(&self, reason: QuitReason) -> QuitOutcome {
        self.tunnel.quit(reason).await
    }
}

mod tunnel;
pub use tunnel::{TunnelService, change_mode, saved_mode};

mod home;
pub use home::{DelayOptions, DelayResult, HomeService, PlaceNamesZh, PolicyPanel};
pub use net::place::Place;

pub struct ProfilesService {
    _shared: Arc<Shared>,
}
pub struct AccountsService {
    _shared: Arc<Shared>,
}
mod settings;
pub use settings::SettingsService;

mod activity;
pub use activity::ActivityService;

mod backup_service;
pub use backup_service::BackupService;
mod about;
pub use about::AboutService;

pub struct I18nService {
    shared: Arc<Shared>,
}

fn resolve_language(preference: &str, ui_languages: &[String]) -> i18n::Lang {
    let preference = match preference {
        "zh" => i18n::LanguagePref::Zh,
        "en" => i18n::LanguagePref::En,
        _ => i18n::LanguagePref::System,
    };
    i18n::resolve(
        preference,
        std::env::var("MSEEK_LANG").ok().as_deref(),
        ui_languages,
    )
}

fn language_of(lang: i18n::Lang) -> Language {
    match lang {
        i18n::Lang::Zh => Language::Zh,
        i18n::Lang::En => Language::En,
    }
}

impl I18nService {
    fn lang(&self) -> i18n::Lang {
        resolve_language(
            &self.shared._settings.current().language,
            &self.shared.config.ui_languages,
        )
    }

    pub fn language(&self) -> watch::Receiver<Language> {
        let mut settings = self.shared._settings.subscribe();
        let ui_languages = self.shared.config.ui_languages.clone();
        let resolve =
            move |preference: &str| language_of(resolve_language(preference, &ui_languages));
        let (sender, receiver) = watch::channel(resolve(&settings.borrow_and_update().language));
        self.shared.handle.spawn(async move {
            loop {
                tokio::select! {
                    _ = sender.closed() => return,
                    change = settings.changed() => {
                        if change.is_err() {
                            return;
                        }
                        let next = resolve(&settings.borrow_and_update().language);
                        sender.send_if_modified(|current| std::mem::replace(current, next) != next);
                    }
                }
            }
        });
        receiver
    }

    pub fn t(
        &self,
        key: String,
        args: Option<std::collections::BTreeMap<String, String>>,
    ) -> String {
        i18n::t(self.lang(), &key, &args.unwrap_or_default())
    }

    pub fn error_text(&self, err: AppError) -> String {
        let detail = if err.message == err.code {
            ""
        } else {
            err.message.as_str()
        };
        i18n::failure_text(self.lang(), &err.code, detail)
    }
}
impl I18nService {
    pub fn size(&self, bytes: u64) -> String {
        i18n::format::size(bytes)
    }

    pub fn rate(&self, bps: u64) -> String {
        i18n::format::rate(bps)
    }

    pub fn uptime(&self, seconds: u64) -> String {
        i18n::format::uptime(seconds)
    }

    pub fn latency(&self, ms: Option<u32>) -> Latency {
        let (text, level) = i18n::format::latency_in(self.lang(), ms);
        Latency {
            text,
            level: match level {
                i18n::LatencyLevel::Unknown => LatencyLevel::Unknown,
                i18n::LatencyLevel::Good => LatencyLevel::Good,
                i18n::LatencyLevel::Fair => LatencyLevel::Fair,
                i18n::LatencyLevel::Poor => LatencyLevel::Poor,
            },
        }
    }

    pub fn date(&self, ts: f64) -> String {
        i18n::format::date(self.lang(), ts, jiff::tz::TimeZone::system())
    }

    pub fn ago(&self, ts: f64) -> String {
        i18n::format::ago_in(
            self.lang(),
            ts,
            self.shared.clock.now(),
            jiff::tz::TimeZone::system(),
        )
    }
}

mod desktop;
pub use desktop::DesktopService;
