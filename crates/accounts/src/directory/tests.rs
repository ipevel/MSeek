use super::*;
use serde_json::json;
use tempfile::TempDir;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00";
const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#4f46e5"/></svg>"##;
const LOGO: &str = "https://panel.example.com/api/v1/app/logos/site/logo";

fn list() -> Vec<u8> {
    json!({"providers":[{"name":"示例云","url":"https://panel.example.com","logo":LOGO},
        {"name":"示例服务商 A","url":"https://a.example.net"}]})
    .to_string()
    .into_bytes()
}

#[derive(Default, Clone)]
struct FakeGet {
    replies: Arc<Mutex<HashMap<&'static str, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeGet {
    fn directory(&self, dir: &TempDir) -> ProviderDirectory {
        ProviderDirectory::with_client(Box::new(self.clone()), dir.path().to_owned())
    }

    async fn requests(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().await)
    }
}

#[async_trait::async_trait]
impl Get for FakeGet {
    async fn get(&self, url: &Url, policy: &Policy) -> Option<Response> {
        assert_eq!(policy.timeout, Duration::from_secs(8));
        assert_eq!(policy.redirects, Redirects::Never);
        assert_eq!(
            policy.max_body,
            if SOURCES.contains(&url.as_str()) {
                65536
            } else {
                262144
            }
        );
        self.asked.lock().await.push(url.to_string());
        let mut body = self.replies.lock().await.get(url.as_str())?.clone();
        let truncated = body.len() > policy.max_body;
        body.truncate(policy.max_body);
        Some(Response {
            status: 200,
            headers: Default::default(),
            final_url: url.clone(),
            body: body.into(),
            truncated,
        })
    }
}

#[test]
fn the_sources_are_github_then_the_cdns() {
    let mut expected =
        vec!["https://raw.githubusercontent.com/openweir/assets/main/providers.json".to_owned()];
    for host in [
        "cdn.jsdmirror.com",
        "cdn.jsdmirror.cn",
        "fastly.jsdelivr.net",
        "gcore.jsdelivr.net",
        "cdn.jsdelivr.net",
    ] {
        expected.push(format!(
            "https://{host}/gh/openweir/assets@main/providers.json"
        ));
    }
    assert_eq!(expected, SOURCES);
}

#[test]
fn a_list_names_each_provider_by_origin() {
    let body = json!({"providers":[
        {"name":"  示例云  ","url":"https://Panel.Example.com/","logo":LOGO},
        {"name":"示例服务商 A","url":"https://a.example.net:8443"},
        {"name":"Example","url":"https://example.org:443","logo":null},
        {"name":"示例服务商 B","url":"https://b.example.net","logo":"http://b.example.net/l.png"},
        {"name":"示例服务商 C","url":"https://c.example.net","logo":format!("https://{}","c".repeat(600))},
        {"name":"示例云 2","url":"https://panel.example.com"}
    ]});
    let listed = parse(body.to_string().as_bytes()).unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|item| (
                item.name.as_str(),
                item.origin.as_str(),
                item.logo.as_ref().map(Url::as_str)
            ))
            .collect::<Vec<_>>(),
        [
            ("示例云", "https://panel.example.com", Some(LOGO)),
            ("示例服务商 A", "https://a.example.net:8443", None),
            ("Example", "https://example.org", None),
            ("示例服务商 B", "https://b.example.net", None),
            ("示例服务商 C", "https://c.example.net", None),
        ]
    );
}

fn providers(count: usize) -> Vec<u8> {
    let entries = (0..count).map(|index|json!({"name":format!("P{index}"),"url":format!("https://p{index}.example.com")})).collect::<Vec<_>>();
    json!({"providers":entries}).to_string().into_bytes()
}

#[test]
fn a_reply_that_is_no_list_is_refused() {
    let refused = |body: &[u8]| {
        assert!(matches!(
            parse(body),
            Err(ProviderListError::InvalidResponse)
        ))
    };
    for body in ["", "<html>blocked</html>", "[]", r#"{"providers":{}}"#] {
        refused(body.as_bytes());
    }
    refused(&providers(0));
    refused(&providers(65));
    refused(&vec![b'['; 100_000]);
    let bad = |entry: Value| refused(json!({"providers":[entry]}).to_string().as_bytes());
    let site = "https://a.example.net";
    bad(json!("a provider"));
    bad(json!(["Name", site, null]));
    bad(json!({"url":site}));
    bad(json!({"url":site,"name":"示例","logo":5}));
    for name in [
        json!("   "),
        json!("x".repeat(65)),
        json!("示例\0"),
        json!("示例\u{200b}"),
        json!(1),
    ] {
        bad(json!({"url":site,"name":name}));
    }
    for url in [
        "http://a.example.net",
        "http://localhost",
        "https://a.example.net/login",
        "https://a.example.net/..",
        "https://a.example.net/?x=1",
        "https://a.example.net/#x",
        "https://user:pass@a.example.net",
        "https://a.example.net:99999",
        "https://",
        &format!("https://{}.net", "a".repeat(250)),
    ] {
        bad(json!({"name":"示例","url":url}));
    }
}

#[test]
fn a_list_takes_as_many_providers_as_the_router() {
    assert_eq!(parse(&providers(64)).unwrap().len(), MAX_PROVIDERS);
}

#[tokio::test]
async fn bad_replies_and_failures_move_on_to_the_next_source() {
    let dir = tempfile::tempdir().unwrap();
    let get = FakeGet::default();
    get.replies.lock().await.extend([
        (SOURCES[1], b"<html>captive portal</html>".to_vec()),
        (
            SOURCES[2],
            br#"{"providers":[{"name":"P","url":"http://a.example.net"}]}"#.to_vec(),
        ),
        (SOURCES[3], list()),
    ]);
    let directory = get.directory(&dir);
    assert_eq!(directory.providers().await.unwrap().len(), 2);
    assert_eq!(get.requests().await, SOURCES[..4]);
    directory.providers().await.unwrap();
    assert_eq!(get.requests().await, [SOURCES[3]]);
    get.directory(&dir).providers().await.unwrap();
    assert_eq!(get.requests().await, [SOURCES[3]]);
    get.replies.lock().await.remove(SOURCES[3]);
    get.replies.lock().await.insert(SOURCES[0], list());
    directory.providers().await.unwrap();
    assert_eq!(
        get.requests().await,
        [SOURCES[3], SOURCES[4], SOURCES[5], SOURCES[0]]
    );
    get.directory(&dir).providers().await.unwrap();
    assert_eq!(get.requests().await, [SOURCES[0]]);
}

#[tokio::test]
async fn no_source_is_no_list() {
    let dir = tempfile::tempdir().unwrap();
    let get = FakeGet::default();
    assert_eq!(
        get.directory(&dir).providers().await.err(),
        Some(ProviderListError::Unavailable)
    );
    assert_eq!(get.requests().await, SOURCES);
    get.replies.lock().await.insert(SOURCES[1], b"{}".to_vec());
    assert_eq!(
        get.directory(&dir).providers().await.err(),
        Some(ProviderListError::InvalidResponse)
    );
    get.requests().await;
    fs::write(dir.path().join("source"), "https://ghfast.top/x").unwrap();
    get.replies.lock().await.insert(SOURCES[5], list());
    get.directory(&dir).providers().await.unwrap();
    assert_eq!(get.requests().await, SOURCES);
}

#[test]
fn logos_the_window_can_draw() {
    assert_eq!(logo_type(PNG), Some("png"));
    assert_eq!(logo_type(b"RIFF\x10\0\0\0WEBPVP8 "), Some("webp"));
    assert_eq!(logo_type(SVG), Some("svg"));
    for tag in ["<script>x()</script>", "<style>*{}</style>"] {
        let unsafe_svg = std::str::from_utf8(SVG)
            .unwrap()
            .replace("</svg>", &format!("{tag}</svg>"));
        assert_eq!(logo_type(unsafe_svg.as_bytes()), None);
    }
    assert_eq!(logo_type(b"\0\0\x01\0"), None);
    assert_eq!(logo_type(b"<html/>"), None);
    assert!(!net::svg::drawable(SVG, SVG.len() - 1));
}

#[tokio::test]
async fn a_logo_is_fetched_once_a_run_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let get = FakeGet::default();
    let url = Url::parse(LOGO).unwrap();
    get.replies.lock().await.insert(LOGO, PNG.to_vec());
    let directory = get.directory(&dir);
    let (first, second) = tokio::join!(directory.logo(&url), directory.logo(&url));
    assert_eq!(first, second);
    let path = directory.logo_path(&url).await.unwrap();
    assert_eq!(path.parent().unwrap(), dir.path().join("logos"));
    assert_eq!(path.extension().unwrap(), "png");
    assert_eq!(fs::read(&path).unwrap(), PNG);
    assert_eq!(first, logo_source(&path));
    assert_eq!(get.requests().await, [LOGO]);
    get.replies.lock().await.insert(LOGO, SVG.to_vec());
    let again = get.directory(&dir).logo(&url).await.unwrap();
    assert!(again.starts_with("data:image/svg+xml;base64,"));
    assert_eq!(fs::read_dir(dir.path().join("logos")).unwrap().count(), 1);
    get.replies.lock().await.clear();
    assert_eq!(get.directory(&dir).logo(&url).await.as_ref(), Some(&again));
    get.replies.lock().await.insert(LOGO, b"<html/>".to_vec());
    assert_eq!(get.directory(&dir).logo(&url).await.as_ref(), Some(&again));
    assert!(
        get.directory(&dir)
            .logo(&url.join("?v=2").unwrap())
            .await
            .is_none()
    );
    fs::write(path.with_extension("svg"), b"<html/>").unwrap();
    assert!(get.directory(&dir).logo(&url).await.is_none());
}

#[test]
fn logo_sources_encode_only_checked_cache_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, subtype, bytes) in [
        ("png", "png", PNG),
        ("webp", "webp", b"RIFF\x10\0\0\0WEBPVP8 ".as_slice()),
        ("svg", "svg+xml", SVG),
    ] {
        let path = dir.path().join("logo").with_extension(extension);
        assert_eq!(logo_source(&path), None);
        fs::write(&path, bytes).unwrap();
        let source = logo_source(&path).unwrap();
        let (prefix, data) = source.split_once(',').unwrap();
        assert_eq!(prefix, format!("data:image/{subtype};base64"));
        assert_eq!(STANDARD.decode(data).unwrap(), bytes);
        fs::write(&path, b"<html/>").unwrap();
        assert_eq!(logo_source(&path), None);
        let mut oversized = bytes.to_vec();
        oversized.resize(MAX_LOGO_BYTES + 1, 0);
        fs::write(&path, oversized).unwrap();
        assert_eq!(logo_source(&path), None);
    }
}

#[tokio::test]
async fn truncated_bodies_are_not_lists_or_logos() {
    let dir = tempfile::tempdir().unwrap();
    let get = FakeGet::default();
    let mut body = list();
    body.resize(MAX_BYTES + 1, b' ');
    let mut logo = PNG.to_vec();
    logo.resize(MAX_LOGO_BYTES + 1, 0);
    get.replies
        .lock()
        .await
        .extend([(SOURCES[0], body), (LOGO, logo)]);
    let directory = get.directory(&dir);
    assert!(directory.providers().await.is_err());
    let url = Url::parse(LOGO).unwrap();
    get.requests().await;
    assert!(directory.logo(&url).await.is_none());
    assert!(directory.logo(&url).await.is_none());
    assert_eq!(get.requests().await, [LOGO]);
}
