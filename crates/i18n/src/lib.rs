mod place;
pub use place::{city_in_region_zh, city_name_zh, country_name, isp_name_zh};
#[cfg(test)]
mod tests;
type Patterns = (&'static str, &'static str);
const MESSAGES: &[(&str, Patterns, Patterns)] = include!(concat!(env!("OUT_DIR"), "/catalog.rs"));
pub type Args = std::collections::BTreeMap<String, String>;
#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Lang {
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
pub enum LatencyLevel {
    Unknown,
    Good,
    Fair,
    Poor,
}

pub fn resolve(pref: LanguagePref, env_override: Option<&str>, ui_languages: &[String]) -> Lang {
    match pref {
        LanguagePref::Zh => Lang::Zh,
        LanguagePref::En => Lang::En,
        LanguagePref::System => match env_override.map(str::trim) {
            Some(value) if value.eq_ignore_ascii_case("zh") => Lang::Zh,
            Some(value) if value.eq_ignore_ascii_case("en") => Lang::En,
            _ if ui_languages
                .first()
                .and_then(|tag| tag.split(['-', '_']).next())
                .is_some_and(|tag| tag.eq_ignore_ascii_case("zh")) =>
            {
                Lang::Zh
            }
            _ => Lang::En,
        },
    }
}

pub fn t(lang: Lang, key: &str, args: &Args) -> String {
    let Ok(index) = MESSAGES.binary_search_by_key(&key, |entry| entry.0) else {
        return key.into();
    };
    let (_, zh, en) = MESSAGES[index];
    let (one, other) = if lang == Lang::Zh { zh } else { en };
    let mut pattern = if args.get("count").is_some_and(|count| count == "1") {
        one
    } else {
        other
    };
    let mut result = String::new();
    while let Some((prefix, rest)) = pattern.split_once("{ $") {
        let Some((name, tail)) = rest.split_once(" }") else {
            break;
        };
        result.push_str(prefix);
        if let Some(value) = args.get(name) {
            result.push_str(value)
        } else {
            result.push_str(&format!("{{ ${name} }}"))
        }
        pattern = tail;
    }
    result.push_str(pattern);
    result
}

pub fn error_text(lang: Lang, code: &str) -> String {
    failure_text(lang, code, "")
}

pub fn failure_text(lang: Lang, code: &str, detail: &str) -> String {
    if cfg!(target_os = "linux") && code == "credentials_unavailable" {
        return t(lang, "error-secret_service", &Args::new());
    }
    if matches!(code, "claim_failed" | "take_over_failed")
        && detail.contains("only a user in an active session at this machine may own the tunnel")
    {
        return t(lang, "error-local_session", &Args::new());
    }
    if code == "started_without_system_proxy"
        && detail.contains("the desktop keeps no proxy settings MSeek can set")
    {
        return t(lang, "error-connected_unsupported", &Args::new());
    }
    let key = format!("error-{code}");
    let mut text = t(lang, &key, &Args::new());
    let unknown = text == key;
    if unknown {
        text = t(lang, "error-operation_failed", &Args::new());
    }
    if !detail.is_empty()
        && (unknown
            || matches!(
                code,
                "invalid_config"
                    | "apply_failed"
                    | "inbound_failed"
                    | "download_failed"
                    | "http_error"
                    | "file_unreadable"
                    | "override_unreadable"
                    | "settings_unwritable"
                    | "login_item_failed"
                    | "storage_failed"
                    | "provider_unreachable"
                    | "provider_bad_response"
            ))
    {
        return t(
            lang,
            "detail",
            &Args::from([("text".into(), text), ("detail".into(), detail.into())]),
        );
    }
    text
}

pub fn region_name(lang: Lang, code: &str) -> String {
    let key = format!("region-{code}");
    let name = t(lang, &key, &Args::new());
    if name == key { code.into() } else { name }
}

pub mod provider {
    use super::*;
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

    pub fn condition(lang: Lang, c: Condition) -> String {
        use Condition::*;
        t(
            lang,
            match c {
                Active => "provider-active",
                Expiring => "provider-expiring",
                TrafficLow => "provider-low",
                Expired => "provider-expired",
                TrafficUsedUp => "provider-used-up",
                NotStarted => "provider-not-started",
                Disabled => "provider-disabled",
                Unusable => "provider-unusable",
            },
            &Args::new(),
        )
    }

    pub fn state(lang: Lang, s: ProviderState) -> String {
        use ProviderState::*;
        t(
            lang,
            match s {
                SignedIn => "provider-signed-in",
                SignInRequired => "provider-sign-in-required",
                AccountDisabled => "provider-account-disabled",
                CredentialsUnavailable => "error-credentials_unavailable",
            },
            &Args::new(),
        )
    }
}

pub mod format {
    use super::*;
    use jiff::{Timestamp, Zoned, tz::TimeZone};
    pub fn size(b: u64) -> String {
        let units = ["B", "KB", "MB", "GB", "TB"];
        if b < 1024 {
            return format!("{b} B");
        }
        let mut value = b as f64;
        let mut unit = 0;
        while value >= 1024.0 && unit < 4 {
            value /= 1024.0;
            unit += 1;
        }
        let mut text = format!("{value:.1}");
        if value >= 100.0 || text == "100.0" {
            text = format!("{value:.0}");
        }
        if text == "1024" && unit < 4 {
            return format!("1.0 {}", units[unit + 1]);
        }
        format!("{text} {}", units[unit])
    }

    pub fn rate(bps: u64) -> String {
        format!("{}/s", size(bps))
    }

    pub fn uptime(s: u64) -> String {
        if s < 3600 {
            format!("{}:{:02}", s / 60, s % 60)
        } else {
            format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        }
    }

    pub fn latency(ms: Option<u32>) -> (String, LatencyLevel) {
        latency_in(Lang::En, ms)
    }

    pub fn latency_in(lang: Lang, ms: Option<u32>) -> (String, LatencyLevel) {
        use LatencyLevel::*;
        match ms {
            None => ("—".into(), Unknown),
            Some(0) => (t(lang, "latency-timeout", &Args::new()), Poor),
            Some(delay) => (
                format!("{delay} ms"),
                match delay {
                    1..100 => Good,
                    100..300 => Fair,
                    _ => Poor,
                },
            ),
        }
    }

    pub fn usage(used: u64, total: u64) -> String {
        let used = size(used);
        let total = size(total);
        let (number, unit) = used.split_once(' ').unwrap();
        if total.ends_with(&format!(" {unit}")) {
            format!("{number} / {total}")
        } else {
            format!("{used} / {total}")
        }
    }

    pub fn date(lang: Lang, ts: f64, tz: TimeZone) -> String {
        local(ts, tz).map_or_else(
            || "—".into(),
            |time| {
                time.strftime(if lang == Lang::En {
                    "%b %-d, %Y"
                } else {
                    "%Y-%m-%d"
                })
                .to_string()
            },
        )
    }

    fn local(ts: f64, tz: TimeZone) -> Option<Zoned> {
        if !ts.is_finite() {
            return None;
        }
        Some(Timestamp::from_second(ts.floor() as i64).ok()?.to_zoned(tz))
    }

    pub fn ago(lang: Lang, ts: f64, now: f64) -> String {
        ago_in(lang, ts, now, TimeZone::UTC)
    }

    pub fn ago_in(lang: Lang, ts: f64, now: f64, tz: TimeZone) -> String {
        if !ts.is_finite() || !now.is_finite() {
            return "—".into();
        }
        let seconds = (now - ts) as u64;
        let (key, count) = match seconds {
            0..60 => return t(lang, "now", &Args::new()),
            60..3600 => ("ago-minute", seconds / 60),
            3600..86400 => ("ago-hour", seconds / 3600),
            86400..604800 => ("ago-day", seconds / 86400),
            _ => {
                if let (Some(then), Some(today)) = (local(ts, tz.clone()), local(now, tz.clone()))
                    && then.year() == today.year()
                {
                    return then
                        .strftime(if lang == Lang::En {
                            "%b %-d"
                        } else {
                            "%-m 月 %-d 日"
                        })
                        .to_string();
                }
                return date(lang, ts, tz);
            }
        };
        t(
            lang,
            key,
            &Args::from([("count".into(), count.to_string())]),
        )
    }

    pub fn version_number(v: &str) -> String {
        static PSEUDO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"[-.](?:0\.)?[0-9]{14}-[0-9A-Za-z]+$").unwrap()
        });
        PSEUDO
            .replace(v.trim().split('+').next().unwrap(), "")
            .into_owned()
    }
}

pub fn keys() -> std::vec::IntoIter<&'static str> {
    MESSAGES
        .iter()
        .map(|entry| entry.0)
        .collect::<Vec<_>>()
        .into_iter()
}
