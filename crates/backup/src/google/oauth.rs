use crate::BackupError;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::{Duration, timeout},
};
use url::Url;

#[async_trait::async_trait]
pub trait OAuthRedirect: Send + Sync {
    async fn authorize(&self, url: Url, state: &str) -> Result<String, BackupError>;
    fn redirect_uri(&self) -> String {
        "mseek:/oauth2redirect".into()
    }
    async fn authorize_flow(
        &self,
        mut url: Url,
        state: &str,
    ) -> Result<(String, String), BackupError> {
        let uri = self.redirect_uri();
        url.query_pairs_mut().append_pair("redirect_uri", &uri);
        Ok((self.authorize(url, state).await?, uri))
    }
}

pub struct LoopbackRedirect {
    open: Box<dyn Fn(Url) -> Result<(), BackupError> + Send + Sync>,
}
impl LoopbackRedirect {
    pub fn new(open: impl Fn(Url) -> Result<(), BackupError> + Send + Sync + 'static) -> Self {
        Self {
            open: Box::new(open),
        }
    }
}
fn callback(line: &str, state: &str) -> Option<Result<String, BackupError>> {
    let mut parts = line.split_ascii_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let query = parts.next()?.strip_prefix("/?")?;
    let mut returned = None;
    let mut code = None;
    let mut denied = false;
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match name.as_ref() {
            "state" => {
                if returned.replace(value).is_some() {
                    return None;
                }
            }
            "code" => {
                if code.replace(value).is_some() {
                    return None;
                }
            }
            "error" => denied = true,
            _ => {}
        }
    }
    if returned.as_deref() != Some(state) {
        return None;
    }
    if denied {
        return Some(Err(BackupError::NotAuthorized));
    }
    Some(Ok(code.filter(|code| !code.is_empty())?.into_owned()))
}
#[async_trait::async_trait]
impl OAuthRedirect for LoopbackRedirect {
    async fn authorize(&self, url: Url, state: &str) -> Result<String, BackupError> {
        Ok(self.authorize_flow(url, state).await?.0)
    }
    async fn authorize_flow(
        &self,
        mut url: Url,
        state: &str,
    ) -> Result<(String, String), BackupError> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| BackupError::Unavailable)?;
        let uri = format!(
            "http://{}",
            listener
                .local_addr()
                .map_err(|_| BackupError::Unavailable)?
        );
        url.query_pairs_mut().append_pair("redirect_uri", &uri);
        (self.open)(url)?;
        loop {
            let (mut socket, _) = listener
                .accept()
                .await
                .map_err(|_| BackupError::Unavailable)?;
            let mut line = String::new();
            let read = async {
                BufReader::new((&mut socket).take(8192))
                    .read_line(&mut line)
                    .await
            };
            if !matches!(timeout(Duration::from_secs(2), read).await, Ok(Ok(_)))
                || !line.ends_with('\n')
            {
                continue;
            }
            let result = callback(&line, state);
            let (status, message) = match &result {
                None => ("404 Not Found", "Not found"),
                Some(Ok(_)) => ("200 OK", "Return to MSeek."),
                Some(Err(_)) => ("400 Bad Request", "Authorization declined."),
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\n\
                 Content-Type: text/plain\r\nContent-Length: {}\r\n\r\n{message}",
                message.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
            if let Some(result) = result {
                return Ok((result?, uri));
            }
        }
    }
}

#[test]
fn the_listener_turns_other_requests_away() {
    for line in [
        "GET /favicon.ico",
        "GET /?state=no&code=x",
        "POST /?state=yes&code=x",
        "GET /?state=yes&state=no&code=x",
    ] {
        assert!(callback(line, "yes").is_none())
    }
    assert_eq!(
        callback("GET /?state=yes&code=a%2Bb HTTP/1.1", "yes"),
        Some(Ok("a+b".into()))
    );
    assert_eq!(
        callback("GET /?state=yes&error=access_denied", "yes"),
        Some(Err(BackupError::NotAuthorized))
    );
}
