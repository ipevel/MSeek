use super::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Body<'a> {
    Email {
        email: &'a str,
        password: &'a str,
    },
    Username {
        username: &'a str,
        password: &'a str,
    },
    Send {
        email: &'a str,
        r#type: &'static str,
    },
    Otp {
        email: &'a str,
        otp: &'a str,
    },
    Verify {
        code: &'a str,
    },
    SignOut {},
}

impl<'a> Body<'a> {
    pub(super) fn secret(&self) -> Option<&'a str> {
        match self {
            Self::Email { password, .. } | Self::Username { password, .. } => Some(password),
            Self::Otp { otp, .. } => Some(otp),
            Self::Verify { code } => Some(code),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct Failure {
    code: String,
}

pub(super) fn error_code(reply: &Response) -> String {
    if reply.truncated || reply.body.len() > 64 * 1024 {
        return String::new();
    }
    read::<Failure>(reply, BadResponse)
        .ok()
        .map(|failure| failure.code)
        .filter(|code| {
            code.len() <= 64
                && code.starts_with(|ch: char| ch.is_ascii_uppercase())
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        })
        .unwrap_or_default()
}

pub(super) fn read<T: DeserializeOwned>(
    reply: &Response,
    code: ProviderCode,
) -> Result<T, ProviderError> {
    if reply.body.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(error(code, "expected a JSON object"));
    }
    serde_json::from_slice(&reply.body).map_err(|_| error(code, "invalid JSON object"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Panel {
    name: String,
    description: Option<String>,
    default_locale: Option<String>,
    currency: PanelCurrency,
}

#[derive(Deserialize)]
struct PanelCurrency {
    code: String,
    symbol: String,
    digits: u64,
}

impl Panel {
    pub(super) fn site(self) -> Result<Site, ProviderError> {
        let PanelCurrency {
            code,
            symbol,
            digits,
        } = self.currency;
        if digits > 8 || code.trim().is_empty() || self.name.trim().is_empty() {
            return Err(error(NotMseek, "invalid site metadata"));
        }
        Ok(Site {
            name: self.name.trim().into(),
            currency: Currency {
                code,
                symbol,
                digits,
            },
            description: self.description.unwrap_or_default(),
            default_locale: self.default_locale.unwrap_or_default(),
        })
    }
}

#[derive(Deserialize)]
struct AuthProvider {
    r#type: String,
    options: Option<Map<String, Value>>,
}

#[derive(Deserialize)]
pub(super) struct Captcha {
    pub scenes: Option<Vec<String>>,
}

pub(super) fn options(reply: &Response) -> Result<SignInOptions, ProviderError> {
    let mut options = SignInOptions::default();
    let providers: Vec<Map<String, Value>> = serde_json::from_slice(&reply.body)
        .map_err(|_| error(BadResponse, "invalid auth providers"))?;
    for provider in providers {
        let AuthProvider {
            r#type: method,
            options: settings,
        } = serde_json::from_value(Value::Object(provider))
            .map_err(|_| error(BadResponse, "invalid auth provider"))?;
        if method.trim().is_empty() {
            return Err(error(BadResponse, "empty auth method"));
        }
        if method == "email_otp"
            && let Some(mut settings) = settings
        {
            options.code_length = field(&mut settings, "otpLength")?.unwrap_or(6);
            if !(1..=32).contains(&options.code_length) {
                return Err(error(BadResponse, "invalid otpLength"));
            }
        }
        if !options.methods.contains(&method) {
            options.methods.push(method);
        }
    }
    Ok(options)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Answer {
    pub token: Option<String>,
    pub user: Option<User>,
    pub two_factor_redirect: Option<bool>,
    pub two_factor_methods: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct User {
    id: String,
    name: Option<String>,
    email: Option<String>,
    display_username: Option<String>,
    username: Option<String>,
}

impl User {
    pub(super) fn account(self) -> Result<Account, ProviderError> {
        if self.id.trim().is_empty() {
            return Err(error(BadResponse, "missing user id"));
        }
        Ok(Account {
            id: self.id,
            name: self.name.unwrap_or_default(),
            email: self.email.unwrap_or_default(),
            username: self
                .display_username
                .filter(|name| !name.is_empty())
                .or(self.username)
                .unwrap_or_default(),
        })
    }
}

type Object = Map<String, Value>;

fn field<T: DeserializeOwned>(object: &mut Object, name: &str) -> Result<Option<T>, ProviderError> {
    serde_json::from_value(object.remove(name).unwrap_or_default())
        .map_err(|_| error(BadResponse, format!("invalid {name}")))
}

fn text(object: &mut Object, name: &str) -> Result<String, ProviderError> {
    field::<String>(object, name)?
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| error(BadResponse, format!("missing {name}")))
}

fn time(object: &mut Object, name: &str) -> Result<Option<f64>, ProviderError> {
    field::<String>(object, name)?
        .map(|value| {
            value
                .parse::<jiff::Timestamp>()
                .or_else(|_| format!("{value}Z").parse())
                .map(|stamp| stamp.as_nanosecond() as f64 / 1e9)
                .map_err(|_| error(BadResponse, format!("invalid {name}")))
        })
        .transpose()
}

pub(super) fn subscription(mut item: Object) -> Result<RemoteSubscription, ProviderError> {
    Ok(RemoteSubscription {
        id: field(&mut item, "id")?
            .filter(|id| *id > 0)
            .ok_or_else(|| error(BadResponse, "invalid id"))?,
        plan_id: text(&mut item, "planId")?,
        status: text(&mut item, "status")?,
        usable: field(&mut item, "usable")?.ok_or_else(|| error(BadResponse, "missing usable"))?,
        plan_name: field(&mut item, "planName")?.unwrap_or_default(),
        user_id: field(&mut item, "userId")?.unwrap_or_default(),
        trial: field(&mut item, "trial")?.unwrap_or_default(),
        start_at: time(&mut item, "startAt")?.unwrap_or_default(),
        expire_at: time(&mut item, "expireAt")?,
        period_start: time(&mut item, "periodStart")?.unwrap_or_default(),
        traffic_limit: field(&mut item, "trafficLimit")?,
        extra_bytes: field(&mut item, "extraBytes")?.unwrap_or_default(),
        upload: field(&mut item, "upload")?.unwrap_or_default(),
        download: field(&mut item, "download")?.unwrap_or_default(),
        total: field(&mut item, "total")?,
        speed_limit: field(&mut item, "speedLimit")?.unwrap_or_default(),
        device_limit: field(&mut item, "deviceLimit")?.unwrap_or_default(),
        online_devices: field(&mut item, "onlineDevices")?.unwrap_or_default(),
        reset_mode: field(&mut item, "resetMode")?.unwrap_or_else(|| "purchase_day".into()),
        access: field(&mut item, "subscriptionAccess")?.unwrap_or_default(),
        created_at: time(&mut item, "createdAt")?.unwrap_or_default(),
        updated_at: time(&mut item, "updatedAt")?.unwrap_or_default(),
        url: field::<String>(&mut item, "url")?
            .filter(|url| !url.is_empty())
            .map(Secret::new),
        urls: field::<Vec<String>>(&mut item, "urls")?
            .unwrap_or_default()
            .into_iter()
            .map(Secret::new)
            .collect(),
    })
}

pub(super) fn subscriptions(reply: &Response) -> Result<Vec<RemoteSubscription>, ProviderError> {
    let items: Vec<Object> = serde_json::from_slice(&reply.body)
        .map_err(|_| error(BadResponse, "subscriptions: no list of objects"))?;
    if items.len() > 128 {
        return Err(error(BadResponse, "more than 128 subscriptions"));
    }
    let mut records = items
        .into_iter()
        .map(subscription)
        .collect::<Result<Vec<_>, _>>()?;
    records.sort_unstable_by_key(|item| item.id);
    if records.windows(2).any(|pair| pair[0].id == pair[1].id) {
        return Err(error(BadResponse, "duplicate ids"));
    }
    Ok(records)
}

fn cboard_value(reply: &Response) -> Result<Value, ProviderError> {
    if reply.body.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(error(BadResponse, "expected a Cboard JSON object"));
    }
    serde_json::from_slice(&reply.body).map_err(|_| error(BadResponse, "invalid Cboard JSON"))
}

fn cboard_data(reply: &Response, code: ProviderCode) -> Result<Value, ProviderError> {
    let mut value = cboard_value(reply)?;
    match value.get_mut("data") {
        Some(Value::Null) | None => Err(error(code, "Cboard response has no data")),
        Some(data) => Ok(data.take()),
    }
}

pub(super) fn cboard_message(reply: &Response) -> String {
    serde_json::from_slice::<Value>(&reply.body)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

#[derive(Deserialize)]
pub(super) struct CboardConfig {
    app_name: Option<String>,
    app_description: Option<String>,
}

impl CboardConfig {
    pub(super) fn site(self, host: &str) -> Site {
        let name = self
            .app_name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| host.to_owned());
        Site {
            name,
            currency: Currency {
                code: "CNY".into(),
                symbol: "¥".into(),
                digits: 2,
            },
            description: self.app_description.unwrap_or_default(),
            default_locale: "zh-CN".into(),
        }
    }
}

pub(super) fn cboard_config(reply: &Response) -> Result<CboardConfig, ProviderError> {
    let data = cboard_data(reply, NotMseek)?;
    let Some(object) = data.as_object() else {
        return Err(error(NotMseek, "Cboard config is not an object"));
    };
    if !["app_name", "app_url", "is_email_verify", "captcha_type"]
        .iter()
        .any(|key| object.contains_key(*key))
    {
        return Err(error(NotMseek, "not a Cboard panel"));
    }
    serde_json::from_value(data).map_err(|_| error(NotMseek, "invalid Cboard config"))
}

#[derive(Deserialize)]
pub(super) struct CboardLogin {
    pub(super) auth_data: String,
}

pub(super) fn cboard_login(reply: &Response) -> Result<CboardLogin, ProviderError> {
    let data = cboard_data(reply, SignInFailed)?;
    serde_json::from_value(data).map_err(|_| error(SignInFailed, "invalid Cboard login reply"))
}

pub(super) fn cboard_user(reply: &Response) -> Result<Account, ProviderError> {
    #[derive(Deserialize)]
    struct User {
        #[serde(default)]
        email: Option<String>,
        #[serde(default)]
        uuid: Option<String>,
    }
    let data = cboard_data(reply, SignInRequired)?;
    let user: User =
        serde_json::from_value(data).map_err(|_| error(BadResponse, "invalid Cboard user"))?;
    let email = user.email.unwrap_or_default().trim().to_owned();
    let id = if email.is_empty() {
        user.uuid.unwrap_or_default().trim().to_owned()
    } else {
        email.clone()
    };
    if id.is_empty() {
        return Err(error(BadResponse, "Cboard user has no identity"));
    }
    Ok(Account {
        id,
        email,
        name: String::new(),
        username: String::new(),
    })
}

#[derive(Deserialize, Default)]
struct CboardPlan {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    speed_limit: Option<u64>,
    #[serde(default)]
    device_limit: Option<u64>,
}

#[derive(Deserialize)]
struct CboardSubscribe {
    #[serde(default)]
    plan_id: Option<i64>,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    expired_at: Option<f64>,
    #[serde(default)]
    u: Option<u64>,
    #[serde(default)]
    d: Option<u64>,
    #[serde(default)]
    transfer_enable: Option<u64>,
    #[serde(default)]
    device_limit: Option<u64>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    plan: Option<CboardPlan>,
    #[serde(default)]
    subscribe_url: Option<String>,
    #[serde(default)]
    alive_ip: Option<u64>,
}

pub(super) fn cboard_subscription(
    reply: &Response,
    now: f64,
    origin: &str,
) -> Result<RemoteSubscription, ProviderError> {
    let data = cboard_data(reply, BadResponse)?;
    let item: CboardSubscribe = serde_json::from_value(data)
        .map_err(|_| error(BadResponse, "invalid Cboard subscription"))?;
    let email = item.email.unwrap_or_default().trim().to_owned();
    if email.is_empty() {
        return Err(error(BadResponse, "Cboard subscription has no owner"));
    }
    let mut url = item.subscribe_url.unwrap_or_default().trim().to_owned();
    if url.is_empty() {
        if let Some(token) = item.token.filter(|token| !token.is_empty()) {
            url = format!("{origin}/api/v1/client/subscribe?token={token}");
        }
    }
    if url.is_empty() {
        return Err(error(BadResponse, "Cboard subscription has no URL"));
    }
    let plan_id = item.plan_id.unwrap_or(0).max(0);
    let plan = item.plan.unwrap_or_default();
    let upload = item.u.unwrap_or(0);
    let download = item.d.unwrap_or(0);
    let total = item.transfer_enable.filter(|total| *total > 0);
    let expire = item.expired_at.filter(|time| *time > 0.0);
    let expired = expire.is_some_and(|time| time <= now);
    let used = upload.saturating_add(download);
    let exhausted = total.is_some_and(|total| used >= total);
    let usable = !expired && !exhausted && total.is_some();
    Ok(RemoteSubscription {
        id: if plan_id > 0 { plan_id } else { 1 },
        plan_id: if plan_id > 0 {
            plan_id.to_string()
        } else {
            String::new()
        },
        status: if expired {
            "expired".into()
        } else {
            "active".into()
        },
        usable,
        plan_name: plan.name.unwrap_or_default(),
        user_id: email,
        trial: false,
        start_at: 0.0,
        expire_at: expire,
        period_start: 0.0,
        traffic_limit: None,
        extra_bytes: 0,
        upload,
        download,
        total,
        speed_limit: plan.speed_limit.unwrap_or(0),
        device_limit: item.device_limit.or(plan.device_limit).unwrap_or(0),
        online_devices: item.alive_ip.unwrap_or(0),
        reset_mode: "purchase_day".into(),
        access: "link".into(),
        created_at: 0.0,
        updated_at: 0.0,
        url: Some(Secret::new(url)),
        urls: Vec::new(),
    })
}
