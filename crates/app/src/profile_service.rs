use super::*;
use accounts::{AccountSummary, sync};
use profiles::{Library, LibraryState, links::Link};
use std::{collections::VecDeque, path::Path, sync::Mutex, time::Duration};
use store::{Profile, ProfileId, secrets::Secret};

pub(super) struct Views {
    profiles: watch::Sender<ProfilesView>,
    pub accounts: watch::Sender<AccountsView>,
    pending: Mutex<VecDeque<(String, Secret)>>,
}

impl Views {
    pub fn new(state: &LibraryState, now: f64) -> Self {
        Self {
            profiles: watch::Sender::new(ProfilesView::read(state, now)),
            accounts: watch::Sender::new(AccountsView::read(state, now)),
            pending: Mutex::default(),
        }
    }
}

fn publish<Value: PartialEq>(sender: &watch::Sender<Value>, value: Value) {
    sender.send_if_modified(|old| {
        if *old == value {
            return false;
        }
        *old = value;
        true
    });
}

fn checks() -> tokio::time::Interval {
    let mut checks = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(5),
        Duration::from_secs(60),
    );
    checks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    checks
}

#[tokio::test(start_paused = true)]
async fn the_first_check_waits_after_start() {
    let start = tokio::time::Instant::now();
    let mut timer = checks();
    assert_eq!(timer.tick().await - start, Duration::from_secs(5));
    assert_eq!(timer.tick().await - start, Duration::from_secs(65));
}

impl Shared {
    pub(super) fn refresh_views(&self) {
        let receiver = self._library.state();
        let state = receiver.borrow();
        let now = self.clock.now();
        publish(&self.views.profiles, ProfilesView::read(&state, now));
        publish(&self.views.accounts, AccountsView::read(&state, now));
    }

    pub(super) fn start_profile_tasks(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let mut state = self._library.state();
        self.handle.spawn(async move {
            while state.changed().await.is_ok() {
                let Some(shared) = weak.upgrade() else { break };
                shared.refresh_views();
            }
        });
        let weak = Arc::downgrade(self);
        let library = self._library.clone();
        self.handle.spawn(async move {
            let mut timer = checks();
            loop {
                timer.tick().await;
                let Some(shared) = weak.upgrade() else { break };
                shared.refresh_views();
                drop(shared);
                library.profiles.update_due().await;
            }
        });
        let mut page = self.page.subscribe();
        let mut foreground = self.foreground.subscribe();
        let library = self._library.clone();
        self.handle.spawn(async move {
            loop {
                let age = tokio::select! {
                    Ok(()) = page.changed() => 60,
                    Ok(()) = foreground.changed() => 1800,
                    else => break,
                };
                if *foreground.borrow() && matches!(*page.borrow(), Page::Accounts | Page::Profiles)
                {
                    library.accounts.sync_all(Duration::from_secs(age)).await;
                }
            }
        });
    }

    pub(super) async fn command<
        Output: Send + 'static,
        Task: Future<Output = Result<Output, AppError>> + Send + 'static,
    >(
        &self,
        operation: impl FnOnce(Arc<Library>) -> Task,
    ) -> Result<Output, AppError> {
        let result = self.run(operation(self._library.clone())).await;
        self.refresh_views();
        result
    }
}

impl App {
    pub fn handle_link(&self, raw: &str) -> LinkAction {
        let mut action = LinkAction {
            kind: LinkKind::Ignored,
            origin: None,
            name: None,
            handle: None,
        };
        match profiles::links::parse(raw) {
            Some(Link::Install { url, name }) => {
                let handle = format!("install:{}", uuid::Uuid::new_v4());
                let mut pending = self
                    .shared
                    .views
                    .pending
                    .lock()
                    .unwrap_or_else(|err| err.into_inner());
                if pending.len() == 32 {
                    pending.pop_front();
                }
                pending.push_back((handle.clone(), Secret::new(url.into())));
                action.kind = LinkKind::Install;
                action.name = (!name.is_empty()).then_some(name);
                action.handle = Some(handle);
                self.set_page(Page::Profiles);
            }
            Some(Link::Provider { origin }) => {
                action.kind = LinkKind::Provider;
                action.origin = Some(origin.as_str().into());
                self.set_page(Page::Accounts);
            }
            None => (),
        }
        if action.kind != LinkKind::Ignored {
            let _ = self.shared.events.send(AppEvent::ShowWindow);
        }
        let _ = self
            .shared
            .events
            .send(AppEvent::LinkReceived(action.clone()));
        action
    }
}

impl From<&store::Usage> for Usage {
    fn from(value: &store::Usage) -> Self {
        Self {
            upload: value.upload,
            download: value.download,
            total: value.total,
            expire: value.expire as f64,
        }
    }
}

fn managed<'a>(profile: &Profile, state: &'a LibraryState) -> Option<(&'a AccountSummary, i64)> {
    let store::ProfileKind::Provider {
        provider_id,
        remote_id,
    } = &profile.kind
    else {
        return None;
    };
    Some((
        state
            .accounts
            .iter()
            .find(|account| account.provider.id == *provider_id)?,
        *remote_id,
    ))
}

fn suggestion(state: &LibraryState, now: f64) -> Option<String> {
    let active = state
        .list
        .profiles
        .iter()
        .find(|profile| Some(&profile.id) == state.list.active.as_ref())?;
    let (account, current) = managed(active, state)?;
    if account.state != accounts::ProviderState::SignedIn
        || account
            .subscriptions
            .iter()
            .any(|sub| sub.id == current && sync::blocked(sub, now).is_none())
    {
        return None;
    }
    let others: std::collections::BTreeMap<_, _> = state
        .list
        .profiles
        .iter()
        .filter_map(|profile| {
            let store::ProfileKind::Provider {
                provider_id,
                remote_id,
            } = &profile.kind
            else {
                return None;
            };
            (provider_id == &account.provider.id && *remote_id != current)
                .then_some((*remote_id, &profile.id))
        })
        .collect();
    let candidates: Vec<_> = account
        .subscriptions
        .iter()
        .filter(|sub| others.contains_key(&sub.id))
        .cloned()
        .collect();
    Some(
        others
            .get(&sync::most_left(&candidates, now)?.id)?
            .as_str()
            .into(),
    )
}

impl ProfilesView {
    pub(super) fn read(state: &LibraryState, now: f64) -> Self {
        Self {
            active: state.list.active.as_ref().map(|id| id.as_str().into()),
            rows: state
                .list
                .profiles
                .iter()
                .map(|profile| ProfileRow::read(profile, state, now))
                .collect(),
            suggested: suggestion(state, now),
        }
    }
}

impl ProfileRow {
    pub(super) fn read(profile: &Profile, state: &LibraryState, now: f64) -> Self {
        let managed = managed(profile, state);
        let billing =
            managed.and_then(|(account, id)| account.subscriptions.iter().find(|sub| sub.id == id));
        let condition = billing.map(|sub| sub.condition(now).into());
        let notice = managed
            .and_then(|(account, id)| account.notices.get(&id))
            .cloned();
        let status = match managed.map(|(account, _)| account.state) {
            Some(accounts::ProviderState::SignInRequired) => "provider_sign_in_required",
            Some(accounts::ProviderState::AccountDisabled) => "provider_account_disabled",
            Some(_) => match notice.as_deref() {
                Some(code @ ("provider_subscription_missing" | "provider_link_unavailable")) => {
                    code
                }
                _ => match condition {
                    Some(Condition::Expiring) => "expiring",
                    Some(Condition::TrafficLow) => "traffic_low",
                    Some(Condition::Expired) => "expired",
                    Some(Condition::TrafficUsedUp) => "traffic_used_up",
                    Some(Condition::NotStarted) => "not_started",
                    Some(Condition::Disabled) => "disabled",
                    Some(Condition::Unusable) => "unusable",
                    _ => notice
                        .as_deref()
                        .unwrap_or(if profile.proxy_count == Some(0) {
                            "no_nodes"
                        } else {
                            ""
                        }),
                },
            },
            None => "",
        };
        let update_failed = status.is_empty() && state.list.update_failed.contains(&profile.id);
        let inspection = state.inspections.get(&profile.id);
        Self {
            id: profile.id.as_str().into(),
            name: profile.name.clone(),
            provider_id: profile
                .provider_identity()
                .map(|(provider, _)| provider.into()),
            remote_id: profile.provider_identity().map(|(_, remote)| remote as f64),
            kind: match profile.kind {
                store::ProfileKind::Subscription { .. } => ProfileKind::Link,
                _ if profile.is_manual() => ProfileKind::Manual,
                store::ProfileKind::File { .. } => ProfileKind::File,
                store::ProfileKind::Provider { .. } => ProfileKind::Provider,
            },
            active: state.list.active.as_ref() == Some(&profile.id),
            in_pool: profile.in_pool,
            has_rules: profile.has_rules,
            auto_update: profile.auto_update_hours > 0,
            hours: profile.auto_update_hours.unsigned_abs().into(),
            updated_at: profile.updated_at,
            usage: billing
                .map(Usage::billing)
                .or_else(|| profile.usage.as_ref().map(Into::into)),
            proxy_count: profile.proxy_count,
            dropped_edits: state.dropped_edits.get(&profile.id).copied(),
            nodes_left_out: inspection.map_or(0, |value| {
                value.nodes_left_out().try_into().unwrap_or(u32::MAX)
            }),
            status: if update_failed {
                "update_failed"
            } else if status.is_empty() && profile.unread {
                "unread"
            } else {
                status
            }
            .into(),
            condition,
            notice,
            update_failed,
        }
    }
}

fn interval(hours: Option<f64>) -> Result<Option<i32>, AppError> {
    hours
        .map(|value| {
            if value.fract() == 0.0 && (0.0..=f64::from(i32::MAX)).contains(&value) {
                Ok(value as i32)
            } else {
                Err(AppError::new(
                    "invalid_update_interval",
                    "Expected whole hours",
                    false,
                ))
            }
        })
        .transpose()
}

impl ProfilesService {
    pub fn view(&self) -> watch::Receiver<ProfilesView> {
        self._shared.views.profiles.subscribe()
    }

    pub async fn import_url(
        &self,
        url: String,
        name: Option<String>,
        auto_update: Option<bool>,
        hours: Option<f64>,
    ) -> Result<(), AppError> {
        let hours = interval(hours)?;
        let url = if url.starts_with("install:") {
            let mut pending = self
                ._shared
                .views
                .pending
                .lock()
                .unwrap_or_else(|err| err.into_inner());
            pending
                .iter()
                .position(|(key, _)| key == &url)
                .and_then(|index| pending.remove(index))
                .ok_or_else(|| AppError::new("invalid_url", "Unknown install handle", false))?
                .1
                .expose()
                .to_owned()
        } else {
            url
        };
        self._shared
            .command(move |library| async move {
                library
                    .profiles
                    .import_url(profiles::UrlImport {
                        url,
                        name,
                        auto_update,
                        hours,
                    })
                    .await?;
                Ok(())
            })
            .await
    }

    pub async fn import_file(&self, path: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.profiles.import_file(Path::new(&path)).await?;
                Ok(())
            })
            .await
    }

    pub async fn import_links(&self, text: String, name: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.profiles.import_links(&text, &name).await?;
                Ok(())
            })
            .await
    }

    pub async fn edit(&self, id: String, edit: ProfileEdit) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library
                    .profiles
                    .edit(
                        &ProfileId::new(id)?,
                        profiles::ProfileEdit {
                            name: edit.name,
                            url: edit.url,
                            auto_update: edit.auto_update,
                            hours: interval(edit.hours)?,
                        },
                    )
                    .await?;
                Ok(())
            })
            .await
    }

    pub async fn update(&self, id: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.profiles.update(&ProfileId::new(id)?).await?;
                Ok(())
            })
            .await
    }

    pub async fn activate(&self, id: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.profiles.activate(&ProfileId::new(id)?).await?;
                Ok(())
            })
            .await
    }

    pub async fn set_auto_update(&self, id: String, on: bool) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library
                    .profiles
                    .set_auto_update(&ProfileId::new(id)?, on)
                    .await?;
                Ok(())
            })
            .await
    }

    pub async fn removal(&self, id: String) -> Result<Removal, AppError> {
        let clock = self._shared.clock.clone();
        self._shared
            .command(move |library| async move {
                let removal = library.profiles.removal(&ProfileId::new(id)?).await?;
                let receiver = library.state();
                let state = receiver.borrow();
                let now = clock.now();
                let row = |profile| ProfileRow::read(profile, &state, now);
                Ok(Removal {
                    profile: row(&removal.profile),
                    active: removal.active,
                    successor: removal.successor.as_ref().map(row),
                    pool_nodes: removal
                        .pool_nodes
                        .map(|count| count.try_into().unwrap_or(u32::MAX)),
                })
            })
            .await
    }

    pub async fn remove(&self, id: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.profiles.remove(&ProfileId::new(id)?).await?;
                Ok(())
            })
            .await
    }
}
