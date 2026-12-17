//! Native mseek module. The TS adapter groups Format and SignInFlow and exposes the launch property.
mod bridge;
mod live;
mod place;
mod signin;
mod views;
use bridge::{Command, bridge, run, services, tunnel};
pub use bridge::{Services, install_services};
pub use ffi;
use nsh_core::prelude::{
    Callback, Instance, JsObject, PropEnum, Registry, Signal, Stop, class, module, native_module,
};
use nsh_core::prelude::{signal, spawn};
use std::sync::Arc;

macro_rules! mirror {
    ($(#[$meta:meta])* $name:ident { $($(#[$doc:meta])* $field:ident: $ty:ty),* $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, PartialEq, JsObject)]
        pub struct $name {
            $($(#[$doc])* pub $field: $ty,)*
        }
    };
}

/// Supported mode values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum Mode {
    Rule,
    Global,
    Direct,
}

/// Supported phase values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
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

/// Supported takeover values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum Takeover {
    Settings,
    Tun,
    None,
}

/// Supported page values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum Page {
    Home,
    Profiles,
    Accounts,
    Settings,
    Activity,
    Backup,
    About,
}

/// Supported quit reason values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum QuitReason {
    User,
    Logout,
    Shutdown,
    Restart,
    Update,
}

/// Supported quit outcome values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum QuitOutcome {
    Quit,
    Cancelled,
}

/// Supported log level values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum LogLevel {
    Debug,
    Info,
    Warning,
    Error,
}

/// Supported restore mode values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum RestoreMode {
    Replace,
    Merge,
}

/// Supported language values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum Language {
    Zh,
    En,
}

/// Supported language pref values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum LanguagePref {
    System,
    Zh,
    En,
}

/// Supported appearance values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum Appearance {
    System,
    Light,
    Dark,
}

/// Supported close action values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum CloseAction {
    Hide,
    Quit,
}

/// Supported tun stack values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum TunStack {
    Profile,
    System,
    Mips,
    Gvisor,
    Mixed,
}

/// Supported delay test values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum DelayTest {
    Http,
    Tcp,
}

/// Supported per app mode values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum PerAppMode {
    Off,
    Include,
    Exclude,
}

/// Supported link kind values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum LinkKind {
    Install,
    Provider,
    Ignored,
}

/// Supported event kind values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum EventKind {
    Link,
    ShowWindow,
    SystemProxyUnavailable,
    RestoreCompleted,
}

/// Supported profile kind values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum ProfileKind {
    Link,
    Manual,
    File,
    Provider,
}

/// Supported condition values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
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

/// Supported provider state values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum ProviderState {
    SignedIn,
    SignInRequired,
    AccountDisabled,
    CredentialsUnavailable,
}

/// Supported step kind values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum StepKind {
    TwoFactor,
    Confirm,
    Replace,
}

/// Supported latency level values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum LatencyLevel {
    Unknown,
    Good,
    Fair,
    Poor,
}

/// Sanitized error with a stable identifier and optional retry delay.
#[derive(Clone, PartialEq, JsObject)]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    pub retry_after_s: Option<f64>,
}

mirror! {
    /// Bytes per second and cumulative bytes.
    Traffic {
        up: f64,
        down: f64,
        up_total: f64,
        down_total: f64,
    }
}

mirror! {
    /// Forty samples per direction, oldest first.
    History {
        up: Vec<f64>,
        down: Vec<f64>,
    }
}

mirror! {
    /// Tunnel snapshot with effective capture settings.
    TunnelState {
        phase: Phase,
        mode: Mode,
        started_at_ms: f64,
        tun_enabled: bool,
        system_proxy_enabled: bool,
        takeover: Takeover,
        can_take_over: bool,
        core_available: bool,
        traffic: Traffic,
        history: History,
        last_error: Option<AppError>,
    }
}

mirror! {
    /// An install handle replaces sensitive URL contents.
    LinkAction {
        kind: LinkKind,
        origin: Option<String>,
        name: Option<String>,
        handle: Option<String>,
    }
}

mirror! {
    /// One application notification; only link events carry a payload.
    Event {
        kind: EventKind,
        link: Option<LinkAction>,
    }
}

mirror! {
    /// A selectable proxy with its last delay.
    Node {
        name: String,
        kind: String,
        delay_ms: Option<f64>,
        selected: bool,
    }
}

mirror! {
    /// Proxies grouped by region.
    Region {
        code: String,
        nodes: Vec<Node>,
    }
}

mirror! {
    /// Active choice and available members of a proxy group.
    Group {
        name: String,
        kind: String,
        now: String,
        selectable: bool,
        auto_member: Option<String>,
        regions: Vec<Region>,
        others: Vec<String>,
    }
}

/// Origin of the displayed policy groups.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum PanelSource {
    Kernel,
    Configuration,
}

mirror! {
    /// Latency method, timeout in seconds and simultaneous probes.
    DelayOptions { method: String, timeout: f64, concurrency: f64 }
}

mirror! {
    /// Nodes the latest delay test has measured, and in all.
    DelayProgress { done: f64, total: f64 }
}

mirror! {
    /// Measurement method used and whether it replaced the requested method.
    DelayResult { method: String, fallback: bool }
}

mirror! {
    /// Mode-specific groups and their origin.
    HomePanel {
        source: PanelSource,
        mode: Mode,
        groups: Vec<Group>,
    }
}

mirror! {
    /// Localized region and map coordinates.
    RegionInfo {
        code: String,
        name: String,
        lon: f64,
        lat: f64,
    }
}

mirror! {
    /// Traffic in bytes and expiry in epoch seconds.
    Usage {
        upload: f64,
        download: f64,
        total: f64,
        expire: f64,
    }
}

mirror! {
    /// A saved proxy available without a running tunnel.
    ProfileNode {
        /// Proxy name in the source profile.
        name: String,
        /// Proxy type from the configuration.
        protocol: String,
        /// Region code, or an empty string when unknown.
        region: String,
        /// Whether the source contains an editable proxy with this name.
        editable: bool,
        /// Whether this device has local settings for the proxy.
        edited: bool,
    }
}
mirror! {
    /// Profile metadata without configuration or subscription URLs.
    ProfileRow {
        id: String,
        name: String,
        kind: ProfileKind,
        provider_id: Option<String>,
        remote_id: Option<f64>,
        active: bool,
        in_pool: bool,
        has_rules: Option<bool>,
        auto_update: bool,
        hours: f64,
        updated_at: f64,
        usage: Option<Usage>,
        proxy_count: Option<f64>,
        /// Local edits discarded by the latest update, or null when none were discarded.
        dropped_edits: Option<f64>,
        status: String,
        condition: Option<Condition>,
        notice: Option<String>,
        update_failed: bool,
    }
}

mirror! {
    /// Ordered profiles and active id.
    ProfilesView {
        rows: Vec<ProfileRow>,
        active: Option<String>,
    }
}

/// Omitted fields retain their previous values (written out for the same reason as `SettingsPatch`).
#[derive(Clone, PartialEq, JsObject)]
pub struct ProfileEdit {
    pub name: Option<String>,
    pub url: Option<String>,
    pub auto_update: Option<bool>,
    pub hours: Option<f64>,
}

mirror! {
    /// Selection and pool impact before removal.
    Removal {
        profile: ProfileRow,
        active: bool,
        successor: Option<ProfileRow>,
        pool_nodes: Option<f64>,
    }
}

mirror! {
    /// Public directory entry.
    ListedProvider {
        name: String,
        origin: String,
        logo: Option<String>,
    }
}

mirror! {
    /// Sanitized subscription summary without download links.
    Subscription {
        id: f64,
        plan_id: String,
        name: String,
        status: String,
        usable: bool,
        condition: Condition,
        usage: Usage,
        notice: Option<String>,
    }
}

mirror! {
    /// Provider account with last known billing status.
    AccountRow {
        id: String,
        name: String,
        origin: String,
        account: String,
        state: ProviderState,
        subscriptions: Vec<Subscription>,
        active: Option<f64>,
        synced_at: Option<f64>,
        error: Option<AppError>,
    }
}

mirror! {
    /// Account list in display order.
    AccountsView {
        rows: Vec<AccountRow>,
    }
}

mirror! {
    /// Managed profiles removed by sign-out.
    ProviderRemoval {
        provider: AccountRow,
        profiles: Vec<ProfileRow>,
        active: bool,
        successor: Option<ProfileRow>,
    }
}

mirror! {
    /// Public authentication policy and existing account match.
    Probe {
        origin: String,
        name: String,
        methods: Vec<String>,
        captcha: Vec<String>,
        code_length: f64,
        provider_id: Option<String>,
    }
}

mirror! {
    /// Next sign-in prompt without session or challenge credentials.
    Step {
        kind: StepKind,
        methods: Vec<String>,
        account: Option<String>,
        expires_at: Option<f64>,
    }
}

mirror! {
    /// Result of committing a completed sign-in.
    SignedIn {
        provider: AccountRow,
        profiles: ProfilesView,
    }
}

mirror! {
    /// Effective user preferences including platform options.
    SettingsView {
        language: LanguagePref,
        appearance: Appearance,
        close_action: CloseAction,
        launch_at_login: bool,
        tun: bool,
        system_proxy: bool,
        mixed_port: f64,
        allow_lan: bool,
        tun_stack: TunStack,
        include_all_networks: bool,
        warp_protocol: String,
        delay_test: DelayTest,
        per_app_mode: PerAppMode,
        per_app_packages: Vec<String>,
        notifications: bool,
        tunnel_settings: String,
        network_settings: String,
        desktop_settings: String,
    }
}

/// Unspecified preferences are unchanged. Written out rather than through `mirror!`: the derive
/// sees `Option` only in a type it can read, and an absent key must mean "unchanged".
#[derive(Clone, PartialEq, JsObject)]
pub struct SettingsPatch {
    pub language: Option<LanguagePref>,
    pub appearance: Option<Appearance>,
    pub close_action: Option<CloseAction>,
    pub launch_at_login: Option<bool>,
    pub tun: Option<bool>,
    pub system_proxy: Option<bool>,
    pub mixed_port: Option<f64>,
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

mirror! {
    /// Effective login item registration.
    LoginItemStatus {
        enabled: bool,
        needs_approval: bool,
    }
}

mirror! {
    /// Live flow with byte totals and per-second rates.
    ConnectionRow {
        id: String,
        host: String,
        network: String,
        rule: String,
        chains: Vec<String>,
        process: String,
        upload: f64,
        download: f64,
        up: f64,
        down: f64,
        started_at_ms: f64,
        source: String,
        destination: String,
        rule_entry_id: String,
    }
}

mirror! {
    /// One sanitized log line with monotonic sequence number.
    LogRow {
        seq: f64,
        level: LogLevel,
        message: String,
        time_ms: f64,
    }
}

mirror! {
    /// Filtered log slice and continuation cursor.
    LogPage {
        rows: Vec<LogRow>,
        next_seq: f64,
        truncated: bool,
    }
}

mirror! {
    /// Notification of newly available log data.
    LogsCursor {
        seq: f64,
        paused: bool,
    }
}

mirror! {
    /// Backup destination and last upload outcome.
    BackupTarget {
        id: String,
        provider: String,
        account: String,
        last_backup_at: Option<f64>,
        last_error: Option<String>,
    }
}

mirror! {
    /// Enabled destinations and progress state.
    BackupView {
        targets: Vec<BackupTarget>,
        busy: bool,
        icloud_available: bool,
    }
}

mirror! {
    /// Backup preview before destructive operations.
    FileInfo {
        legacy: bool,
        created_at: f64,
        device: String,
        app_version: String,
        profiles: f64,
        plans: f64,
    }
}

mirror! {
    /// Remote backup preview and byte length.
    BackupEntry {
        id: String,
        info: FileInfo,
        size: f64,
    }
}

mirror! {
    /// Installed component versions.
    Versions {
        app: String,
        core: String,
        service: String,
    }
}

mirror! {
    /// Bundled dependency notice.
    License {
        name: String,
        version: String,
        license: String,
        text: String,
    }
}

mirror! {
    /// Local crash metadata without raw report contents.
    CrashReport {
        id: String,
        created_at: f64,
        summary: String,
    }
}

mirror! {
    /// Formatted delay and display category.
    Latency {
        text: String,
        level: LatencyLevel,
    }
}

mirror! {
    /// Stable tray action and localized label.
    TrayItem {
        id: String,
        label: String,
        enabled: bool,
        checked: bool,
    }
}

mirror! {
    /// Desktop menu state.
    TrayModel {
        connected: bool,
        items: Vec<TrayItem>,
    }
}

/// Tunnel native API.
#[module]
pub struct Tunnel;
#[module]
impl Tunnel {
    /// Watch the latest tunnel and traffic snapshot.
    pub async fn state() -> Signal<TunnelState> {
        live::pump();
        if let Some(app) = app::App::try_global() {
            return bridge(app.tunnel.state(), |state| state.into());
        }
        signal(TunnelState::unavailable())
    }

    /// Start the active configuration.
    pub async fn connect() -> Result<(), String> {
        tunnel(Command::Start).await
    }

    /// Stop the tunnel.
    pub async fn disconnect() -> Result<(), String> {
        tunnel(Command::Stop).await
    }

    /// Connect or disconnect according to the current phase.
    pub async fn toggle() -> Result<(), String> {
        tunnel(Command::Toggle).await
    }

    /// Change routing mode.
    pub async fn set_mode(mode: Mode) -> Result<(), String> {
        tunnel(Command::Mode(mode)).await
    }

    /// Change TUN capture.
    pub async fn set_tun(on: bool) -> Result<(), String> {
        tunnel(Command::Tun(on)).await
    }

    /// Change system proxy capture.
    pub async fn set_system_proxy(on: bool) -> Result<(), String> {
        tunnel(Command::Proxy(on)).await
    }

    /// Request ownership with user authorization.
    pub async fn take_over() -> Result<(), String> {
        app::App::try_global()
            .ok_or("unavailable")?
            .tunnel
            .take_over()
            .await
            .map_err(|error| error.code)
    }

    /// Request system extension deactivation.
    pub async fn deactivate_extension() -> Result<(), String> {
        tunnel(Command::Deactivate).await
    }

    /// Re-read host status.
    pub async fn refresh() -> Result<(), String> {
        tunnel(Command::Refresh).await
    }
}

/// App native API.
#[module]
pub struct App;
#[module]
impl App {
    /// Whether the host has installed the application.
    pub fn installed() -> bool {
        live::app().is_some()
    }

    /// Adjust polling for visibility.
    pub fn set_foreground(visible: bool) {
        if let Some(app) = live::app() {
            app.set_foreground(visible)
        }
    }

    /// Update current page for polling.
    pub fn set_page(page: Page) {
        let Some(app) = live::app() else { return };
        app.set_page(match page {
            Page::Home => app::Page::Home,
            Page::Profiles => app::Page::Profiles,
            Page::Accounts => app::Page::Accounts,
            Page::Settings => app::Page::Settings,
            Page::Activity => app::Page::Activity,
            Page::Backup => app::Page::Backup,
            Page::About => app::Page::About,
        })
    }

    /// Subscribe to application notifications until stopped.
    pub fn on_event(cb: Callback<Event>) -> Stop {
        live::forward_events(cb)
    }

    /// Validate an incoming link and return a safe action.
    pub fn handle_link(raw: String) -> LinkAction {
        let Some(app) = live::app() else {
            return LinkAction {
                kind: LinkKind::Ignored,
                origin: None,
                name: None,
                handle: None,
            };
        };
        app.handle_link(&raw).into()
    }

    /// Apply the platform shutdown policy.
    pub async fn quit(reason: QuitReason) -> Result<QuitOutcome, String> {
        Ok(
            match live::app()
                .ok_or("unavailable")?
                .quit(match reason {
                    QuitReason::User => app::QuitReason::User,
                    QuitReason::Logout => app::QuitReason::Logout,
                    QuitReason::Shutdown => app::QuitReason::Shutdown,
                    QuitReason::Restart => app::QuitReason::Restart,
                    QuitReason::Update => app::QuitReason::Update,
                })
                .await
            {
                app::QuitOutcome::Quit => QuitOutcome::Quit,
                app::QuitOutcome::Cancelled => QuitOutcome::Cancelled,
            },
        )
    }
}

/// Home native API.
#[module]
pub struct Home;
#[module]
impl Home {
    /// Watch current proxy groups.
    pub async fn panel() -> Signal<HomePanel> {
        if let Some(app) = live::app() {
            return live::watch(app.home.panel(), |value| HomePanel::from(value));
        }
        signal(HomePanel {
            source: PanelSource::Configuration,
            mode: Mode::Rule,
            groups: vec![],
        })
    }

    /// Watch the latest delay test's progress.
    pub async fn delay_progress() -> Signal<DelayProgress> {
        if let Some(app) = live::app() {
            return live::watch(app.home.delay_progress(), |value| {
                DelayProgress::from(value)
            });
        }
        signal(DelayProgress {
            done: 0.0,
            total: 0.0,
        })
    }

    /// Select a member of a manual group.
    pub async fn select_proxy(group: String, proxy: String) -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .home
            .select_proxy(group, proxy)
            .await
            .map_err(live::code)
    }

    /// Measure delays for one group or all groups.
    pub async fn test_delays(
        group: Option<String>,
        options: Option<DelayOptions>,
    ) -> Result<DelayResult, String> {
        let options = options.map(|options| app::DelayOptions {
            method: options.method,
            timeout: whole(options.timeout),
            concurrency: whole(options.concurrency) as usize,
        });
        let result = live::app()
            .ok_or("unavailable")?
            .home
            .measure(group, options)
            .await
            .map_err(live::code)?;
        Ok(DelayResult {
            method: result.method,
            fallback: result.fallback,
        })
    }

    /// List localized map regions.
    pub fn regions() -> Vec<RegionInfo> {
        live::app().map_or_else(Vec::new, |app| {
            app.home.regions().into_iter().map(Into::into).collect()
        })
    }

    /// Resolve a cached flag path if available.
    pub async fn flag_path(code: String) -> Result<Option<String>, String> {
        let app = live::app().ok_or("unavailable")?;
        app.home.flag_path(code).await.map_err(live::code)
    }
}

/// Profiles native API.
#[module]
pub struct Profiles;
#[module]
impl Profiles {
    /// Change a source's membership in the shared pool.
    pub async fn set_in_pool(id: String, on: bool) -> Result<(), String> {
        run(move |host| async move {
            host.library
                .profiles
                .set_in_pool(&store::ProfileId::new(id)?, on)
                .await?;
            Ok(())
        })
        .await
    }
    /// Enable or disable a subscription alongside the others.
    pub async fn set_enabled(id: String, on: bool) -> Result<(), String> {
        run(move |host| async move {
            Ok(host
                .library
                .profiles
                .set_enabled(&store::ProfileId::new(id)?, on)
                .await?)
        })
        .await
    }
    /// Add one JSON proxy to My Nodes.
    pub async fn add_manual_node(document: String) -> Result<(), String> {
        run(move |host| async move {
            Ok(host
                .library
                .profiles
                .change_manual_node(None, Some(&document))
                .await?)
        })
        .await
    }
    /// Replace a manual proxy by its original name.
    pub async fn edit_manual_node(name: String, document: String) -> Result<(), String> {
        run(move |host| async move {
            Ok(host
                .library
                .profiles
                .change_manual_node(Some(&name), Some(&document))
                .await?)
        })
        .await
    }
    /// Delete one manual proxy.
    pub async fn remove_manual_node(name: String) -> Result<(), String> {
        run(move |host| async move {
            Ok(host
                .library
                .profiles
                .change_manual_node(Some(&name), None)
                .await?)
        })
        .await
    }
    /// List saved proxies in configuration order.
    pub async fn nodes(id: String) -> Result<Vec<ProfileNode>, String> {
        run(|host| async move {
            Ok(host
                .library
                .profiles
                .nodes(&store::ProfileId::new(id)?)
                .await?
                .into_iter()
                .map(|node| ProfileNode {
                    name: node.name,
                    protocol: node.protocol,
                    region: node.region,
                    editable: node.editable,
                    edited: node.edited,
                })
                .collect())
        })
        .await
    }
    /// Read the complete proxy settings as JSON.
    pub async fn node(id: String, name: String) -> Result<String, String> {
        run(|host| async move {
            Ok(host
                .library
                .profiles
                .node(&store::ProfileId::new(id)?, &name)
                .await?)
        })
        .await
    }
    /// Replace a subscription proxy's settings on this device.
    pub async fn edit_node(id: String, name: String, document: String) -> Result<(), String> {
        run(|host| async move {
            Ok(host
                .library
                .profiles
                .edit_node(&store::ProfileId::new(id)?, &name, &document)
                .await?)
        })
        .await
    }
    /// Revert to the subscription's settings for this proxy.
    pub async fn restore_node(id: String, name: String) -> Result<(), String> {
        run(|host| async move {
            Ok(host
                .library
                .profiles
                .restore_node(&store::ProfileId::new(id)?, &name)
                .await?)
        })
        .await
    }
    /// Check for a newer routing template and optionally apply it.
    pub async fn check_template(apply: bool) -> Result<String, String> {
        run(move |host| async move { Ok(host.library.profiles.check_template(apply).await?) }).await
    }
    /// Watch the profile list.
    pub async fn view() -> Signal<ProfilesView> {
        if let Some(app) = live::app() {
            return live::watch(app.profiles.view(), |value| ProfilesView::from(value));
        }
        signal(ProfilesView {
            active: None,
            rows: vec![],
        })
    }

    /// Import a subscription URL or a pending install handle.
    pub async fn import_url(
        url: String,
        name: Option<String>,
        auto_update: Option<bool>,
        hours: Option<f64>,
        in_pool: Option<bool>,
    ) -> Result<(), String> {
        let hours = views::hours(hours)?;
        run(|host| async move {
            host.library
                .profiles
                .import_url_in_pool(
                    profiles::UrlImport {
                        url,
                        name,
                        auto_update,
                        hours,
                    },
                    in_pool.unwrap_or(true),
                )
                .await?;
            Ok(())
        })
        .await
    }

    /// Import a local configuration.
    pub async fn import_file(path: String) -> Result<(), String> {
        run(|host| async move {
            host.library
                .profiles
                .import_file(std::path::Path::new(&path))
                .await?;
            Ok(())
        })
        .await
    }

    /// Import pasted node links.
    pub async fn import_links(text: String, name: String) -> Result<(), String> {
        run(|host| async move {
            host.library.profiles.import_links(&text, &name).await?;
            Ok(())
        })
        .await
    }

    /// Apply supplied profile fields.
    pub async fn edit(id: String, edit: ProfileEdit) -> Result<(), String> {
        let hours = views::hours(edit.hours)?;
        run(|host| async move {
            host.library
                .profiles
                .edit(
                    &store::ProfileId::new(id)?,
                    profiles::ProfileEdit {
                        name: edit.name,
                        url: edit.url,
                        auto_update: edit.auto_update,
                        hours,
                    },
                )
                .await?;
            Ok(())
        })
        .await
    }

    /// Refresh one profile.
    pub async fn update(id: String) -> Result<(), String> {
        run(|host| async move {
            host.library
                .profiles
                .update(&store::ProfileId::new(id)?)
                .await?;
            Ok(())
        })
        .await
    }

    /// Select and apply a profile.
    pub async fn activate(id: String) -> Result<(), String> {
        run(|host| async move {
            host.library
                .profiles
                .activate(&store::ProfileId::new(id)?)
                .await?;
            Ok(())
        })
        .await
    }

    /// Change scheduled updates.
    pub async fn set_auto_update(id: String, on: bool) -> Result<(), String> {
        run(|host| async move {
            host.library
                .profiles
                .set_auto_update(&store::ProfileId::new(id)?, on)
                .await?;
            Ok(())
        })
        .await
    }

    /// Preview removal before confirmation.
    pub async fn removal(id: String) -> Result<Removal, String> {
        let removal = live::app()
            .ok_or("unavailable")?
            .profiles
            .removal(id)
            .await
            .map_err(live::code)?;
        Ok(Removal {
            profile: (&removal.profile).into(),
            active: removal.active,
            successor: removal.successor.as_ref().map(Into::into),
            pool_nodes: removal.pool_nodes.map(f64::from),
        })
    }

    /// Delete a confirmed profile.
    pub async fn remove(id: String) -> Result<(), String> {
        run(|host| async move {
            host.library
                .profiles
                .remove(&store::ProfileId::new(id)?)
                .await?;
            Ok(())
        })
        .await
    }
}

/// Accounts native API.
#[module]
pub struct Accounts;
#[module]
impl Accounts {
    /// Watch provider summaries.
    pub async fn view() -> Signal<AccountsView> {
        if let Some(app) = live::app() {
            return live::watch(app.accounts.view(), |value| AccountsView::from(value));
        }
        signal(AccountsView { rows: vec![] })
    }

    /// Load public providers.
    pub async fn directory() -> Result<Vec<ListedProvider>, String> {
        let app = live::app().ok_or("unavailable")?;
        let list = app.accounts.directory().await.map_err(live::code)?;
        Ok(list.into_iter().map(Into::into).collect())
    }

    /// Get a validated logo as a data URL.
    pub async fn logo(url: String) -> Result<Option<String>, String> {
        let app = live::app().ok_or("unavailable")?;
        app.accounts.logo(url).await.map_err(live::code)
    }

    /// Refresh one account.
    pub async fn sync(id: String) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.accounts.sync(id).await.map_err(live::code)
    }

    /// Refresh stale accounts.
    pub async fn sync_all(max_age_s: Option<f64>) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.accounts.sync_all(max_age_s).await.map_err(live::code)
    }

    /// Preview sign-out consequences.
    pub async fn sign_out_removal(id: String) -> Result<ProviderRemoval, String> {
        let app = live::app().ok_or("unavailable")?;
        Ok(app
            .accounts
            .sign_out_removal(id)
            .await
            .map_err(live::code)?
            .into())
    }

    /// Forget an account and its managed profiles.
    pub async fn sign_out(id: String) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.accounts.sign_out(id).await.map_err(live::code)
    }

    /// Select the specified remote subscription.
    pub async fn r#use(id: String, remote_id: f64) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        if remote_id.fract() != 0.0 || !remote_id.is_finite() {
            return Err("invalid_input".into());
        }
        app.accounts
            .r#use(id, remote_id as i64)
            .await
            .map_err(live::code)
    }

    /// Return the account security destination.
    pub fn security_url(id: String) -> String {
        views::provider_url(&id, true)
    }

    /// Return the device management destination.
    pub fn devices_url(id: String) -> String {
        views::provider_url(&id, false)
    }
}

/// SignInFlow native API.
#[class]
pub struct SignInFlow {
    service: Option<Arc<app::SignInFlow>>,
}
#[class]
impl SignInFlow {
    /// Start an isolated flow, optionally prefilling an address.
    pub fn new(address: Option<String>) -> Self {
        Self {
            service: live::app().map(|app| Arc::new(app.accounts.sign_in_flow(address))),
        }
    }

    /// Resolve site policy and reset earlier credentials.
    pub async fn probe(this: Instance<Self>, address: String) -> Result<Probe, String> {
        signin::service(&this)?
            .probe(address)
            .await
            .map(Into::into)
            .map_err(live::code)
    }

    /// Submit credentials and return only the next prompt.
    pub async fn sign_in_password(
        this: Instance<Self>,
        identifier: String,
        pw: String,
    ) -> Result<Step, String> {
        signin::service(&this)?
            .sign_in_password(identifier, pw)
            .await
            .map(Into::into)
            .map_err(live::code)
    }

    /// Request an email verification code.
    pub async fn send_email_code(this: Instance<Self>, email: String) -> Result<(), String> {
        signin::service(&this)?
            .send_email_code(email)
            .await
            .map_err(live::code)
    }

    /// Submit the one-time code.
    pub async fn sign_in_email_code(
        this: Instance<Self>,
        email: String,
        code: String,
    ) -> Result<Step, String> {
        signin::service(&this)?
            .sign_in_email_code(email, code)
            .await
            .map(Into::into)
            .map_err(live::code)
    }

    /// Verify TOTP against the in-memory challenge.
    pub async fn verify_two_factor(this: Instance<Self>, code: String) -> Result<Step, String> {
        signin::service(&this)?
            .verify_two_factor(code)
            .await
            .map(Into::into)
            .map_err(live::code)
    }

    /// Persist the session after replacement consent.
    pub async fn complete(this: Instance<Self>, replace: bool) -> Result<SignedIn, String> {
        signin::service(&this)?
            .complete(replace)
            .await
            .map(Into::into)
            .map_err(live::code)
    }
}

/// Settings native API.
#[module]
pub struct Settings;
#[module]
impl Settings {
    /// Watch effective preferences.
    pub async fn settings() -> Signal<SettingsView> {
        if let Some(app) = live::app() {
            return live::watch(app.settings.settings(), |value| SettingsView::from(value));
        }
        signal(SettingsView::from(&app::SettingsView::default()))
    }

    /// Persist changed fields only.
    pub async fn update(patch: SettingsPatch) -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .settings
            .update(live::settings_patch(patch)?)
            .await
            .map_err(live::code)
    }

    /// Read one of the app's own secrets (a password or key a settings document leaves out, D155)
    /// from the platform's credential store: `tunnel.*` and `network.*` keys only; null when none is kept.
    pub async fn secret(key: String) -> Result<Option<String>, String> {
        let key = views::secret_key(&key)?;
        run(|host| async move {
            let credentials = host.library.dependencies().credentials.clone();
            Ok(credentials
                .read(&key)?
                .map(|secret| secret.expose().to_owned()))
        })
        .await
    }

    /// Keep one of the app's own secrets in the platform's credential store, or forget it (empty).
    pub async fn set_secret(key: String, value: String) -> Result<(), String> {
        let key = views::secret_key(&key)?;
        run(|host| async move {
            let credentials = host.library.dependencies().credentials.clone();
            if value.is_empty() {
                credentials.delete(&key)?;
            } else {
                credentials.write(&key, &value)?;
            }
            if key.starts_with("settings.network.") {
                host.library.tunnel.refresh_networks().await?;
            }
            Ok(())
        })
        .await
    }

    /// Watch effective launch registration.
    pub async fn login_item() -> Signal<LoginItemStatus> {
        if let Some(app) = live::app() {
            return live::watch(app.settings.login_item(), |value| {
                LoginItemStatus::from(value)
            });
        }
        signal(LoginItemStatus {
            enabled: false,
            needs_approval: false,
        })
    }

    /// Request launch registration or removal.
    pub async fn set_launch_at_login(on: bool) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.settings
            .set_launch_at_login(on)
            .await
            .map_err(live::code)
    }

    /// Watch capture availability.
    pub async fn system_proxy_available() -> Signal<bool> {
        match live::app() {
            Some(app) => live::watch(app.settings.system_proxy_available(), |available| {
                *available
            }),
            None => signal(false),
        }
    }
}

/// Activity native API.
#[module]
pub struct Activity;
#[module]
impl Activity {
    /// Poll only while at least one listener is active.
    pub fn on_connections(cb: Callback<Vec<ConnectionRow>>) -> Stop {
        match live::app() {
            Some(app) => live::forward(app.activity.connections(), cb, |rows| {
                rows.iter().map(Into::into).collect()
            }),
            None => Stop::new(|| {}),
        }
    }

    /// Close the named connection.
    pub async fn close_connection(id: String) -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .activity
            .close_connection(id)
            .await
            .map_err(live::code)
    }

    /// Close every connection.
    pub async fn close_all() -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .activity
            .close_all()
            .await
            .map_err(live::code)
    }

    /// Read matching lines after the cursor.
    pub fn logs(since_seq: f64, level: LogLevel, query: String) -> LogPage {
        if let Some(app) = live::app() {
            let since = if since_seq.is_finite() && since_seq > 0.0 {
                since_seq as u64
            } else {
                0
            };
            return app
                .activity
                .logs(since, live::log_level(level), query)
                .into();
        }
        LogPage {
            rows: vec![],
            next_seq: since_seq,
            truncated: false,
        }
    }

    /// Subscribe to cursor changes without stopping collection.
    pub fn on_logs(cb: Callback<LogsCursor>) -> Stop {
        match live::app() {
            Some(app) => live::forward(app.activity.logs_cursor(), cb, |cursor| {
                LogsCursor::from(cursor)
            }),
            None => Stop::new(|| {}),
        }
    }

    /// Change the minimum collected level.
    pub async fn set_log_level(level: LogLevel) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.activity
            .set_log_level(live::log_level(level))
            .await
            .map_err(live::code)
    }

    /// Pause presentation, not collection.
    pub fn pause_logs(paused: bool) {
        if let Some(app) = live::app() {
            app.activity.pause_logs(paused);
        }
    }

    /// Clear buffered entries.
    pub fn clear_logs() {
        if let Some(app) = live::app() {
            app.activity.clear_logs();
        }
    }

    /// Format matching lines for export.
    pub fn export_logs(level: LogLevel, query: String) -> String {
        match live::app() {
            Some(app) => app.activity.export_logs(live::log_level(level), query),
            None => "unavailable".into(),
        }
    }
}

/// Backup native API.
#[module]
pub struct Backup;
#[module]
impl Backup {
    /// Watch backup progress and targets.
    pub async fn view() -> Signal<BackupView> {
        if let Some(app) = live::app() {
            return live::watch(app.backup.view(), |value| BackupView::from(value));
        }
        signal(BackupView {
            targets: vec![],
            busy: false,
            icloud_available: false,
        })
    }

    /// Write a portable snapshot.
    pub async fn export_file(path: String) -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .backup
            .export_file(path)
            .await
            .map_err(live::code)
    }

    /// Preview a current or legacy backup.
    pub async fn inspect_file(path: String) -> Result<FileInfo, String> {
        live::app()
            .ok_or("unavailable")?
            .backup
            .inspect_file(path)
            .await
            .map(Into::into)
            .map_err(live::code)
    }

    /// Restore a confirmed file using the selected policy.
    pub async fn restore_file(path: String, mode: RestoreMode) -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .backup
            .restore_file(path, live::restore_mode(mode))
            .await
            .map_err(live::code)
    }

    /// Enable Apple cloud backup.
    pub async fn enable_i_cloud() -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup.enable_i_cloud().await.map_err(live::code)
    }

    /// Authorize Drive backup through the platform redirect.
    pub async fn sign_in_google() -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup.sign_in_google().await.map_err(live::code)
    }

    /// Disconnect Drive without deleting remote files.
    pub async fn sign_out_google() -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup.sign_out_google().await.map_err(live::code)
    }

    /// Disable future uploads without deleting files.
    pub async fn disable_target(id: String) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup.disable_target(id).await.map_err(live::code)
    }

    /// Start a manual backup.
    pub async fn backup_now() -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup.backup_now().await.map_err(live::code)
    }

    /// List available snapshots for the destination.
    pub async fn list(target_id: String) -> Result<Vec<BackupEntry>, String> {
        let app = live::app().ok_or("unavailable")?;
        Ok(app
            .backup
            .list(target_id)
            .await
            .map_err(live::code)?
            .into_iter()
            .map(Into::into)
            .collect())
    }

    /// Restore one remote snapshot.
    pub async fn restore(
        target_id: String,
        entry_id: String,
        mode: RestoreMode,
    ) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup
            .restore(target_id, entry_id, live::restore_mode(mode))
            .await
            .map_err(live::code)
    }

    /// Delete all backups at the confirmed destination.
    pub async fn delete_all(target_id: String) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.backup.delete_all(target_id).await.map_err(live::code)
    }
}

/// About native API.
#[module]
pub struct About;
static BUNDLED: std::sync::OnceLock<Versions> = std::sync::OnceLock::new();

pub fn install_versions(versions: Versions) -> Result<(), String> {
    BUNDLED
        .set(versions)
        .map_err(|_| "already_installed".into())
}

#[module]
impl About {
    /// Read component versions.
    pub fn versions() -> Versions {
        if let Some(versions) = BUNDLED.get() {
            return versions.clone();
        }
        if let Some(versions) = live::cached_versions() {
            return versions;
        }
        Versions {
            app: env!("CARGO_PKG_VERSION").into(),
            core: "unavailable".into(),
            service: "unavailable".into(),
        }
    }

    /// List bundled license notices.
    pub fn licenses() -> Vec<License> {
        live::app().map_or_else(Vec::new, |app| {
            app.about.licenses().into_iter().map(Into::into).collect()
        })
    }

    /// Write sanitized diagnostics locally.
    pub async fn export_diagnostics(path: String) -> Result<(), String> {
        let app = live::app().ok_or("unavailable")?;
        app.about.export_diagnostics(path).await.map_err(live::code)
    }

    /// List local crash reports without uploading them.
    pub async fn crash_reports() -> Result<Vec<CrashReport>, String> {
        let app = live::app().ok_or("unavailable")?;
        Ok(app
            .about
            .crash_reports()
            .await
            .map_err(live::code)?
            .into_iter()
            .map(Into::into)
            .collect())
    }
}

/// I18n native API.
#[module]
pub struct I18n;
#[module]
impl I18n {
    /// Watch the resolved language.
    pub async fn language() -> Signal<Language> {
        let language = |value: &app::Language| match value {
            app::Language::Zh => Language::Zh,
            app::Language::En => Language::En,
        };
        match app::App::try_global() {
            Some(app) => bridge(app.i18n.language(), language),
            None => signal(Language::En),
        }
    }

    /// Format a native message synchronously.
    pub fn t(key: String, args: Option<std::collections::BTreeMap<String, String>>) -> String {
        match app::App::try_global() {
            Some(app) => app.i18n.t(key, args),
            None => key,
        }
    }

    /// Translate an error by stable code.
    pub fn error_text(err: AppError) -> String {
        match app::App::try_global() {
            Some(app) => app.i18n.error_text(app::AppError {
                code: err.code,
                message: err.message,
                retryable: err.retryable,
                retry_after_s: err.retry_after_s,
            }),
            None if err.message.is_empty() => err.code,
            None => err.message,
        }
    }
}

/// A count from TSX as the catalogue's whole number (negative and non-finite read as zero).
fn whole(value: f64) -> u64 {
    if value.is_finite() && value > 0.0 {
        value as u64
    } else {
        0
    }
}

/// Format native API.
#[module]
pub struct Format;
#[module]
impl Format {
    /// Format a byte count.
    pub fn size(bytes: f64) -> String {
        app::App::try_global().map_or_else(|| "—".into(), |app| app.i18n.size(whole(bytes)))
    }

    /// Format bytes per second.
    pub fn rate(bps: f64) -> String {
        app::App::try_global().map_or_else(|| "—".into(), |app| app.i18n.rate(whole(bps)))
    }

    /// Format elapsed seconds.
    pub fn uptime(seconds: f64) -> String {
        app::App::try_global().map_or_else(|| "—".into(), |app| app.i18n.uptime(whole(seconds)))
    }

    /// Format delay and classify quality.
    pub fn latency(ms: Option<f64>) -> Latency {
        let Some(app) = app::App::try_global() else {
            return Latency {
                text: "—".into(),
                level: LatencyLevel::Unknown,
            };
        };
        let latency = app
            .i18n
            .latency(ms.map(|value| whole(value).min(u32::MAX as u64) as u32));
        Latency {
            text: latency.text,
            level: match latency.level {
                app::LatencyLevel::Unknown => LatencyLevel::Unknown,
                app::LatencyLevel::Good => LatencyLevel::Good,
                app::LatencyLevel::Fair => LatencyLevel::Fair,
                app::LatencyLevel::Poor => LatencyLevel::Poor,
            },
        }
    }

    /// Format Unix seconds as a calendar date.
    pub fn date(ts: f64) -> String {
        app::App::try_global().map_or_else(|| "—".into(), |app| app.i18n.date(ts))
    }

    /// Format relative time.
    pub fn ago(ts: f64) -> String {
        app::App::try_global().map_or_else(|| "—".into(), |app| app.i18n.ago(ts))
    }
}
#[cfg(not(any(target_os = "android", target_os = "ios")))]
/// Desktop native API.
#[module]
pub struct Desktop;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[module]
impl Desktop {
    /// Open the business layer once, before the first page: the app's data, the system keychain
    /// and login item, and the platform's service (the development socket in
    /// `MSEEK_DEV_SOCKET`, the Windows service, the Linux service, the macOS system extension).
    /// `uiLanguages` (BCP 47, most preferred first) resolve the "system" language.
    pub async fn open(ui_languages: Vec<String>) -> Result<(), String> {
        live::open_desktop(ui_languages).await
    }

    /// Read the installed components' versions from the service, without holding the engine.
    pub async fn versions() -> Result<Versions, String> {
        let app = live::app().ok_or("unavailable")?;
        Ok(live::read_versions(app).await)
    }

    /// Query or change the installed service or system extension.
    pub async fn service(action: String) -> Result<bool, String> {
        live::app()
            .ok_or("unavailable")?
            .desktop
            .service(action)
            .await
            .map_err(live::code)
    }

    /// Clear the local reports listed by About.
    pub async fn clear_reports() -> Result<(), String> {
        live::app()
            .ok_or("unavailable")?
            .about
            .clear_crash_reports()
            .await
            .map_err(live::code)
    }

    /// Watch tray state.
    pub async fn tray() -> Signal<TrayModel> {
        let tray = |model: &app::TrayModel| TrayModel {
            connected: model.connected,
            items: model
                .items
                .iter()
                .map(|item| TrayItem {
                    id: item.id.clone(),
                    label: item.label.clone(),
                    enabled: item.enabled,
                    checked: item.checked,
                })
                .collect(),
        };
        match live::app() {
            Some(app) => bridge(app.desktop.tray(), tray),
            None => signal(TrayModel {
                connected: false,
                items: vec![],
            }),
        }
    }

    /// Report whether the host shows a tray icon the window can be reopened from: without one,
    /// closing the window quits.
    pub fn set_tray_available(available: bool) {
        if let Some(app) = live::app() {
            app.desktop.set_tray_available(available);
        }
    }

    /// Resolve window close policy.
    pub fn close_requested() -> CloseAction {
        match live::app().map(|app| app.desktop.close_requested()) {
            Some(app::CloseAction::Hide) => CloseAction::Hide,
            _ => CloseAction::Quit,
        }
    }

    /// Whether this process was started at login.
    #[getter]
    pub fn launched_at_login() -> bool {
        live::app().is_some_and(|app| app.desktop.launched_at_login())
    }
}
mod routing;
pub use routing::{KernelRule, MeshNetwork, MeshState, Networks, Plans, Routing, RuleTest};

#[native_module("mseek")]
fn native(registry: &mut Registry) {
    registry.module::<Tunnel>();
    registry.module::<App>();
    registry.module::<Home>();
    registry.module::<Profiles>();
    registry.module::<Accounts>();
    registry.class::<SignInFlow>();
    registry.module::<Settings>();
    registry.module::<Activity>();
    registry.module::<Backup>();
    registry.module::<About>();
    registry.module::<I18n>();
    registry.module::<Format>();
    registry.module::<Routing>();
    registry.module::<Plans>();
    registry.module::<Networks>();
    registry.module::<place::Place>();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    registry.module::<Desktop>();
}
