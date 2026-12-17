use super::*;
use configuration::Configuration;
use std::{collections::HashSet, time::Duration};
use tokio::{sync::Mutex, task::JoinSet};

pub struct DelayOptions {
    pub method: String,
    pub timeout: u64,
    pub concurrency: usize,
}

pub struct DelayResult {
    pub method: String,
    pub fallback: bool,
}

#[derive(Default)]
struct Snapshot {
    key: Option<String>,
    config: Configuration,
    delays: HashMap<String, u32>,
}

pub struct PolicyPanel {
    library: Arc<profiles::Library>,
    current: Mutex<Snapshot>,
    output: watch::Sender<HomePanel>,
    probes: Mutex<()>,
    progress: watch::Sender<DelayProgress>,
}

impl PolicyPanel {
    pub fn new(library: Arc<profiles::Library>) -> Self {
        let mode = library.dependencies().settings.with(crate::saved_mode);
        Self {
            library,
            current: Mutex::default(),
            probes: Mutex::default(),
            progress: watch::Sender::default(),
            output: watch::Sender::new(HomePanel {
                source: PanelSource::Configuration,
                mode,
                groups: vec![],
            }),
        }
    }

    pub fn subscribe(&self) -> watch::Receiver<HomePanel> {
        self.output.subscribe()
    }

    pub fn progress(&self) -> watch::Receiver<DelayProgress> {
        self.progress.subscribe()
    }

    fn report(&self, done: usize, total: usize) {
        let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
        self.progress.send_replace(DelayProgress {
            done: count(done),
            total: count(total),
        });
    }

    pub(crate) fn edits(&self) -> watch::Receiver<()> {
        self.library.dependencies().db.policy_changes()
    }

    fn publish(&self, snapshot: &Snapshot, mode: Mode, source: PanelSource) {
        let test = self.library.dependencies().settings.with(delay_test);
        let mut panel = project(
            mode,
            &snapshot.config.groups,
            test,
            source,
            &snapshot.config.regions,
        );
        if source == PanelSource::Configuration {
            for node in panel
                .groups
                .iter_mut()
                .flat_map(|group| &mut group.regions)
                .flat_map(|region| &mut region.nodes)
            {
                node.delay_ms = snapshot.delays.get(&node.name).copied();
            }
        }
        self.output
            .send_if_modified(|current| std::mem::replace(current, panel) != *current);
    }

    pub(crate) async fn show_mode(&self, mode: Mode) {
        let snapshot = self.current.lock().await;
        let source = self.output.borrow().source;
        self.publish(&snapshot, mode, source);
    }

    async fn load_kernel(&self, snapshot: &mut Snapshot) -> Result<(), AppError> {
        let deps = self.library.dependencies();
        let groups = deps.backend.list_groups().await?;
        let test = deps.settings.with(delay_test);
        for proxy in groups.iter().flat_map(|group| &group.proxies) {
            if let Some(delay) = proxy.delay(test) {
                snapshot.delays.insert(proxy.name.clone(), delay);
            }
        }
        snapshot.config = Configuration {
            groups,
            ..Default::default()
        };
        Ok(())
    }

    pub async fn refresh(&self, mode: Mode, live: bool, fetch: bool) -> Result<(), AppError> {
        let mut snapshot = self.current.lock().await;
        self.library.tunnel.prepare_routing().await?;
        let key = self.library.tunnel.choice_key();
        let deps = self.library.dependencies();
        let switched = key != snapshot.key;
        if switched {
            *snapshot = Snapshot {
                key,
                ..Default::default()
            };
        }
        let source = if live {
            PanelSource::Kernel
        } else {
            PanelSource::Configuration
        };
        let changed = self.output.borrow().source != source;
        if live && fetch {
            self.load_kernel(&mut snapshot).await?;
        } else if live && changed {
            snapshot.config = Configuration::default();
        } else if !live && (fetch || changed || switched) {
            let mut config = configuration::read(&self.library).await.unwrap_or_default();
            if let Some(key) = &snapshot.key
                && let Some(choices) = store::State(&deps.db).get::<HashMap<String, String>>(key)?
            {
                for group in config.groups.iter_mut().filter(|group| group.selectable()) {
                    if let Some(member) = choices.get(&group.name)
                        && group.proxies.iter().any(|proxy| &proxy.name == member)
                    {
                        group.now.clone_from(member);
                    }
                }
            }
            let Snapshot {
                config: previous,
                delays,
                ..
            } = &mut *snapshot;
            delays.retain(|name, _| {
                previous
                    .endpoints
                    .get(name)
                    .is_none_or(|old| config.endpoints.get(name) == Some(old))
            });
            snapshot.config = config;
        } else if !switched && self.output.borrow().mode == mode {
            return Ok(());
        }
        self.publish(&snapshot, mode, source);
        Ok(())
    }

    pub async fn select(&self, group: &str, proxy: &str) -> Result<(), AppError> {
        let mut snapshot = self.current.lock().await;
        let Some(key) = &snapshot.key else {
            return Ok(());
        };
        if !self.output.borrow().groups.iter().any(|item| {
            item.name == group && item.selectable && item.now != proxy && item.contains(proxy)
        }) {
            return Ok(());
        }
        self.library.tunnel.choose(key, group, proxy).await?;
        let (mode, source) = {
            let panel = self.output.borrow();
            (panel.mode, panel.source)
        };
        if source == PanelSource::Kernel {
            self.load_kernel(&mut snapshot).await?;
        } else if let Some(item) = snapshot
            .config
            .groups
            .iter_mut()
            .find(|item| item.name == group)
        {
            item.now = proxy.into();
        }
        self.publish(&snapshot, mode, source);
        Ok(())
    }

    pub async fn measure(
        &self,
        group: Option<String>,
        options: Option<DelayOptions>,
    ) -> Result<DelayResult, AppError> {
        let _batch = self.probes.lock().await;
        let deps = self.library.dependencies();
        let options = options.unwrap_or_else(|| DelayOptions {
            method: deps.settings.with(|s| s.delay_test.clone()),
            timeout: 5,
            concurrency: 8,
        });
        let snapshot = self.current.lock().await;
        let panel = self.output.borrow().clone();
        let mut names: Vec<_> = panel
            .groups
            .iter()
            .filter(|item| group.as_ref().is_none_or(|name| name == &item.name))
            .map(|item| item.name.clone())
            .collect();
        if panel.source == PanelSource::Kernel {
            let key = snapshot.key.clone();
            drop(snapshot);
            let (test, method) = deps
                .settings
                .with(|s| (delay_test(s), s.delay_test.clone()));
            let members = |name: &str| {
                panel
                    .groups
                    .iter()
                    .filter(|item| item.name == name)
                    .flat_map(|item| &item.regions)
                    .flat_map(|region| &region.nodes)
                    .map(|node| node.name.clone())
                    .collect::<Vec<_>>()
            };
            let total = names
                .iter()
                .flat_map(|name| members(name))
                .collect::<HashSet<_>>()
                .len();
            let mut measured = HashSet::new();
            self.report(0, total);
            for name in names {
                deps.backend.health_check(&name, test).await?;
                measured.extend(members(&name));
                self.report(measured.len(), total);
            }
            let mut current = self.current.lock().await;
            if current.key == key && self.output.borrow().source == PanelSource::Kernel {
                self.load_kernel(&mut current).await?;
                let mode = self.output.borrow().mode;
                self.publish(&current, mode, PanelSource::Kernel);
            }
            return Ok(DelayResult {
                method,
                fallback: false,
            });
        }
        let mut targets = HashMap::new();
        let key = {
            let mut seen = HashSet::new();
            while let Some(name) = names.pop() {
                if !seen.insert(name.clone()) {
                    continue;
                }
                if let Some(group) = snapshot
                    .config
                    .groups
                    .iter()
                    .find(|group| group.name == name)
                {
                    names.extend(group.proxies.iter().map(|item| item.name.clone()));
                } else if let Some(endpoint) = snapshot.config.endpoints.get(&name) {
                    targets.insert(name, endpoint.clone());
                }
            }
            snapshot.key.clone()
        };
        drop(snapshot);
        let total = targets.len();
        let mut done = 0;
        self.report(done, total);
        let timeout = Duration::from_secs(options.timeout.clamp(1, 15));
        let mut pending = JoinSet::new();
        let mut targets = targets.into_iter();
        loop {
            while pending.len() < options.concurrency.clamp(1, 16) {
                let Some((name, (server, port))) = targets.next() else {
                    break;
                };
                pending.spawn(async move {
                    let delay = net::tcp_delay(&server, port, timeout).await;
                    (name, (server, port), delay)
                });
            }
            let Some(result) = pending.join_next().await else {
                break;
            };
            let (name, endpoint, delay) =
                result.map_err(|_| AppError::new("cancelled", "Probe cancelled", true))?;
            done += 1;
            self.report(done, total);
            let mut snapshot = self.current.lock().await;
            if snapshot.key != key || self.output.borrow().source != PanelSource::Configuration {
                break;
            }
            if snapshot.config.endpoints.get(&name) == Some(&endpoint) {
                snapshot.delays.insert(name, delay);
            }
        }
        let snapshot = self.current.lock().await;
        let mode = self.output.borrow().mode;
        if self.output.borrow().source == PanelSource::Configuration {
            self.publish(&snapshot, mode, PanelSource::Configuration);
        }
        Ok(DelayResult {
            method: "tcp".into(),
            fallback: options.method != "tcp",
        })
    }
}
