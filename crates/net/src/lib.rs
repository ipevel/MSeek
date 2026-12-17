use bytes::Bytes;
use reqwest::{Method, header};
pub use reqwest::{
    Request,
    header::{HeaderMap, HeaderName},
};
use std::time::Duration;
use url::Url;

pub async fn tcp_delay(server: &str, port: u16, timeout: Duration) -> u32 {
    let start = tokio::time::Instant::now();
    match tokio::time::timeout(timeout, tokio::net::TcpStream::connect((server, port))).await {
        Ok(Ok(_)) => start.elapsed().as_millis().clamp(1, u32::MAX as u128) as u32,
        _ => 0,
    }
}
#[cfg(any(test, feature = "testing"))]
type PendingReply =
    std::pin::Pin<Box<dyn Future<Output = Result<reqwest::Response, NetError>> + Send>>;
#[cfg(any(test, feature = "testing"))]
type Mock = dyn Fn(Request) -> PendingReply + Send + Sync;
#[derive(Clone)]
pub struct HttpClient {
    client: Option<reqwest::Client>,
    #[cfg(any(test, feature = "testing"))]
    mock: Option<std::sync::Arc<Mock>>,
}
#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum Redirects {
    Never,
    HttpOnly,
}

pub struct Policy {
    pub user_agent: String,
    pub timeout: Duration,
    pub max_body: usize,
    pub redirects: Redirects,
    pub headers: Vec<(HeaderName, String)>,
    pub scrub: Vec<String>,
}

pub struct Response {
    pub status: u16,
    pub headers: HeaderMap,
    pub final_url: Url,
    pub body: Bytes,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    InvalidRequest,
    Timeout,
    Redirect,
    Transport(String),
    Body(String),
}
impl NetError {
    pub fn code(&self) -> &str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::Timeout => "timeout",
            Self::Redirect => "redirect",
            Self::Transport(_) => "transport",
            Self::Body(_) => "body",
        }
    }
}
impl HttpClient {
    #[cfg(feature = "testing")]
    pub fn from_handler(handler: impl Fn(Request) -> PendingReply + Send + Sync + 'static) -> Self {
        Self {
            client: None,
            mock: Some(std::sync::Arc::new(handler)),
        }
    }
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .use_rustls_tls()
                .redirect(reqwest::redirect::Policy::none())
                .referer(false)
                .build()
                .ok(),
            #[cfg(any(test, feature = "testing"))]
            mock: None,
        }
    }

    pub async fn send(&self, mut req: Request, policy: &Policy) -> Result<Response, NetError> {
        if !http_url(req.url()) {
            return Err(NetError::InvalidRequest);
        }
        let headers = std::iter::once((&header::USER_AGENT, &policy.user_agent))
            .chain(policy.headers.iter().map(|(name, value)| (name, value)));
        for (name, value) in headers {
            let value = value.parse().map_err(|_| NetError::InvalidRequest)?;
            req.headers_mut()
                .try_insert(name.clone(), value)
                .map_err(|_| NetError::InvalidRequest)?;
        }
        tokio::time::timeout(policy.timeout, self.follow(req, policy))
            .await
            .map_err(|_| NetError::Timeout)?
            .map_err(|error| error.scrubbed(&policy.scrub))
    }

    async fn follow(&self, mut req: Request, policy: &Policy) -> Result<Response, NetError> {
        for _ in 0..=10 {
            let url = req.url().clone();
            let head = req.method() == Method::HEAD;
            let previous = (policy.redirects == Redirects::HttpOnly)
                .then(|| req.try_clone())
                .flatten();
            let reply = self.execute(req).await?;
            let status = reply.status().as_u16();
            if policy.redirects == Redirects::HttpOnly
                && matches!(status, 301 | 302 | 303 | 307 | 308)
                && let Some(location) = reply.headers().get(header::LOCATION)
            {
                let target = url
                    .join(location.to_str().map_err(|_| NetError::Redirect)?)
                    .map_err(|_| NetError::Redirect)?;
                if !http_url(&target) {
                    return Err(NetError::Redirect);
                }
                req = previous.ok_or(NetError::Redirect)?;
                if status == 303 || (matches!(status, 301 | 302) && req.method() == Method::POST) {
                    if !head {
                        *req.method_mut() = Method::GET;
                    }
                    *req.body_mut() = None;
                    for name in [
                        header::CONTENT_LENGTH,
                        header::CONTENT_TYPE,
                        header::CONTENT_ENCODING,
                        header::TRANSFER_ENCODING,
                    ] {
                        req.headers_mut().remove(name);
                    }
                }
                if url.origin() != target.origin() {
                    if req.body().is_some() {
                        return Err(NetError::Redirect);
                    }
                    req.headers_mut().retain(|name, _| {
                        matches!(
                            *name,
                            header::USER_AGENT | header::ACCEPT | header::ACCEPT_LANGUAGE
                        )
                    });
                }
                req.headers_mut().remove(header::IF_NONE_MATCH);
                *req.url_mut() = target;
                continue;
            }
            return bounded(reply, url, head, policy.max_body).await;
        }
        Err(NetError::Redirect)
    }

    async fn execute(&self, request: Request) -> Result<reqwest::Response, NetError> {
        #[cfg(any(test, feature = "testing"))]
        if let Some(mock) = &self.mock {
            return mock(request).await;
        }
        let client = self
            .client
            .as_ref()
            .ok_or_else(|| NetError::Transport("client initialization failed".into()))?;
        client.execute(request).await.map_err(|error| {
            if error.is_timeout() {
                NetError::Timeout
            } else if error.is_builder() {
                NetError::InvalidRequest
            } else {
                NetError::Transport(error.without_url().to_string())
            }
        })
    }
}

impl NetError {
    fn scrubbed(mut self, secrets: &[String]) -> Self {
        if let Self::Transport(reason) | Self::Body(reason) = &mut self {
            let mut values: Vec<_> = secrets.iter().filter(|value| !value.is_empty()).collect();
            values.sort_unstable_by_key(|value| std::cmp::Reverse(value.len()));
            for value in values {
                *reason = reason.replace(value, "<hidden>");
            }
            let text = reason
                .split_whitespace()
                .map(|word| if word.contains("://") { "<url>" } else { word })
                .collect::<Vec<_>>()
                .join(" ");
            *reason = text.chars().take(200).collect();
            if reason.is_empty() {
                *reason = "unknown error".into();
            }
        }
        self
    }
}

impl Default for HttpClient {
    fn default() -> Self {
        Self::new()
    }
}

fn http_url(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
}

async fn bounded(
    mut reply: reqwest::Response,
    final_url: Url,
    head: bool,
    limit: usize,
) -> Result<Response, NetError> {
    let status = reply.status().as_u16();
    let headers = std::mem::take(reply.headers_mut());
    let mut body = Vec::new();
    let mut truncated = false;
    while let Some(chunk) = reply.chunk().await.map_err(|error| {
        if error.is_timeout() {
            NetError::Timeout
        } else {
            NetError::Body(error.without_url().to_string())
        }
    })? {
        let remaining = limit - body.len();
        body.extend_from_slice(&chunk[..remaining.min(chunk.len())]);
        if chunk.len() > remaining {
            truncated = true;
            break;
        }
    }
    if !head
        && !truncated
        && !matches!(status, 100..=199 | 204 | 304)
        && !headers.contains_key(header::TRANSFER_ENCODING)
        && let Some(length) = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|value| value.to_str().ok())
            .and_then(|text| text.parse::<u64>().ok())
        && length > body.len() as u64
    {
        return Err(NetError::Body("incomplete response".into()));
    }
    Ok(Response {
        status,
        headers,
        final_url,
        body: body.into(),
        truncated,
    })
}

pub mod flags;
pub mod mirror;
pub mod place;
pub mod svg;
#[cfg(test)]
mod tests;
