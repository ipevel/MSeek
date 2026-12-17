use super::{Lang::*, *};
const MB: u64 = 1024 * 1024;
const GB: u64 = 1024 * MB;

#[test]
fn language_choice() {
    assert_eq!(resolve(LanguagePref::En, Some("zh"), &["zh".into()]), En);
    assert_eq!(resolve(LanguagePref::Zh, Some("en"), &[]), Zh);
    for (value, want) in [(" EN ", En), ("fr", Zh), ("zh", Zh)] {
        assert_eq!(
            resolve(LanguagePref::System, Some(value), &["zh-Hans".into()]),
            want
        )
    }
}
#[test]
fn resolution_from_given_languages() {
    for tag in ["zh-Hant-TW", "zh_CN", "zh-Hans-US", "zh"] {
        assert_eq!(resolve(LanguagePref::System, None, &[tag.into()]), Zh)
    }
    assert_eq!(
        resolve(LanguagePref::System, None, &["ja-JP".into(), "zh".into()]),
        En
    );
    assert_eq!(resolve(LanguagePref::System, None, &[]), En);
}
#[test]
fn english_formats() {
    assert_eq!(format::date(En, 0., jiff::tz::TimeZone::UTC), "Jan 1, 1970");
    assert_eq!(format::latency(Some(0)).0, "Timeout");
    for (seconds, text) in [
        (30, "just now"),
        (60, "1 minute ago"),
        (300, "5 minutes ago"),
        (3600, "1 hour ago"),
        (259200, "3 days ago"),
        (604800, "Jan 1"),
    ] {
        assert_eq!(format::ago(En, 0., seconds as f64), text)
    }
}
#[test]
fn english_plurals() {
    for (count, text) in [("1", "1 day ago"), ("2", "2 days ago"), ("0", "0 days ago")] {
        assert_eq!(
            t(En, "ago-day", &Args::from([("count".into(), count.into())])),
            text
        )
    }
}
#[test]
fn english_failures() {
    for (code, detail, text) in [
        ("http_error", "HTTP 404", "Download failed: HTTP 404"),
        ("timeout", "no reply", "The service isn’t responding"),
        ("brand_new", "boom", "Operation failed: boom"),
        (
            "response_too_large",
            "internal",
            "Too much data; it exceeds the transfer limit",
        ),
        (
            "provider_update_failed",
            "EOF",
            "Couldn’t update the proxy or rule provider",
        ),
    ] {
        assert_eq!(failure_text(En, code, detail), text)
    }
}
#[test]
fn catalogs_cover_the_sources() {
    for code in include_str!("../../client/src/error.rs")
        .lines()
        .filter_map(|line| {
            line.split_once("=> \"")?
                .1
                .split_once('"')
                .map(|pair| pair.0)
        })
    {
        assert!(keys().any(|key| key == format!("error-{code}")), "{code}");
    }
    for key in keys() {
        for lang in [Zh, En] {
            let value = t(lang, key, &Args::new());
            assert!(!value.is_empty());
            assert_ne!(key, value)
        }
    }
    assert_eq!(region_name(En, "US"), "United States");
    assert_eq!(region_name(Zh, "US"), "美国");
}
#[test]
fn every_account_error_has_a_text() {
    let codes = include_str!("../../accounts/src/types.rs")
        .lines()
        .filter_map(|line| {
            line.split_once("=> \"")?
                .1
                .split_once('"')
                .map(|pair| pair.0)
        })
        .filter(|code| code.starts_with("provider_"));
    assert!(codes.clone().count() >= 22);
    for code in codes {
        for lang in [Zh, En] {
            assert_ne!(
                error_text(lang, code),
                error_text(lang, "operation_failed"),
                "{code}"
            )
        }
    }
}
#[test]
fn size() {
    for (bytes, text) in [
        (0, "0 B"),
        (512, "512 B"),
        (2048, "2.0 KB"),
        (MB - 1, "1.0 MB"),
        (GB * 1024 - 1, "1.0 TB"),
        (9997 * GB / 100, "100 GB"),
        (2048 * 1024 * GB, "2048 TB"),
    ] {
        assert_eq!(format::size(bytes), text)
    }
}
#[test]
fn rate_and_uptime() {
    assert_eq!(format::rate(86 * MB / 10), "8.6 MB/s");
    assert_eq!(format::uptime(8076), "2:14:36");
    assert_eq!(format::uptime(59), "0:59")
}
#[test]
fn usage() {
    assert_eq!(format::usage(382 * GB / 10, 200 * GB), "38.2 / 200 GB");
    assert_eq!(format::usage(512 * MB, 200 * GB), "512 MB / 200 GB");
    assert_eq!(format::usage(0, 100 * GB), "0 B / 100 GB")
}
#[test]
fn shanghai_dates_cross_midnight() {
    let zone = jiff::tz::TimeZone::get("Asia/Shanghai").unwrap();
    let ts = "2026-12-14T23:30Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second() as f64;
    assert_eq!(format::date(Zh, ts, zone.clone()), "2026-12-15");
    assert_eq!(format::ago_in(En, ts, ts + 604800., zone), "Dec 15");
}
#[test]
fn dates_and_ago() {
    assert_eq!(
        format::date(
            Zh,
            0.,
            jiff::tz::TimeZone::get("America/Los_Angeles").unwrap()
        ),
        "1969-12-31"
    );
    for (delta, text) in [
        (-30, "刚刚"),
        (300, "5 分钟前"),
        (7200, "2 小时前"),
        (259200, "3 天前"),
        (604800, "1 月 1 日"),
        (31536000, "1970-01-01"),
    ] {
        assert_eq!(format::ago(Zh, 0., delta as f64), text)
    }
}
#[test]
fn latency_levels() {
    use LatencyLevel::*;
    for (delay, level) in [
        (None, Unknown),
        (Some(0), Poor),
        (Some(99), Good),
        (Some(100), Fair),
        (Some(299), Fair),
        (Some(300), Poor),
    ] {
        assert_eq!(format::latency(delay).1, level)
    }
}
#[test]
fn version_number() {
    for (version, number) in [
        (
            "mseek-v1.0.0+v1.19.34-0.20261120141919-01b2f212fab3",
            "mseek-v1.0.0",
        ),
        (
            "v1.20.0-alpha.1.0.20261103155416-c2de0f865c7e+dirty",
            "v1.20.0-alpha.1",
        ),
        (" v1.19.33\n", "v1.19.33"),
    ] {
        assert_eq!(format::version_number(version), number)
    }
}
