use super::*;
use crate::tunnel::tests::{Host, fixture};
use LogLevel::{Debug, Error, Info, Warning};
use tokio::time::{advance, timeout};

fn flow(id: &str) -> Connection {
    Connection {
        id: id.into(),
        host: format!("{id}.example.com"),
        network: "tcp".into(),
        rule: "MATCH".into(),
        chains: vec!["节点选择".into(), "香港 01".into()],
        process: "/usr/bin/curl".into(),
        upload: 0,
        download: 0,
        started_at_unix_ms: 1000,
        source: String::new(),
        destination: "198.18.0.1:443".into(),
        rule_entry_id: String::new(),
    }
}
#[test]
fn rates_average_over_the_last_polls() {
    let mut rates = Rates::default();
    let now = Instant::now();
    let mut sample = flow("one");
    for (offset, (total, expected)) in [0, 1000, 1000, 4000, 6000, 8000]
        .into_iter()
        .zip([0, 1000, 500, 1333, 1666, 2333])
        .enumerate()
    {
        sample.download = total;
        let rows = rates.track(
            vec![sample.clone()],
            now + Duration::from_secs(offset as u64),
        );
        assert_eq!(rows[0].down, expected);
    }
}
#[tokio::test]
async fn a_stopped_core_has_no_connections() {
    let (_dir, host, app) = fixture().await;
    app.set_foreground(true);
    let rows = app.activity.connections();
    app.tunnel.refresh().await.unwrap();
    assert!(!rows.has_changed().unwrap());
    assert!(rows.borrow().is_empty());
    assert_eq!(host.count("poll_connections"), 0);
}
#[test]
fn search_and_network_filter() {
    let mut rows = Rates::default().track(
        vec![flow("one"), flow("two"), flow("three")],
        Instant::now(),
    );
    rows[0].host = "github.com".into();
    rows[0].process = "Code Helper".into();
    rows[1].network = "udp".into();
    rows[1].destination = "223.5.5.5:53".into();
    rows[2].chains = vec!["DIRECT".into()];
    let ids = |query, network| {
        ConnectionRow::arrange(&rows, query, network, "duration", true)
            .into_iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("GITHUB", "all"), ["one"]);
    assert_eq!(ids("code", "all"), ["one"]);
    assert_eq!(ids("223.5", "all"), ["two"]);
    assert_eq!(ids("direct", "all"), ["three"]);
    assert_eq!(ids("", "udp"), ["two"]);
    assert_eq!(ids("  ", "tcp"), ["one", "three"]);
}
#[test]
fn sorts_largest_first_and_keeps_ties_in_place() {
    let mut rows =
        Rates::default().track(vec![flow("old"), flow("new"), flow("mid")], Instant::now());
    for (row, (start, rate, total)) in
        rows.iter_mut()
            .zip([(1000, 5, 10), (3000, 50, 10), (2000, 5, 900)])
    {
        row.started_at_ms = start;
        row.down = rate;
        row.download = total;
    }
    let ids = |sort, desc| {
        ConnectionRow::arrange(&rows, "", "all", sort, desc)
            .into_iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("duration", true), ["old", "mid", "new"]);
    assert_eq!(ids("duration", false), ["new", "mid", "old"]);
    assert_eq!(ids("rate", true), ["new", "old", "mid"]);
    assert_eq!(ids("rate", false), ["old", "mid", "new"]);
    assert_eq!(ids("traffic", true), ["mid", "old", "new"]);
}
#[test]
fn table_text() {
    let mut row = Rates::default()
        .track(vec![flow("one")], Instant::now())
        .remove(0);
    assert_eq!(row.address(), "one.example.com:443");
    assert_eq!(row.protocol(), "TCP · HTTPS");
    assert_eq!(row.chain(), "节点选择 › 香港 01");
    assert_eq!(row.process_name(), "curl");
    row.host.clear();
    row.network = "udp".into();
    row.destination = "223.5.5.5:53".into();
    row.process = r"C:\Chrome\chrome.exe".into();
    assert_eq!(row.address(), "223.5.5.5:53");
    assert_eq!(row.protocol(), "UDP · DNS");
    assert_eq!(row.process_name(), "chrome.exe");
}
#[tokio::test(start_paused = true)]
async fn connections_poll_only_while_shown() {
    let host = Arc::new(Host::default());
    let (visible, shown) = watch::channel(false);
    let connections = Arc::new(Connections {
        rows: watch::Sender::new(vec![]),
        wake: Notify::new(),
    });
    let (_dir, _, app) = fixture().await;
    let mut connected = app.tunnel.state().borrow().clone();
    connected.phase = Phase::Connected;
    let (_state, state) = watch::channel(connected);
    let rows = connections.rows.subscribe();
    tokio::spawn(connections.monitor(host.clone(), shown, state));
    tick(2000).await;
    assert_eq!(host.count("get_status"), 0);
    assert_eq!(host.count("poll_connections"), 0);
    visible.send(true).unwrap();
    tick(999).await;
    assert_eq!(host.count("poll_connections"), 1);
    tick(1).await;
    assert_eq!(host.count("poll_connections"), 2);
    assert!(!rows.has_changed().unwrap());
    drop(rows);
    tick(3000).await;
    assert_eq!(host.count("poll_connections"), 2);
    assert_eq!(host.count("get_status"), 0);
}
#[tokio::test]
async fn closing_connections_and_the_detail() {
    let (_dir, _, app) = fixture().await;
    app.set_foreground(true);
    app.tunnel.connect().await.unwrap();
    let mut rows = app.activity.connections();
    timeout(Duration::from_secs(3), async {
        let id = rows.wait_for(|rows| !rows.is_empty()).await.unwrap()[0]
            .id
            .clone();
        app.activity.close_connection(id.clone()).await.unwrap();
        rows.wait_for(|rows| rows.iter().all(|row| row.id != id))
            .await
            .unwrap();
        app.activity.close_all().await.unwrap();
        rows.wait_for(Vec::is_empty).await.unwrap();
    })
    .await
    .unwrap();
}

fn entry(level: LogLevel, message: &str) -> LogEntry {
    LogEntry {
        level,
        message: message.into(),
        time_unix_ms: 7,
    }
}
fn lines() -> Buffer {
    let mut buffer = Buffer::default();
    buffer.extend(vec![
        entry(Debug, "[DNS] github.com"),
        entry(Info, "[TCP] github.com:443"),
        entry(Warning, "dial error"),
        entry(Error, "pull error"),
    ]);
    buffer
}
#[test]
fn buffer_keeps_the_most_recent_lines() {
    let mut buffer = Buffer::default();
    buffer.extend(vec![entry(Info, "line"); LIMIT + 2]);
    let page = buffer.page(0, Info, "");
    assert!(page.truncated);
    assert_eq!(page.rows[0].seq, 2);
    assert_eq!(page.next_seq, LIMIT as u64 + 2);
    assert_eq!(buffer.page(page.next_seq - 1, Info, "").rows.len(), 1);
}
#[test]
fn level_and_search_filter() {
    let buffer = lines();
    assert_eq!(buffer.page(0, Info, "").rows.len(), 3);
    assert_eq!(buffer.page(0, Debug, "GITHUB").rows.len(), 2);
    assert_eq!(buffer.page(0, Warning, " error ").rows.len(), 2);
}
#[test]
fn debug_is_the_only_filter_that_subscribes_below_info() {
    assert_eq!(subscription(Debug), Debug);
    assert_eq!([Info, Warning, Error].map(subscription), [Info; 3]);
}
#[test]
fn export_text() {
    let mut buffer = Buffer::default();
    let mut started = entry(Info, "started");
    started.time_unix_ms = 1007;
    buffer.extend(vec![entry(Warning, "[TCP] dial error"), started]);
    assert_eq!(
        export(&buffer.page(0, Info, "").rows, TimeZone::UTC),
        "1970-01-01 00:00:00.007 WARN  [TCP] dial error\n1970-01-01 00:00:01.007 INFO  started\n"
    );
}
#[tokio::test]
async fn level_filter_shows_and_hides_held_lines() {
    let (_dir, _, app) = fixture().await;
    app.activity.logs.update(|buffer| *buffer = lines());
    for (level, count) in [(Error, 1), (Warning, 2), (Debug, 4), (Info, 3)] {
        app.activity.set_log_level(level).await.unwrap();
        assert_eq!(app.activity.logs(0, level, String::new()).rows.len(), count);
        assert_eq!(*app.activity.level.borrow(), subscription(level));
    }
}
#[tokio::test]
async fn pause_holds_new_lines_until_resumed() {
    let (_dir, _, app) = fixture().await;
    let cursor = app.activity.logs_cursor();
    app.activity.pause_logs(true);
    app.activity.logs.update(|buffer| {
        buffer.extend(vec![
            entry(Info, "one"),
            entry(Debug, "hidden"),
            entry(Info, "two"),
        ])
    });
    assert!(cursor.borrow().paused);
    assert!(app.activity.logs(0, Info, String::new()).rows.is_empty());
    app.activity.pause_logs(false);
    assert_eq!(app.activity.logs(0, Info, String::new()).rows.len(), 2);
    app.activity.clear_logs();
    assert_eq!(cursor.borrow().seq, 3);
    assert!(app.activity.logs(0, Debug, String::new()).rows.is_empty());
}
async fn tick(ms: u64) {
    tokio::task::yield_now().await;
    advance(Duration::from_millis(ms)).await;
    tokio::task::yield_now().await;
}
#[tokio::test(start_paused = true)]
async fn logs_keep_arriving_slower_while_the_window_hides() {
    let host = Arc::new(Host::default());
    let (visible, shown) = watch::channel(false);
    let (page, current) = watch::channel(Page::Activity);
    let (_level, threshold) = watch::channel(Info);
    let logs = Arc::new(Logs {
        buffer: Mutex::default(),
        cursor: watch::Sender::new(Buffer::default().cursor()),
    });
    tokio::spawn(logs.monitor(host.clone(), shown, current, threshold));
    tick(59999).await;
    assert_eq!(host.count("poll_logs"), 0);
    tick(1).await;
    assert_eq!(host.count("poll_logs"), 1);
    visible.send(true).unwrap();
    tick(500).await;
    assert_eq!(host.count("poll_logs"), 3);
    page.send(Page::Home).unwrap();
    tick(9999).await;
    assert_eq!(host.count("poll_logs"), 3);
    tick(1).await;
    assert_eq!(host.count("poll_logs"), 4);
}
#[test]
fn buffer_limit_drops_the_oldest_lines() {
    let mut buffer = lines();
    buffer.extend(vec![entry(Info, "recent"); LIMIT]);
    let page = buffer.page(2, Debug, "");
    assert!(page.truncated);
    assert_eq!(page.rows.len(), LIMIT);
    assert!(page.rows.iter().all(|row| row.message == "recent"));
    assert!(!buffer.page(4, Debug, "").truncated);
}
#[test]
fn export_preserves_unicode_sequences() {
    let mut buffer = Buffer::default();
    let message = "香港 🇭🇰 👩‍💻 e\u{301}";
    buffer.extend(vec![entry(Info, message)]);
    assert!(
        export(&buffer.page(0, Info, "").rows, TimeZone::UTC).ends_with(&format!("{message}\n"))
    );
}
#[test]
fn the_logs_are_read_at_full_rate_only_while_the_activity_page_shows() {
    for page in [Page::Activity, Page::Home, Page::Settings] {
        assert_eq!(log_interval(false, page), Duration::from_secs(60));
        assert_eq!(
            log_interval(true, page),
            Duration::from_millis(if page == Page::Activity { 500 } else { 10000 })
        );
    }
}

#[tokio::test(start_paused = true)]
async fn repeated_hidden_log_reads() {
    let host = Arc::new(Host::default());
    let (_visible, shown) = watch::channel(false);
    let (_page, current) = watch::channel(Page::Home);
    let (_level, threshold) = watch::channel(Info);
    let logs = Arc::new(Logs {
        buffer: Mutex::default(),
        cursor: watch::Sender::new(Buffer::default().cursor()),
    });
    tokio::spawn(logs.monitor(host.clone(), shown, current, threshold));
    let start = std::time::Instant::now();
    for _ in 0..360 {
        tick(10000).await;
    }
    println!(
        "hidden logs {:?} polls {}",
        start.elapsed(),
        host.count("poll_logs")
    );
    assert_eq!(host.count("poll_logs"), 60);
}
