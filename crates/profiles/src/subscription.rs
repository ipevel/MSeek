use super::{ProfileCode, ProfileError, Usage};
use base64::{Engine, engine::general_purpose::STANDARD};
use icu_properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup},
};
use net::{HeaderMap, Policy, Redirects, Request, Response};
use reqwest::{Method, header};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs::File, io::Read, path::Path, time::Duration};
pub use store::EntityTag;
use url::Url;

const MAX_CONFIG_BYTES: usize = protocol::frame::MAX_REQUEST - (1 << 20);
const WEBSITE: &str = "profile-web-page-url";
const SUPPORT: &str = "support-url";

fn error(code: ProfileCode, message: impl Into<String>) -> ProfileError {
    ProfileError {
        code,
        message: message.into(),
    }
}
#[async_trait::async_trait]
pub trait Fetcher: Send + Sync {
    async fn resource(
        &self,
        url: &Url,
        _limit: usize,
        _timeout: Duration,
    ) -> Result<Vec<u8>, ProfileError> {
        Ok(self.fetch(url).await?.body)
    }
    async fn fetch(&self, url: &Url) -> Result<Download, ProfileError>;
    async fn fetch_if_changed(&self, url: &Url, tag: &EntityTag) -> Result<Fetched, ProfileError>;
}

pub struct UrlFetcher {
    client: net::HttpClient,
    policy: Policy,
    #[cfg(test)]
    mock: Option<Box<tests::Mock>>,
}
impl UrlFetcher {
    pub fn new(client: net::HttpClient, user_agent: String) -> Self {
        Self {
            client,
            policy: Policy {
                user_agent,
                timeout: Duration::from_secs(30),
                max_body: MAX_CONFIG_BYTES,
                redirects: Redirects::Never,
                headers: Vec::new(),
                scrub: Vec::new(),
            },
            #[cfg(test)]
            mock: None,
        }
    }

    async fn send(&self, request: Request, policy: &Policy) -> Result<Response, net::NetError> {
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            return mock(request, policy);
        }
        self.client.send(request, policy).await
    }

    async fn download(&self, url: &Url, tag: Option<&EntityTag>) -> Result<Response, ProfileError> {
        if !http_url(url) {
            return Err(error(ProfileCode::InvalidUrl, "invalid subscription URL"));
        }
        let mut target = url.clone();
        for _ in 0..=10 {
            let mut request = Request::new(Method::GET, target.clone());
            let validator = tag
                .filter(|tag| tag.resource == resource_id(&target))
                .and_then(|tag| tag_bytes(&tag.value));
            if let Some(value) = &validator {
                request
                    .headers_mut()
                    .insert(header::IF_NONE_MATCH, value.clone());
            }
            let response = self
                .send(request, &self.policy)
                .await
                .map_err(|failure| error(ProfileCode::DownloadFailed, failure.code()))?;
            match response.status {
                301 | 302 | 303 | 307 | 308 => {
                    target = response
                        .headers
                        .get(header::LOCATION)
                        .and_then(|location| location.to_str().ok())
                        .and_then(|location| target.join(location).ok())
                        .filter(http_url)
                        .ok_or_else(|| {
                            error(ProfileCode::HttpError, format!("HTTP {}", response.status))
                        })?;
                }
                304 if validator.is_some() && response.final_url == target => return Ok(response),
                206 => {
                    return Err(error(
                        ProfileCode::DownloadFailed,
                        "partial subscription response",
                    ));
                }
                200..=299 if response.truncated || response.body.len() > MAX_CONFIG_BYTES => {
                    return Err(error(
                        ProfileCode::TooLarge,
                        format!("more than {MAX_CONFIG_BYTES} bytes"),
                    ));
                }
                200..=299 => return Ok(response),
                403 => return Err(error(ProfileCode::HttpForbidden, "HTTP 403")),
                status => return Err(error(ProfileCode::HttpError, format!("HTTP {status}"))),
            }
        }
        Err(error(ProfileCode::HttpError, "too many redirects"))
    }
}
#[async_trait::async_trait]
impl Fetcher for UrlFetcher {
    async fn resource(
        &self,
        url: &Url,
        limit: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, ProfileError> {
        let policy = Policy {
            user_agent: self.policy.user_agent.clone(),
            timeout,
            max_body: limit,
            redirects: Redirects::Never,
            headers: Vec::new(),
            scrub: Vec::new(),
        };
        let response = self
            .send(Request::new(Method::GET, url.clone()), &policy)
            .await
            .map_err(|failure| error(ProfileCode::DownloadFailed, failure.code()))?;
        if response.status != 200
            || response.final_url != *url
            || response.truncated
            || response.body.len() > limit
        {
            return Err(error(
                ProfileCode::DownloadFailed,
                "invalid template response",
            ));
        }
        Ok(response.body.to_vec())
    }
    async fn fetch(&self, url: &Url) -> Result<Download, ProfileError> {
        Ok(read_download(&self.download(url, None).await?))
    }
    async fn fetch_if_changed(&self, url: &Url, tag: &EntityTag) -> Result<Fetched, ProfileError> {
        let response = self.download(url, Some(tag)).await?;
        if response.status == 304 {
            let headers = &response.headers;
            return Ok(Fetched::NotModified(NotModified {
                usage: usage_from_headers(headers),
                website: web_link(headers, WEBSITE),
                support: web_link(headers, SUPPORT),
            }));
        }
        Ok(Fetched::Download(read_download(&response)))
    }
}

#[derive(Clone)]
pub struct Download {
    pub body: Vec<u8>,
    pub usage: Option<Usage>,
    pub filename: Option<String>,
    pub interval: Option<u64>,
    pub title: String,
    pub website: String,
    pub support: String,
    pub etag: Option<EntityTag>,
}

#[derive(Clone)]
pub struct NotModified {
    pub usage: Option<Usage>,
    pub website: Option<String>,
    pub support: Option<String>,
}

pub enum Fetched {
    Download(Download),
    NotModified(NotModified),
}
pub fn read_download(response: &Response) -> Download {
    let headers = &response.headers;
    let interval = headers
        .get("profile-update-interval")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|text| text.len() <= 10 && text.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|text| text.parse::<u64>().ok())
        .filter(|hours| (1..=i32::MAX as u64).contains(hours));
    let etag = headers.get(header::ETAG).and_then(|value| {
        let value: String = value.as_bytes().iter().copied().map(char::from).collect();
        tag_bytes(&value)?;
        Some(EntityTag {
            value,
            resource: resource_id(&response.final_url),
        })
    });
    Download {
        body: response.body.to_vec(),
        usage: usage_from_headers(headers),
        filename: headers
            .get(header::CONTENT_DISPOSITION)
            .and_then(|value| suggested_name(&header_text(value))),
        interval,
        title: headers
            .get("profile-title")
            .and_then(title)
            .unwrap_or_default(),
        website: web_link(headers, WEBSITE).unwrap_or_default(),
        support: web_link(headers, SUPPORT).unwrap_or_default(),
        etag,
    }
}

fn resource_id(url: &Url) -> String {
    sha256(url.as_str().as_bytes())
}

pub(crate) fn sha256(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

fn tag_bytes(value: &str) -> Option<header::HeaderValue> {
    let opaque = value
        .strip_prefix("W/")
        .unwrap_or(value)
        .strip_prefix('"')?
        .strip_suffix('"')?;
    if !opaque
        .chars()
        .all(|ch| matches!(ch, '!' | '#'..='~' | '\u{80}'..='ÿ'))
    {
        return None;
    }
    let bytes: Vec<_> = value.chars().map(|ch| ch as u8).collect();
    header::HeaderValue::from_bytes(&bytes).ok()
}

fn header_text(value: &header::HeaderValue) -> String {
    std::str::from_utf8(value.as_bytes())
        .map(str::to_owned)
        .unwrap_or_else(|_| value.as_bytes().iter().copied().map(char::from).collect())
}

fn title(value: &header::HeaderValue) -> Option<String> {
    let text = header_text(value);
    let decoded;
    let text = match text.trim().strip_prefix("base64:") {
        Some(encoded) => {
            decoded = String::from_utf8(STANDARD.decode(encoded).ok()?).ok()?;
            &decoded
        }
        None => &text,
    };
    let categories = CodePointMapData::<GeneralCategory>::new();
    let clean: String = text
        .chars()
        .filter(|ch| !GeneralCategoryGroup::Other.contains(categories.get(*ch)))
        .collect();
    Some(clean.trim().chars().take(100).collect())
}

fn suggested_name(disposition: &str) -> Option<String> {
    let mut quoted = false;
    let parameters = disposition.split(|ch| {
        if ch == '"' {
            quoted = !quoted;
        }
        ch == ';' && !quoted
    });
    let mut filename = None;
    for parameter in parameters.skip(1) {
        let Some((key, value)) = parameter.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        if key.trim().eq_ignore_ascii_case("filename") {
            filename = Some(value.to_owned());
            break;
        }
        if key.trim().eq_ignore_ascii_case("filename*") {
            let mut parts = value.splitn(3, '\'');
            let charset = parts.next()?;
            let encoded = parts.nth(1)?;
            let bytes = percent_encoding::percent_decode_str(encoded);
            filename = Some(if charset.eq_ignore_ascii_case("iso-8859-1") {
                bytes.map(char::from).collect()
            } else {
                bytes.decode_utf8_lossy().into_owned()
            });
        }
    }
    let filename = filename?;
    let mut name = filename
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty() && *part != ".")?;
    for suffix in [".yaml", ".yml", ".json", ".txt"] {
        name = name.strip_suffix(suffix).unwrap_or(name);
    }
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn web_link(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = header_text(headers.get(name)?);
    let link = raw.trim();
    if link
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_ascii_control() || ch == '\\')
        || check_url(link).is_err()
    {
        return Some(String::new());
    }
    Some(link.to_owned())
}

fn usage_from_headers(headers: &HeaderMap) -> Option<Usage> {
    [
        "subscription-userinfo",
        "x-amz-meta-subscription-userinfo",
        "x-obs-meta-subscription-userinfo",
        "x-cos-meta-subscription-userinfo",
    ]
    .iter()
    .find_map(|name| headers.get(*name))
    .and_then(|value| parse_userinfo(&header_text(value)))
}

pub fn parse_userinfo(header: &str) -> Option<Usage> {
    let mut usage = Usage {
        upload: 0,
        download: 0,
        total: 0,
        expire: 0,
    };
    let mut found = false;
    for part in header.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let field = match key.trim().to_ascii_lowercase().as_str() {
            "upload" => &mut usage.upload,
            "download" => &mut usage.download,
            "total" => &mut usage.total,
            "expire" => &mut usage.expire,
            _ => continue,
        };
        found = true;
        *field = value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .unwrap_or_default() as u64;
    }
    found.then_some(usage)
}

pub fn decode_config(body: &[u8]) -> Result<String, ProfileError> {
    if body.len() > MAX_CONFIG_BYTES {
        return Err(error(
            ProfileCode::TooLarge,
            format!("{} bytes", body.len()),
        ));
    }
    let text = std::str::from_utf8(body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(body))
        .map_err(|failure| error(ProfileCode::NotText, failure.to_string()))?;
    if text.trim().is_empty() {
        return Err(error(ProfileCode::EmptyConfig, "the config is empty"));
    }
    Ok(text.to_owned())
}

pub(crate) fn read_config_file(path: &Path) -> Result<String, ProfileError> {
    let mut body = Vec::new();
    File::open(path)
        .and_then(|file| {
            file.take(MAX_CONFIG_BYTES as u64 + 1)
                .read_to_end(&mut body)
        })
        .map_err(|failure| error(ProfileCode::FileUnreadable, failure.to_string()))?;
    decode_config(&body)
}

fn http_url(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
}

pub fn check_url(input: &str) -> Result<Url, ProfileError> {
    let input = input.trim();
    input
        .split_once("://")
        .filter(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
        })
        .and_then(|(_, rest)| rest.split(['/', '\\', '?', '#']).next())
        .filter(|authority| !authority.is_empty() && !authority.contains('@'))
        .and_then(|_| Url::parse(input).ok())
        .filter(http_url)
        .ok_or_else(|| error(ProfileCode::InvalidUrl, "invalid subscription URL"))
}

pub fn node_links(text: &str) -> Result<String, ProfileError> {
    let text = decode_config(text.as_bytes())?;
    let mut seen = HashSet::new();
    let mut result = String::new();
    for line in text
        .split([
            '\n', '\r', '\x0b', '\x0c', '\x1c', '\x1d', '\x1e', '\u{85}', '\u{2028}', '\u{2029}',
        ])
        .map(str::trim)
    {
        if line.is_empty() || !seen.insert(line) {
            continue;
        }
        if !line.split_once("://").is_some_and(|(scheme, body)| {
            !body.is_empty()
                && scheme.bytes().any(|byte| byte.is_ascii_alphanumeric())
                && scheme
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'+')
        }) {
            return Err(error(
                ProfileCode::InvalidNodeLinks,
                format!("line {}", seen.len()),
            ));
        }
        result.push_str(line);
        result.push('\n');
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
