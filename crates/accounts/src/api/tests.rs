use super::*;
use axum::{
    Router,
    body::Bytes,
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response as Reply},
};
use product::ClientPlatform::*;
use serde_json::{Value, json};
use std::{collections::VecDeque, sync::Mutex};
use testkit::FakeProvider;
use tokio::{net::TcpListener, sync::mpsc};

const EMAIL: &str = "user@example.com";
const PASSWORD: &str = "correct horse battery";
const NOW: f64 = 1800000000.;
const PANEL: &str = r#"{"name":"test","currency":{"code":"CNY","symbol":"¥","digits":2}}"#;
const LOGIN: &str = r#"{"token":"session-token","user":{"id":"user-1"}}"#;

fn client() -> HttpProviderApi {
    let mut api = HttpProviderApi::new(net::HttpClient::new(), Linux, Arc::new(|| "zh".into()));
    api.now = || NOW;
    api
}

async fn provider() -> (HttpProviderApi, FakeProvider, Origin) {
    let server = FakeProvider::start().await.unwrap();
    let base = origin(&server.address()).unwrap();
    (client(), server, base)
}

fn secret(text: &str) -> Secret {
    Secret::new(text.into())
}

fn failure<T>(result: Result<T, ProviderError>) -> ProviderError {
    match result {
        Err(error) => error,
        Ok(_) => panic!("expected a provider error"),
    }
}

async fn login(api: &HttpProviderApi, base: &Origin) -> Session {
    let SignInOutcome::Session(session) =
        api.sign_in_password(base, EMAIL, PASSWORD).await.unwrap()
    else {
        panic!("expected session")
    };
    session
}

async fn challenge(api: &HttpProviderApi, base: &Origin) -> TwoFactorChallenge {
    let SignInOutcome::TwoFactor(step) = api.sign_in_password(base, EMAIL, PASSWORD).await.unwrap()
    else {
        panic!("expected challenge")
    };
    step
}

fn refusal(status: u16, code: &str) -> Reply {
    (
        StatusCode::from_u16(status).unwrap(),
        json!({"code":code}).to_string(),
    )
        .into_response()
}

async fn script(
    replies: impl IntoIterator<Item = Reply>,
) -> (Origin, mpsc::UnboundedReceiver<(Parts, Bytes)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = origin(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let (sender, receiver) = mpsc::unbounded_channel();
    let queue = Arc::new(Mutex::new(replies.into_iter().collect::<VecDeque<_>>()));
    let app = Router::new().fallback(move |parts: Parts, body: Bytes| async move {
        let _ = sender.send((parts, body));
        queue
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, receiver)
}

#[tokio::test]
async fn calls_take_origins_only() {
    let (api, server, _) = provider().await;
    let base = origin(&format!("{}/api?secret", server.address())).unwrap();
    api.site(&base).await.unwrap();
    assert_eq!(server.requests(), ["GET /api/v1/app/site"]);
}

#[tokio::test]
async fn site_reads_the_panel_and_sends_the_app_headers() {
    let (api, _server, base) = provider().await;
    let site = api.site(&base).await.unwrap();
    assert_eq!(site.name, "示例服务商");
    assert_eq!(site.description, "测试用的服务商");
    assert_eq!(site.default_locale, "zh-CN");
    assert_eq!(site.currency.code, "CNY");
    assert_eq!(site.currency.symbol, "¥");
    assert_eq!(site.currency.digits, 2);
    let (base, mut requests) = script([PANEL.into_response()]).await;
    api.site(&base).await.unwrap();
    let headers = requests.try_recv().unwrap().0.headers;
    assert_eq!(headers["user-agent"], product::api_user_agent(Linux));
    assert_eq!(headers["accept-language"], "zh-CN");
    assert_eq!(headers["accept"], "application/json");
    for key in ["authorization", "cookie", "origin", "sec-fetch-site"] {
        assert!(!headers.contains_key(key));
    }
}

#[test]
fn the_client_header_names_the_platform() {
    for (platform, name) in [
        (Windows, "windows"),
        (MacOs, "macos"),
        (Linux, "linux"),
        (Ios, "ios"),
        (Android, "android"),
    ] {
        assert_eq!(product::client_header(platform), name);
    }
}

#[tokio::test]
async fn every_api_call_names_the_client() {
    let api = client();
    let (base, mut requests) = script((0..13).map(|_| refusal(500, ""))).await;
    let token = secret("stored");
    let _ = api.site(&base).await;
    let _ = api.send_email_code(&base, EMAIL).await;
    let _ = api.sign_in_password(&base, EMAIL, PASSWORD).await;
    let _ = api.sign_in_password(&base, "user1", PASSWORD).await;
    let _ = api.sign_in_email_code(&base, EMAIL, "123456").await;
    let _ = api.verify_totp(&step(&base), "246810").await;
    let _ = api.account(&base, &token).await;
    let _ = api.subscriptions(&base, &token).await;
    let _ = api.subscription(&base, &token, 7).await;
    let _ = api.config(&base, &token, 7).await;
    let _ = api.sign_out(&base, &token).await;
    let (other, mut options) = script(["[]".into_response(), "{}".into_response()]).await;
    api.sign_in_options(&other).await.unwrap();
    assert_eq!((requests.len(), options.len()), (11, 2));
    for (index, (parts, bytes)) in std::iter::from_fn(|| requests.try_recv().ok())
        .chain(std::iter::from_fn(|| options.try_recv().ok()))
        .enumerate()
    {
        let headers = parts.headers;
        assert_eq!(headers["x-mseek-client"], "linux");
        assert!(!headers.contains_key("sec-fetch-site"));
        assert_eq!(headers.contains_key("cookie"), index == 5);
        assert_eq!(
            headers.contains_key("authorization"),
            (6..=10).contains(&index)
        );
        if parts.method == Method::POST {
            assert_eq!(headers["origin"], base.as_str());
            assert_eq!(headers["content-type"], "application/json");
            let expected = match index {
                1 => json!({"email":EMAIL,"type":"sign-in"}),
                2 => json!({"email":EMAIL,"password":PASSWORD}),
                3 => json!({"username":"user1","password":PASSWORD}),
                4 => json!({"email":EMAIL,"otp":"123456"}),
                5 => json!({"code":"246810"}),
                10 => json!({}),
                _ => panic!("unexpected POST"),
            };
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), expected);
        }
        if index == 9 {
            assert_eq!(headers["user-agent"], product::config_user_agent(Linux));
            assert_ne!(
                headers.get("accept").and_then(|value| value.to_str().ok()),
                Some("application/json")
            );
        }
    }
}

#[tokio::test]
async fn accept_language_follows_the_ui_language() {
    let mut api = client();
    let languages = Mutex::new(["zh", "en"].into_iter().rev());
    api.locale = Arc::new(move || languages.lock().unwrap().next().unwrap().into());
    let (base, mut requests) = script([PANEL.into_response(), PANEL.into_response()]).await;
    for language in ["en-US", "zh-CN"] {
        api.site(&base).await.unwrap();
        assert_eq!(
            requests.try_recv().unwrap().0.headers["accept-language"],
            language
        );
    }
}

#[tokio::test]
async fn an_address_that_is_no_panel() {
    let (base, _) = script([
        refusal(404, "NOT_FOUND"),
        refusal(404, "NOT_FOUND"),
        "<html>".into_response(),
        "<html>".into_response(),
        r#"{"name":"Blog"}"#.into_response(),
        r#"{"data":{"foo":"bar"}}"#.into_response(),
        "[1,2,3]".into_response(),
        "[1,2,3]".into_response(),
        refusal(401, "UNAUTHORIZED"),
        refusal(401, "UNAUTHORIZED"),
        refusal(503, "NOT_INSTALLED"),
    ])
    .await;
    let api = client();
    for expected in [
        NotMseek,
        NotMseek,
        NotMseek,
        NotMseek,
        NotMseek,
        Unreachable,
    ] {
        assert_eq!(failure(api.site(&base).await).code, expected);
    }
}

#[tokio::test]
async fn sign_in_options() {
    let (api, _server, base) = provider().await;
    let options = api.sign_in_options(&base).await.unwrap();
    assert_eq!(
        options.methods,
        ["email_password", "username", "email_otp", "two_factor"]
    );
    assert!(
        options.captcha.is_empty()
            && options.password()
            && options.username()
            && options.email_code()
    );
    assert_eq!(options.code_length, 6);
}

#[tokio::test]
async fn sign_in_options_with_a_captcha() {
    let (base, _) = script([r#"[{"type":"username"},{"type":"username"},{"type":"email_otp","options":{"otpLength":8}}]"#.into_response(),r#"{"scenes":["sign_in","send_code"]}"#.into_response()]).await;
    let options = client().sign_in_options(&base).await.unwrap();
    assert_eq!(options.methods, ["username", "email_otp"]);
    assert_eq!(options.captcha, ["sign_in", "send_code"]);
    assert_eq!(options.code_length, 8);
    assert!(options.password() && !options.email_code());
    assert_eq!(options.unavailable(), None);
}

#[tokio::test]
async fn sign_in_options_without_the_captcha_module() {
    let (base, _) = script(["[]".into_response(), refusal(404, "NOT_FOUND")]).await;
    let options = client().sign_in_options(&base).await.unwrap();
    assert!(options.captcha.is_empty());
    assert_eq!(options.unavailable(), Some(SignInUnsupported));
}

#[tokio::test]
async fn password_sign_in_by_email() {
    let (api, server, base) = provider().await;
    let session = login(&api, &base).await;
    assert_eq!(session.origin, base);
    assert_eq!(session.user_id(), "user-1");
    assert_eq!(session.account.email, EMAIL);
    assert_eq!(session.account.name, "Example User");
    assert_eq!(session.account.username, "user1");
    assert!(session.token.expose().contains('.'));
    assert!(!format!("{session:?}").contains(session.token.expose()));
    assert_eq!(server.requests(), ["POST /api/auth/sign-in/email"]);
}

#[tokio::test]
async fn password_sign_in_by_user_name() {
    let (api, server, base) = provider().await;
    let SignInOutcome::Session(session) = api
        .sign_in_password(&base, " user1 ", PASSWORD)
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(session.user_id(), "user-1");
    assert_eq!(server.requests(), ["POST /api/auth/sign-in/username"]);
}

#[tokio::test]
async fn the_token_falls_back_to_the_answers_body() {
    let (base, mut requests) =
        script([LOGIN.into_response(), r#"{"id":"user-1"}"#.into_response()]).await;
    let api = client();
    let session = login(&api, &base).await;
    assert_eq!(session.token.expose(), "session-token");
    assert_eq!(
        api.account(&base, &session.token).await.unwrap().id,
        "user-1"
    );
    requests.try_recv().unwrap();
    assert_eq!(
        requests.try_recv().unwrap().0.headers["authorization"],
        "Bearer session-token"
    );
}

#[tokio::test]
async fn wrong_credentials() {
    let (api, _server, base) = provider().await;
    for (identifier, password) in [
        (EMAIL, "wrong password"),
        ("nobody@example.com", PASSWORD),
        ("nobody", PASSWORD),
        ("@", PASSWORD),
    ] {
        let err = failure(api.sign_in_password(&base, identifier, password).await);
        assert_eq!(err.code, SignInFailed);
        assert!(!err.message.contains(password));
    }
}

#[tokio::test]
async fn a_disabled_or_unverified_account() {
    let (base, _) = script([refusal(403, ""), refusal(403, "EMAIL_NOT_VERIFIED")]).await;
    for expected in [AccountDisabled, EmailUnverified] {
        assert_eq!(
            failure(client().sign_in_password(&base, EMAIL, PASSWORD).await).code,
            expected
        );
    }
}

#[tokio::test]
async fn sign_in_refusals() {
    let cases = [
        (400, "MISSING_RESPONSE", CaptchaRequired),
        (403, "VERIFICATION_FAILED", CaptchaRequired),
        (400, "EMAIL_PASSWORD_DISABLED", SignInUnsupported),
        (404, "NOT_FOUND", SignInUnsupported),
        (403, "FORBIDDEN", AccountDisabled),
        (403, "INVALID_ORIGIN", BadResponse),
        (400, "VALIDATION_ERROR", SignInFailed),
        (401, "", SignInFailed),
        (429, "RATE_LIMITED", RateLimited),
        (500, "UNKNOWN_ERROR", Unreachable),
        (418, "", BadResponse),
    ];
    let (base, _) = script(cases.map(|(status, code, _)| refusal(status, code))).await;
    let api = client();
    for (status, code, expected) in cases {
        let err = failure(api.sign_in_password(&base, EMAIL, PASSWORD).await);
        assert_eq!(err.code, expected);
        assert_eq!(err.message, format!("HTTP {status} {code}").trim());
    }
}

#[tokio::test]
async fn a_captcha_on_sign_in_lets_the_client_through() {
    let (api, server, base) = provider().await;
    server.set_captcha(vec!["sign_in".into()]);
    login(&api, &base).await;
    assert!(matches!(
        api.sign_in_password(&base, "user1", PASSWORD).await,
        Ok(SignInOutcome::Session(_))
    ));
}

#[tokio::test]
async fn a_provider_that_asks_the_client_for_the_captcha_too() {
    let (base, _) = script([refusal(400, "MISSING_RESPONSE")]).await;
    assert_eq!(
        failure(client().sign_in_password(&base, EMAIL, PASSWORD).await).code,
        CaptchaRequired
    );
}

fn step(base: &Origin) -> TwoFactorChallenge {
    TwoFactorChallenge {
        origin: base.clone(),
        identifier: EMAIL.into(),
        methods: vec!["totp".into()],
        expires_at: NOW + 600.,
        cookies: vec![("better-auth.two_factor".into(), secret("2fa-x.y"))],
    }
}

#[tokio::test]
async fn two_factor_sign_in() {
    let (api, server, base) = provider().await;
    server.set_two_factor(true);
    let step = challenge(&api, &base).await;
    assert_eq!(step.origin, base);
    assert_eq!(step.identifier, EMAIL);
    assert_eq!(step.methods, ["totp"]);
    assert_eq!(step.expires_at, NOW + 600.);
    assert_eq!(step.cookies.len(), 1);
    assert_eq!(step.cookies[0].0, "better-auth.two_factor");
    assert!(!format!("{step:?}").contains(step.cookies[0].1.expose()));
    assert_eq!(
        failure(api.verify_totp(&step, "000000").await).code,
        TwoFactorInvalid
    );
    let session = api.verify_totp(&step, " 246810 ").await.unwrap();
    assert_eq!(session.user_id(), "user-1");
    assert_eq!(session.origin, base);
    assert_eq!(server.requests().len(), 3);
}

#[tokio::test]
async fn two_factor_without_the_user_reads_me() {
    let (base, mut requests) = script([
        r#"{"token":"signed"}"#.into_response(),
        r#"{"id":"user-1","email":"user@example.com","name":"Example User"}"#.into_response(),
    ])
    .await;
    let session = client().verify_totp(&step(&base), "246810").await.unwrap();
    assert_eq!(session.account.email, EMAIL);
    let verify = requests.try_recv().unwrap().0;
    assert_eq!(verify.headers["cookie"], "better-auth.two_factor=2fa-x.y");
    let me = requests.try_recv().unwrap().0;
    assert_eq!(me.uri.path(), "/api/v1/app/me");
    assert_eq!(me.headers["authorization"], "Bearer signed");
    assert!(!me.headers.contains_key("cookie"));
}

#[tokio::test]
async fn two_factor_expires() {
    let (mut api, server, base) = provider().await;
    server.set_two_factor(true);
    let step = challenge(&api, &base).await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(600)).await;
    tokio::time::resume();
    assert_eq!(
        failure(api.verify_totp(&step, "246810").await).code,
        TwoFactorExpired
    );
    api.now = || NOW + 600.;
    assert_eq!(
        failure(api.verify_totp(&step, "246810").await).code,
        TwoFactorExpired
    );
    assert_eq!(server.requests().len(), 2);
}

#[tokio::test]
async fn a_two_factor_answer_without_a_cookie() {
    let body = r#"{"twoFactorRedirect":true,"twoFactorMethods":[]}"#;
    let (base, _) = script([
        body.into_response(),
        (
            [
                ("set-cookie", "a=old"),
                ("set-cookie", "a=gone; Max-Age=0"),
                ("set-cookie", "b=old; Expires=Sun, 06 Nov 1994 08:49:37 GMT"),
                ("set-cookie", "c=bad,value"),
            ],
            body,
        )
            .into_response(),
    ])
    .await;
    for _ in 0..2 {
        assert_eq!(
            failure(client().sign_in_password(&base, EMAIL, PASSWORD).await).code,
            BadResponse
        );
    }
}

#[tokio::test]
async fn email_code_sign_in() {
    let (api, _server, base) = provider().await;
    api.send_email_code(&base, &format!(" {EMAIL} "))
        .await
        .unwrap();
    assert_eq!(
        failure(api.sign_in_email_code(&base, EMAIL, "000000").await).code,
        CodeInvalid
    );
    let SignInOutcome::Session(session) = api
        .sign_in_email_code(&base, EMAIL, " 123456 ")
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(session.user_id(), "user-1");
    assert_eq!(
        failure(api.sign_in_email_code(&base, EMAIL, "123456").await).code,
        CodeInvalid
    );
}

#[tokio::test]
async fn email_code_refusals() {
    let (base, _) = script([
        refusal(403, "TOO_MANY_ATTEMPTS"),
        refusal(400, "OTP_EXPIRED"),
        refusal(400, "VALIDATION_ERROR"),
    ])
    .await;
    for _ in 0..3 {
        assert_eq!(
            failure(client().sign_in_email_code(&base, EMAIL, "123456").await).code,
            CodeInvalid
        );
    }
}

#[tokio::test]
async fn sending_a_code_behind_a_captcha() {
    let (api, server, base) = provider().await;
    server.set_captcha(vec!["send_code".into()]);
    for email in [EMAIL, "invalid"] {
        assert_eq!(
            failure(api.send_email_code(&base, email).await).code,
            CaptchaRequired
        );
    }
    server.set_captcha(vec![]);
    assert_eq!(
        failure(api.send_email_code(&base, "invalid").await).code,
        SignInFailed
    );
}

#[tokio::test]
async fn two_factor_refusals() {
    let (base, _) = script([
        refusal(401, "INVALID_TWO_FACTOR_COOKIE"),
        refusal(400, "TOO_MANY_ATTEMPTS_REQUEST_NEW_CODE"),
        refusal(401, "INVALID_CODE"),
    ])
    .await;
    for expected in [TwoFactorExpired, TwoFactorInvalid, TwoFactorInvalid] {
        assert_eq!(
            failure(client().verify_totp(&step(&base), "246810").await).code,
            expected
        );
    }
}

#[tokio::test]
async fn sign_out() {
    let (api, server, base) = provider().await;
    let token = login(&api, &base).await.token;
    api.sign_out(&base, &token).await.unwrap();
    api.sign_out(&base, &token).await.unwrap();
    server.respond_next(503, None);
    assert_eq!(failure(api.sign_out(&base, &token).await).code, Unreachable);
}

#[tokio::test]
async fn subscriptions() {
    let (api, _server, base) = provider().await;
    let token = login(&api, &base).await.token;
    let items = api.subscriptions(&base, &token).await.unwrap();
    let [pro, basic] = items.as_slice() else {
        panic!()
    };
    assert_eq!((pro.id, basic.id), (7, 9));
    assert_eq!(pro.plan_id, "pro");
    assert_eq!(pro.plan_name, "专业版");
    assert_eq!(pro.status, "active");
    assert!(pro.usable);
    assert_eq!(pro.user_id, "user-1");
    assert_eq!(pro.access, "both");
    assert_eq!(pro.expire_at, Some(NOW + 30. * 86400.));
    assert_eq!(pro.start_at, NOW - 30. * 86400.);
    assert_eq!(pro.period_start, NOW - 10. * 86400.);
    assert_eq!(pro.updated_at, NOW - 86400.);
    let gib = 1 << 30;
    assert_eq!(
        (pro.traffic_limit, pro.total, pro.upload, pro.download),
        (Some(100 * gib), Some(100 * gib), gib, 9 * gib)
    );
    assert_eq!((pro.device_limit, pro.online_devices), (3, 2));
    assert_eq!(pro.url.as_ref().unwrap().expose(), pro.urls[0].expose());
    assert_eq!(basic.condition(NOW), Condition::Expired);
}

#[tokio::test]
async fn subscriptions_without_links_while_app_only() {
    let (api, server, base) = provider().await;
    server.set_access("app");
    let pro = api
        .subscription(&base, &login(&api, &base).await.token, 7)
        .await
        .unwrap();
    assert_eq!(pro.access, "app");
    assert!(pro.url.is_none() && pro.urls.is_empty());
}

#[tokio::test]
async fn subscriptions_that_make_no_sense() {
    let item = json!({"id":1,"planId":"pro","status":"active","usable":true});
    let mut cases = vec![
        (json!({"items":[]}), "no list"),
        (json!([item, item]), "duplicate ids"),
        (Value::Array(vec![item.clone(); 129]), "more than 128"),
    ];
    for (field, value) in [
        ("usable", Value::Null),
        ("id", json!("1")),
        ("expireAt", json!("soon")),
        ("total", json!(true)),
    ] {
        let mut invalid = item.clone();
        invalid[field] = value;
        cases.push((json!([invalid]), field));
    }
    let (base, _) = script(
        cases
            .iter()
            .map(|(payload, _)| payload.to_string().into_response()),
    )
    .await;
    let api = client();
    for (_, reason) in cases {
        let err = failure(api.subscriptions(&base, &secret("token")).await);
        assert_eq!(err.code, BadResponse);
        assert!(err.message.contains(reason));
    }
}

#[tokio::test]
async fn one_subscription() {
    let (api, server, base) = provider().await;
    let token = login(&api, &base).await.token;
    assert_eq!(api.subscription(&base, &token, 7).await.unwrap().id, 7);
    for id in [11, 0, -1] {
        assert_eq!(
            failure(api.subscription(&base, &token, id).await).code,
            SubscriptionMissing
        );
    }
    assert_eq!(server.requests().len(), 3);
    let (base, _) =
        script([r#"{"id":9,"planId":"pro","status":"active","usable":true}"#.into_response()])
            .await;
    assert_eq!(
        failure(api.subscription(&base, &secret("token"), 7).await).code,
        BadResponse
    );
}

#[tokio::test]
async fn a_session_that_ended() {
    let (api, _server, base) = provider().await;
    let token = login(&api, &base).await.token;
    api.sign_out(&base, &token).await.unwrap();
    assert_eq!(
        failure(api.account(&base, &token).await).code,
        SignInRequired
    );
    assert_eq!(
        failure(api.subscriptions(&base, &token).await).code,
        SignInRequired
    );
}

#[tokio::test]
async fn a_disabled_account_on_billing() {
    let (base, _) = script([
        refusal(403, "FORBIDDEN"),
        refusal(403, "CROSS_SITE_REQUEST"),
    ])
    .await;
    let api = client();
    assert_eq!(
        failure(api.subscriptions(&base, &secret("token")).await).code,
        AccountDisabled
    );
    assert_eq!(
        failure(api.subscription(&base, &secret("token"), 7).await).code,
        BadResponse
    );
}

#[tokio::test]
async fn a_malformed_token_is_never_sent() {
    let (api, server, base) = provider().await;
    for token in [
        "token\r\nX-Evil: 1",
        "",
        "bad token",
        "非",
        &"a".repeat(8193),
    ] {
        assert_eq!(
            failure(api.subscriptions(&base, &secret(token)).await).code,
            SignInRequired
        );
    }
    let mut invalid = step(&base);
    invalid.cookies[0].1 = secret("bad;value");
    assert_eq!(
        failure(api.verify_totp(&invalid, "246810").await).code,
        TwoFactorExpired
    );
    assert!(server.requests().is_empty());
}

#[tokio::test]
async fn config_signed_in() {
    let (api, _server, base) = provider().await;
    let reply = api
        .config(&base, &login(&api, &base).await.token, 7)
        .await
        .unwrap();
    assert_eq!(
        reply.final_url.path(),
        "/api/v1/app/proxy/subscriptions/7/config"
    );
    assert!(reply.body.starts_with(b"mixed-port:"));
    assert_eq!(reply.headers["profile-update-interval"], "24");
    assert_eq!(
        reply.headers["subscription-userinfo"],
        "upload=1073741824; download=9663676416; total=107374182400; expire=1802592000"
    );
    assert!(reply.headers.contains_key("content-disposition"));
    assert!(!reply.headers.contains_key("etag"));
}

#[tokio::test]
async fn config_refusals() {
    let (api, server, base) = provider().await;
    let token = login(&api, &base).await.token;
    server.set_access("link");
    assert_eq!(
        failure(api.config(&base, &token, 7).await).code,
        AppDisabled
    );
    server.set_access("both");
    for id in [0, 11, 404] {
        assert_eq!(
            failure(api.config(&base, &token, id).await).code,
            SubscriptionMissing
        );
    }
    server.respond_next(404, None);
    assert_eq!(
        failure(api.config(&base, &token, 7).await).code,
        SubscriptionMissing
    );
    api.sign_out(&base, &token).await.unwrap();
    assert_eq!(
        failure(api.config(&base, &token, 7).await).code,
        SignInRequired
    );
}

#[tokio::test]
async fn a_config_too_large() {
    let (base, _) = script([
        vec![b'#'; MAX_CONFIG + 1].into_response(),
        vec![b'#'; MAX_CONFIG].into_response(),
    ])
    .await;
    let api = client();
    assert_eq!(
        failure(api.config(&base, &secret("token"), 7).await).code,
        BadResponse
    );
    assert_eq!(
        api.config(&base, &secret("token"), 7)
            .await
            .unwrap()
            .body
            .len(),
        MAX_CONFIG
    );
}

#[tokio::test]
async fn link_download_carries_no_token() {
    let (api, _server, base) = provider().await;
    let token = login(&api, &base).await.token;
    let url = api
        .subscription(&base, &token, 7)
        .await
        .unwrap()
        .url
        .unwrap();
    let reply = api.link(&url).await.unwrap();
    assert_eq!(reply.headers["profile-update-interval"], "24");
    assert_eq!(reply.body, api.config(&base, &token, 7).await.unwrap().body);
    let (mirror, mut requests) = script(["config".into_response()]).await;
    api.link(&secret(mirror.as_str())).await.unwrap();
    let headers = requests.try_recv().unwrap().0.headers;
    for name in ["authorization", "cookie", "origin", "x-mseek-client"] {
        assert!(!headers.contains_key(name));
    }
    assert_eq!(headers["user-agent"], product::config_user_agent(Linux));
    assert_ne!(
        headers.get("accept").and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
}

#[tokio::test]
async fn link_refusals() {
    let (api, server, base) = provider().await;
    let token = login(&api, &base).await.token;
    let url = api
        .subscription(&base, &token, 7)
        .await
        .unwrap()
        .url
        .unwrap();
    server.set_access("app");
    assert_eq!(failure(api.link(&url).await).code, LinkUnavailable);
    server.set_access("link");
    let missing = base.page("/api/v1/app/proxy/subscriptions/missing");
    assert_eq!(
        failure(api.link(&secret(missing.as_str())).await).code,
        LinkUnavailable
    );
    server.respond_next(403, None);
    assert_eq!(failure(api.link(&url).await).code, BadResponse);
    let count = server.requests().len();
    for bad in [
        "ftp://example.com/sub",
        "https://user:pw@example.com/sub",
        "not a link",
        "",
        "https:///path",
        "http://@localhost/",
        "https://localhost:99999/",
    ] {
        let err = failure(api.link(&secret(bad)).await);
        assert_eq!(err.code, LinkUnavailable);
        assert!(!err.message.contains("pw@"));
    }
    assert_eq!(server.requests().len(), count);
}

#[tokio::test]
async fn no_request_follows_a_redirect() {
    let (api, server, base) = provider().await;
    let elsewhere = FakeProvider::start().await.unwrap();
    let token = login(&api, &base).await.token;
    let target = format!("{}/api/v1/app/me", elsewhere.address());
    for status in [301, 302, 303, 307, 308] {
        server.respond_next(status, Some(target.clone()));
        let err = failure(api.config(&base, &token, 7).await);
        assert_eq!(err.code, BadResponse);
        assert_eq!(err.message, format!("redirected (HTTP {status})"));
    }
    for _ in 0..4 {
        server.respond_next(307, Some(target.clone()));
    }
    assert_eq!(
        failure(api.link(&secret(base.as_str())).await).code,
        BadResponse
    );
    assert_eq!(
        failure(api.sign_in_password(&base, EMAIL, PASSWORD).await).code,
        BadResponse
    );
    assert_eq!(
        failure(api.subscriptions(&base, &token).await).code,
        BadResponse
    );
    assert_eq!(
        failure(api.verify_totp(&step(&base), "246810").await).code,
        BadResponse
    );
    assert!(elsewhere.requests().is_empty());
}

#[tokio::test]
async fn the_token_goes_to_the_origin_only() {
    let (mirror, mut external) = script([refusal(404, "NOT_FOUND")]).await;
    let link = mirror.page("/mirror/token");
    let item =
        json!({"id":7,"planId":"pro","usable":true,"status":"active","urls":[link.as_str()]});
    let (base, mut local) = script([
        ([("set-cookie", "unused=secret")], LOGIN).into_response(),
        json!([item]).to_string().into_response(),
        item.to_string().into_response(),
        "config".into_response(),
        "{}".into_response(),
    ])
    .await;
    let api = client();
    let token = login(&api, &base).await.token;
    let items = api.subscriptions(&base, &token).await.unwrap();
    api.subscription(&base, &token, 7).await.unwrap();
    api.config(&base, &token, 7).await.unwrap();
    assert_eq!(
        failure(api.link(&items[0].urls[0]).await).code,
        LinkUnavailable
    );
    api.sign_out(&base, &token).await.unwrap();
    assert_eq!(external.len(), 1);
    let headers = external.try_recv().unwrap().0.headers;
    assert!(!headers.contains_key("authorization") && !headers.contains_key("cookie"));
    for index in 0..5 {
        let headers = local.try_recv().unwrap().0.headers;
        assert!(!headers.contains_key("cookie"));
        assert_eq!(
            headers
                .get("authorization")
                .map(|value| value.to_str().unwrap()),
            (index != 0).then_some("Bearer session-token")
        );
    }
}

#[tokio::test]
async fn rate_limits() {
    let date = httpdate::fmt_http_date(UNIX_EPOCH + Duration::from_secs(NOW as u64 + 120));
    let cases = [
        (Some("30"), Some(30.)),
        (Some(date.as_str()), Some(120.)),
        (Some("999999999"), Some(86400.)),
        (Some("soon"), None),
        (None, None),
    ];
    let (base, _) = script(cases.map(|(value, _)| {
        let mut reply = refusal(429, "RATE_LIMITED");
        if let Some(value) = value {
            reply
                .headers_mut()
                .insert(header::RETRY_AFTER, value.parse().unwrap());
        }
        reply
    }))
    .await;
    let api = client();
    for (_, delay) in cases {
        let err = failure(api.subscriptions(&base, &secret("token")).await);
        assert_eq!(err.code, RateLimited);
        assert_eq!(err.retry_after, delay);
        assert_eq!(err.message, "HTTP 429 RATE_LIMITED");
    }
}

#[tokio::test]
async fn server_errors_are_unreachable() {
    let (api, server, base) = provider().await;
    for status in [500, 502, 503, 504, 408] {
        server.respond_next(status, None);
        let err = failure(api.account(&base, &secret("token")).await);
        assert_eq!(err.code, Unreachable);
        assert_eq!(err.message, format!("HTTP {status}"));
    }
}

#[tokio::test]
async fn an_unreachable_provider() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let base = origin(&format!("http://{address}")).unwrap();
    tokio::spawn(async move {
        for _ in 0..3 {
            drop(listener.accept().await.unwrap());
        }
    });
    let api = client();
    for err in [
        failure(api.site(&base).await),
        failure(api.subscriptions(&base, &secret("secret-token")).await),
        failure(
            api.link(&secret(&format!("{}/tok-secret?x=1", base.as_str())))
                .await,
        ),
    ] {
        assert_eq!(err.code, Unreachable);
        assert!(
            !err.message.contains("secret") && !err.message.contains(&address.port().to_string())
        );
    }
}

#[tokio::test]
async fn answers_over_the_json_limit() {
    let padding = " ".repeat(MAX_JSON);
    let (base, _) = script([
        format!("{{\"id\":\"user-1\"}}{padding}").into_response(),
        format!("{PANEL}{padding}").into_response(),
        refusal(404, "NOT_FOUND"),
        format!("{PANEL}{}", &padding[PANEL.len()..]).into_response(),
    ])
    .await;
    let api = client();
    assert_eq!(
        failure(api.account(&base, &secret("token")).await).code,
        BadResponse
    );
    assert_eq!(failure(api.site(&base).await).code, NotMseek);
    api.site(&base).await.unwrap();
}

#[tokio::test]
async fn answers_that_are_no_json() {
    let (base, _) = script([
        "<html></html>".into_response(),
        "[".repeat(100000).into_response(),
        vec![0xffu8, 0xfe].into_response(),
    ])
    .await;
    let api = client();
    for _ in 0..3 {
        assert_eq!(
            failure(api.account(&base, &secret("token")).await).code,
            BadResponse
        );
    }
}

#[tokio::test]
async fn the_api_message_is_never_used() {
    let (base, _) = script([
        (
            StatusCode::BAD_REQUEST,
            r#"{"code":"bad code with https://evil.example","message":"session-token"}"#,
        )
            .into_response(),
        refusal(400, "SECRET_TOKEN"),
    ])
    .await;
    for token in ["session-token", "SECRET_TOKEN"] {
        assert_eq!(
            failure(client().account(&base, &secret(token)).await).message,
            "HTTP 400"
        );
    }
}

#[tokio::test]
async fn errors_never_hold_a_secret() {
    let (origin, _) = script([refusal(400, "PATH_TOKEN"), refusal(400, "QUERY_TOKEN")]).await;
    let url = secret(&format!("{}/PATH_TOKEN?key=QUERY_TOKEN", origin.as_str()));
    for _ in 0..2 {
        assert_eq!(failure(client().link(&url).await).message, "HTTP 400");
    }
    let (api, server, base) = provider().await;
    let token = login(&api, &base).await.token;
    let link = format!(
        "{}/api/v1/app/proxy/subscriptions/tok-secret?flag=secret-query",
        base.as_str()
    );
    for status in [301, 400, 401, 403, 404, 409, 429, 500, 503] {
        server.respond_next(status, Some(link.clone()));
        server.respond_next(status, Some(link.clone()));
        for err in [
            failure(api.config(&base, &token, 7).await),
            failure(api.link(&secret(&link)).await),
        ] {
            for sensitive in [token.expose(), base.as_str(), "tok-secret", "secret-query"] {
                assert!(!format!("{err:?}").contains(sensitive));
            }
        }
    }
}

const CBOARD_CONFIG: &str = r#"{"status":"success","data":{"app_name":"C-Box","app_description":"拼车","is_email_verify":0,"captcha_type":"turnstile"}}"#;
const CBOARD_JWT: &str = "eyJhbGciOiJIUzI1NiJ9.eyJpZCI6MX0.c2lnbmF0dXJl";

#[tokio::test]
async fn cboard_sign_in_and_subscription() {
    let login =
        json!({"status":"success","data":{"token":"subtoken","is_admin":0,"auth_data":CBOARD_JWT}})
            .to_string();
    let user = json!({"status":"success","data":{"email":EMAIL,"uuid":"u-1"}}).to_string();
    let sub = json!({"status":"success","data":{
        "plan_id":"7","token":"subtoken","expired_at":"1900000000","u":"100","d":"200",
        "transfer_enable":"1000","device_limit":3,"email":EMAIL,"alive_ip":2,
        "plan":{"name":"Pro","speed_limit":100,"device_limit":5},
        "subscribe_url":"https://panel.example/sub?token=tok"
    }})
    .to_string();
    let (base, mut requests) = script([
        refusal(404, "ROUTE_NOT_FOUND"),
        CBOARD_CONFIG.into_response(),
        login.into_response(),
        user.into_response(),
        sub.into_response(),
    ])
    .await;
    let api = client();
    let site = api.site(&base).await.unwrap();
    assert_eq!(site.name, "C-Box");
    assert_eq!(site.description, "拼车");
    let options = api.sign_in_options(&base).await.unwrap();
    assert_eq!(options.methods, ["email_password"]);
    let SignInOutcome::Session(session) =
        api.sign_in_password(&base, EMAIL, PASSWORD).await.unwrap()
    else {
        panic!("expected session")
    };
    assert_eq!(session.token.expose(), CBOARD_JWT);
    assert_eq!(session.user_id(), EMAIL);
    let subs = api.subscriptions(&base, &session.token).await.unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].id, 7);
    assert_eq!(subs[0].plan_name, "Pro");
    assert_eq!(subs[0].usage().total, 1000);
    assert_eq!(subs[0].upload, 100);
    assert_eq!(subs[0].download, 200);
    assert_eq!(subs[0].device_limit, 3);
    assert_eq!(subs[0].access, "link");
    assert_eq!(
        subs[0].url.as_ref().unwrap().expose(),
        "https://panel.example/sub?token=tok"
    );
    let requests: Vec<_> = std::iter::from_fn(|| requests.try_recv().ok()).collect();
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[0].0.uri.path(), "/api/v1/app/site");
    assert_eq!(requests[1].0.uri.path(), "/api/v1/guest/comm/config");
    assert_eq!(requests[2].0.uri.path(), "/api/v1/passport/auth/login");
    assert_eq!(requests[3].0.uri.path(), "/api/v1/user/info");
    assert_eq!(requests[3].0.headers["authorization"], CBOARD_JWT);
    assert_eq!(requests[4].0.uri.path(), "/api/v1/user/getSubscribe");
    assert_eq!(requests[4].0.headers["authorization"], CBOARD_JWT);
    assert!(
        !requests[4].0.headers["authorization"]
            .to_str()
            .unwrap()
            .starts_with("Bearer ")
    );
    assert_eq!(
        failure(api.send_email_code(&base, EMAIL).await).code,
        SignInUnsupported
    );
}

#[tokio::test]
async fn cboard_login_refusals() {
    let (base, _) = script([
        refusal(404, "ROUTE_NOT_FOUND"),
        CBOARD_CONFIG.into_response(),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({"message":"Incorrect email or password"}).to_string(),
        )
            .into_response(),
        (
            StatusCode::FORBIDDEN,
            json!({"message":"账号不可用"}).to_string(),
        )
            .into_response(),
    ])
    .await;
    let api = client();
    api.site(&base).await.unwrap();
    let wrong = failure(api.sign_in_password(&base, EMAIL, "wrong-password").await);
    assert_eq!(wrong.code, SignInFailed);
    assert!(!wrong.message.contains("wrong-password"));
    let banned = failure(api.sign_in_password(&base, EMAIL, PASSWORD).await);
    assert_eq!(banned.code, AccountDisabled);
}

#[tokio::test]
async fn cboard_token_is_recognized_without_probe() {
    let user = json!({"status":"success","data":{"email":EMAIL,"uuid":"u-1"}}).to_string();
    let (base, mut requests) = script([user.into_response()]).await;
    let account = client().account(&base, &secret(CBOARD_JWT)).await.unwrap();
    assert_eq!(account.id, EMAIL);
    let requests: Vec<_> = std::iter::from_fn(|| requests.try_recv().ok()).collect();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].0.uri.path(), "/api/v1/user/info");
    assert_eq!(requests[0].0.headers["authorization"], CBOARD_JWT);
}
