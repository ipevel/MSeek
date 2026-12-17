use accounts::{
    AccountSummary, Origin, Probe, ProviderApi, ProviderError, ProviderRemoval, Session,
    SignInOutcome, SignedIn, TwoFactorChallenge,
};
use client::{CompositionReport, KernelBackend, RunOptions, SourceInspection};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};
use store::{
    Clock, Database, Profile, ProfileId, ProfileList, RoutingState, Settings, SettingsStore,
    StoreError, Usage, secrets::CredentialStore,
};
use subscription::Fetcher;
use tokio::sync::watch;
use url::Url;
mod library;

macro_rules! profile_codes {
    ($($variant:ident => $code:literal),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Eq)]
        pub enum ProfileCode {
            $($variant,)+
            Other(String),
        }

        impl ProfileCode {
            fn from_code(code: &str) -> Self {
                match code {
                    $($code => Self::$variant,)+
                    other => Self::Other(other.into()),
                }
            }
        }

        impl ProfileError {
            pub fn code(&self) -> &str {
                match &self.code {
                    $(ProfileCode::$variant => $code,)+
                    ProfileCode::Other(code) => code,
                }
            }
        }
    };
}

profile_codes! {
    NotImplemented => "not_implemented",
    UnsupportedMethod => "unsupported_method",
    ServiceUnavailable => "service_unavailable",
    ConnectionClosed => "connection_closed",
    Timeout => "timeout",
    CoreUnresponsive => "core_unresponsive",
    ResponseTooLarge => "response_too_large",
    Cancelled => "cancelled",
    ExtensionBusy => "extension_busy",
    ExtensionDeactivationPending => "extension_deactivation_pending",
    OwnedByOtherUser => "owned_by_other_user",
    TakeOverFailed => "take_over_failed",
    NotAuthorized => "not_authorized",
    InvalidConfig => "invalid_config",
    NotRunning => "not_running",
    AlreadyRunning => "already_running",
    ExtensionNeedsApproval => "extension_needs_approval",
    ExtensionNeedsReboot => "extension_needs_reboot",
    ApplyFailed => "apply_failed",
    InboundFailed => "inbound_failed",
    SystemProxyFailed => "system_proxy_failed",
    StartedWithoutSystemProxy => "started_without_system_proxy",
    SystemProxyUnavailable => "system_proxy_unavailable",
    ProviderUpdateFailed => "provider_update_failed",
    MeshLoginFailed => "mesh_login_failed",
    ClaimFailed => "claim_failed",
    InvalidUrl => "invalid_url",
    InvalidName => "invalid_name",
    InvalidUpdateInterval => "invalid_update_interval",
    InvalidNodeLinks => "invalid_node_links",
    NoProfileSource => "no_profile_source",
    DownloadFailed => "download_failed",
    HttpError => "http_error",
    HttpForbidden => "http_forbidden",
    TooLarge => "too_large",
    NotText => "not_text",
    EmptyConfig => "empty_config",
    FileUnreadable => "file_unreadable",
    ConfigMissing => "config_missing",
    NodeNotEditable => "node_not_editable",
    UnknownProfile => "unknown_profile",
    NoProfile => "no_profile",
    ProfileInUse => "profile_in_use",
    OverrideUnreadable => "override_unreadable",
    TunUnsupported => "tun_unsupported",
    SystemProxyUnsupported => "system_proxy_unsupported",
    TunAndSystemProxyUnsupported => "tun_and_system_proxy_unsupported",
    SettingsUnwritable => "settings_unwritable",
    LoginItemFailed => "login_item_failed",
    StorageFailed => "storage_failed",
    CredentialsUnavailable => "credentials_unavailable",
    AccountProfile => "account_profile",
    ProviderInvalidAddress => "provider_invalid_address",
    ProviderNotMseek => "provider_not_mseek",
    ProviderUnreachable => "provider_unreachable",
    ProviderRateLimited => "provider_rate_limited",
    ProviderBadResponse => "provider_bad_response",
    ProviderSignInFailed => "provider_sign_in_failed",
    ProviderEmailUnverified => "provider_email_unverified",
    ProviderCodeInvalid => "provider_code_invalid",
    ProviderTwoFactorInvalid => "provider_two_factor_invalid",
    ProviderTwoFactorExpired => "provider_two_factor_expired",
    ProviderCaptchaRequired => "provider_captcha_required",
    ProviderSignInUnsupported => "provider_sign_in_unsupported",
    ProviderAccountDisabled => "provider_account_disabled",
    ProviderAccountConflict => "provider_account_conflict",
    ProviderSignInRequired => "provider_sign_in_required",
    ProviderSubscriptionExpired => "provider_subscription_expired",
    ProviderSubscriptionUnusable => "provider_subscription_unusable",
    ProviderSubscriptionDisabled => "provider_subscription_disabled",
    ProviderSubscriptionMissing => "provider_subscription_missing",
    ProviderLinkUnavailable => "provider_link_unavailable",
    ProviderAppDisabled => "provider_app_disabled",
    ProviderUnknown => "provider_unknown",
}

#[derive(Debug, Clone)]
pub struct ProfileError {
    pub code: ProfileCode,
    pub message: String,
}
#[derive(Clone)]
pub struct UrlImport {
    pub url: String,
    pub name: Option<String>,
    pub auto_update: Option<bool>,
    pub hours: Option<i32>,
}

#[derive(Default, Clone)]
pub struct ProfileEdit {
    pub name: Option<String>,
    pub url: Option<String>,
    pub auto_update: Option<bool>,
    pub hours: Option<i32>,
}

#[derive(Clone)]
pub struct Updated {
    pub profiles: ProfileList,
    pub changed: bool,
    pub applied: bool,
}

#[derive(Clone)]
pub struct Removal {
    pub profile: Profile,
    pub active: bool,
    pub successor: Option<Profile>,
    pub pool_nodes: Option<u64>,
}

pub struct LibraryDeps {
    pub db: Arc<Database>,
    pub backend: Arc<dyn KernelBackend>,
    pub fetcher: Arc<dyn Fetcher>,
    pub provider_api: Arc<dyn ProviderApi>,
    pub credentials: Arc<dyn CredentialStore>,
    pub settings: SettingsStore,
    pub clock: Arc<dyn Clock>,
    pub plan_locale: Arc<dyn Fn() -> &'static str + Send + Sync>,
}
pub struct Library {
    pub profiles: Profiles,
    pub accounts: Accounts,
    pub tunnel: Tunnel,
}
#[derive(Clone)]
pub struct LibraryState {
    pub list: ProfileList,
    pub routing: RoutingState,
    pub dropped_edits: BTreeMap<ProfileId, u32>,
    pub inspections: BTreeMap<ProfileId, SourceInspection>,
    pub report: Option<CompositionReport>,
    pub accounts: Vec<AccountSummary>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct ProfileNode {
    pub name: String,
    pub protocol: String,
    pub region: String,
    pub editable: bool,
    pub edited: bool,
}
pub struct Profiles {
    core: Arc<library::Core>,
}

pub struct Accounts {
    core: Arc<library::Core>,
}

pub struct Tunnel {
    core: Arc<library::Core>,
    proxy_unavailable: watch::Sender<bool>,
}

pub use library::{IpStack, ip_stack, run_options};

pub mod subscription;

pub mod plans;

pub mod services;

pub mod regions;

pub mod links;
