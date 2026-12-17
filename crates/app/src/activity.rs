use super::*;
#[cfg(test)]
mod tests;
use client::{Connection, LogEntry};
use jiff::{Timestamp, tz::TimeZone};
use std::{
    collections::{HashMap, VecDeque},
    fmt::Write,
    sync::Mutex,
};
use tokio::{
    sync::Notify,
    time::{Duration, Instant, sleep},
};

type Window = VecDeque<(Instant, u64, u64)>;

#[derive(Default)]
struct Rates(HashMap<String, Window>);

impl Rates {
    fn track(&mut self, connections: Vec<Connection>, now: Instant) -> Vec<ConnectionRow> {
        let mut old = std::mem::take(&mut self.0);
        connections
            .into_iter()
            .map(|flow| {
                let mut window = old.remove(&flow.id).unwrap_or_default();
                if window.len() == 4 {
                    window.pop_front();
                }
                window.push_back((now, flow.upload, flow.download));
                let (start, upload, download) = window[0];
                let span = now.duration_since(start).as_secs_f64();
                let rate = |delta: u64| {
                    if span > 0.0 {
                        (delta as f64 / span) as u64
                    } else {
                        0
                    }
                };
                self.0.insert(flow.id.clone(), window);
                ConnectionRow {
                    id: flow.id,
                    host: flow.host,
                    network: flow.network,
                    rule: flow.rule,
                    chains: flow.chains,
                    process: flow.process,
                    upload: flow.upload,
                    download: flow.download,
                    up: rate(flow.upload.saturating_sub(upload)),
                    down: rate(flow.download.saturating_sub(download)),
                    started_at_ms: flow.started_at_unix_ms,
                    source: flow.source,
                    destination: flow.destination,
                    rule_entry_id: flow.rule_entry_id,
                }
            })
            .collect()
    }
}

impl ConnectionRow {
    pub fn arrange<'a>(
        rows: &'a [Self],
        query: &str,
        network: &str,
        sort: &str,
        descending: bool,
    ) -> Vec<&'a Self> {
        let needle = query.trim().to_lowercase();
        let mut shown: Vec<_> = rows
            .iter()
            .filter(|row| {
                (network == "all" || row.network.eq_ignore_ascii_case(network))
                    && (needle.is_empty()
                        || [&row.host, &row.destination, &row.process, &row.rule]
                            .into_iter()
                            .chain(&row.chains)
                            .any(|field| field.to_lowercase().contains(&needle)))
            })
            .collect();
        shown.sort_by_key(|row| (row.started_at_ms, &row.id));
        if matches!(sort, "rate" | "traffic") {
            shown.sort_by_key(|row| {
                let total = if sort == "rate" {
                    row.up as u128 + row.down as u128
                } else {
                    row.upload as u128 + row.download as u128
                };
                if descending { u128::MAX - total } else { total }
            });
        } else if !descending {
            shown.reverse();
        }
        shown
    }
    fn port(&self) -> &str {
        self.destination
            .rsplit_once(':')
            .map_or("", |(_, port)| port)
    }
    pub fn address(&self) -> String {
        if self.host.is_empty() {
            self.destination.clone()
        } else if self.port().is_empty() {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port())
        }
    }
    pub fn protocol(&self) -> String {
        let network = self.network.to_ascii_uppercase();
        let label = match (network.as_str(), self.port()) {
            ("TCP", "80") => "HTTP",
            ("TCP", "443") => "HTTPS",
            ("UDP", "443") => "QUIC",
            ("TCP" | "UDP", "53") => "DNS",
            _ => return network,
        };
        format!("{network} · {label}")
    }
    pub fn chain(&self) -> String {
        self.chains.join(" › ")
    }
    pub fn process_name(&self) -> &str {
        self.process.rsplit(['/', '\\']).next().unwrap_or_default()
    }
}

struct Connections {
    rows: watch::Sender<Vec<ConnectionRow>>,
    wake: Notify,
}

impl Connections {
    async fn monitor(
        self: Arc<Self>,
        backend: Arc<dyn KernelBackend>,
        mut visible: watch::Receiver<bool>,
        state: watch::Receiver<TunnelState>,
    ) {
        let mut rates = Rates::default();
        loop {
            if self.rows.receiver_count() == 0 || !*visible.borrow() {
                rates.0.clear();
                tokio::select! {
                    _ = self.wake.notified() => (),
                    result = visible.changed() => if result.is_err() { return; },
                }
                continue;
            }
            let running = state.borrow().phase == Phase::Connected;
            let flows = if running {
                backend.poll_connections().await.unwrap_or_default()
            } else {
                vec![]
            };
            let rows = rates.track(flows, Instant::now());
            self.rows.send_if_modified(|current| {
                if *current == rows {
                    return false;
                }
                *current = rows;
                true
            });
            tokio::select! {
                _ = sleep(Duration::from_secs(1)) => (),
                _ = self.rows.closed() => (),
                _ = self.wake.notified() => (),
                result = visible.changed() => if result.is_err() { return; },
            }
        }
    }
}

const LIMIT: usize = 5000;

#[derive(Default)]
struct Buffer {
    lines: VecDeque<LogRow>,
    next: u64,
    paused_at: Option<u64>,
}

impl Buffer {
    fn extend(&mut self, entries: Vec<LogEntry>) {
        for entry in entries {
            if self.lines.len() == LIMIT {
                self.lines.pop_front();
            }
            self.lines.push_back(LogRow {
                seq: self.next,
                level: entry.level,
                message: entry.message,
                time_ms: entry.time_unix_ms,
            });
            self.next += 1;
        }
    }
    fn cursor(&self) -> LogsCursor {
        LogsCursor {
            seq: self.paused_at.unwrap_or(self.next),
            paused: self.paused_at.is_some(),
        }
    }
    fn page(&self, since: u64, level: LogLevel, query: &str) -> LogPage {
        let next_seq = self.cursor().seq;
        let first = self.lines.front().map_or(self.next, |line| line.seq);
        let needle = query.trim().to_lowercase();
        let rows = self
            .lines
            .iter()
            .filter(|line| {
                line.seq >= since
                    && line.seq < next_seq
                    && line.level as u8 >= level as u8
                    && (needle.is_empty() || line.message.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect();
        LogPage {
            rows,
            next_seq,
            truncated: since < first,
        }
    }
}

fn export(rows: &[LogRow], zone: TimeZone) -> String {
    let mut output = String::new();
    for row in rows {
        let label = match row.level {
            LogLevel::Debug => "DEBUG",
            LogLevel::Info => "INFO",
            LogLevel::Warning => "WARN",
            LogLevel::Error => "ERROR",
        };
        let stamp = i64::try_from(row.time_ms)
            .ok()
            .and_then(|ms| Timestamp::from_millisecond(ms).ok())
            .unwrap_or(Timestamp::UNIX_EPOCH)
            .to_zoned(zone.clone());
        let _ = writeln!(
            output,
            "{} {label:<5} {}",
            stamp.strftime("%Y-%m-%d %H:%M:%S%.3f"),
            row.message
        );
    }
    output
}

fn subscription(level: LogLevel) -> LogLevel {
    if level == LogLevel::Debug {
        level
    } else {
        LogLevel::Info
    }
}
fn log_interval(visible: bool, page: Page) -> Duration {
    if !visible {
        Duration::from_secs(60)
    } else if page == Page::Activity {
        Duration::from_millis(500)
    } else {
        Duration::from_secs(10)
    }
}

struct Logs {
    buffer: Mutex<Buffer>,
    cursor: watch::Sender<LogsCursor>,
}

impl Logs {
    fn update(&self, change: impl FnOnce(&mut Buffer)) {
        let mut buffer = self
            .buffer
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        change(&mut buffer);
        self.cursor.send_replace(buffer.cursor());
    }
    async fn monitor(
        self: Arc<Self>,
        backend: Arc<dyn KernelBackend>,
        mut visible: watch::Receiver<bool>,
        mut page: watch::Receiver<Page>,
        mut level: watch::Receiver<LogLevel>,
    ) {
        let mut interval = log_interval(*visible.borrow(), *page.borrow());
        let mut deadline = Instant::now() + interval;
        loop {
            let changed = tokio::select! {
                _ = tokio::time::sleep_until(deadline) => false,
                result = visible.changed() => if result.is_err() { return; } else { true },
                result = page.changed() => if result.is_err() { return; } else { true },
                result = level.changed() => if result.is_err() { return; } else { false },
            };
            if changed {
                let next = log_interval(*visible.borrow_and_update(), *page.borrow_and_update());
                if next == interval {
                    continue;
                }
                interval = next;
                if interval >= Duration::from_secs(10) {
                    deadline = Instant::now() + interval;
                    continue;
                }
            }
            let threshold = *level.borrow_and_update();
            if let Ok(entries) = backend.poll_logs(threshold).await
                && !entries.is_empty()
            {
                self.update(|buffer| buffer.extend(entries));
            }
            deadline = Instant::now() + interval;
        }
    }
}

pub struct ActivityService {
    shared: Arc<Shared>,
    connections: Arc<Connections>,
    logs: Arc<Logs>,
    level: watch::Sender<LogLevel>,
}

impl ActivityService {
    pub(super) fn new(shared: Arc<Shared>, state: watch::Receiver<TunnelState>) -> Self {
        let connections = Arc::new(Connections {
            rows: watch::Sender::new(vec![]),
            wake: Notify::new(),
        });
        let logs = Arc::new(Logs {
            buffer: Mutex::default(),
            cursor: watch::Sender::new(LogsCursor {
                seq: 0,
                paused: false,
            }),
        });
        let level = watch::Sender::new(LogLevel::Info);
        shared.handle.spawn(connections.clone().monitor(
            shared.backend.clone(),
            shared.foreground.subscribe(),
            state,
        ));
        shared.handle.spawn(logs.clone().monitor(
            shared.backend.clone(),
            shared.foreground.subscribe(),
            shared.page.subscribe(),
            level.subscribe(),
        ));
        Self {
            shared,
            connections,
            logs,
            level,
        }
    }
    pub fn connections(&self) -> watch::Receiver<Vec<ConnectionRow>> {
        let receiver = self.connections.rows.subscribe();
        if self.connections.rows.receiver_count() == 1 {
            self.connections.wake.notify_one();
        }
        receiver
    }
    async fn close(&self, id: Option<String>) -> Result<(), AppError> {
        let backend = self.shared.backend.clone();
        let connections = self.connections.clone();
        self.shared
            .run(async move {
                match id {
                    Some(id) => backend.close_connection(&id).await?,
                    None => backend.close_all_connections().await?,
                }
                connections.wake.notify_one();
                Ok(())
            })
            .await
    }
    pub async fn close_connection(&self, id: String) -> Result<(), AppError> {
        self.close(Some(id)).await
    }
    pub async fn close_all(&self) -> Result<(), AppError> {
        self.close(None).await
    }
    pub fn logs(&self, since_seq: u64, level: LogLevel, query: String) -> LogPage {
        self.logs
            .buffer
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .page(since_seq, level, &query)
    }
    pub fn logs_cursor(&self) -> watch::Receiver<LogsCursor> {
        self.logs.cursor.subscribe()
    }
    pub async fn set_log_level(&self, level: LogLevel) -> Result<(), AppError> {
        let threshold = subscription(level);
        self.level
            .send_if_modified(|current| std::mem::replace(current, threshold) != threshold);
        Ok(())
    }
    pub fn pause_logs(&self, paused: bool) {
        self.logs.update(|buffer| {
            if paused {
                buffer.paused_at.get_or_insert(buffer.next);
            } else {
                buffer.paused_at = None;
            }
        });
    }
    pub fn clear_logs(&self) {
        self.logs.update(|buffer| {
            buffer.lines.clear();
            if buffer.paused_at.is_some() {
                buffer.paused_at = Some(buffer.next);
            }
        });
    }
    pub fn export_logs(&self, level: LogLevel, query: String) -> String {
        export(&self.logs(0, level, query).rows, TimeZone::system())
    }
}
