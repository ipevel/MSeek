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
