mod oauth;
use crate::{
    BackupEntry, BackupError, BackupProvider, Counts, Snapshot, SnapshotInfo,
    provider::{blocking, filename, newest, owned},
    snapshot::{LIMIT, fit},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use net::{HttpClient, Policy, Redirects, Response};
pub use oauth::{LoopbackRedirect, OAuthRedirect};
use reqwest::{Method, Request, header};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{sync::Arc, time::Duration};
use store::secrets::{CredentialStore, GoogleToken, Secret};
use tokio::sync::Mutex;
use url::Url;

const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
const API: &str = "https://www.googleapis.com";
const AUTH: &str = "https://oauth2.googleapis.com";
const META: usize = 4 * 1024 * 1024;
type Result<T> = std::result::Result<T, BackupError>;
fn failed() -> BackupError {
    BackupError::Transfer("invalid_response".into())
}
fn random() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| BackupError::Unavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn text(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(failed)
}
fn json_body(response: Response) -> Result<Value> {
    serde_json::from_slice(&response.body).map_err(|_| failed())
}
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}
fn check(response: Response) -> Result<Response> {
    if response.truncated {
        return Err(BackupError::TooLarge);
    }
    if (200..300).contains(&response.status) {
        return Ok(response);
    }
    let status = response.status;
    let body = json_body(response).unwrap_or_default();
    Err(
        match (status, body["error"]["errors"][0]["reason"].as_str()) {
            (404, _) => BackupError::NotFound,
            (401, _) => BackupError::NotSignedIn,
            (_, Some("storageQuotaExceeded" | "quotaExceeded")) => BackupError::Full,
            (408 | 429 | 500..=599, _)
            | (_, Some("rateLimitExceeded" | "userRateLimitExceeded")) => BackupError::Unreachable,
            _ if body["error"] == "invalid_grant" => BackupError::NotSignedIn,
            _ => failed(),
        },
    )
}
#[derive(Serialize, Deserialize)]
struct Grant {
    account: String,
    refresh_token: String,
    client_id: String,
}
pub struct GoogleDriveProvider {
    client: HttpClient,
    client_id: String,
    secret: Option<Secret>,
    redirect: Arc<dyn OAuthRedirect>,
    credentials: Arc<dyn CredentialStore>,
    access: Mutex<Option<Secret>>,
    #[cfg(feature = "testing")]
    origin: Option<String>,
}
impl GoogleDriveProvider {
    pub fn new(
        client: HttpClient,
        client_id: String,
        redirect: Arc<dyn OAuthRedirect>,
        credentials: Arc<dyn CredentialStore>,
    ) -> Self {
        Self {
            client,
            client_id: client_id.trim().into(),
            secret: None,
            redirect,
            credentials,
            access: Mutex::default(),
            #[cfg(feature = "testing")]
            origin: None,
        }
    }
    pub fn with_client_secret(mut self, secret: Secret) -> Self {
        self.secret = Some(secret);
        self
    }
    #[cfg(feature = "testing")]
    pub fn with_loopback_server(mut self, port: u16) -> Self {
        self.origin = Some(format!("http://127.0.0.1:{port}"));
        self
    }
    fn url(&self, origin: &str, path: &str) -> Url {
        #[cfg(feature = "testing")]
        let origin = self.origin.as_deref().unwrap_or(origin);
        Url::parse(&format!("{origin}{path}")).unwrap()
    }
    async fn vault<T: Send + 'static>(
        &self,
        operation: impl FnOnce(
            GoogleToken<'_>,
        ) -> std::result::Result<T, store::secrets::CredentialError>
        + Send
        + 'static,
    ) -> Result<T> {
        let credentials = self.credentials.clone();
        blocking(move || {
            operation(GoogleToken(credentials.as_ref())).map_err(|_| BackupError::Credentials)
        })
        .await
    }
    async fn grant(&self) -> Result<Grant> {
        let value = self
            .vault(|vault| vault.read())
            .await?
            .ok_or(BackupError::NotSignedIn)?;
        serde_json::from_str::<Grant>(value.expose())
            .ok()
            .filter(|grant| {
                grant.client_id == self.client_id
                    && !grant.refresh_token.is_empty()
                    && !grant.account.is_empty()
            })
            .ok_or(BackupError::NotSignedIn)
    }
    async fn send(
        &self,
        request: Request,
        bearer: Option<&Secret>,
        max_body: usize,
    ) -> Result<Response> {
        let mut policy = Policy {
            user_agent: format!("MSeek/{} ({})", product::version(), std::env::consts::OS),
            timeout: Duration::from_secs(60),
            max_body,
            redirects: Redirects::Never,
            headers: vec![],
            scrub: vec![],
        };
        if let Some(token) = bearer {
            policy
                .headers
                .push((header::AUTHORIZATION, format!("Bearer {}", token.expose())))
        }
        self.client
            .send(request, &policy)
            .await
            .map_err(|_| BackupError::Unreachable)
    }
    async fn form(&self, path: &str, fields: &[(&str, &str)]) -> Result<Response> {
        let body = {
            let mut form = url::form_urlencoded::Serializer::new(String::new());
            form.extend_pairs(fields);
            if path == "/token" {
                form.append_pair("client_id", &self.client_id);
                if let Some(secret) = &self.secret {
                    form.append_pair("client_secret", secret.expose());
                }
            }
            form.finish()
        };
        let mut request = Request::new(Method::POST, self.url(AUTH, path));
        request.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/x-www-form-urlencoded"),
        );
        *request.body_mut() = Some(body.into());
        check(self.send(request, None, META).await?)
    }
    async fn drive(&self, request: Request, limit: usize) -> Result<Response> {
        let mut access = self.access.lock().await;
        for attempt in 0..2 {
            if access.is_none() {
                let grant = self.grant().await?;
                let response = self
                    .form(
                        "/token",
                        &[
                            ("grant_type", "refresh_token"),
                            ("refresh_token", &grant.refresh_token),
                        ],
                    )
                    .await;
                if matches!(response, Err(BackupError::NotSignedIn)) {
                    self.vault(|vault| vault.delete()).await?;
                }
                *access = Some(Secret::new(
                    text(&json_body(response?)?["access_token"])?.into(),
                ));
            }
            let response = self
                .send(
                    request.try_clone().ok_or_else(failed)?,
                    access.as_ref(),
                    limit,
                )
                .await?;
            if response.status != 401 {
                return check(response);
            }
            *access = None;
            if attempt == 1 {
                self.vault(|vault| vault.delete()).await?;
            }
        }
        Err(BackupError::NotSignedIn)
    }
}
fn entry(file: &Value) -> Option<BackupEntry> {
    let id = file["id"].as_str()?;
    let props = &file["appProperties"];
    if !valid_id(id) || !owned(file["name"].as_str()?) || props["version"] != "3" {
        return None;
    }
    let created_at: f64 = props["created_at"].as_str()?.parse().ok()?;
    if !created_at.is_finite() || created_at < 0. {
        return None;
    }
    Some(BackupEntry {
        id: id.into(),
        size: file["size"].as_str()?.parse().ok()?,
        info: SnapshotInfo {
            created_at,
            device: props["device"].as_str()?.into(),
            app_version: props["app_version"].as_str()?.into(),
            counts: Counts {
                profiles: props["profiles"].as_str()?.parse().ok()?,
                plans: props["plans"].as_str()?.parse().ok()?,
            },
        },
    })
}
#[async_trait::async_trait]
impl BackupProvider for GoogleDriveProvider {
    fn kind(&self) -> &str {
        "google_drive"
    }
    async fn account(&self) -> Option<String> {
        self.grant().await.ok().map(|grant| grant.account)
    }
    async fn sign_in(&self) -> Result<String> {
        if self.client_id.is_empty() {
            return Err(BackupError::Unavailable);
        }
        let mut access = self.access.lock().await;
        self.vault(|vault| vault.read()).await?;
        let verifier = random()?;
        let state = random()?;
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let mut url = self.url("https://accounts.google.com", "/o/oauth2/v2/auth");
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.client_id.as_str()),
            ("scope", SCOPE),
            ("response_type", "code"),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", &state),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
        let (code, uri) = tokio::time::timeout(
            Duration::from_secs(180),
            self.redirect.authorize_flow(url, &state),
        )
        .await
        .map_err(|_| BackupError::SignInTimedOut)??;
        if code.is_empty() {
            return Err(BackupError::NotAuthorized);
        }
        let tokens = json_body(
            self.form(
                "/token",
                &[
                    ("grant_type", "authorization_code"),
                    ("code", &code),
                    ("code_verifier", &verifier),
                    ("redirect_uri", &uri),
                ],
            )
            .await?,
        )?;
        if !tokens["scope"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .any(|scope| scope == SCOPE)
        {
            return Err(BackupError::NotAuthorized);
        }
        let token = Secret::new(text(&tokens["access_token"])?.into());
        let refresh_token = text(&tokens["refresh_token"])?.into();
        let about = Request::new(
            Method::GET,
            self.url(API, "/drive/v3/about?fields=user(emailAddress,displayName)"),
        );
        let about = json_body(check(self.send(about, Some(&token), META).await?)?)?;
        let user = &about["user"];
        let account = text(&user["emailAddress"])
            .or_else(|_| text(&user["displayName"]))?
            .to_owned();
        let grant = Secret::new(
            serde_json::to_string(&Grant {
                account: account.clone(),
                refresh_token,
                client_id: self.client_id.clone(),
            })
            .map_err(|_| failed())?,
        );
        self.vault(move |vault| vault.write(&grant)).await?;
        *access = Some(token);
        Ok(account)
    }
    async fn sign_out(&self) -> Result<()> {
        let mut access = self.access.lock().await;
        let grant = self.grant().await;
        self.vault(|vault| vault.delete()).await?;
        *access = None;
        if let Ok(grant) = grant {
            let _ = self
                .form("/revoke", &[("token", &grant.refresh_token)])
                .await;
        }
        Ok(())
    }
    async fn upload(&self, snapshot: &Snapshot) -> Result<BackupEntry> {
        let info = snapshot.info();
        let boundary = random()?;
        let metadata = json!({
            "name": filename(),
            "parents": ["appDataFolder"],
            "appProperties": {
                "version": "3",
                "device": fit("device", &info.device),
                "app_version": fit("app_version", &info.app_version),
                "created_at": info.created_at.to_string(),
                "profiles": info.counts.profiles.to_string(),
                "plans": info.counts.plans.to_string()
            }
        });
        let mut body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n\
             {metadata}\r\n--{boundary}\r\nContent-Type: application/json\r\n\r\n"
        )
        .into_bytes();
        let data = snapshot.encode();
        let size = data.len() as u64;
        body.extend(data);
        body.extend(format!("\r\n--{boundary}--\r\n").bytes());
        let mut request = Request::new(
            Method::POST,
            self.url(API, "/upload/drive/v3/files?uploadType=multipart&fields=id"),
        );
        request.headers_mut().insert(
            header::CONTENT_TYPE,
            format!("multipart/related; boundary={boundary}")
                .parse()
                .map_err(|_| failed())?,
        );
        *request.body_mut() = Some(body.into());
        let response = json_body(self.drive(request, META).await?)?;
        let id = text(&response["id"])?;
        if !valid_id(id) {
            return Err(failed());
        }
        Ok(BackupEntry {
            id: id.into(),
            info,
            size,
        })
    }
    async fn list(&self) -> Result<Vec<BackupEntry>> {
        let mut entries = vec![];
        let mut pages = std::collections::HashSet::new();
        let mut page = String::new();
        loop {
            let mut url = self.url(API, "/drive/v3/files");
            url.query_pairs_mut().extend_pairs([
                ("spaces", "appDataFolder"),
                ("q", "trashed = false"),
                ("fields", "nextPageToken,files(id,name,size,appProperties)"),
            ]);
            if !page.is_empty() {
                url.query_pairs_mut().append_pair("pageToken", &page);
            }
            let response = json_body(self.drive(Request::new(Method::GET, url), META).await?)?;
            entries.extend(
                response["files"]
                    .as_array()
                    .ok_or_else(failed)?
                    .iter()
                    .filter_map(entry),
            );
            let Some(next) = response["nextPageToken"]
                .as_str()
                .filter(|next| !next.is_empty())
            else {
                break;
            };
            page = next.into();
            if !pages.insert(page.clone()) || pages.len() > 1000 {
                return Err(failed());
            }
        }
        newest(&mut entries);
        Ok(entries)
    }
    async fn download(&self, id: &str) -> Result<Snapshot> {
        if !valid_id(id) {
            return Err(BackupError::NotFound);
        }
        let request = Request::new(
            Method::GET,
            self.url(API, &format!("/drive/v3/files/{id}?alt=media")),
        );
        Snapshot::decode(&self.drive(request, LIMIT).await?.body)
    }
    async fn delete(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Ok(());
        }
        let request = Request::new(
            Method::DELETE,
            self.url(API, &format!("/drive/v3/files/{id}")),
        );
        match self.drive(request, META).await {
            Ok(_) | Err(BackupError::NotFound) => Ok(()),
            Err(error) => Err(error),
        }
    }
}
