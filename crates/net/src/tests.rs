use super::{flags::FlagCache, *};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<Request>>>;
const FLAG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><mask id="a"><circle cx="256" cy="256" r="256" fill="#fff"/></mask><g mask="url(#a)"><path fill="#eee" d="M0 0h512v512H0z"/><circle cx="256" cy="256" r="111.3" fill="#d80027"/></g></svg>"##;
const LIMIT: usize = 16 * 1024;

fn mock(
    handler: impl Fn(&Request) -> Result<reqwest::Response, NetError> + Send + Sync + 'static,
) -> (HttpClient, Log) {
    let log = Log::default();
    let requests = log.clone();
    let mock = Arc::new(move |request: Request| -> PendingReply {
        let result = handler(&request);
        requests.lock().unwrap().push(request);
        Box::pin(std::future::ready(result))
    });
    (
        HttpClient {
            client: None,
            mock: Some(mock),
        },
        log,
    )
}

fn reply(status: u16, body: &'static str) -> reqwest::Response {
    http::Response::builder()
        .status(status)
        .body(body)
        .unwrap()
        .into()
}

fn redirect(location: &'static str) -> reqwest::Response {
    http::Response::builder()
        .status(302)
        .header(header::LOCATION, location)
        .body("")
        .unwrap()
        .into()
}

fn policy(redirects: Redirects) -> Policy {
    Policy {
        user_agent: "test-agent".into(),
        timeout: Duration::from_secs(10),
        max_body: 4,
        redirects,
        headers: vec![],
        scrub: vec![],
    }
}

fn request() -> Request {
    Request::new(Method::GET, Url::parse("https://example.org/list").unwrap())
}

#[tokio::test(start_paused = true)]
async fn timeout_covers_the_entire_redirect_chain() {
    let client = HttpClient {
        client: None,
        mock: Some(Arc::new(|req| {
            Box::pin(async move {
                tokio::time::sleep(Duration::from_secs(6)).await;
                Ok(if req.url().path() == "/list" {
                    redirect("/final")
                } else {
                    reply(200, "done")
                })
            })
        })),
    };
    assert_eq!(
        client
            .send(request(), &policy(Redirects::HttpOnly))
            .await
            .err(),
        Some(NetError::Timeout)
    );
}

#[tokio::test]
async fn redirect_loops_and_zero_byte_limits_are_bounded() {
    let (client, log) = mock(|_| Ok(redirect("/list")));
    assert_eq!(
        client
            .send(request(), &policy(Redirects::HttpOnly))
            .await
            .err(),
        Some(NetError::Redirect)
    );
    assert_eq!(log.lock().unwrap().len(), 11);
    let mut settings = policy(Redirects::Never);
    settings.max_body = 0;
    for text in ["", "a"] {
        let (client, _) = mock(move |_| Ok(reply(200, text)));
        let result = client.send(request(), &settings).await.unwrap();
        assert!(result.body.is_empty());
        assert_eq!(result.truncated, !text.is_empty());
    }
}

#[test]
fn the_sources_are_the_mirrors_then_github() {
    assert_eq!(
        flags::urls("JP")
            .iter()
            .map(Url::as_str)
            .collect::<Vec<_>>(),
        [
            "https://cdn.jsdmirror.com/gh/HatScripts/circle-flags@2.9.0/flags/jp.svg",
            "https://fastly.jsdelivr.net/gh/HatScripts/circle-flags@2.9.0/flags/jp.svg",
            "https://testingcf.jsdelivr.net/gh/HatScripts/circle-flags@2.9.0/flags/jp.svg",
            "https://gcore.jsdelivr.net/gh/HatScripts/circle-flags@2.9.0/flags/jp.svg",
            "https://cdn.jsdelivr.net/gh/HatScripts/circle-flags@2.9.0/flags/jp.svg",
            "https://raw.githubusercontent.com/HatScripts/circle-flags/v2.9.0/flags/jp.svg",
        ]
    );
    assert_eq!(flags::CODES.len(), 25);
    assert!(!flags::CODES.contains(&"ZZ"));
}

#[test]
fn a_reply_that_is_not_a_plain_flag_is_refused() {
    for text in [
        "",
        "<html>blocked</html>",
        "<?xml version='1.0'?><svg/>",
        "<svg><script/></svg>",
        "<svg><foreignObject/></svg>",
        "<svg><image href='https://example.org'/></svg>",
        "<svg onload='alert(1)'/>",
        "<svg xmlns:xlink='http://www.w3.org/1999/xlink'><a xlink:href='https://example.org'/></svg>",
        "<svg mask='url(https://example.org/m.svg#a)'/>",
        "<!DOCTYPE svg [<!ENTITY x 'y'>]><svg/>",
        "<svg><g></svg>",
        "<svg fill='u&#114;l(http://example.org)'/>",
        "<svg><style/></svg>",
    ] {
        assert!(!svg::drawable(text.as_bytes(), LIMIT), "{text}");
    }
    assert!(!svg::drawable(b"\xff\xfe<svg/>", LIMIT));
    assert!(!svg::drawable(FLAG.as_bytes(), FLAG.len() - 1));
}

#[test]
fn a_flag_that_takes_long_to_draw_is_refused() {
    for (tag, child, levels, fan) in [
        ("g", "<use href='#mN'/>", 6, 10),
        ("mask", "<rect mask='url(#mN)'/>", 8, 4),
        ("mask", "<rect style='mask: url(#mN)'/>", 8, 4),
    ] {
        let mut text = String::from("<svg><defs><g id='m0'><circle/></g>");
        for level in 1..=levels {
            let repeated = child.replace('N', &(level - 1).to_string()).repeat(fan);
            text.push_str(&format!("<{tag} id='m{level}'>{repeated}</{tag}>"));
        }
        text.push_str("</defs></svg>");
        assert!(text.len() <= LIMIT && !svg::drawable(text.as_bytes(), LIMIT));
    }
    for text in [
        "<svg><g id='b'><use href='#b'/></g></svg>",
        "<svg><mask id='b'><rect mask='url(#b)'/></mask></svg>",
        &format!("<svg>{}{}</svg>", "<g>".repeat(2000), "</g>".repeat(2000)),
    ] {
        assert!(text.len() <= LIMIT && !svg::drawable(text.as_bytes(), LIMIT));
    }
}

#[test]
fn a_flag_is_accepted() {
    for text in [
        FLAG.to_owned(),
        FLAG.replace("</svg>", "<use href='#a'/></svg>"),
        FLAG.replace("url(#a)", "url('#a')"),
    ] {
        assert!(svg::drawable(text.as_bytes(), text.len()));
    }
}

#[tokio::test]
async fn a_flag_is_fetched_once_and_then_read_from_disk() {
    let dir = tempfile::tempdir().unwrap();
    let (client, log) = mock(|_| Ok(reply(200, FLAG)));
    let cache = FlagCache::new(dir.path().into(), client.clone());
    let path = dir.path().join("jp.svg");
    let (first, second) = tokio::join!(cache.get("JP"), cache.get("JP"));
    assert_eq!(first, Some(path.clone()));
    assert_eq!(second, first);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), FLAG);
    let again = FlagCache::new(dir.path().into(), client);
    assert_eq!(again.get("JP").await, first);
    assert_eq!(again.cached(), [("JP".into(), path)].into());
    assert_eq!(log.lock().unwrap().len(), 1);
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}

#[tokio::test]
async fn bad_replies_and_failures_move_on_to_the_next_host() {
    let dir = tempfile::tempdir().unwrap();
    let (client, log) = mock(|req| match req.url().host_str().unwrap() {
        "cdn.jsdmirror.com" => Ok(reply(200, "<html/>")),
        "fastly.jsdelivr.net" => Err(NetError::Timeout),
        "testingcf.jsdelivr.net" => Ok(reply(200, "<svg><script/></svg>")),
        "gcore.jsdelivr.net" => Ok(reply(200, FLAG)),
        _ => panic!(),
    });
    let cache = FlagCache::new(dir.path().into(), client);
    assert_eq!(cache.get("HK").await, Some(dir.path().join("hk.svg")));
    assert_eq!(cache.get("JP").await, Some(dir.path().join("jp.svg")));
    assert_eq!(
        log.lock()
            .unwrap()
            .iter()
            .map(|req| req.url().host_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "cdn.jsdmirror.com",
            "fastly.jsdelivr.net",
            "testingcf.jsdelivr.net",
            "gcore.jsdelivr.net",
            "gcore.jsdelivr.net"
        ]
    );
}

#[tokio::test]
async fn a_flag_no_host_gives_is_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (client, log) = mock(|_| Ok(reply(404, "404: Not Found")));
    let cache = FlagCache::new(dir.path().into(), client);
    assert_eq!(cache.get("US").await, None);
    assert_eq!(cache.get("ZZ").await, None);
    assert_eq!(log.lock().unwrap().len(), 6);
    let path = dir.path().join("us.svg");
    assert!(!path.exists());
    std::fs::write(path, "<html/>").unwrap();
    assert!(cache.cached().is_empty());
    assert_eq!(cache.get("US").await, None);
}

#[tokio::test]
async fn get_takes_a_200_within_the_limit_and_follows_no_redirect() {
    let (client, log) = mock(|req| {
        Ok(match req.url().path() {
            "/list" => reply(200, "list"),
            "/redirect" => redirect("/list"),
            "/large" => reply(200, "large"),
            "/partial" => reply(203, "list"),
            "/missing" => reply(404, ""),
            _ => panic!(),
        })
    });
    let sources = mirror::Sources::new(client, policy(Redirects::Never));
    for path in ["list", "redirect", "large", "partial", "missing"] {
        let url = request().url().join(path).unwrap();
        let answer = sources
            .first_answer(&[url], async |reply| Some(reply.body))
            .await;
        assert_eq!(
            answer,
            (path == "list").then_some(Bytes::from_static(b"list"))
        );
    }
    assert_eq!(log.lock().unwrap().len(), 5);
}

#[tokio::test]
async fn a_redirect_leaves_http_for_nothing() {
    let (client, log) = mock(|_| Ok(redirect("ftp://example.org/token")));
    assert!(matches!(
        client.send(request(), &policy(Redirects::HttpOnly)).await,
        Err(NetError::Redirect)
    ));
    assert_eq!(log.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn redirects_strip_private_headers_and_cap_the_final_body() {
    let (client, _) = mock(|req| {
        assert_eq!(req.headers()[header::USER_AGENT], "test-agent");
        if req.url().path() == "/list" {
            assert_eq!(req.headers()[header::AUTHORIZATION], "private");
            return Ok(redirect("https://other.example/next"));
        }
        assert!(!req.headers().contains_key(header::AUTHORIZATION));
        assert!(!req.headers().contains_key(header::IF_NONE_MATCH));
        Ok(reply(500, "abcdef"))
    });
    let mut settings = policy(Redirects::HttpOnly);
    settings.headers = vec![
        (header::AUTHORIZATION, "private".into()),
        (header::IF_NONE_MATCH, "tag".into()),
    ];
    let response = client.send(request(), &settings).await.unwrap();
    assert_eq!(response.final_url.as_str(), "https://other.example/next");
    assert_eq!(response.status, 500);
    assert!(response.truncated);
    assert_eq!(response.body, "abcd");
}

#[tokio::test]
async fn short_bodies_and_sensitive_failures() {
    let (client, _) = mock(|_| {
        Ok(http::Response::builder()
            .header(header::CONTENT_LENGTH, 4)
            .body("abc")
            .unwrap()
            .into())
    });
    let mut settings = policy(Redirects::Never);
    assert!(matches!(
        client.send(request(), &settings).await,
        Err(NetError::Body(_))
    ));
    let (client, _) = mock(|_| {
        Err(NetError::Transport(
            "failed https://example.org/path private-value".into(),
        ))
    });
    settings.scrub = vec!["private".into(), "private-value".into()];
    assert_eq!(
        client.send(request(), &settings).await.err(),
        Some(NetError::Transport("failed <url> <hidden>".into()))
    );
    settings.user_agent = "bad\nheader".into();
    assert_eq!(
        client.send(request(), &settings).await.err(),
        Some(NetError::InvalidRequest)
    );
}
