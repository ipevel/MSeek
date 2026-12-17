use super::*;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin(Url);

impl Origin {
    pub fn as_str(&self) -> &str {
        &self.0[..url::Position::BeforePath]
    }

    pub(crate) fn page(&self, path: &str) -> Url {
        let mut url = self.0.clone();
        url.set_path(path);
        url
    }
}

pub fn origin(address: &str) -> Result<Origin, ProviderError> {
    let invalid = || ProviderError {
        code: ProviderCode::InvalidAddress,
        message: "invalid provider address".into(),
        retry_after: None,
    };
    let value = address.trim();
    if value.contains('\\')
        || value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(invalid());
    }
    let (scheme, rest) = value
        .split_once("://")
        .filter(|(prefix, _)| !prefix.contains(['/', '?', '#']))
        .unwrap_or(("https", value));
    let authority = rest.split(['/', '?', '#']).next().ok_or_else(invalid)?;
    if !(scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        || authority.is_empty()
        || authority.contains(['@', '%'])
        || authority.ends_with(':')
    {
        return Err(invalid());
    }
    let url = Url::parse(&format!("{scheme}://{authority}")).map_err(|_| invalid())?;
    let host = authority
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit()))
        .map_or(authority, |(host, _)| host);
    let local = host.eq_ignore_ascii_case("localhost") || matches!(host, "127.0.0.1" | "[::1]");
    if !url.has_host()
        || url.port() == Some(0)
        || !(url.scheme() == "https" || url.scheme() == "http" && local)
    {
        return Err(invalid());
    }
    Ok(Origin(url))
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
pub enum ProviderCode {
    InvalidAddress,
    NotMseek,
    Unreachable,
    RateLimited,
    BadResponse,
    SignInFailed,
    EmailUnverified,
    CodeInvalid,
    TwoFactorInvalid,
    TwoFactorExpired,
    CaptchaRequired,
    SignInUnsupported,
    AccountDisabled,
    AccountConflict,
    SignInRequired,
    SubscriptionExpired,
    SubscriptionUnusable,
    SubscriptionDisabled,
    SubscriptionMissing,
    LinkUnavailable,
    AppDisabled,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct ProviderError {
    pub code: ProviderCode,
    pub message: String,
    pub retry_after: Option<f64>,
}
#[derive(Clone)]
pub struct Currency {
    pub code: String,
    pub symbol: String,
    pub digits: u64,
}

#[derive(Clone)]
pub struct Site {
    pub name: String,
    pub currency: Currency,
    pub description: String,
    pub default_locale: String,
}

#[derive(Clone)]
pub struct SignInOptions {
    pub methods: Vec<String>,
    pub captcha: Vec<String>,
    pub code_length: u64,
}

#[derive(Clone, Debug)]
pub struct Account {
    pub id: String,
    pub email: String,
    pub name: String,
    pub username: String,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub origin: Origin,
    pub token: Secret,
    pub account: Account,
}

#[derive(Clone)]
pub struct TwoFactorChallenge {
    pub origin: Origin,
    pub identifier: String,
    pub methods: Vec<String>,
    pub expires_at: f64,
    pub cookies: Vec<(String, Secret)>,
}

#[derive(Clone)]
pub struct Probe {
    pub origin: Origin,
    pub site: Site,
    pub options: SignInOptions,
    pub provider: Option<ProviderRecord>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RemoteSubscription {
    pub id: i64,
    pub plan_id: String,
    pub status: String,
    pub usable: bool,
    #[serde(default)]
    pub plan_name: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub trial: bool,
    #[serde(default)]
    pub start_at: f64,
    pub expire_at: Option<f64>,
    #[serde(default)]
    pub period_start: f64,
    pub traffic_limit: Option<u64>,
    #[serde(default)]
    pub extra_bytes: u64,
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    pub total: Option<u64>,
    #[serde(default)]
    pub speed_limit: u64,
    #[serde(default)]
    pub device_limit: u64,
    #[serde(default)]
    pub online_devices: u64,
    #[serde(default = "purchase_day")]
    pub reset_mode: String,
    #[serde(default)]
    pub access: String,
    #[serde(default)]
    pub created_at: f64,
    #[serde(default)]
    pub updated_at: f64,
    #[serde(skip)]
    pub url: Option<Secret>,
    #[serde(skip)]
    pub urls: Vec<Secret>,
}

#[derive(Clone)]
pub struct AccountSummary {
    pub provider: ProviderRecord,
    pub state: ProviderState,
    pub subscriptions: Vec<RemoteSubscription>,
    pub site: Option<Site>,
    pub synced_at: Option<f64>,
    pub error: String,
    pub active: Option<i64>,
    pub notices: BTreeMap<i64, String>,
}

#[derive(Clone)]
pub struct SignedIn {
    pub provider: ProviderRecord,
    pub subscriptions: Vec<RemoteSubscription>,
    pub profiles: ProfileList,
}

#[derive(Clone)]
pub struct ProviderRemoval {
    pub provider: ProviderRecord,
    pub profiles: Vec<Profile>,
    pub active: bool,
    pub successor: Option<Profile>,
}

pub enum SignInOutcome {
    Session(Session),
    TwoFactor(TwoFactorChallenge),
}

fn purchase_day() -> String {
    "purchase_day".into()
}

impl fmt::Debug for TwoFactorChallenge {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TwoFactorChallenge")
            .field("origin", &self.origin)
            .field("identifier", &self.identifier)
            .field("methods", &self.methods)
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

impl Session {
    pub fn user_id(&self) -> &str {
        &self.account.id
    }
}

impl Account {
    pub fn display(&self) -> &str {
        if !self.email.is_empty() && !self.email.ends_with(".invalid") {
            &self.email
        } else if !self.username.is_empty() {
            &self.username
        } else if !self.name.is_empty() {
            &self.name
        } else {
            &self.email
        }
    }
}

impl Default for SignInOptions {
    fn default() -> Self {
        Self {
            methods: vec![],
            captcha: vec![],
            code_length: 6,
        }
    }
}

impl SignInOptions {
    pub fn username(&self) -> bool {
        self.methods.iter().any(|method| method == "username")
    }
    pub fn password(&self) -> bool {
        self.username() || self.methods.iter().any(|method| method == "email_password")
    }
    pub fn email_code(&self) -> bool {
        self.methods.iter().any(|method| method == "email_otp")
            && !self.captcha.iter().any(|scene| scene == "send_code")
    }
    pub fn unavailable(&self) -> Option<ProviderCode> {
        if self.password() || self.email_code() {
            None
        } else if self.methods.iter().any(|method| method == "email_otp") {
            Some(ProviderCode::CaptchaRequired)
        } else {
            Some(ProviderCode::SignInUnsupported)
        }
    }
}

impl ProviderState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SignedIn => "signed_in",
            Self::SignInRequired => "sign_in_required",
            Self::AccountDisabled => "account_disabled",
            Self::CredentialsUnavailable => "credentials_unavailable",
        }
    }
}

impl ProviderError {
    pub fn code(&self) -> &str {
        use ProviderCode::*;
        match self.code {
            InvalidAddress => "provider_invalid_address",
            NotMseek => "provider_not_mseek",
            Unreachable => "provider_unreachable",
            RateLimited => "provider_rate_limited",
            BadResponse => "provider_bad_response",
            SignInFailed => "provider_sign_in_failed",
            EmailUnverified => "provider_email_unverified",
            CodeInvalid => "provider_code_invalid",
            TwoFactorInvalid => "provider_two_factor_invalid",
            TwoFactorExpired => "provider_two_factor_expired",
            CaptchaRequired => "provider_captcha_required",
            SignInUnsupported => "provider_sign_in_unsupported",
            AccountDisabled => "provider_account_disabled",
            AccountConflict => "provider_account_conflict",
            SignInRequired => "provider_sign_in_required",
            SubscriptionExpired => "provider_subscription_expired",
            SubscriptionUnusable => "provider_subscription_unusable",
            SubscriptionDisabled => "provider_subscription_disabled",
            SubscriptionMissing => "provider_subscription_missing",
            LinkUnavailable => "provider_link_unavailable",
            AppDisabled => "provider_app_disabled",
            Unknown => "provider_unknown",
        }
    }
}
impl fmt::Display for ProviderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code(), self.message)
    }
}
impl std::error::Error for ProviderError {}

impl RemoteSubscription {
    pub fn condition(&self, now: f64) -> Condition {
        let used = self.upload.saturating_add(self.download);
        match sync::blocked(self, now) {
            Some(ProviderCode::SubscriptionDisabled) => Condition::Disabled,
            Some(ProviderCode::SubscriptionExpired) => Condition::Expired,
            Some(_) if self.total.is_some_and(|total| used >= total) => Condition::TrafficUsedUp,
            Some(_) if self.start_at > now => Condition::NotStarted,
            Some(_) => Condition::Unusable,
            None if self.expire_at.is_some_and(|end| end - now <= 3.0 * 86400.0) => {
                Condition::Expiring
            }
            None if self
                .total
                .is_some_and(|total| total > 0 && used >= total - total / 10) =>
            {
                Condition::TrafficLow
            }
            None => Condition::Active,
        }
    }

    pub fn usage(&self) -> store::Usage {
        store::Usage {
            upload: self.upload,
            download: self.download,
            total: self.total.unwrap_or_default(),
            expire: self.expire_at.unwrap_or_default() as u64,
        }
    }

    pub fn record(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    pub fn from_record(value: &serde_json::Value) -> Option<Self> {
        serde::Deserialize::deserialize(value).ok()
    }
}
