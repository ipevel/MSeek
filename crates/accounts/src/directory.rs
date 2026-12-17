use super::{Origin, Url, origin};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};
use net::{HttpClient, Policy, Redirects, Request, Response};
use product::ClientPlatform;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{Mutex, OnceCell},
    task::spawn_blocking,
};

#[cfg(test)]
mod tests;

const SOURCES: [&str; 6] = [
    "https://raw.githubusercontent.com/openweir/assets/main/providers.json",
    "https://cdn.jsdmirror.com/gh/openweir/assets@main/providers.json",
    "https://cdn.jsdmirror.cn/gh/openweir/assets@main/providers.json",
    "https://fastly.jsdelivr.net/gh/openweir/assets@main/providers.json",
    "https://gcore.jsdelivr.net/gh/openweir/assets@main/providers.json",
    "https://cdn.jsdelivr.net/gh/openweir/assets@main/providers.json",
];
const MAX_BYTES: usize = 64 * 1024;
const MAX_LOGO_BYTES: usize = 256 * 1024;
const MAX_LOGO_URL: usize = 512;
const MAX_PROVIDERS: usize = 64;

#[derive(Clone)]
pub struct Listed {
    pub name: String,
    pub origin: Origin,
    pub logo: Option<Url>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderListError {
    Unavailable,
    InvalidResponse,
}

impl ProviderListError {
    pub fn code(&self) -> &str {
        match self {
            Self::Unavailable => "unavailable",
            Self::InvalidResponse => "invalid_response",
        }
    }
}

fn https_rest(value: &str, limit: usize) -> Option<&str> {
    if value.len() > limit
        || value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
    {
        return None;
    }
    let (scheme, rest) = value.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    (scheme.eq_ignore_ascii_case("https") && !authority.is_empty() && !authority.contains('@'))
        .then_some(rest)
}

fn parse(body: &[u8]) -> Result<Vec<Listed>, ProviderListError> {
    use ProviderListError::InvalidResponse;
    let document: Value = serde_json::from_slice(body).map_err(|_| InvalidResponse)?;
    let providers = document["providers"].as_array().ok_or(InvalidResponse)?;
    if !(1..=MAX_PROVIDERS).contains(&providers.len()) {
        return Err(InvalidResponse);
    }
    let categories = CodePointMapData::<GeneralCategory>::new();
    let mut listed = Vec::<Listed>::new();
    for entry in providers {
        let name = entry["name"].as_str().ok_or(InvalidResponse)?.trim();
        let url = entry["url"].as_str().ok_or(InvalidResponse)?;
        let logo = match &entry["logo"] {
            Value::Null => None,
            Value::String(value) => {
                https_rest(value, MAX_LOGO_URL).and_then(|_| Url::parse(value).ok())
            }
            _ => return Err(InvalidResponse),
        };
        let rest = https_rest(url, 256).ok_or(InvalidResponse)?;
        if rest
            .strip_suffix('/')
            .unwrap_or(rest)
            .contains(['/', '?', '#'])
            || !(1..=64).contains(&name.chars().count())
            || name.chars().any(|ch| {
                let category = categories.get(ch);
                ch != ' '
                    && (GeneralCategoryGroup::Other.contains(category)
                        || GeneralCategoryGroup::Separator.contains(category))
            })
        {
            return Err(InvalidResponse);
        }
        let address = origin(url).map_err(|_| InvalidResponse)?;
        if !listed.iter().any(|item| item.origin == address) {
            listed.push(Listed {
                name: name.to_owned(),
                origin: address,
                logo,
            });
        }
    }
    Ok(listed)
}

#[async_trait::async_trait]
trait Get: Send + Sync {
    async fn get(&self, url: &Url, policy: &Policy) -> Option<Response>;
}

#[async_trait::async_trait]
impl Get for HttpClient {
    async fn get(&self, url: &Url, policy: &Policy) -> Option<Response> {
        self.send(Request::new(reqwest::Method::GET, url.clone()), policy)
            .await
            .ok()
    }
}

type Logo = Arc<OnceCell<Option<PathBuf>>>;

pub struct ProviderDirectory {
    client: Box<dyn Get>,
    dir: PathBuf,
    first: Mutex<Option<usize>>,
    logos: Mutex<HashMap<Url, Logo>>,
}

impl ProviderDirectory {
    pub fn new(client: HttpClient, dir: PathBuf) -> Self {
        Self::with_client(Box::new(client), dir)
    }

    fn with_client(client: Box<dyn Get>, dir: PathBuf) -> Self {
        Self {
            client,
            dir,
            first: Mutex::new(None),
            logos: Mutex::default(),
        }
    }

    async fn get(&self, url: &Url, max_body: usize) -> Option<Response> {
        let platform = match std::env::consts::OS {
            "windows" => ClientPlatform::Windows,
            "macos" => ClientPlatform::MacOs,
            "android" => ClientPlatform::Android,
            "ios" => ClientPlatform::Ios,
            _ => ClientPlatform::Linux,
        };
        let policy = Policy {
            user_agent: product::api_user_agent(platform),
            timeout: Duration::from_secs(8),
            max_body,
            redirects: Redirects::Never,
            headers: vec![],
            scrub: vec![],
        };
        let reply = self.client.get(url, &policy).await?;
        (reply.status == 200 && !reply.truncated && reply.body.len() <= max_body).then_some(reply)
    }

    pub async fn providers(&self) -> Result<Vec<Listed>, ProviderListError> {
        let mut first = self.first.lock().await;
        let source = self.dir.join("source");
        if first.is_none() {
            let path = source.clone();
            let remembered = spawn_blocking(move || {
                let data = read(&path, 1024)?;
                let value = std::str::from_utf8(&data).ok()?.trim();
                SOURCES.iter().position(|url| *url == value)
            })
            .await
            .ok()
            .flatten();
            *first = Some(remembered.unwrap_or_default());
        }
        let start = first.unwrap_or_default();
        let mut error = ProviderListError::Unavailable;
        for step in 0..SOURCES.len() {
            let index = (start + step) % SOURCES.len();
            let url = Url::parse(SOURCES[index]).map_err(|_| ProviderListError::InvalidResponse)?;
            let Some(reply) = self.get(&url, MAX_BYTES).await else {
                continue;
            };
            match parse(&reply.body) {
                Ok(listed) => {
                    if index != start {
                        *first = Some(index);
                        let _ =
                            spawn_blocking(move || save(&source, SOURCES[index].as_bytes())).await;
                    }
                    return Ok(listed);
                }
                Err(reason) => error = reason,
            }
        }
        Err(error)
    }

    pub async fn logo(&self, url: &Url) -> Option<String> {
        let path = self.logo_path(url).await?;
        spawn_blocking(move || logo_source(&path)).await.ok()?
    }

    async fn logo_path(&self, url: &Url) -> Option<PathBuf> {
        https_rest(url.as_str(), MAX_LOGO_URL)?;
        let cell = self
            .logos
            .lock()
            .await
            .entry(url.clone())
            .or_default()
            .clone();
        cell.get_or_init(|| async {
            let reply = self.get(url, MAX_LOGO_BYTES).await;
            let mut hash = String::with_capacity(32);
            for byte in &Sha256::digest(url.as_str().as_bytes())[..16] {
                write!(hash, "{byte:02x}").ok()?;
            }
            let base = self.dir.join("logos").join(hash);
            spawn_blocking(move || {
                cache_logo(&base, reply.as_ref().map(|response| response.body.as_ref()))
            })
            .await
            .ok()
            .flatten()
        })
        .await
        .clone()
    }
}

fn read(path: &Path, limit: usize) -> Option<Vec<u8>> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() <= limit).then_some(data)
}

fn save(path: &Path, body: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(body)?;
    file.persist(path)?;
    Ok(())
}

fn logo_type(body: &[u8]) -> Option<&'static str> {
    if body.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if body.starts_with(b"RIFF") && body.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else {
        net::svg::drawable(body, MAX_LOGO_BYTES).then_some("svg")
    }
}

fn logo_source(path: &Path) -> Option<String> {
    let bytes = read(path, MAX_LOGO_BYTES)?;
    let kind = logo_type(&bytes)?;
    if path.extension()? != kind {
        return None;
    }
    let subtype = if kind == "svg" { "svg+xml" } else { kind };
    Some(format!(
        "data:image/{subtype};base64,{}",
        STANDARD.encode(bytes)
    ))
}

fn cache_logo(base: &Path, body: Option<&[u8]>) -> Option<PathBuf> {
    const KINDS: [&str; 3] = ["png", "webp", "svg"];
    if let Some(data) = body
        && let Some(kind) = logo_type(data)
    {
        let path = base.with_extension(kind);
        if save(&path, data).is_ok() {
            for other in KINDS.into_iter().filter(|other| *other != kind) {
                let _ = fs::remove_file(base.with_extension(other));
            }
            return Some(path);
        }
    }
    KINDS.into_iter().find_map(|kind| {
        let path = base.with_extension(kind);
        (logo_type(&read(&path, MAX_LOGO_BYTES)?) == Some(kind)).then_some(path)
    })
}
