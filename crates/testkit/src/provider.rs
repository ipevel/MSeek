use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use axum::extract::{MatchedPath, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::time::Instant;

const EMAIL: &str = "user@example.com";
const OTHER: &str = "other@example.com";
const GIB: u64 = 1 << 30;
const YAML: &str = "mixed-port: 7890\nproxies: []\nproxy-groups: []\nrules: []\n";

type Shared = Arc<Server>;
type Failure = (StatusCode, Json<Value>);

struct Server {
    config: &'static str,
    origin: String,
    links: [(i64, String); 3],
    data: Mutex<Data>,
}

#[derive(Default)]
struct Data {
    access: &'static str,
    scenes: Vec<String>,
    answers: VecDeque<Response>,
    requests: Vec<String>,
    sessions: HashMap<String, (&'static str, String)>,
    codes: HashSet<String>,
    two_factor: bool,
    challenges: HashMap<String, Instant>,
}

impl Server {
    fn data(&self) -> MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(|err| err.into_inner())
    }
}

fn token() -> std::io::Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

pub struct FakeProvider {
    server: Shared,
    _shutdown: oneshot::Sender<()>,
}

impl FakeProvider {
    pub async fn start() -> std::io::Result<Self> {
        Self::with_config(YAML).await
    }

    pub async fn with_config(yaml: &'static str) -> std::io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let server = Arc::new(Server {
            config: yaml,
            origin: format!("http://{}", listener.local_addr()?),
            links: [(9, token()?), (7, token()?), (11, token()?)],
            data: Mutex::new(Data {
                access: "both",
                ..Data::default()
            }),
        });
        let app = Router::new()
            .route("/api/v1/app/site", get(site))
            .route("/api/v1/app/auth-settings/providers", get(providers))
            .route("/api/v1/app/captcha", get(captcha))
            .route("/api/auth/sign-in/email", post(password))
            .route("/api/auth/sign-in/username", post(password))
            .route(
                "/api/auth/email-otp/send-verification-otp",
                post(email_code),
            )
            .route("/api/auth/sign-in/email-otp", post(email_code))
            .route("/api/auth/two-factor/verify-totp", post(verify))
            .route("/api/auth/sign-out", post(sign_out))
            .route("/api/v1/app/me", get(me))
            .route("/api/v1/app/billing/subscriptions", get(subscriptions))
            .route("/api/v1/app/billing/subscriptions/{id}", get(subscription))
            .route("/api/v1/app/proxy/subscriptions/{id}/config", get(config))
            .route("/api/v1/app/proxy/subscriptions/{token}", get(link))
            .fallback(|| async { error(StatusCode::NOT_FOUND, "NOT_FOUND", "Not found") })
            .layer(middleware::from_fn_with_state(server.clone(), record))
            .with_state(server.clone());
        let (shutdown, stopped) = oneshot::channel();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await;
        });
        Ok(Self {
            server,
            _shutdown: shutdown,
        })
    }

    pub fn address(&self) -> String {
        self.server.origin.clone()
    }

    pub fn set_access(&self, mode: &str) {
        self.server.data().access = match mode {
            "app" => "app",
            "link" => "link",
            "both" => "both",
            _ => return,
        };
    }

    pub fn respond_next(&self, status: u16, redirect: Option<String>) {
        let status = StatusCode::from_u16(status)
            .ok()
            .filter(|code| !code.is_informational())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let answer = match redirect {
            Some(url) => match HeaderValue::try_from(url) {
                Ok(location) => (status, [(header::LOCATION, location)]).into_response(),
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            },
            None => (
                status,
                Json(json!({"message":format!("failed with {}", status.as_u16())})),
            )
                .into_response(),
        };
        self.server.data().answers.push_back(answer);
    }

    pub fn set_captcha(&self, scenes: Vec<String>) {
        self.server.data().scenes = scenes;
    }

    pub fn set_two_factor(&self, enabled: bool) {
        self.server.data().two_factor = enabled;
    }

    pub fn requests(&self) -> Vec<String> {
        self.server.data().requests.clone()
    }
}

async fn record(State(server): State<Shared>, request: Request, next: Next) -> Response {
    let path = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unknown", MatchedPath::as_str);
    let method = match *request.method() {
        Method::GET => "GET",
        Method::POST => "POST",
        Method::HEAD => "HEAD",
        _ => "OTHER",
    };
    let answer = {
        let mut data = server.data();
        data.requests.push(format!("{method} {path}"));
        data.answers.pop_front()
    };
    match answer {
        Some(answer) => answer,
        None => next.run(request).await,
    }
}

async fn site() -> impl IntoResponse {
    (
        [(header::VARY, "Accept-Language")],
        Json(json!({
            "name":"示例服务商", "description":"测试用的服务商", "defaultLocale":"zh-CN",
            "images":{"logo":false,"share":false}, "currency":{"code":"CNY","symbol":"¥","digits":2}
        })),
    )
}

async fn providers() -> Json<Value> {
    Json(json!([
        {"id":"email","type":"email_password","name":"邮箱","category":"basic",
         "options":{"allowSignUp":true,"requireEmailVerification":false,"minPasswordLength":8}},
        {"id":"username","type":"username","name":"用户名","category":"basic"},
        {"id":"otp","type":"email_otp","name":"邮箱验证码","category":"basic","options":{"otpLength":6}},
        {"id":"2fa","type":"two_factor","name":"两步验证","category":"security"}
    ]))
}

async fn captcha(State(server): State<Shared>) -> Json<Value> {
    let data = server.data();
    let enabled = !data.scenes.is_empty();
    Json(json!({
        "type": enabled.then_some("turnstile"),
        "siteKey": enabled.then_some("site-key"),
        "scenes": data.scenes,
        "recaptcha": null
    }))
}

fn error(status: StatusCode, code: &str, message: &str) -> Failure {
    (status, Json(json!({"code":code,"message":message})))
}

fn field<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

fn guard(server: &Server, headers: &HeaderMap, scene: &str) -> Result<(), Failure> {
    let exempt = scene == "sign_in"
        && !field(headers, "x-mseek-client").is_empty()
        && field(headers, "sec-fetch-site").is_empty();
    if !exempt
        && field(headers, "x-captcha-response").is_empty()
        && server.data().scenes.iter().any(|item| item == scene)
    {
        return Err(error(
            StatusCode::BAD_REQUEST,
            "MISSING_RESPONSE",
            "Missing CAPTCHA response",
        ));
    }
    if !field(headers, "cookie").is_empty() && field(headers, "origin") != server.origin {
        return Err(error(
            StatusCode::FORBIDDEN,
            "INVALID_ORIGIN",
            "Invalid origin",
        ));
    }
    Ok(())
}

fn user(email: &str) -> Value {
    let (id, name) = if email == EMAIL {
        ("user-1", "Example User")
    } else {
        ("user-2", "User")
    };
    json!({"id":id,"email":email,"name":name,"emailVerified":true,"image":null})
}

fn secret() -> Result<String, Failure> {
    token().map_err(|_| {
        error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "INTERNAL_ERROR",
            "Token generation failed",
        )
    })
}

fn session(data: &mut Data, email: &'static str, verified: bool) -> Result<Response, Failure> {
    let raw = secret()?;
    let signed = format!("{raw}.{}", secret()?);
    let mut account = user(email);
    account["twoFactorEnabled"] = json!(email == EMAIL && data.two_factor);
    if email == EMAIL {
        account["username"] = json!("user1");
        account["displayUsername"] = json!("user1");
    }
    let mut body = json!({"token":raw,"user":account});
    if !verified {
        body["redirect"] = json!(false);
        body["url"] = Value::Null;
    }
    let cookie = format!("better-auth.session_token={signed}; Path=/; HttpOnly");
    data.sessions.insert(raw, (email, signed.clone()));
    let mut response = (
        [
            ("set-cookie", cookie),
            ("set-auth-token", signed),
            ("access-control-expose-headers", "set-auth-token".into()),
        ],
        Json(body),
    )
        .into_response();
    if verified {
        response.headers_mut().append(
            header::SET_COOKIE,
            HeaderValue::from_static("better-auth.two_factor=; Max-Age=0; Path=/"),
        );
    }
    Ok(response)
}

async fn password(
    State(server): State<Shared>,
    path: MatchedPath,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Response, Failure> {
    guard(&server, &headers, "sign_in")?;
    let (email, refusal) = if path.as_str().ends_with("/username") {
        let valid = body["username"]
            .as_str()
            .is_some_and(|name| name.eq_ignore_ascii_case("user1"));
        (valid.then_some(EMAIL), "INVALID_USERNAME_OR_PASSWORD")
    } else {
        let email = email_address(&body)?;
        (
            [EMAIL, OTHER].into_iter().find(|item| *item == email),
            "INVALID_EMAIL_OR_PASSWORD",
        )
    };
    let email = email
        .filter(|_| body["password"] == "correct horse battery")
        .ok_or_else(|| {
            error(
                StatusCode::UNAUTHORIZED,
                refusal,
                "Invalid email or password",
            )
        })?;
    let mut data = server.data();
    if email == EMAIL && data.two_factor {
        let challenge = format!("2fa-{}.{}", secret()?, secret()?);
        let cookie = format!(
            "better-auth.two_factor={challenge}; Max-Age=600; Path=/; HttpOnly; SameSite=Lax"
        );
        data.challenges
            .insert(challenge, Instant::now() + Duration::from_secs(600));
        return Ok((
            [
                (
                    header::SET_COOKIE,
                    "better-auth.session_token=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax",
                ),
                (header::SET_COOKIE, &cookie),
            ],
            Json(json!({"twoFactorRedirect":true,"twoFactorMethods":["totp"]})),
        )
            .into_response());
    }
    session(&mut data, email, false)
}

fn email_address(body: &Value) -> Result<String, Failure> {
    body["email"]
        .as_str()
        .filter(|email| email.contains('@'))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| error(StatusCode::BAD_REQUEST, "INVALID_EMAIL", "Invalid email"))
}

async fn email_code(
    State(server): State<Shared>,
    path: MatchedPath,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Response, Failure> {
    if path.as_str().ends_with("/send-verification-otp") {
        guard(&server, &headers, "send_code")?;
        let email = email_address(&body)?;
        if body["type"] != "sign-in" {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "VALIDATION_ERROR",
                "Invalid OTP type",
            ));
        }
        server.data().codes.insert(email);
        return Ok(Json(json!({"success":true})).into_response());
    }
    let email = email_address(&body)?;
    let mut data = server.data();
    if !data.codes.contains(&email) {
        return Err(error(StatusCode::BAD_REQUEST, "OTP_EXPIRED", "OTP expired"));
    }
    let invalid = || error(StatusCode::BAD_REQUEST, "INVALID_OTP", "Invalid OTP");
    if body["otp"] != "123456" {
        return Err(invalid());
    }
    data.codes.remove(&email);
    let account = [EMAIL, OTHER]
        .into_iter()
        .find(|item| *item == email)
        .ok_or_else(invalid)?;
    session(&mut data, account, false)
}

async fn verify(
    State(server): State<Shared>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Response, Failure> {
    guard(&server, &headers, "")?;
    let cookie = field(&headers, "cookie")
        .split(';')
        .find_map(|part| part.trim().strip_prefix("better-auth.two_factor="))
        .unwrap_or_default();
    let mut data = server.data();
    data.challenges
        .retain(|_, expires| *expires > Instant::now());
    if !data.challenges.contains_key(cookie) {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "INVALID_TWO_FACTOR_COOKIE",
            "Invalid two factor cookie",
        ));
    }
    if body["code"] != "246810" {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "INVALID_CODE",
            "Invalid code",
        ));
    }
    data.challenges.remove(cookie);
    session(&mut data, EMAIL, true)
}

impl Data {
    fn authenticate<'a>(&self, headers: &'a HeaderMap) -> Result<(&'a str, &'static str), Failure> {
        let unauthorized = || error(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", "Sign in required");
        let bearer = field(headers, "authorization")
            .strip_prefix("Bearer ")
            .ok_or_else(unauthorized)?;
        let raw = bearer.split_once('.').map_or(bearer, |(raw, _)| raw);
        let (email, signed) = self.sessions.get(raw).ok_or_else(unauthorized)?;
        if bearer != raw && bearer != signed {
            return Err(unauthorized());
        }
        Ok((raw, email))
    }
}

async fn sign_out(
    State(server): State<Shared>,
    headers: HeaderMap,
) -> Result<Json<Value>, Failure> {
    let mut data = server.data();
    let (raw, _) = data.authenticate(&headers)?;
    data.sessions.remove(raw);
    Ok(Json(json!({"success":true})))
}

async fn me(State(server): State<Shared>, headers: HeaderMap) -> Result<Json<Value>, Failure> {
    Ok(Json(user(server.data().authenticate(&headers)?.1)))
}

fn owner(id: i64) -> &'static str {
    if id == 11 { OTHER } else { EMAIL }
}

fn missing() -> Failure {
    error(StatusCode::NOT_FOUND, "NOT_FOUND", "Subscription not found")
}

impl Server {
    fn view(&self, id: i64, token: &str, access: &str) -> Value {
        let url = (access != "app")
            .then(|| format!("{}/api/v1/app/proxy/subscriptions/{token}", self.origin));
        let expired = id == 9;
        json!({
            "id": id, "userId": user(owner(id))["id"], "user": null,
            "subscriptionAccess": access, "url": url, "urls": url.as_ref().map(|link| [link]),
            "planId": if expired { "basic" } else { "pro" },
            "planName": if expired { "基础版" } else { "专业版" },
            "status": if expired { "expired" } else { "active" },
            "usable": !expired, "trial": false,
            "startAt": "2026-12-16T08:00:00Z",
            "expireAt": if expired { "2027-01-13T08:00:00Z" } else { "2027-02-14T08:00:00Z" },
            "periodStart": "2027-01-05T08:00:00Z",
            "trafficLimit": 100 * GIB, "extraBytes": 0,
            "upload": GIB, "download": 9 * GIB, "total": 100 * GIB,
            "speedLimit": 0, "deviceLimit": 3, "onlineDevices": 2,
            "resetMode": "purchase_day", "autoRenew": false,
            "createdAt": "2026-12-16T08:00:00Z", "updatedAt": "2027-01-14T08:00:00Z"
        })
    }
}

async fn subscriptions(
    State(server): State<Shared>,
    headers: HeaderMap,
) -> Result<Json<Vec<Value>>, Failure> {
    let data = server.data();
    let (_, email) = data.authenticate(&headers)?;
    Ok(Json(
        server
            .links
            .iter()
            .filter(|(id, _)| owner(*id) == email)
            .map(|(id, token)| server.view(*id, token, data.access))
            .collect(),
    ))
}

async fn subscription(
    State(server): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Json<Value>, Failure> {
    let data = server.data();
    let (_, email) = data.authenticate(&headers)?;
    let (_, token) = server
        .links
        .iter()
        .find(|(key, _)| *key == id && owner(id) == email)
        .ok_or_else(missing)?;
    Ok(Json(server.view(id, token, data.access)))
}

async fn config(
    State(server): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<Response, Failure> {
    let data = server.data();
    let (_, email) = data.authenticate(&headers)?;
    if data.access == "link" {
        return Err(error(
            StatusCode::FORBIDDEN,
            "SUBSCRIPTION_APP_DISABLED",
            "Pulled through links for now",
        ));
    }
    if owner(id) != email || !server.links.iter().any(|(key, _)| *key == id) {
        return Err(missing());
    }
    Ok(rendered(server.config))
}

async fn link(
    State(server): State<Shared>,
    Path(token): Path<String>,
) -> Result<Response, Failure> {
    if server.data().access == "app" {
        return Err(error(
            StatusCode::FORBIDDEN,
            "SUBSCRIPTION_LINK_DISABLED",
            "Subscription links are turned off",
        ));
    }
    if !server.links.iter().any(|(_, key)| *key == token) {
        return Err(missing());
    }
    Ok(rendered(server.config))
}

fn rendered(yaml: &'static str) -> Response {
    (
        [
            ("content-type", "text/yaml; charset=utf-8"),
            ("profile-update-interval", "24"),
            (
                "subscription-userinfo",
                "upload=1073741824; download=9663676416; total=107374182400; expire=1802592000",
            ),
            (
                "content-disposition",
                "attachment; filename*=UTF-8''%E7%A4%BA%E4%BE%8B%E6%9C%8D%E5%8A%A1%E5%95%86.yaml",
            ),
            ("cache-control", "no-store"),
        ],
        yaml,
    )
        .into_response()
}
