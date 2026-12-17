use super::*;
use serde_json::json;
use store::ProfileKind;

mod sync_tests;

const NOW: f64 = 1_800_000_000.0;
const DAY: f64 = 86400.0;
const GIB: u64 = 1 << 30;
const BASE: &str = "https://example.com";
const LINK: &str = "https://sub.example.com/secret-token";

fn subscription(id: i64) -> RemoteSubscription {
    RemoteSubscription {
        id,
        plan_id: "pro".into(),
        status: "active".into(),
        usable: true,
        plan_name: "专业版".into(),
        user_id: "user-1".into(),
        trial: false,
        start_at: NOW - 30.0 * DAY,
        expire_at: Some(NOW + 30.0 * DAY),
        period_start: NOW - 10.0 * DAY,
        traffic_limit: Some(100 * GIB),
        extra_bytes: 0,
        upload: GIB,
        download: 9 * GIB,
        total: Some(100 * GIB),
        speed_limit: 0,
        device_limit: 3,
        online_devices: 2,
        reset_mode: "purchase_day".into(),
        access: "both".into(),
        created_at: 0.0,
        updated_at: NOW - DAY,
        url: Some(Secret::new(LINK.into())),
        urls: vec![
            Secret::new(LINK.into()),
            Secret::new(LINK.replace("sub.", "mirror.")),
        ],
    }
}

fn provider() -> ProviderRecord {
    ProviderRecord {
        id: "p1".into(),
        origin: BASE.into(),
        name: "示例服务商".into(),
        account: "user@example.com".into(),
        user_id: "user-1".into(),
        position: 0,
        created_at: NOW,
        updated_at: NOW,
    }
}

fn account() -> Account {
    Account {
        id: "user-1".into(),
        email: "user@example.com".into(),
        name: "User".into(),
        username: "user".into(),
    }
}

#[test]
fn values_are_frozen() {
    let original = subscription(7);
    let mut edited = original.clone();
    edited.plan_name.clear();
    edited.urls.clear();
    assert_eq!(original.plan_name, "专业版");
    assert_eq!(original.urls.len(), 2);
    fn value<T: Clone + Send + Sync>() {}
    value::<Currency>();
    value::<Site>();
    value::<SignInOptions>();
    value::<Account>();
    value::<Session>();
    value::<TwoFactorChallenge>();
    value::<ProviderRecord>();
    value::<RemoteSubscription>();
}

#[test]
fn secrets_stay_out_of_repr() {
    let session = Session {
        origin: origin(BASE).unwrap(),
        token: Secret::new("secret-session-token".into()),
        account: account(),
    };
    assert_eq!(session.user_id(), "user-1");
    assert!(format!("{session:?}").contains("user@example.com"));
    assert!(!format!("{session:?}").contains("secret-session-token"));
    let challenge = TwoFactorChallenge {
        origin: session.origin,
        identifier: session.account.email,
        methods: vec!["totp".into()],
        expires_at: NOW,
        cookies: vec![(
            "better-auth.two_factor".into(),
            Secret::new("signed".into()),
        )],
    };
    let debug = format!("{challenge:?}");
    assert!(!debug.contains("signed") && !debug.contains("two_factor"));
    let remote = subscription(7);
    let debug = format!("{remote:?}");
    assert!(!debug.contains(LINK) && !debug.contains("mirror."));
    assert_eq!(
        remote.record(),
        RemoteSubscription {
            url: None,
            urls: vec![],
            ..remote
        }
        .record()
    );
}

#[test]
fn the_stored_record_has_no_links_and_round_trips() {
    let mut record = subscription(7).record();
    assert!(record.get("url").is_none() && record.get("urls").is_none());
    let text = record.to_string();
    assert!(!text.contains("sub.example.com"));
    let restored = RemoteSubscription::from_record(&serde_json::from_str(&text).unwrap()).unwrap();
    assert_eq!(restored.record(), record);
    record["later"] = json!(1);
    record["url"] = json!(LINK);
    record["urls"] = json!([LINK]);
    let restored = RemoteSubscription::from_record(&record).unwrap();
    assert!(restored.url.is_none() && restored.urls.is_empty());
    assert!(RemoteSubscription::from_record(&json!({"id":7})).is_none());
    let minimal = json!({"id":7,"plan_id":"pro","status":"active","usable":true});
    assert_eq!(
        RemoteSubscription::from_record(&minimal)
            .unwrap()
            .reset_mode,
        "purchase_day"
    );
}

#[test]
fn billing_usage_reads_like_the_userinfo_header() {
    let mut remote = subscription(7);
    remote.total = Some(110 * GIB);
    remote.extra_bytes = 10 * GIB;
    let usage = remote.usage();
    assert_eq!(
        (usage.upload, usage.download, usage.total, usage.expire),
        (GIB, 9 * GIB, 110 * GIB, (NOW + 30.0 * DAY) as u64)
    );
    remote.total = None;
    remote.expire_at = None;
    assert_eq!((remote.usage().total, remote.usage().expire), (0, 0));
}

#[test]
fn the_condition_shown() {
    use Condition::*;
    let base = RemoteSubscription {
        total: Some(110 * GIB),
        extra_bytes: 10 * GIB,
        ..subscription(7)
    };
    let unavailable = RemoteSubscription {
        usable: false,
        ..base.clone()
    };
    for (remote, expected) in [
        (base.clone(), Active),
        (
            RemoteSubscription {
                expire_at: Some(NOW + 2.0 * DAY),
                ..base.clone()
            },
            Expiring,
        ),
        (
            RemoteSubscription {
                download: 99 * GIB,
                ..base.clone()
            },
            TrafficLow,
        ),
        (
            RemoteSubscription {
                status: "disabled".into(),
                ..unavailable.clone()
            },
            Disabled,
        ),
        (
            RemoteSubscription {
                status: "expired".into(),
                ..unavailable.clone()
            },
            Expired,
        ),
        (
            RemoteSubscription {
                expire_at: Some(NOW - DAY),
                ..unavailable.clone()
            },
            Expired,
        ),
        (
            RemoteSubscription {
                download: 109 * GIB,
                ..unavailable.clone()
            },
            TrafficUsedUp,
        ),
        (
            RemoteSubscription {
                start_at: NOW + DAY,
                ..unavailable.clone()
            },
            NotStarted,
        ),
        (unavailable, Unusable),
        (
            RemoteSubscription {
                expire_at: Some(NOW - DAY),
                ..base.clone()
            },
            Expiring,
        ),
        (
            RemoteSubscription {
                expire_at: None,
                total: None,
                ..base
            },
            Active,
        ),
    ] {
        assert_eq!(remote.condition(NOW), expected);
    }
}

#[test]
fn sign_in_options() {
    let mut options = SignInOptions {
        methods: vec!["email_password".into(), "email_otp".into()],
        ..Default::default()
    };
    assert!(options.password() && options.email_code() && !options.username());
    assert_eq!(options.unavailable(), None);
    options.captcha.push("sign_in".into());
    assert!(options.password() && options.email_code());
    options.captcha.push("send_code".into());
    assert!(options.password() && !options.email_code());
    assert_eq!(options.unavailable(), None);
    options.captcha.remove(0);
    assert!(options.password() && !options.email_code());
    options.methods.remove(0);
    assert_eq!(options.unavailable(), Some(ProviderCode::CaptchaRequired));
    options.methods = vec!["username".into()];
    assert!(options.password() && options.username());
    options.methods = vec!["github".into(), "passkey".into(), "two_factor".into()];
    assert_eq!(options.unavailable(), Some(ProviderCode::SignInUnsupported));
}

#[test]
fn the_account_shown() {
    let mut user = account();
    assert_eq!(user.display(), "user@example.com");
    user.email = "phone@phone.invalid".into();
    user.username.clear();
    assert_eq!(user.display(), "User");
    user.name.clear();
    user.username = "handle".into();
    assert_eq!(user.display(), "handle");
}

#[test]
fn provider_errors_are_profile_errors() {
    let error = ProviderError {
        code: ProviderCode::RateLimited,
        message: "HTTP 429".into(),
        retry_after: Some(30.0),
    };
    assert_eq!(error.retry_after, Some(30.0));
    let diagnostic: &dyn std::error::Error = &error;
    assert_eq!(diagnostic.to_string(), "provider_rate_limited: HTTP 429");
    assert_eq!(origin("").unwrap_err().retry_after, None);
}

#[test]
fn the_codes() {
    use ProviderCode::*;
    for (code, suffix) in [
        (InvalidAddress, "invalid_address"),
        (NotMseek, "not_mseek"),
        (Unreachable, "unreachable"),
        (RateLimited, "rate_limited"),
        (BadResponse, "bad_response"),
        (SignInFailed, "sign_in_failed"),
        (EmailUnverified, "email_unverified"),
        (CodeInvalid, "code_invalid"),
        (TwoFactorInvalid, "two_factor_invalid"),
        (TwoFactorExpired, "two_factor_expired"),
        (CaptchaRequired, "captcha_required"),
        (SignInUnsupported, "sign_in_unsupported"),
        (AccountDisabled, "account_disabled"),
        (AccountConflict, "account_conflict"),
        (SignInRequired, "sign_in_required"),
        (SubscriptionExpired, "subscription_expired"),
        (SubscriptionUnusable, "subscription_unusable"),
        (SubscriptionDisabled, "subscription_disabled"),
        (SubscriptionMissing, "subscription_missing"),
        (LinkUnavailable, "link_unavailable"),
        (AppDisabled, "app_disabled"),
        (Unknown, "unknown"),
    ] {
        let error = ProviderError {
            code,
            message: String::new(),
            retry_after: None,
        };
        assert_eq!(error.code(), format!("provider_{suffix}"));
    }
}

#[test]
fn states() {
    use ProviderState::*;
    assert_eq!(
        [
            SignedIn,
            SignInRequired,
            AccountDisabled,
            CredentialsUnavailable
        ]
        .map(ProviderState::as_str),
        [
            "signed_in",
            "sign_in_required",
            "account_disabled",
            "credentials_unavailable"
        ]
    );
    let summary = AccountSummary {
        provider: provider(),
        state: SignInRequired,
        subscriptions: vec![],
        site: None,
        synced_at: None,
        error: String::new(),
        active: None,
        notices: BTreeMap::new(),
    };
    assert!(summary.subscriptions.is_empty() && summary.error.is_empty());
    let probe = Probe {
        origin: origin(BASE).unwrap(),
        site: Site {
            name: provider().name,
            currency: Currency {
                code: "CNY".into(),
                symbol: "¥".into(),
                digits: 2,
            },
            description: String::new(),
            default_locale: String::new(),
        },
        options: SignInOptions::default(),
        provider: None,
    };
    assert!(probe.provider.is_none());
}

#[test]
fn the_interfaces() {
    fn contract<Client: ProviderApi>() {
        let _ = (
            Client::site,
            Client::sign_in_options,
            Client::sign_in_password,
            Client::send_email_code,
            Client::sign_in_email_code,
            Client::verify_totp,
            Client::account,
            Client::sign_out,
            Client::subscriptions,
            Client::subscription,
            Client::config,
            Client::link,
        );
    }
    contract::<HttpProviderApi>();
}

#[test]
fn origin_keeps_scheme_host_and_port() {
    for (address, expected) in [
        ("example.com", BASE),
        ("  https://Example.COM/path/?query=1#fragment ", BASE),
        ("HTTPS://example.com:443", BASE),
        ("example.com:8443/user", "https://example.com:8443"),
        ("http://localhost:8787/", "http://localhost:8787"),
        ("http://127.0.0.1:80", "http://127.0.0.1"),
        ("http://[::1]:8080", "http://[::1]:8080"),
        ("https://[2001:db8::1]", "https://[2001:db8::1]"),
        ("例子.测试", "https://xn--fsqu00a.xn--0zwm56d"),
    ] {
        assert_eq!(origin(address).unwrap().as_str(), expected);
    }
}

#[test]
fn origin_refuses_what_is_no_https_origin() {
    for address in [
        "",
        "  ",
        "http://example.com",
        "http://localhost.example.com",
        "http://127.1",
        "ftp://example.com",
        "https://user:secret@example.com",
        "https://user@example.com",
        "https://@example.com",
        "https://",
        "https:///example.com",
        "https://example.com:99999",
        "https://example.com:0",
        "https://exa mple.com",
        "https://example.com\\@evil.example",
        "https://exam\nple.com",
        "javascript:alert(1)",
    ] {
        let error = origin(address).unwrap_err();
        assert_eq!(error.code, ProviderCode::InvalidAddress);
        assert!(!error.message.contains("secret") && !error.message.contains("example"));
    }
}

#[test]
fn user_center_links() {
    let base = origin(BASE).unwrap();
    assert_eq!(
        web::security(&base).as_str(),
        "https://example.com/settings/security"
    );
    assert_eq!(
        web::devices(&base).as_str(),
        "https://example.com/settings/devices"
    );
    assert_eq!(
        web::devices(&origin("http://127.0.0.1:8787").unwrap()).as_str(),
        "http://127.0.0.1:8787/settings/devices"
    );
}

#[test]
fn user_center_links_stay_on_the_origin() {
    assert!(origin("http://example.com").is_err());
    for address in [
        "https://example.com/path",
        "example.com",
        "https://example.com//evil.example?secret#x",
    ] {
        let base = origin(address).unwrap();
        for page in [web::security(&base), web::devices(&base)] {
            assert_eq!(page.origin().ascii_serialization(), BASE);
            assert!(page.query().is_none() && page.fragment().is_none());
        }
    }
}
