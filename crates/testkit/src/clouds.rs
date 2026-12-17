use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use backup::{
    BackupEntry, BackupError, BackupProvider, ICloudLibrary, MemoryProvider, OAuthRedirect,
    Snapshot,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};
use url::Url;

pub struct FakeICloud {
    pub storage: MemoryProvider,
    pub failure: Mutex<Option<BackupError>>,
    pub list_failure: Mutex<Option<BackupError>>,
    pub gate: tokio::sync::Mutex<()>,
}
impl Default for FakeICloud {
    fn default() -> Self {
        Self {
            storage: MemoryProvider::new("cloud-account".into()),
            failure: Mutex::default(),
            list_failure: Mutex::default(),
            gate: tokio::sync::Mutex::new(()),
        }
    }
}
#[async_trait::async_trait]
impl ICloudLibrary for FakeICloud {
    async fn status(&self) -> Result<Option<String>, BackupError> {
        Ok(self.storage.account().await)
    }
    async fn save(&self, data: Vec<u8>) -> Result<String, BackupError> {
        let _guard = self.gate.lock().await;
        if let Some(error) = self.failure.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self.storage.upload(&Snapshot::decode(&data)?).await?.id)
    }
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError> {
        if let Some(error) = self.list_failure.lock().unwrap().clone() {
            return Err(error);
        }
        self.storage.list().await
    }
    async fn download(&self, id: &str) -> Result<Vec<u8>, BackupError> {
        Ok(self.storage.download(id).await?.encode())
    }
    async fn delete(&self, id: &str) -> Result<(), BackupError> {
        self.storage.delete(id).await
    }
}

#[derive(Default)]
struct Data {
    account: String,
    challenge: Option<(String, String)>,
    access: String,
    refresh: String,
    serial: usize,
    files: BTreeMap<String, (Value, Vec<u8>)>,
    failure: Option<(StatusCode, Value)>,
    scope: Option<String>,
    pub refreshes: usize,
}
type Shared = Arc<Mutex<Data>>;
pub struct FakeGoogle {
    pub browser: tokio::sync::Mutex<()>,
    pub port: u16,
    data: Shared,
    server: Option<tokio::task::JoinHandle<()>>,
}
impl Drop for FakeGoogle {
    fn drop(&mut self) {
        self.stop()
    }
}
impl FakeGoogle {
    pub fn offline(account: String) -> Self {
        Self {
            browser: tokio::sync::Mutex::new(()),
            port: 0,
            data: Arc::new(Mutex::new(Data {
                account,
                ..Data::default()
            })),
            server: None,
        }
    }
    pub fn client(&self) -> net::HttpClient {
        let data = self.data.clone();
        net::HttpClient::from_handler(move |request| {
            let data = data.clone();
            Box::pin(async move {
                let uri = request.url().as_str().parse().unwrap();
                let body = request
                    .body()
                    .map(|body| Bytes::copy_from_slice(body.as_bytes().unwrap()))
                    .unwrap_or_default();
                let response = handle(
                    State(data),
                    request.method().clone(),
                    uri,
                    request.headers().clone(),
                    body,
                )
                .await;
                let (parts, body) = response.into_parts();
                let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
                Ok(axum::http::Response::from_parts(parts, bytes).into())
            })
        })
    }
    pub fn revoked(&self) -> bool {
        self.data.lock().unwrap().refresh.is_empty()
    }
    pub async fn start(account: String) -> std::io::Result<Self> {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let data = Arc::new(Mutex::new(Data {
            account,
            ..Data::default()
        }));
        let router = Router::new()
            .fallback(handle)
            .layer(axum::extract::DefaultBodyLimit::max(65 * 1024 * 1024))
            .with_state(data.clone());
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok(Self {
            browser: tokio::sync::Mutex::new(()),
            port,
            data,
            server: Some(server),
        })
    }
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    pub fn expire_access(&self) {
        self.data.lock().unwrap().access.clear()
    }
    pub fn revoke_all(&self) {
        let mut data = self.data.lock().unwrap();
        data.refresh.clear();
        data.access.clear()
    }
    pub fn refreshes(&self) -> usize {
        self.data.lock().unwrap().refreshes
    }
    pub fn fail_next(&self, status: u16, body: Value) {
        self.data.lock().unwrap().failure = Some((StatusCode::from_u16(status).unwrap(), body))
    }
    pub fn grant_scope(&self, scope: &str) {
        self.data.lock().unwrap().scope = Some(scope.into())
    }
    pub fn stop(&self) {
        if let Some(server) = &self.server {
            server.abort()
        }
    }
    pub fn add_file(&self, metadata: Value, content: Vec<u8>) {
        self.data.lock().unwrap().insert(metadata, content);
    }
}
impl Data {
    fn insert(&mut self, mut metadata: Value, content: Vec<u8>) -> String {
        self.serial += 1;
        let id = self.serial.to_string();
        metadata["id"] = json!(id);
        metadata["size"] = json!(content.len().to_string());
        self.files.insert(id.clone(), (metadata, content));
        id
    }
}
const SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
#[async_trait::async_trait]
impl OAuthRedirect for FakeGoogle {
    async fn authorize(&self, url: Url, state: &str) -> Result<String, BackupError> {
        let _guard = self.browser.lock().await;
        let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
        if query["state"] != state
            || state.len() < 32
            || query["scope"] != SCOPE
            || query["response_type"] != "code"
            || query["code_challenge_method"] != "S256"
            || query["code_challenge"].len() != 43
        {
            return Err(BackupError::NotAuthorized);
        }
        self.data.lock().unwrap().challenge = Some((
            query["code_challenge"].clone(),
            query["redirect_uri"].clone(),
        ));
        Ok("sample-code".into())
    }
}
fn multipart(body: &[u8]) -> Option<(Value, Vec<u8>)> {
    let body = std::str::from_utf8(body).ok()?;
    let boundary = body.lines().next()?;
    let mut parts = body.split(boundary).skip(1);
    let mut part = || parts.next()?.split_once("\r\n\r\n")?.1.strip_suffix("\r\n");
    let metadata: Value = serde_json::from_str(part()?).ok()?;
    if metadata["parents"] != json!(["appDataFolder"]) {
        return None;
    }
    Some((metadata, part()?.as_bytes().into()))
}
async fn handle(
    State(shared): State<Shared>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut data = shared.lock().unwrap();
    let path = uri.path();
    if let Some((status, body)) = data.failure.take() {
        return (status, Json(body)).into_response();
    }
    if path == "/token" || path == "/revoke" {
        let fields: HashMap<_, _> = url::form_urlencoded::parse(&body).into_owned().collect();
        if path == "/revoke" {
            if fields["token"] == data.refresh {
                data.refresh.clear();
                data.access.clear()
            }
            return StatusCode::OK.into_response();
        }
        let valid = if fields["grant_type"] == "authorization_code" {
            let challenge =
                URL_SAFE_NO_PAD.encode(Sha256::digest(fields["code_verifier"].as_bytes()));
            fields["code"] == "sample-code"
                && data.challenge.take() == Some((challenge, fields["redirect_uri"].clone()))
        } else {
            data.refreshes += 1;
            !data.refresh.is_empty() && data.refresh == fields["refresh_token"]
        };
        if !valid {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error":"invalid_grant"})),
            )
                .into_response();
        }
        data.serial += 1;
        data.access = format!("access-{}", data.serial);
        data.refresh = "temporary-refresh-grant".into();
        return Json(json!({"access_token":data.access,"refresh_token":data.refresh,"scope":data.scope.as_deref().unwrap_or(SCOPE)})).into_response();
    }
    if data.access.is_empty()
        || headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            != Some(&format!("Bearer {}", data.access))
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match path {
        "/drive/v3/about" => Json(json!({"user":{"emailAddress":data.account}})).into_response(),
        "/upload/drive/v3/files" => {
            let Some((metadata, content)) = multipart(&body) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            Json(json!({"id":data.insert(metadata,content)})).into_response()
        }
        "/drive/v3/files" => {
            let query: HashMap<_, _> =
                url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes())
                    .into_owned()
                    .collect();
            if query["spaces"] != "appDataFolder" {
                return StatusCode::BAD_REQUEST.into_response();
            }
            let start = query
                .get("pageToken")
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
            let files: Vec<_> = data
                .files
                .values()
                .skip(start)
                .take(2)
                .map(|(metadata, _)| metadata)
                .collect();
            Json(json!({"files":files,"nextPageToken":(start+2<data.files.len()).then(||(start+2).to_string())})).into_response()
        }
        _ => {
            let id = path.rsplit('/').next().unwrap();
            if method == Method::DELETE && data.files.remove(id).is_some() {
                return StatusCode::NO_CONTENT.into_response();
            }
            data.files
                .get(id)
                .map(|(_, body)| body.clone().into_response())
                .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
        }
    }
}
