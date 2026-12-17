use super::*;
use subscription::{Download, EntityTag, Fetched};

const FLOORS: Floors = Floors {
    hard: 10,
    soft: 12,
    ahead: 20,
};

fn manifest(version: u64) -> Value {
    json!({"version":version,"generated":"2026-12-01T00:00:00Z","files":[{
        "kind":"template","path":"template.yaml","size":4,"sha256":subscription::sha256(b"good")
    }]})
}

fn answer(version: u64, millis: u64) -> Probe {
    Probe::Received(
        parse(
            manifest(version).to_string().into_bytes(),
            Duration::from_millis(millis),
        )
        .unwrap(),
    )
}

#[test]
fn agreement_requires_identical_bytes_from_distinct_operators() {
    let mut answers = [
        answer(13, 5),
        answer(13, 2),
        answer(18, 1),
        answer(18, 3),
        Probe::Pending,
        answer(16, 4),
    ];
    let selected = choose(&answers, &FLOORS).unwrap();
    assert_eq!(selected.version, 13);
    assert!(selected.trusted);
    assert_eq!(selected.ranked, [1, 0, 4, 2, 3, 5]);
    if let Probe::Received(peer) = &mut answers[0] {
        peer.raw.push(b' ');
    }
    assert_eq!(choose(&answers, &FLOORS).unwrap().version, 16);
    answers[5] = answer(18, 4);
    answers[0] = answer(13, 5);
    assert_eq!(choose(&answers, &FLOORS).unwrap().version, 18);
}

#[test]
fn lone_hosts_follow_hops_then_version_and_only_trust_origin() {
    let mut answers = [
        answer(20, 1),
        answer(14, 2),
        answer(15, 3),
        Probe::Failed,
        Probe::Failed,
        answer(21, 1),
    ];
    let selected = choose(&answers, &FLOORS).unwrap();
    assert_eq!(selected.version, 15);
    assert!(!selected.trusted);
    answers[5] = answer(10, 5);
    let selected = choose(&answers, &FLOORS).unwrap();
    assert_eq!(selected.version, 10);
    assert!(selected.trusted);
    assert!(choose(&[answer(11, 1)], &FLOORS).is_none());
    assert!(choose(&[answer(11, 1), answer(11, 2)], &FLOORS).is_some());
    assert!(choose(&[answer(9, 1), answer(9, 2)], &FLOORS).is_none());
    assert!(choose(&[answer(21, 1)], &FLOORS).is_none());
}

#[test]
fn malformed_or_oversized_manifest_is_not_a_vote() {
    let valid = |value: Value| parse(value.to_string().into_bytes(), Duration::ZERO).is_some();
    let mut data = manifest(12);
    let file = data["files"][0].clone();
    data["files"] = json!([file, file]);
    assert!(!valid(data.clone()));
    data["files"][1]["kind"] = json!("provider");
    data["files"][1]["path"] = json!("../bad");
    assert!(!valid(data));
    for (field, value) in [
        ("size", json!(LIMIT + 1)),
        ("sha256", json!("bad")),
        ("kind", json!("other")),
        ("path", json!("wrong.yaml")),
    ] {
        let mut data = manifest(12);
        data["files"][0][field] = value;
        assert!(!valid(data));
    }
    let mut raw = manifest(12).to_string().into_bytes();
    raw.resize(LIMIT + 1, b' ');
    assert!(parse(raw, Duration::ZERO).is_none());
    assert!(parse(b"{".to_vec(), Duration::ZERO).is_none());
}

struct Mock;

#[async_trait::async_trait]
impl Fetcher for Mock {
    async fn resource(
        &self,
        url: &Url,
        limit: usize,
        duration: Duration,
    ) -> Result<Vec<u8>, ProfileError> {
        let index = HOSTS
            .iter()
            .position(|host| url.as_str().starts_with(host.0))
            .unwrap();
        if url.path().ends_with("/manifest.json") {
            assert_eq!((limit, duration), (LIMIT, PROBE));
            if index > 1 {
                std::future::pending::<()>().await;
            }
            tokio::time::sleep(Duration::from_millis(index as u64 * 2000)).await;
            return Ok(manifest(if index == 0 { 11 } else { 14 })
                .to_string()
                .into_bytes());
        }
        assert_eq!((limit, duration), (4, DOWNLOAD));
        Ok(match index {
            1 => b"bad!".to_vec(),
            2 => b"good!".to_vec(),
            3 => b"good".to_vec(),
            _ => panic!("unexpected fallback"),
        })
    }
    async fn fetch(&self, _: &Url) -> Result<Download, ProfileError> {
        unreachable!()
    }
    async fn fetch_if_changed(&self, _: &Url, _: &EntityTag) -> Result<Fetched, ProfileError> {
        unreachable!()
    }
}

#[tokio::test(start_paused = true)]
async fn rollback_does_not_start_settle_and_corrupt_hosts_are_skipped() {
    let fetcher: Arc<dyn Fetcher> = Arc::new(Mock);
    let start = Instant::now();
    let mut selected = latest(&fetcher, &FLOORS).await.unwrap();
    assert_eq!(start.elapsed(), Duration::from_millis(3500));
    assert_eq!(selected.ranked, [1, 2, 3, 4, 5, 0]);
    assert_eq!(selected.fetch(&Mock).await.unwrap(), b"good");
    selected.ranked.truncate(2);
    assert!(selected.fetch(&Mock).await.is_err());
}
