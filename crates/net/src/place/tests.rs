use super::*;
use std::sync::Arc;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

async fn server(replies: Vec<(u16, &'static str)>) -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!(
        "http://{}/api/v1/json",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    tokio::spawn(async move {
        for (status, body) in replies {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(stream.read_u8().await.unwrap());
            }
            assert!(request.starts_with(b"GET /api/v1/json HTTP/1.1\r\n"));
            let response = format!(
                "HTTP/1.1 {status} Reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });
    url
}

#[tokio::test]
async fn bypasses_configured_proxy() {
    let url = server(vec![(200, r#"{"cityName":"Shanghai"}"#)]).await;
    let proxy = server(vec![(502, "")]).await;
    let builder = reqwest::Client::builder().proxy(reqwest::Proxy::all(proxy).unwrap());
    assert_eq!(
        request(&direct(builder), url, "test".into())
            .await
            .unwrap()
            .city
            .as_deref(),
        Some("Shanghai")
    );
}

#[tokio::test]
async fn full_response() {
    let mut local = LocalPlace::new(product::ClientPlatform::Ios);
    local.client.mock = Some(Arc::new(|_| {
        Box::pin(async {
            let body = r#"{"ipAddress":"198.51.100.23","cityName":"Shanghai","regionName":"Shanghai","countryName":"China","countryCode":"CN","asnOrganization":"China Telecom","longitude":121.47,"latitude":31.23}"#;
            Ok(http::Response::new(body).into())
        })
    }));
    assert_eq!(
        local.refresh().await.unwrap(),
        Place {
            ip: Some("198.51.100.23".parse().unwrap()),
            city: Some("Shanghai".into()),
            region: Some("Shanghai".into()),
            country_code: Some("CN".into()),
            isp: Some("China Telecom".into()),
            longitude: Some(121.47),
            latitude: Some(31.23),
        }
    );
}

#[tokio::test(start_paused = true)]
async fn partial_nulls_and_failed_attempts_preserve_last_success() {
    let mut local = LocalPlace::new(product::ClientPlatform::Android);
    let replies = std::sync::Mutex::new(
        [
            (
                200,
                r#"{"cityName":"上海","ipAddress":null,"latitude":null}"#,
            ),
            (503, ""),
            (200, r#"{"ipAddress":null,"cityName":null}"#),
            (200, r#"{"cityName":"上海"}"#),
        ]
        .into_iter(),
    );
    local.client.mock = Some(Arc::new(move |request| {
        assert_eq!(request.url().as_str(), ENDPOINT);
        assert_eq!(request.method(), Method::GET);
        let (status, body) = replies.lock().unwrap().next().unwrap();
        Box::pin(async move {
            Ok(http::Response::builder()
                .status(status)
                .body(body)
                .unwrap()
                .into())
        })
    }));
    let mut changes = local.subscribe();
    assert!(local.updated_at().is_none());
    let place = local.refresh().await.unwrap();
    assert_eq!(
        place,
        Place {
            city: Some("上海".into()),
            ..Place::default()
        }
    );
    assert_eq!(changes.borrow_and_update().as_ref(), Some(&place));
    let time = local.updated_at().unwrap();
    for expected in [PlaceError::Status(503), PlaceError::InvalidResponse] {
        assert!(matches!(
            local.refresh().await,
            Err(PlaceError::RateLimited(_))
        ));
        tokio::time::advance(Duration::from_secs(60)).await;
        assert_eq!(local.refresh().await, Err(expected));
        assert_eq!(local.updated_at(), Some(time));
        assert_eq!(changes.borrow().as_ref(), Some(&place));
    }
    tokio::time::advance(Duration::from_secs(60)).await;
    assert_eq!(local.refresh().await, Ok(place));
    assert!(!changes.has_changed().unwrap());
}

#[tokio::test(start_paused = true)]
async fn timeout_and_minute_guard_include_in_flight_attempts() {
    let mut local = LocalPlace::new(product::ClientPlatform::Ios);
    local.client.mock = Some(Arc::new(|_| Box::pin(std::future::pending())));
    let start = Instant::now();
    let (first, concurrent) = tokio::join!(local.refresh(), local.refresh());
    assert_eq!(first, Err(PlaceError::Network(NetError::Timeout)));
    assert_eq!(
        concurrent,
        Err(PlaceError::RateLimited(Duration::from_secs(60)))
    );
    assert_eq!(start.elapsed(), Duration::from_secs(5));
    tokio::time::advance(Duration::from_secs(54)).await;
    assert_eq!(
        local.refresh().await,
        Err(PlaceError::RateLimited(Duration::from_secs(1)))
    );
    tokio::time::advance(Duration::from_secs(1)).await;
    assert_eq!(
        local.refresh().await,
        Err(PlaceError::Network(NetError::Timeout))
    );
}
