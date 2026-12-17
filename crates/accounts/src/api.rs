use super::*;
use ProviderCode::*;
use net::{HeaderMap, Policy, Redirects, Request, Response};
use reqwest::{Method, header};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use wire::Body;

#[cfg(test)]
mod tests;
mod wire;

const MAX_JSON: usize = 1 << 20;
const MAX_CONFIG: usize = protocol::frame::MAX_REQUEST - MAX_JSON;
const SUBSCRIPTIONS: &str = "/api/v1/app/billing/subscriptions";

#[derive(Clone, Copy, PartialEq, Eq)]
enum PanelKind {
    Mseek,
    Cboard,
}

pub struct HttpProviderApi {
    client: net::HttpClient,
    platform: product::ClientPlatform,
    locale: Arc<dyn Fn() -> String + Send + Sync>,
    now: fn() -> f64,
    kinds: Mutex<HashMap<String, PanelKind>>,
}

#[derive(Clone, Copy)]
enum Endpoint<'a> {
    Site,
    Public,
    Captcha,
    Auth(ProviderCode),
    Verify(&'a TwoFactorChallenge),
    Account(&'a Secret),
    SignOut(&'a Secret),
    Subscription(&'a Secret),
    Config(&'a Secret),
    Link,
}

fn error(code: ProviderCode, message: impl Into<String>) -> ProviderError {
    ProviderError {
        code,
        message: message.into(),
        retry_after: None,
    }
}

fn http_time(value: &str) -> Option<f64> {
    let time = httpdate::parse_http_date(value).ok()?;
    Some(time.duration_since(UNIX_EPOCH).ok()?.as_secs_f64())
}

fn retry_after(headers: &HeaderMap, now: f64) -> Option<f64> {
    let value = headers.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    let seconds = if value.len() <= 10 && value.bytes().all(|byte| byte.is_ascii_digit()) {
        value.parse::<u64>().ok()? as f64
    } else {
        http_time(value)? - now
    };
    Some(seconds.clamp(0., 86400.))
}

fn rejected(status: u16, code: &str, fallback: ProviderCode) -> ProviderCode {
    match code {
        "INVALID_EMAIL_OR_PASSWORD"
        | "INVALID_USERNAME_OR_PASSWORD"
        | "INVALID_EMAIL"
        | "INVALID_USERNAME"
        | "USERNAME_TOO_SHORT"
        | "USERNAME_TOO_LONG"
        | "PASSWORD_TOO_LONG"
        | "USER_NOT_FOUND" => SignInFailed,
        "EMAIL_NOT_VERIFIED" => EmailUnverified,
        "INVALID_OTP" | "OTP_EXPIRED" | "TOO_MANY_ATTEMPTS" => CodeInvalid,
        "INVALID_CODE" | "TOO_MANY_ATTEMPTS_REQUEST_NEW_CODE" => TwoFactorInvalid,
        "INVALID_TWO_FACTOR_COOKIE" => TwoFactorExpired,
        "MISSING_RESPONSE" | "VERIFICATION_FAILED" => CaptchaRequired,
        "EMAIL_PASSWORD_DISABLED" => SignInUnsupported,
        "VALIDATION_ERROR" => fallback,
        "" | "FORBIDDEN" if status == 403 => AccountDisabled,
        _ if status == 401 => fallback,
        _ if status == 404 => SignInUnsupported,
        _ => BadResponse,
    }
}

impl Endpoint<'_> {
    fn failure(self, reply: &Response, now: f64, secrets: &[String]) -> ProviderError {
        let status = reply.status;
        let code = wire::error_code(reply);
        let mut detail = format!("HTTP {status}");
        let echoed = |part: &str| !part.is_empty() && code.contains(part);
        let echoes_link = matches!(self, Self::Link)
            && (reply.final_url.path().split('/').any(echoed)
                || reply
                    .final_url
                    .query_pairs()
                    .any(|(_, value)| echoed(&value)));
        if !code.is_empty() && !echoes_link && !secrets.iter().any(|secret| echoed(secret)) {
            detail.push(' ');
            detail.push_str(&code);
        }
        let kind = match status {
            300..400 => return error(BadResponse, format!("redirected ({detail})")),
            429 => {
                return ProviderError {
                    code: RateLimited,
                    message: detail,
                    retry_after: retry_after(&reply.headers, now),
                };
            }
            408 | 500.. => Unreachable,
            _ => match self {
                Self::Site => NotMseek,
                Self::Auth(fallback) => rejected(status, &code, fallback),
                Self::Verify(_) => rejected(status, &code, TwoFactorInvalid),
                Self::Link
                    if status == 404 || status == 403 && code == "SUBSCRIPTION_LINK_DISABLED" =>
                {
                    LinkUnavailable
                }
                Self::Public | Self::Captcha | Self::Link => BadResponse,
                Self::Config(_) if status == 403 && code == "SUBSCRIPTION_APP_DISABLED" => {
                    AppDisabled
                }
                Self::Subscription(_) | Self::Config(_) if status == 404 => SubscriptionMissing,
                _ if status == 401 => SignInRequired,
                _ if status == 403 && matches!(code.as_str(), "" | "FORBIDDEN") => AccountDisabled,
                _ => BadResponse,
            },
        };
        error(kind, detail)
    }
}

fn valid_token(token: &str) -> bool {
    (1..=8192).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_graphic())
}

fn valid_cookie(name: &str, value: &str) -> bool {
    (1..=256).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
        && (1..=4096).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !b"\",;\\".contains(&byte))
}

fn cookies(headers: &HeaderMap, now: f64) -> Vec<(String, Secret)> {
    let mut jar = Vec::new();
    for header in headers.get_all(header::SET_COOKIE) {
        let Ok(text) = header.to_str() else { continue };
        let mut parts = text.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        jar.retain(|(key, _)| key != name);
        let expired = parts
            .filter_map(|part| part.split_once('='))
            .any(|(key, value)| {
                let (key, value) = (key.trim(), value.trim());
                key.eq_ignore_ascii_case("max-age")
                    && value.parse::<i64>().is_ok_and(|age| age <= 0)
                    || key.eq_ignore_ascii_case("expires")
                        && http_time(value).is_some_and(|end| end <= now)
            });
        if valid_cookie(name, value) && !expired {
            jar.push((name.to_owned(), Secret::new(value.to_owned())));
        }
    }
    jar
}

impl HttpProviderApi {
    pub fn new(
        client: net::HttpClient,
        platform: product::ClientPlatform,
        locale: Arc<dyn Fn() -> String + Send + Sync>,
    ) -> Self {
        Self {
            client,
            platform,
            locale,
            now: || {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs_f64()
            },
            kinds: Mutex::new(HashMap::new()),
        }
    }

    fn kind(&self, origin: &Origin) -> Option<PanelKind> {
        self.kinds
            .lock()
            .ok()
            .and_then(|kinds| kinds.get(origin.as_str()).copied())
    }

    fn remember(&self, origin: &Origin, kind: PanelKind) {
        if let Ok(mut kinds) = self.kinds.lock() {
            kinds.insert(origin.as_str().to_owned(), kind);
        }
    }

    fn is_cboard(&self, origin: &Origin, token: Option<&Secret>) -> bool {
        if let Some(kind) = self.kind(origin) {
            return kind == PanelKind::Cboard;
        }
        let Some(token) = token else { return false };
        let text = token.expose();
        let is_jwt = text.len() > 20
            && text.split('.').count() == 3
            && text.split('.').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            });
        if is_jwt {
            self.remember(origin, PanelKind::Cboard);
        }
        is_jwt
    }

    async fn send_cboard(
        &self,
        origin: &Origin,
        method: Method,
        path: &str,
        token: Option<&Secret>,
        body: Option<serde_json::Value>,
        login: bool,
    ) -> Result<Response, ProviderError> {
        let url = origin.page(path);
        let language = (self.locale)();
        let language = match language.as_str() {
            "en" | "en-US" => "en-US",
            _ => "zh-CN",
        };
        let mut headers = vec![
            (header::ACCEPT_LANGUAGE, language.to_owned()),
            (header::ACCEPT, "application/json".into()),
        ];
        let mut scrub = vec![url.to_string(), url.path().to_owned()];
        if let Some(token) = token {
            if !valid_token(token.expose()) {
                return Err(error(SignInRequired, "malformed stored token"));
            }
            headers.push((header::AUTHORIZATION, token.expose().to_owned()));
            scrub.push(token.expose().to_owned());
        }
        let mut request = Request::new(method, url);
        if let Some(body) = body {
            headers.push((header::CONTENT_TYPE, "application/json".into()));
            headers.push((header::ORIGIN, origin.as_str().to_owned()));
            *request.body_mut() = Some(
                serde_json::to_vec(&body)
                    .map_err(|_| error(BadResponse, "invalid request body"))?
                    .into(),
            );
        }
        let policy = Policy {
            user_agent: product::api_user_agent(self.platform),
            max_body: MAX_JSON,
            timeout: Duration::from_secs(30),
            redirects: Redirects::Never,
            headers,
            scrub,
        };
        let reply = self
            .client
            .send(request, &policy)
            .await
            .map_err(|failure| error(Unreachable, failure.code()))?;
        if reply.truncated {
            return Err(error(BadResponse, "answer exceeds size limit"));
        }
        if reply.status == 200 {
            return Ok(reply);
        }
        let status = reply.status;
        let message = wire::cboard_message(&reply);
        let mut detail = format!("HTTP {status}");
        if !message.is_empty() {
            detail.push_str(&format!(": {message}"));
        }
        if status == 429 {
            return Err(ProviderError {
                code: RateLimited,
                message: detail,
                retry_after: retry_after(&reply.headers, (self.now)()),
            });
        }
        if login {
            let code = if status == 403 {
                AccountDisabled
            } else {
                SignInFailed
            };
            return Err(error(
                code,
                if status == 403 {
                    detail
                } else {
                    format!("HTTP {status}")
                },
            ));
        }
        let code = if matches!(status, 401 | 403) {
            SignInRequired
        } else {
            BadResponse
        };
        Err(error(code, detail))
    }

    async fn cboard_site(&self, origin: &Origin) -> Result<Site, ProviderError> {
        let reply = self
            .send_cboard(
                origin,
                Method::GET,
                "/api/v1/guest/comm/config",
                None,
                None,
                false,
            )
            .await
            .map_err(|failure| {
                if matches!(failure.code, BadResponse | SignInRequired) {
                    error(NotMseek, "not a Cboard panel")
                } else {
                    failure
                }
            })?;
        let config =
            wire::cboard_config(&reply).map_err(|_| error(NotMseek, "not a Cboard panel"))?;
        let host = Url::parse(origin.as_str())
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_default();
        Ok(config.site(&host))
    }

    async fn cboard_account(
        &self,
        origin: &Origin,
        token: &Secret,
    ) -> Result<Account, ProviderError> {
        let reply = self
            .send_cboard(
                origin,
                Method::GET,
                "/api/v1/user/info",
                Some(token),
                None,
                false,
            )
            .await?;
        wire::cboard_user(&reply)
    }

    async fn cboard_subscribe(
        &self,
        origin: &Origin,
        token: &Secret,
    ) -> Result<RemoteSubscription, ProviderError> {
        let reply = self
            .send_cboard(
                origin,
                Method::GET,
                "/api/v1/user/getSubscribe",
                Some(token),
                None,
                false,
            )
            .await?;
        wire::cboard_subscription(&reply, (self.now)(), origin.as_str())
    }

    async fn send(
        &self,
        url: Url,
        endpoint: Endpoint<'_>,
        body: Option<Body<'_>>,
    ) -> Result<Response, ProviderError> {
        let download = matches!(endpoint, Endpoint::Config(_) | Endpoint::Link);
        let language = (self.locale)();
        let language = match language.as_str() {
            "en" | "en-US" => "en-US",
            _ => "zh-CN",
        };
        let mut headers = vec![(header::ACCEPT_LANGUAGE, language.to_owned())];
        let mut scrub = vec![url.to_string(), url.path().to_owned()];
        if let Some(query) = url.query() {
            scrub.push(query.to_owned());
        }
        if !matches!(endpoint, Endpoint::Link) {
            headers.push((
                net::HeaderName::from_static("x-mseek-client"),
                product::client_header(self.platform).into(),
            ));
        }
        if !download {
            headers.push((header::ACCEPT, "application/json".into()));
        }
        match endpoint {
            Endpoint::Account(token)
            | Endpoint::SignOut(token)
            | Endpoint::Subscription(token)
            | Endpoint::Config(token) => {
                if !valid_token(token.expose()) {
                    return Err(error(SignInRequired, "malformed stored token"));
                }
                headers.push((header::AUTHORIZATION, format!("Bearer {}", token.expose())));
                scrub.push(token.expose().to_owned());
            }
            Endpoint::Verify(challenge) => {
                let mut pairs = Vec::new();
                for (name, value) in &challenge.cookies {
                    if !valid_cookie(name, value.expose()) {
                        return Err(error(TwoFactorExpired, "malformed cookie"));
                    }
                    pairs.push(format!("{name}={}", value.expose()));
                    scrub.push(value.expose().to_owned());
                }
                headers.push((header::COOKIE, pairs.join("; ")));
            }
            _ => {}
        }
        let request = if let Some(body) = body {
            headers.push((header::ORIGIN, url.origin().ascii_serialization()));
            headers.push((header::CONTENT_TYPE, "application/json".into()));
            let mut request = Request::new(Method::POST, url);
            scrub.extend(body.secret().map(str::to_owned));
            *request.body_mut() = Some(
                serde_json::to_vec(&body)
                    .map_err(|_| error(BadResponse, "invalid request"))?
                    .into(),
            );
            request
        } else {
            Request::new(Method::GET, url)
        };
        let policy = Policy {
            user_agent: if download {
                product::config_user_agent(self.platform)
            } else {
                product::api_user_agent(self.platform)
            },
            max_body: if download { MAX_CONFIG } else { MAX_JSON },
            timeout: Duration::from_secs(30),
            redirects: Redirects::Never,
            headers,
            scrub,
        };
        let reply = self
            .client
            .send(request, &policy)
            .await
            .map_err(|failure| error(Unreachable, failure.code()))?;
        match (endpoint, reply.status) {
            (Endpoint::Captcha, 404) | (Endpoint::SignOut(_), 401) => Ok(reply),
            (_, 200) if reply.truncated => Err(error(
                if matches!(endpoint, Endpoint::Site) {
                    NotMseek
                } else {
                    BadResponse
                },
                "answer exceeds size limit",
            )),
            (_, 200) => Ok(reply),
            _ => Err(endpoint.failure(&reply, (self.now)(), &policy.scrub)),
        }
    }

    async fn signed_in(
        &self,
        origin: &Origin,
        identifier: &str,
        reply: Response,
    ) -> Result<SignInOutcome, ProviderError> {
        let answer: wire::Answer = wire::read(&reply, BadResponse)?;
        if answer.two_factor_redirect == Some(true) {
            let now = (self.now)();
            let cookies = cookies(&reply.headers, now);
            if cookies.is_empty() {
                return Err(error(BadResponse, "no two-factor cookie"));
            }
            return Ok(SignInOutcome::TwoFactor(TwoFactorChallenge {
                origin: origin.clone(),
                identifier: identifier.into(),
                cookies,
                expires_at: now + 600.,
                methods: answer
                    .two_factor_methods
                    .filter(|methods| !methods.is_empty())
                    .unwrap_or_else(|| vec!["totp".into()]),
            }));
        }
        self.session(origin, &reply.headers, answer)
            .await
            .map(SignInOutcome::Session)
    }

    async fn session(
        &self,
        origin: &Origin,
        headers: &HeaderMap,
        answer: wire::Answer,
    ) -> Result<Session, ProviderError> {
        let token = match headers
            .get("set-auth-token")
            .filter(|header| !header.is_empty())
        {
            Some(header) => header.to_str().ok(),
            None => answer.token.as_deref(),
        }
        .filter(|token| valid_token(token))
        .ok_or_else(|| error(BadResponse, "invalid session token"))?;
        let token = Secret::new(token.into());
        let account = match answer.user {
            Some(user) => user.account()?,
            None => self.account(origin, &token).await?,
        };
        Ok(Session {
            origin: origin.clone(),
            token,
            account,
        })
    }
}

fn check_id(id: i64) -> Result<(), ProviderError> {
    if id <= 0 {
        return Err(error(SubscriptionMissing, "invalid subscription id"));
    }
    Ok(())
}

#[async_trait::async_trait]
impl ProviderApi for HttpProviderApi {
    async fn site(&self, origin: &Origin) -> Result<Site, ProviderError> {
        if self.kind(origin) == Some(PanelKind::Cboard) {
            return self.cboard_site(origin).await;
        }
        let mseek = match self
            .send(origin.page("/api/v1/app/site"), Endpoint::Site, None)
            .await
        {
            Ok(reply) => match wire::read::<wire::Panel>(&reply, NotMseek).and_then(|p| p.site()) {
                Ok(site) => {
                    self.remember(origin, PanelKind::Mseek);
                    return Ok(site);
                }
                Err(failure) => failure,
            },
            Err(failure) => failure,
        };
        if mseek.code != NotMseek {
            return Err(mseek);
        }
        match self.cboard_site(origin).await {
            Ok(site) => {
                self.remember(origin, PanelKind::Cboard);
                Ok(site)
            }
            Err(failure) if failure.code == NotMseek => Err(mseek),
            Err(failure) => Err(failure),
        }
    }

    async fn sign_in_options(&self, origin: &Origin) -> Result<SignInOptions, ProviderError> {
        if self.kind(origin) == Some(PanelKind::Cboard) {
            return Ok(SignInOptions {
                methods: vec!["email_password".into()],
                ..SignInOptions::default()
            });
        }
        let providers = self
            .send(
                origin.page("/api/v1/app/auth-settings/providers"),
                Endpoint::Public,
                None,
            )
            .await?;
        let mut options = wire::options(&providers)?;
        let captcha = self
            .send(origin.page("/api/v1/app/captcha"), Endpoint::Captcha, None)
            .await?;
        if captcha.status == 200 {
            options.captcha = wire::read::<wire::Captcha>(&captcha, BadResponse)?
                .scenes
                .unwrap_or_default();
        }
        Ok(options)
    }

    async fn sign_in_password(
        &self,
        origin: &Origin,
        identifier: &str,
        password: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        if self.kind(origin) == Some(PanelKind::Cboard) {
            let reply = self
                .send_cboard(
                    origin,
                    Method::POST,
                    "/api/v1/passport/auth/login",
                    None,
                    Some(serde_json::json!({
                        "email": identifier.trim(),
                        "password": password,
                    })),
                    true,
                )
                .await?;
            let login = wire::cboard_login(&reply)?;
            if !valid_token(&login.auth_data) {
                return Err(error(BadResponse, "invalid session token"));
            }
            let token = Secret::new(login.auth_data);
            let account = self.cboard_account(origin, &token).await?;
            return Ok(SignInOutcome::Session(Session {
                origin: origin.clone(),
                token,
                account,
            }));
        }
        let identifier = identifier.trim();
        let (path, body) = if identifier.contains('@') {
            (
                "/api/auth/sign-in/email",
                Body::Email {
                    email: identifier,
                    password,
                },
            )
        } else {
            (
                "/api/auth/sign-in/username",
                Body::Username {
                    username: identifier,
                    password,
                },
            )
        };
        let reply = self
            .send(origin.page(path), Endpoint::Auth(SignInFailed), Some(body))
            .await?;
        self.signed_in(origin, identifier, reply).await
    }

    async fn send_email_code(&self, origin: &Origin, email: &str) -> Result<(), ProviderError> {
        if self.kind(origin) == Some(PanelKind::Cboard) {
            return Err(error(
                SignInUnsupported,
                "Cboard supports password sign-in only",
            ));
        }
        self.send(
            origin.page("/api/auth/email-otp/send-verification-otp"),
            Endpoint::Auth(SignInFailed),
            Some(Body::Send {
                email: email.trim(),
                r#type: "sign-in",
            }),
        )
        .await?;
        Ok(())
    }

    async fn sign_in_email_code(
        &self,
        origin: &Origin,
        email: &str,
        code: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        if self.kind(origin) == Some(PanelKind::Cboard) {
            return Err(error(
                SignInUnsupported,
                "Cboard supports password sign-in only",
            ));
        }
        let email = email.trim();
        let reply = self
            .send(
                origin.page("/api/auth/sign-in/email-otp"),
                Endpoint::Auth(CodeInvalid),
                Some(Body::Otp {
                    email,
                    otp: code.trim(),
                }),
            )
            .await?;
        self.signed_in(origin, email, reply).await
    }

    async fn verify_totp(
        &self,
        challenge: &TwoFactorChallenge,
        code: &str,
    ) -> Result<Session, ProviderError> {
        if self.kind(&challenge.origin) == Some(PanelKind::Cboard) {
            return Err(error(
                TwoFactorExpired,
                "cboard has no two-factor challenge",
            ));
        }
        if challenge.cookies.is_empty()
            || !challenge.expires_at.is_finite()
            || (self.now)() >= challenge.expires_at
        {
            return Err(error(TwoFactorExpired, "expired two-factor challenge"));
        }
        let reply = self
            .send(
                challenge.origin.page("/api/auth/two-factor/verify-totp"),
                Endpoint::Verify(challenge),
                Some(Body::Verify { code: code.trim() }),
            )
            .await?;
        self.session(
            &challenge.origin,
            &reply.headers,
            wire::read(&reply, BadResponse)?,
        )
        .await
    }

    async fn account(&self, origin: &Origin, token: &Secret) -> Result<Account, ProviderError> {
        if self.is_cboard(origin, Some(token)) {
            return self.cboard_account(origin, token).await;
        }
        let reply = self
            .send(
                origin.page("/api/v1/app/me"),
                Endpoint::Account(token),
                None,
            )
            .await?;
        wire::read::<wire::User>(&reply, BadResponse)?.account()
    }

    async fn sign_out(&self, origin: &Origin, token: &Secret) -> Result<(), ProviderError> {
        if self.is_cboard(origin, Some(token)) {
            return Ok(());
        }
        self.send(
            origin.page("/api/auth/sign-out"),
            Endpoint::SignOut(token),
            Some(Body::SignOut {}),
        )
        .await?;
        Ok(())
    }

    async fn subscriptions(
        &self,
        origin: &Origin,
        token: &Secret,
    ) -> Result<Vec<RemoteSubscription>, ProviderError> {
        if self.is_cboard(origin, Some(token)) {
            return Ok(vec![self.cboard_subscribe(origin, token).await?]);
        }
        let reply = self
            .send(origin.page(SUBSCRIPTIONS), Endpoint::Account(token), None)
            .await?;
        wire::subscriptions(&reply)
    }

    async fn subscription(
        &self,
        origin: &Origin,
        token: &Secret,
        id: i64,
    ) -> Result<RemoteSubscription, ProviderError> {
        check_id(id)?;
        if self.is_cboard(origin, Some(token)) {
            let item = self.cboard_subscribe(origin, token).await?;
            if item.id != id {
                return Err(error(SubscriptionMissing, "different subscription id"));
            }
            return Ok(item);
        }
        let reply = self
            .send(
                origin.page(&format!("{SUBSCRIPTIONS}/{id}")),
                Endpoint::Subscription(token),
                None,
            )
            .await?;
        let item = wire::subscription(wire::read(&reply, BadResponse)?)?;
        if item.id != id {
            return Err(error(BadResponse, "different subscription id"));
        }
        Ok(item)
    }

    async fn config(
        &self,
        origin: &Origin,
        token: &Secret,
        id: i64,
    ) -> Result<Response, ProviderError> {
        check_id(id)?;
        if self.is_cboard(origin, Some(token)) {
            let item = self.cboard_subscribe(origin, token).await?;
            if item.id != id {
                return Err(error(SubscriptionMissing, "different subscription id"));
            }
            let url = item
                .url
                .ok_or_else(|| error(LinkUnavailable, "cboard subscription has no URL"))?;
            return self.link(&url).await;
        }
        self.send(
            origin.page(&format!("/api/v1/app/proxy/subscriptions/{id}/config")),
            Endpoint::Config(token),
            None,
        )
        .await
    }

    async fn link(&self, url: &Secret) -> Result<Response, ProviderError> {
        let invalid = || error(LinkUnavailable, "invalid subscription link");
        let text = url.expose().trim();
        let (_, rest) = text.split_once("://").ok_or_else(invalid)?;
        let authority = rest.split(['/', '?', '#']).next().ok_or_else(invalid)?;
        if authority.is_empty()
            || authority.contains('@')
            || text.contains('\\')
            || text.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(invalid());
        }
        let url = Url::parse(text).map_err(|_| invalid())?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.has_host()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(invalid());
        }
        self.send(url, Endpoint::Link, None).await
    }
}
