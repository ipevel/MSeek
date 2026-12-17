use super::*;
use product::ROUTING_HOSTS as HOSTS;
use serde::Deserialize;
use std::{cmp::Reverse, collections::HashSet};
use tokio::{
    task::JoinSet,
    time::{Instant, timeout, timeout_at},
};

#[cfg(test)]
mod tests;

const LIMIT: usize = 1 << 20;
const PROBE: Duration = Duration::from_secs(10);
const SETTLE: Duration = Duration::from_millis(1500);
const DOWNLOAD: Duration = Duration::from_secs(60);

#[derive(Clone, Deserialize)]
struct Entry {
    path: String,
    size: i64,
    sha256: String,
    #[serde(default)]
    kind: String,
}

#[derive(Deserialize)]
struct Manifest {
    version: u64,
    generated: String,
    files: Vec<Entry>,
}

struct Answer {
    raw: Vec<u8>,
    latency: Duration,
    version: u64,
    generated: String,
    template: Entry,
}

fn parse(raw: Vec<u8>, latency: Duration) -> Option<Answer> {
    if raw.len() > LIMIT {
        return None;
    }
    let Manifest {
        version,
        generated,
        files,
    } = serde_json::from_slice(&raw).ok()?;
    if version == 0 || version > i64::MAX as u64 || generated.len() < 10 {
        return None;
    }
    let mut seen = HashSet::new();
    for file in &files {
        if file.path.len() > 200
            || !seen.insert(&file.path)
            || file.path.split('/').any(|part| {
                matches!(part, "" | "." | "..")
                    || !part
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
            })
            || file.size < 0
            || file.sha256.len() != 64
            || !file
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
            || (file.kind == "template") != (file.path == "template.yaml")
        {
            return None;
        }
    }
    let template = files.into_iter().find(|file| file.kind == "template")?;
    if template.size > LIMIT as i64 {
        return None;
    }
    Some(Answer {
        raw,
        latency,
        version,
        generated,
        template,
    })
}

pub(super) struct Floors {
    pub hard: u64,
    soft: u64,
    ahead: u64,
}

impl Floors {
    pub fn new(current: &Value, now: f64) -> Self {
        let ahead = now as u64 + 86400;
        let base = bundled()["version"].as_u64().unwrap();
        let hard = base.max(
            current["floor"]
                .as_u64()
                .filter(|value| *value <= ahead)
                .unwrap_or_default(),
        );
        let soft = hard.max(current["version"].as_u64().unwrap_or_default());
        Self { hard, soft, ahead }
    }

    fn accepts(&self, version: u64, trusted: bool) -> bool {
        (self.hard..=self.ahead).contains(&version) && (trusted || version >= self.soft)
    }
}

enum Probe {
    Pending,
    Failed,
    Received(Answer),
}

pub(super) struct Snapshot {
    pub version: u64,
    pub generated: String,
    pub trusted: bool,
    template: Entry,
    ranked: Vec<usize>,
}

fn choose(answers: &[Probe], floors: &Floors) -> Option<Snapshot> {
    let received = answers
        .iter()
        .enumerate()
        .filter_map(|(index, probe)| match probe {
            Probe::Received(answer) => Some((index, answer)),
            _ => None,
        });
    let (_, winner, trusted) = received
        .clone()
        .filter_map(|(index, answer)| {
            let (_, operator, hops) = HOSTS[index];
            let agreed = received
                .clone()
                .any(|(other, peer)| HOSTS[other].1 != operator && peer.raw == answer.raw);
            let trusted = agreed || hops == 0;
            let priority = if agreed { 0 } else { hops + 1 };
            floors.accepts(answer.version, trusted).then_some((
                (priority, Reverse(answer.version)),
                answer,
                trusted,
            ))
        })
        .min_by_key(|candidate| candidate.0)?;
    let mut ranked: Vec<_> = (0..answers.len())
        .filter(|&index| !matches!(answers[index], Probe::Failed))
        .collect();
    ranked.sort_by_key(|&index| match &answers[index] {
        Probe::Received(answer) if answer.raw == winner.raw => (0, answer.latency),
        Probe::Pending => (1, Duration::ZERO),
        Probe::Received(answer) => (2, answer.latency),
        Probe::Failed => unreachable!(),
    });
    Some(Snapshot {
        version: winner.version,
        generated: winner.generated.clone(),
        trusted,
        template: winner.template.clone(),
        ranked,
    })
}

async fn get(
    fetcher: &dyn Fetcher,
    index: usize,
    path: &str,
    limit: usize,
    duration: Duration,
) -> Option<Vec<u8>> {
    let url = url::Url::parse(&format!("{}/{path}", HOSTS[index].0)).ok()?;
    timeout(duration, fetcher.resource(&url, limit, duration))
        .await
        .ok()?
        .ok()
        .filter(|body| body.len() <= limit)
}

pub(super) async fn latest(
    fetcher: &Arc<dyn Fetcher>,
    floors: &Floors,
) -> Result<Snapshot, ProfileError> {
    let mut tasks = JoinSet::new();
    let mut answers = Vec::new();
    for index in 0..HOSTS.len() {
        answers.push(Probe::Pending);
        let fetcher = fetcher.clone();
        tasks.spawn(async move {
            let start = Instant::now();
            let answer = get(fetcher.as_ref(), index, "manifest.json", LIMIT, PROBE)
                .await
                .and_then(|raw| parse(raw, start.elapsed()));
            (index, answer)
        });
    }
    let mut deadline = None;
    while !tasks.is_empty() {
        let result = match deadline {
            Some(end) => timeout_at(end, tasks.join_next()).await.ok().flatten(),
            None => tasks.join_next().await,
        };
        let Some(Ok((index, answer))) = result else {
            break;
        };
        if deadline.is_none()
            && answer
                .as_ref()
                .is_some_and(|answer| floors.accepts(answer.version, HOSTS[index].2 == 0))
        {
            deadline = Some(Instant::now() + SETTLE);
        }
        answers[index] = answer.map_or(Probe::Failed, Probe::Received);
    }
    tasks.shutdown().await;
    choose(&answers, floors)
        .ok_or_else(|| ProfileError::new(ProfileCode::DownloadFailed, "no usable routing manifest"))
}

impl Snapshot {
    pub fn needs_install(&self, current: &Value, floors: &Floors) -> bool {
        floors.accepts(self.version, self.trusted)
            && (self.version > floors.soft
                || (self.trusted
                    && floors.soft > floors.hard
                    && (self.version != floors.soft || current["sha256"] != self.template.sha256)))
    }

    pub fn digest(&self) -> &str {
        &self.template.sha256
    }

    pub async fn fetch(&self, fetcher: &dyn Fetcher) -> Result<Vec<u8>, ProfileError> {
        let size = self.template.size as usize;
        for &index in &self.ranked {
            if let Some(body) = get(fetcher, index, &self.template.path, size, DOWNLOAD).await
                && body.len() == size
                && subscription::sha256(&body) == self.template.sha256
            {
                return Ok(body);
            }
        }
        Err(ProfileError::new(
            ProfileCode::DownloadFailed,
            "no verified routing template",
        ))
    }
}
