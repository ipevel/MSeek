use reqwest::{Client, StatusCode, redirect::Policy};
use serde_json::{Value, json};
use std::time::Duration;
use testkit::FakeProvider;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn client() -> Result<Client> {
    Ok(Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .build()?)
}

fn credentials() -> Value {
    json!({"email":"user@example.com","password":"correct horse battery"})
}

#[tokio::test]
async fn loopback_scripts_are_fifo_and_single_use() -> Result {
    let server = FakeProvider::start().await?;
    let client = client()?;
    let origin = server.address();
    let port: u16 = origin
        .strip_prefix("http://127.0.0.1:")
        .ok_or("not loopback")?
        .parse()?;
    assert_ne!(port, 0);
    let site = format!("{origin}/api/v1/app/site");
    for status in [401, 403, 429, 503] {
        server.respond_next(status, None);
    }
    server.respond_next(302, Some("/elsewhere".into()));
    for status in [401, 403, 429, 503] {
        let answer = client.get(&site).send().await?;
        assert_eq!(answer.status(), status);
        assert_eq!(
            answer.json::<Value>().await?["message"],
            format!("failed with {status}")
        );
    }
    let redirect = client.get(&site).send().await?;
    assert_eq!(redirect.status(), 302);
    assert_eq!(redirect.headers()["location"], "/elsewhere");
    let answer = client.get(site).send().await?;
    assert_eq!(answer.headers()["vary"], "Accept-Language");
    assert_eq!(answer.json::<Value>().await?["name"], "示例服务商");
    assert_eq!(server.requests(), ["GET /api/v1/app/site"; 6]);
    Ok(())
}

#[tokio::test]
async fn access_modes_ownership_and_session_lifetime() -> Result {
    let server = FakeProvider::start().await?;
    let client = client()?;
    let origin = server.address();
    let login = client
        .post(format!("{origin}/api/auth/sign-in/email"))
        .json(&credentials())
        .send()
        .await?;
    let signed = login.headers()["set-auth-token"].to_str()?.to_owned();
    let body = login.json::<Value>().await?;
    let raw = body["token"].as_str().ok_or("missing token")?;
    let get = |path: &str| {
        client
            .get(format!("{origin}/api/v1/app/{path}"))
            .bearer_auth(&signed)
    };
    let list = get("billing/subscriptions")
        .send()
        .await?
        .json::<Vec<Value>>()
        .await?;
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["id"], 9);
    assert_eq!(list[0]["status"], "expired");
    assert_eq!(list[1]["id"], 7);
    assert_eq!(list[1]["subscriptionAccess"], "both");
    assert_eq!(get("billing/subscriptions/11").send().await?.status(), 404);
    let link = list[1]["url"].as_str().ok_or("missing link")?;
    assert!(link.starts_with(&format!("{origin}/api/v1/app/proxy/subscriptions/")));
    let config = || get("proxy/subscriptions/7/config").send();
    let answer = config().await?;
    assert_eq!(answer.headers()["profile-update-interval"], "24");
    let yaml = answer.text().await?;
    assert!(yaml.contains("mixed-port: 7890"));
    server.set_access("link");
    assert_eq!(config().await?.status(), 403);
    assert_eq!(client.get(link).send().await?.text().await?, yaml);
    server.set_access("app");
    assert_eq!(client.get(link).send().await?.status(), 403);
    assert_eq!(config().await?.text().await?, yaml);
    let item = get("billing/subscriptions/7")
        .send()
        .await?
        .json::<Value>()
        .await?;
    assert_eq!(item["subscriptionAccess"], "app");
    assert!(item["url"].is_null() && item["urls"].is_null());
    let out = client
        .post(format!("{origin}/api/auth/sign-out"))
        .bearer_auth(raw)
        .send()
        .await?;
    assert_eq!(out.status(), 200);
    assert_eq!(get("me").send().await?.status(), 401);
    assert!(
        server
            .requests()
            .contains(&"GET /api/v1/app/proxy/subscriptions/{token}".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn captcha_scenes_exempt_only_native_password_requests() -> Result {
    let server = FakeProvider::start().await?;
    let client = client()?;
    let origin = server.address();
    let captcha = || client.get(format!("{origin}/api/v1/app/captcha")).send();
    assert!(captcha().await?.json::<Value>().await?["type"].is_null());
    server.set_captcha(vec!["sign_in".into(), "send_code".into()]);
    let settings = captcha().await?.json::<Value>().await?;
    assert_eq!(settings["scenes"], json!(["sign_in", "send_code"]));
    assert_eq!(settings["type"], "turnstile");
    let login = || {
        client
            .post(format!("{origin}/api/auth/sign-in/username"))
            .json(&json!({"username":"USER1","password":"correct horse battery"}))
    };
    assert_eq!(
        login().send().await?.json::<Value>().await?["code"],
        "MISSING_RESPONSE"
    );
    assert_eq!(
        login()
            .header("x-mseek-client", "test")
            .send()
            .await?
            .status(),
        200
    );
    assert_eq!(
        login()
            .header("x-mseek-client", "test")
            .header("sec-fetch-site", "same-origin")
            .send()
            .await?
            .status(),
        400
    );
    let send = || {
        client
            .post(format!("{origin}/api/auth/email-otp/send-verification-otp"))
            .header("x-mseek-client", "test")
            .json(&json!({"email":"user@example.com","type":"sign-in"}))
    };
    assert_eq!(send().send().await?.status(), 400);
    assert_eq!(
        send()
            .header("x-captcha-response", "ok")
            .send()
            .await?
            .status(),
        200
    );
    let verify = || {
        client
            .post(format!("{origin}/api/auth/sign-in/email-otp"))
            .json(&json!({"email":"user@example.com","otp":"123456"}))
            .send()
    };
    assert_eq!(verify().await?.status(), 200);
    assert_eq!(
        verify().await?.json::<Value>().await?["code"],
        "OTP_EXPIRED"
    );
    Ok(())
}

async fn challenge_cookie(client: &Client, origin: &str) -> Result<String> {
    let challenge = client
        .post(format!("{origin}/api/auth/sign-in/email"))
        .json(&credentials())
        .send()
        .await?;
    let cookie = challenge
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|item| item.to_str().ok())
        .find(|item| item.starts_with("better-auth.two_factor="))
        .and_then(|item| item.split(';').next())
        .ok_or("missing challenge")?
        .to_owned();
    assert_eq!(challenge.json::<Value>().await?["twoFactorRedirect"], true);
    Ok(cookie)
}

#[tokio::test]
async fn two_factor_checks_origin_and_consumes_cookie_only_on_success() -> Result {
    let server = FakeProvider::start().await?;
    server.set_two_factor(true);
    let origin = server.address();
    let client = client()?;
    let cookie = challenge_cookie(&client, &origin).await?;
    let verify = |code: &str| {
        client
            .post(format!("{origin}/api/auth/two-factor/verify-totp"))
            .header("cookie", &cookie)
            .json(&json!({"code":code}))
    };
    assert_eq!(verify("246810").send().await?.status(), 403);
    assert_eq!(
        verify("000000")
            .header("origin", &origin)
            .send()
            .await?
            .status(),
        401
    );
    let answer = verify("246810").header("origin", &origin).send().await?;
    assert!(answer.headers().contains_key("set-auth-token"));
    assert_eq!(
        verify("246810")
            .header("origin", &origin)
            .send()
            .await?
            .status(),
        401
    );
    Ok(())
}

#[tokio::test]
async fn challenge_expires_after_ten_minutes() -> Result {
    let server = FakeProvider::start().await?;
    server.set_two_factor(true);
    let origin = server.address();
    let client = client()?;
    let cookie = challenge_cookie(&client, &origin).await?;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(600)).await;
    tokio::time::resume();
    let answer = client
        .post(format!("{origin}/api/auth/two-factor/verify-totp"))
        .header("cookie", cookie)
        .header("origin", origin)
        .json(&json!({"code":"246810"}))
        .send()
        .await?;
    assert_eq!(
        answer.json::<Value>().await?["code"],
        "INVALID_TWO_FACTOR_COOKIE"
    );
    Ok(())
}

#[tokio::test]
async fn drop_releases_the_listener() -> Result {
    let server = FakeProvider::start().await?;
    let origin = server.address();
    let address = origin
        .trim_start_matches("http://")
        .parse::<std::net::SocketAddr>()?;
    drop(server);
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match tokio::net::TcpListener::bind(address).await {
                Ok(_) => return Ok(()),
                Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
                    tokio::task::yield_now().await
                }
                Err(err) => return Err(err),
            }
        }
    })
    .await??;
    Ok(())
}

#[tokio::test]
async fn log_omits_untrusted_paths_queries_headers_and_bodies() -> Result {
    let server = FakeProvider::start().await?;
    let client = client()?;
    let origin = server.address();
    let answer = client
        .post(format!("{origin}/api/auth/sign-in/email?secret"))
        .bearer_auth("secret")
        .body("secret")
        .header("content-type", "application/json")
        .send()
        .await?;
    assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
    client.get(format!("{origin}/secret")).send().await?;
    client
        .get(format!("{origin}/api/v1/app/proxy/subscriptions/secret"))
        .send()
        .await?;
    assert_eq!(
        server.requests(),
        [
            "POST /api/auth/sign-in/email",
            "GET unknown",
            "GET /api/v1/app/proxy/subscriptions/{token}"
        ]
    );
    Ok(())
}
