use super::{
    Fetched, Fetcher, HeaderMap, Policy, ProfileCode, Request, Response, Url, UrlFetcher, Usage,
    header,
};
use net::NetError;

const CONFIG: &str = "proxies: []\n";
const AGENT: &str = "MSeek/1.0 (Linux) clash.meta";
const USAGE: &str = "upload=1; download=2; total=10; expire=99";
pub(super) type Mock = dyn Fn(Request, &Policy) -> Result<Response, NetError> + Send + Sync;

fn url() -> Url {
    Url::parse("https://sub.example/sub").unwrap()
}

fn fetcher(
    mock: impl Fn(Request, &Policy) -> Result<Response, NetError> + Send + Sync + 'static,
) -> UrlFetcher {
    let mut fetcher = UrlFetcher::new(net::HttpClient::new(), AGENT.into());
    fetcher.mock = Some(Box::new(mock));
    fetcher
}

fn reply(request: Request, status: u16, fields: &[(&str, &str)]) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"Local Sub.yaml\"".parse().unwrap(),
    );
    for (key, value) in fields {
        headers.insert(
            key.parse::<header::HeaderName>().unwrap(),
            value.parse().unwrap(),
        );
    }
    Response {
        status,
        headers,
        body: CONFIG.into(),
        final_url: request.url().clone(),
        truncated: false,
    }
}

fn counters(usage: Option<Usage>) -> Option<[u64; 4]> {
    usage.map(|usage| [usage.upload, usage.download, usage.total, usage.expire])
}

#[test]
fn parse_userinfo() {
    for (input, expected) in [
        (
            "upload=455727941; download=6174315083; total=1073741824000; expire=1671815872",
            Some([455727941, 6174315083, 1073741824000, 1671815872]),
        ),
        ("upload=1;download=2;total=3", Some([1, 2, 3, 0])),
        ("Upload = 1.5e3; expire=", Some([1500, 0, 0, 0])),
        ("download=-5; total=nan; color=blue", Some([0; 4])),
        ("total=1;total=inf;expire=1e999", Some([0; 4])),
        ("color=blue", None),
        ("", None),
    ] {
        assert_eq!(counters(super::parse_userinfo(input)), expected);
    }
}

#[test]
fn suggested_name() {
    for (input, expected) in [
        ("attachment; filename=\"My Sub.yaml\"", Some("My Sub")),
        (
            "attachment; filename*=UTF-8''%E7%A4%BA%E4%BE%8B%E8%AE%A2%E9%98%85",
            Some("示例订阅"),
        ),
        ("attachment; filename=\"../../etc/x.yml\"", Some("x")),
        (r#"inline; filename="dir\a;b.txt""#, Some("a;b")),
        ("inline", None),
        ("", None),
    ] {
        assert_eq!(super::suggested_name(input).as_deref(), expected);
    }
}

#[test]
fn decode_config() {
    assert_eq!(
        super::decode_config(b"\xef\xbb\xbfproxies: []").unwrap(),
        "proxies: []"
    );
    assert_eq!(
        super::decode_config(b"\xff\xfe").unwrap_err().code,
        ProfileCode::NotText
    );
    assert_eq!(
        super::decode_config(b" \n").unwrap_err().code,
        ProfileCode::EmptyConfig
    );
    assert_eq!(
        super::decode_config(&vec![0; super::MAX_CONFIG_BYTES + 1])
            .unwrap_err()
            .code,
        ProfileCode::TooLarge
    );
}

#[test]
fn invalid_config_encoding_is_rejected() {
    for body in [
        b"\xd6\xd0\xce\xc4".as_slice(),
        b"\xff\xfep\0r\0o\0x\0i\0e\0s\0:\0 \0[\0]\0",
        b"proxies: [\xff]",
        b"name: \xf0\x9f\x98",
        b"name: \xed\xa0\x80",
        b"name: \xc0\xaf",
    ] {
        assert_eq!(
            super::decode_config(body).unwrap_err().code,
            ProfileCode::NotText
        );
    }
}

#[test]
fn read_config_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    std::fs::write(&path, CONFIG).unwrap();
    assert_eq!(super::read_config_file(&path).unwrap(), CONFIG);
    assert_eq!(
        super::read_config_file(&dir.path().join("missing.yaml"))
            .unwrap_err()
            .code,
        ProfileCode::FileUnreadable
    );
}

#[tokio::test]
async fn url_fetcher_downloads_with_usage() {
    let transport = fetcher(|request, policy| {
        assert_eq!(policy.user_agent, AGENT);
        assert_eq!(policy.max_body, 15 << 20);
        assert_eq!(policy.redirects, net::Redirects::Never);
        assert_eq!(request.method(), "GET");
        Ok(reply(request, 200, &[("Subscription-Userinfo", USAGE)]))
    });
    let download = transport.fetch(&url()).await.unwrap();
    assert_eq!(download.body, CONFIG.as_bytes());
    assert_eq!(download.filename.as_deref(), Some("Local Sub"));
    assert_eq!(counters(download.usage), Some([1, 2, 10, 99]));
}

#[tokio::test]
async fn url_fetcher_reads_usage_metadata() {
    for name in [
        "sUbScRiPtIoN-uSeRiNfO",
        "X-Amz-Meta-Subscription-Userinfo",
        "x-amz-meta-subscription-userinfo",
        "X-Obs-Meta-Subscription-Userinfo",
        "x-obs-meta-subscription-userinfo",
        "X-Cos-Meta-Subscription-Userinfo",
        "x-cos-meta-subscription-userinfo",
    ] {
        let transport = fetcher(move |request, _| Ok(reply(request, 200, &[(name, USAGE)])));
        let download = transport.fetch(&url()).await.unwrap();
        assert_eq!(counters(download.usage), Some([1, 2, 10, 99]));
        assert_eq!(download.body, CONFIG.as_bytes());
        assert_eq!(download.filename.as_deref(), Some("Local Sub"));
    }
}

#[tokio::test]
async fn url_fetcher_selects_usage_without_merging_headers() {
    let cos = ("X-Cos-Meta-Subscription-Userinfo", "upload=4");
    let obs = ("X-Obs-Meta-Subscription-Userinfo", "upload=3");
    let amz = ("X-Amz-Meta-Subscription-Userinfo", "upload=2");
    let plain = "subscription-userinfo";
    for (fields, expected) in [
        (vec![cos, obs, amz, (plain, "upload=1")], Some([1, 0, 0, 0])),
        (vec![cos, obs, amz], Some([2, 0, 0, 0])),
        (vec![cos, obs], Some([3, 0, 0, 0])),
        (vec![amz, (plain, "")], None),
        (vec![amz, (plain, "color=blue")], None),
        (
            vec![(amz.0, "download=-5; total=nan; expire=99")],
            Some([0, 0, 0, 99]),
        ),
        (vec![(amz.0, "color=blue")], None),
        (vec![], None),
        (
            vec![
                ("Not-Subscription-Userinfo", "upload=1"),
                ("X-Amz-Meta-Subscription-Userinfo-Extra", "upload=2"),
                ("X-Amz-MetaSubscription-Userinfo", "upload=3"),
            ],
            None,
        ),
    ] {
        let transport = fetcher(move |request, _| Ok(reply(request, 200, &fields)));
        assert_eq!(
            counters(transport.fetch(&url()).await.unwrap().usage),
            expected
        );
    }
}

#[tokio::test]
async fn url_fetcher_failures() {
    for (status, expected) in [
        (403, ProfileCode::HttpForbidden),
        (404, ProfileCode::HttpError),
        (200, ProfileCode::TooLarge),
        (206, ProfileCode::DownloadFailed),
        (304, ProfileCode::HttpError),
    ] {
        let transport = fetcher(move |request, _| {
            let mut response = reply(request, status, &[]);
            response.truncated = status == 200;
            Ok(response)
        });
        assert_eq!(transport.fetch(&url()).await.err().unwrap().code, expected);
    }
    let short = fetcher(|_, _| Err(NetError::Body("incomplete response".into())));
    assert_eq!(
        short.fetch(&url()).await.err().unwrap().code,
        ProfileCode::DownloadFailed
    );
}

#[tokio::test]
async fn url_fetcher_rejects_other_schemes_and_dead_hosts() {
    for input in [
        "file:///etc/passwd",
        "sub.example.com",
        "https://",
        "https:///bad",
    ] {
        assert_eq!(
            super::check_url(input).unwrap_err().code,
            ProfileCode::InvalidUrl
        );
    }
    let transport = fetcher(|_, _| Err(NetError::Transport("secret".into())));
    assert_eq!(
        transport
            .fetch(&Url::parse("file:///etc/passwd").unwrap())
            .await
            .err()
            .unwrap()
            .code,
        ProfileCode::InvalidUrl
    );
    let failure = transport.fetch(&url()).await.err().unwrap();
    assert_eq!(failure.code, ProfileCode::DownloadFailed);
    assert!(!failure.message.contains("secret"));
}

#[tokio::test]
async fn a_redirect_leaves_http_for_nothing() {
    let transport = fetcher(|request, _| {
        assert_eq!(request.url(), &url());
        Ok(reply(
            request,
            302,
            &[("location", "ftp://example.org/sub.yaml")],
        ))
    });
    assert_eq!(
        transport.fetch(&url()).await.err().unwrap().code,
        ProfileCode::HttpError
    );
}

#[tokio::test]
async fn conditional_requests_follow_only_the_tagged_resource() {
    let transport = fetcher(|request, _| {
        if request.url() == &url() {
            assert!(!request.headers().contains_key(header::IF_NONE_MATCH));
            return Ok(reply(request, 302, &[("location", "/signed?secret")]));
        }
        if let Some(value) = request.headers().get(header::IF_NONE_MATCH) {
            assert_eq!(value, "W/\"first\"");
            return Ok(reply(
                request,
                304,
                &[
                    (super::SUPPORT, "file:///bad"),
                    ("subscription-userinfo", USAGE),
                ],
            ));
        }
        Ok(reply(request, 200, &[("etag", "W/\"first\"")]))
    });
    let tag = transport.fetch(&url()).await.unwrap().etag.unwrap();
    assert_eq!(tag.resource.len(), 64);
    assert!(!tag.resource.contains("secret"));
    let Fetched::NotModified(metadata) = transport.fetch_if_changed(&url(), &tag).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(metadata.website, None);
    assert_eq!(metadata.support.as_deref(), Some(""));
    assert_eq!(counters(metadata.usage), Some([1, 2, 10, 99]));
    let changed = fetcher(|request, _| {
        if request.url().path() == "/signed" {
            assert!(request.headers().contains_key(header::IF_NONE_MATCH));
            return Ok(reply(request, 307, &[("location", "/new")]));
        }
        assert!(!request.headers().contains_key(header::IF_NONE_MATCH));
        Ok(reply(request, 304, &[]))
    });
    assert_eq!(
        changed
            .fetch_if_changed(&url().join("/signed?secret").unwrap(), &tag)
            .await
            .err()
            .unwrap()
            .code,
        ProfileCode::HttpError
    );
}

#[test]
fn metadata_is_validated() {
    let mut response = reply(
        Request::new(reqwest::Method::GET, url()),
        200,
        &[
            ("profile-title", "base64:5rWL6K+V"),
            ("profile-update-interval", "2147483647"),
            (super::WEBSITE, "https://example.org"),
            (super::SUPPORT, "https://user@example.org"),
            ("etag", "*"),
        ],
    );
    let download = super::read_download(&response);
    assert_eq!(download.title, "测试");
    assert_eq!(download.interval, Some(2147483647));
    assert_eq!(download.website, "https://example.org");
    assert!(download.support.is_empty());
    assert!(download.etag.is_none());
    for (bytes, expected) in [
        (b"Caf\xe9".as_slice(), "Café"),
        ("名\u{202e}称".as_bytes(), "名称"),
        (b"base64:!", ""),
    ] {
        response.headers.insert(
            "profile-title",
            header::HeaderValue::from_bytes(bytes).unwrap(),
        );
        response
            .headers
            .insert("profile-update-interval", "2147483648".parse().unwrap());
        let download = super::read_download(&response);
        assert_eq!(download.title, expected);
        assert_eq!(download.interval, None);
    }
}

#[test]
fn node_links_preserve_order_and_number_unique_lines() {
    assert_eq!(
        super::node_links(" ss://a \r\n\n ss://a\nother+1://b").unwrap(),
        "ss://a\nother+1://b\n"
    );
    for bad in ["+://a", "é://a", "ss://", "not a URI"] {
        let failure = super::node_links(&format!("ss://a\nss://a\n{bad}")).unwrap_err();
        assert_eq!(failure.code, ProfileCode::InvalidNodeLinks);
        assert_eq!(failure.message, "line 2");
    }
}
