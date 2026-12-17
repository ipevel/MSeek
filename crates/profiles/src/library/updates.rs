use super::*;
use store::EntityTag;
use subscription::{Download, Fetched, check_url, decode_config, read_config_file};

impl Profiles {
    pub async fn removal(&self, id: &ProfileId) -> Result<Removal, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let mut state = core.state.borrow().clone();
        let profile = state.list.profiles[position(&state.list, id)?].clone();
        let count = state.inspections.len();
        core.inspect_missing(&mut state).await;
        let active = state.list.active.as_ref() == Some(id);
        let successor = if active {
            successor(&state, Some(id)).cloned()
        } else {
            None
        };
        let pool_nodes = if profile.in_pool && state.routing.mode.as_deref() == Some("plan") {
            state
                .inspections
                .get(id)
                .map(|inspection| inspection.node_count() as u64)
        } else {
            None
        };
        if count != state.inspections.len() {
            core.state.send_replace(state);
        }
        Ok(Removal {
            profile,
            active,
            successor,
            pool_nodes,
        })
    }

    pub async fn remove(&self, id: &ProfileId) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        let mut refresh = core.lock.lock().await;
        core.migrate().await?;
        let mut state = core.state.borrow().clone();
        let index = position(&state.list, id)?;
        let profile = state.list.profiles.remove(index);
        if let ProfileKind::Provider {
            provider_id,
            remote_id,
        } = &profile.kind
            && !state.accounts.iter().any(|account| {
                &account.provider.id == provider_id
                    && account
                        .notices
                        .get(remote_id)
                        .is_some_and(|code| code == "provider_subscription_missing")
            })
        {
            return Err(ProfileError::new(
                ProfileCode::AccountProfile,
                "sign out to remove account profiles",
            ));
        }
        core.discard(state, &[profile], &mut refresh).await
    }
}

impl Core {
    pub(super) async fn discard(
        &self,
        mut state: LibraryState,
        removed: &[Profile],
        refresh: &mut RefreshState,
    ) -> Result<ProfileList, ProfileError> {
        let core = self;
        let pooled = removed.iter().any(|profile| profile.in_pool);
        for profile in removed {
            state.inspections.remove(&profile.id);
            state.dropped_edits.remove(&profile.id);
            state.list.update_failed.remove(&profile.id);
        }
        if pooled {
            state.report = None;
        }
        core.inspect_missing(&mut state).await;
        let active = removed
            .iter()
            .any(|profile| state.list.active.as_ref() == Some(&profile.id));
        if active {
            state.list.active = successor(&state, None).map(|profile| profile.id.clone());
            if pooled
                && let Some(next) = state
                    .list
                    .profiles
                    .iter_mut()
                    .find(|p| Some(&p.id) == state.list.active.as_ref())
            {
                next.in_pool = true;
            }
        }
        if pooled && core.deps.backend.core_available() {
            let plan = core.current_plan(&state.routing)?;
            let mut config = core.plan_config(&state, &plan, None)?;
            state.report = core.check(&config).await?;
            if core.reload_if_running(&mut config).await? {
                state.report = core.state.borrow().report.clone();
            }
        }
        let list = core.save(state)?;
        for profile in removed {
            core.unlink(profile)?;
            refresh.forget(&profile.id);
            core.store().delete_config(&profile.id)?;
        }
        Ok(list)
    }
}

impl Profiles {
    pub async fn restore(
        &self,
        write: Box<dyn FnOnce() -> Result<(), StoreError> + Send>,
    ) -> Result<ProfileList, ProfileError> {
        let core = self.core.clone();
        let requests = tokio::task::spawn_blocking(move || {
            let mut refresh = core.lock.blocking_lock();
            write()?;
            let list = core.store().load()?;
            let accounts = account_ops::load(
                &core.deps,
                &list,
                &core.state.borrow().accounts,
                &mut refresh,
            )?;
            refresh.sources.clear();
            refresh.failed.clear();
            let mut routing = Routing(&core.deps.db).state()?;
            routing.profile_id = list.active.clone();
            let requests = list
                .profiles
                .iter()
                .cloned()
                .map(|profile| refresh.request(profile, true))
                .collect::<Vec<_>>();
            core.state.send_replace(LibraryState {
                dropped_edits: nodes::dropped(&core.store(), &list)?,
                list,
                routing,
                inspections: BTreeMap::new(),
                report: None,
                accounts,
            });
            Ok::<_, StoreError>(requests)
        })
        .await
        .map_err(|_| ProfileError::new(ProfileCode::StorageFailed, "restore worker failed"))??;
        for request in requests {
            let _ = self.refresh(request).await;
        }
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let mut state = core.state.borrow().clone();
        if state.list.active.is_none()
            && let Some(profile) = successor(&state, None)
        {
            state.list.active = Some(profile.id.clone());
            core.save(state.clone())?;
        }
        if core.deps.backend.get_status().await?.state == RunState::Running {
            core.reload_if_running(&mut core.current_config(&state)?)
                .await?;
        }
        Ok(state.list)
    }
}

#[derive(Default)]
pub(super) struct RefreshState {
    pub(super) runs: BTreeMap<String, account_ops::Run>,
    pub(super) sources: BTreeMap<ProfileId, Arc<()>>,
    failed: BTreeMap<ProfileId, f64>,
}

struct Request {
    profile: Profile,
    source: Arc<()>,
    restoring: bool,
}

struct Content {
    text: String,
    download: Option<Download>,
}

impl RefreshState {
    fn request(&mut self, profile: Profile, restoring: bool) -> Request {
        let source = self.sources.entry(profile.id.clone()).or_default().clone();
        Request {
            profile,
            source,
            restoring,
        }
    }

    fn current(&self, request: &Request) -> bool {
        self.sources
            .get(&request.profile.id)
            .is_some_and(|source| Arc::ptr_eq(source, &request.source))
    }

    pub(super) fn forget(&mut self, id: &ProfileId) {
        self.sources.remove(id);
        self.failed.remove(id);
    }

    fn due(&self, profile: &Profile, now: f64, accounts: &[AccountSummary]) -> bool {
        account_ops::eligible(profile, accounts, now)
            && profile.auto_update_hours > 0
            && match self.failed.get(&profile.id) {
                Some(failed) => now - failed >= 1800.0,
                None => now - profile.updated_at >= f64::from(profile.auto_update_hours) * 3600.0,
            }
    }
}

pub(super) fn position(list: &ProfileList, id: &ProfileId) -> Result<usize, StoreError> {
    list.profiles
        .iter()
        .position(|profile| &profile.id == id)
        .ok_or(StoreError::UnknownProfile)
}

pub(super) fn successor<'a>(
    state: &'a LibraryState,
    exclude: Option<&ProfileId>,
) -> Option<&'a Profile> {
    state
        .list
        .profiles
        .iter()
        .filter(|p| Some(&p.id) != exclude)
        .min_by_key(|p| (!p.in_pool, p.unread))
}

impl Profiles {
    pub async fn edit(
        &self,
        id: &ProfileId,
        edit: ProfileEdit,
    ) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        let mut refresh = core.lock.lock().await;
        core.migrate().await?;
        let mut state = core.state.borrow().clone();
        let index = position(&state.list, id)?;
        let profile = &mut state.list.profiles[index];
        let name = edit.name.as_deref().unwrap_or(&profile.name).trim();
        if name.is_empty() {
            return Err(ProfileError::new(
                ProfileCode::InvalidName,
                "a name is required",
            ));
        }
        if matches!(profile.kind, ProfileKind::Provider { .. })
            && (name != profile.name
                || edit
                    .url
                    .as_deref()
                    .is_some_and(|url| !url.trim().is_empty()))
        {
            return Err(ProfileError::new(
                ProfileCode::AccountProfile,
                "account manages this profile",
            ));
        }
        let recompose = name != profile.name
            && profile.in_pool
            && state.routing.mode.as_deref() == Some("plan");
        profile.name = name.into();
        let mut changed = false;
        if let (ProfileKind::Subscription { url }, Some(input)) = (&mut profile.kind, edit.url) {
            let next = check_url(&input)?.to_string();
            if next != *url {
                *url = next;
                changed = true;
                profile.updated_at = 0.0;
                profile.usage = None;
                profile.website.clear();
                profile.support.clear();
                state.list.update_failed.remove(id);
            }
        }
        if !matches!(profile.kind, ProfileKind::File { .. })
            && (edit.hours.is_some() || edit.auto_update.is_some())
        {
            let enabled = edit.auto_update.unwrap_or(profile.auto_update_hours > 0);
            let hours = edit
                .hours
                .filter(|hours| enabled || *hours != 0)
                .or_else(|| {
                    profile
                        .auto_update_hours
                        .checked_abs()
                        .filter(|hours| *hours > 0)
                })
                .unwrap_or(12);
            profile.auto_update_hours = imports::interval(enabled, hours)?;
        }
        let config = if recompose {
            let config = core.current_config(&state)?;
            state.report = core.check(&config).await?;
            Some(config)
        } else {
            None
        };
        let list = core.save(state)?;
        if changed {
            refresh.forget(id);
        }
        if let Some(mut config) = config {
            core.reload_if_running(&mut config).await?;
        }
        Ok(list)
    }

    pub async fn set_auto_update(
        &self,
        id: &ProfileId,
        on: bool,
    ) -> Result<ProfileList, ProfileError> {
        self.edit(
            id,
            ProfileEdit {
                auto_update: Some(on),
                ..Default::default()
            },
        )
        .await
    }

    pub async fn update(&self, id: &ProfileId) -> Result<Updated, ProfileError> {
        let request = {
            let mut refresh = self.core.lock.lock().await;
            let state = self.core.state.borrow();
            let profile = &state.list.profiles[position(&state.list, id)?];
            if matches!(profile.kind, ProfileKind::File { path: None }) {
                return Err(ProfileError::new(
                    ProfileCode::NoProfileSource,
                    "pasted nodes have no external source",
                ));
            }
            refresh.request(profile.clone(), false)
        };
        self.refresh(request).await
    }

    pub(super) fn updated(&self, changed: bool, applied: bool) -> Updated {
        Updated {
            profiles: self.core.state.borrow().list.clone(),
            changed,
            applied,
        }
    }

    pub async fn update_due(&self) -> Updated {
        let core = &self.core;
        let synced = Accounts { core: core.clone() }
            .sync_all(Duration::from_secs(1800))
            .await;
        if !core.deps.backend.core_available() {
            return synced;
        }
        let now = core.deps.clock.now();
        let ids: Vec<_> = {
            let refresh = core.lock.lock().await;
            let state = core.state.borrow();
            state
                .list
                .profiles
                .iter()
                .filter(|profile| refresh.due(profile, now, &state.accounts))
                .map(|profile| profile.id.clone())
                .collect()
        };
        let mut changed = synced.changed;
        let mut applied = synced.applied;
        for id in ids {
            let request = {
                let mut refresh = core.lock.lock().await;
                let state = core.state.borrow();
                let Ok(index) = position(&state.list, &id) else {
                    continue;
                };
                let profile = &state.list.profiles[index];
                if !refresh.due(profile, now, &state.accounts) {
                    continue;
                }
                refresh.request(profile.clone(), false)
            };
            if let Ok(result) = self.refresh(request).await {
                changed |= result.changed;
                applied |= result.applied;
            }
        }
        self.updated(changed, applied)
    }

    async fn refresh(&self, request: Request) -> Result<Updated, ProfileError> {
        let core = &self.core;
        let id = &request.profile.id;
        let result = self.fetch_content(&request).await;
        let mut refresh = core.lock.lock().await;
        if !request.restoring {
            core.migrate().await?;
        }
        let state = core.state.borrow().clone();
        let index = position(&state.list, id)?;
        if !refresh.current(&request) {
            return Ok(self.updated(false, false));
        }
        let result = match result {
            Ok(Some(content)) => {
                self.commit_update(state, index, content, request.restoring)
                    .await
            }
            Ok(None) => return Ok(self.updated(false, false)),
            Err(error) => Err(error),
        };
        match result {
            Ok((changed, applied)) => {
                refresh.failed.remove(id);
                Ok(self.updated(changed, applied))
            }
            Err(error) => {
                if !account_ops::keeps_config(&error.code) {
                    refresh.failed.insert(id.clone(), core.deps.clock.now());
                    core.state.send_modify(|state| {
                        state.list.update_failed.insert(id.clone());
                    });
                }
                Err(error)
            }
        }
    }

    async fn download(
        &self,
        request: &Request,
        url: &str,
    ) -> Result<Option<Download>, ProfileError> {
        let core = &self.core;
        let id = &request.profile.id;
        let address = check_url(url)?;
        let failed = core.state.borrow().list.update_failed.contains(id);
        let tag = if request.restoring || request.profile.unread || failed {
            None
        } else {
            core.store().cached_etag(id, url)?
        };
        if let Some(tag) = tag {
            match core.deps.fetcher.fetch_if_changed(&address, &tag).await? {
                Fetched::Download(body) => return Ok(Some(body)),
                Fetched::NotModified(metadata) => {
                    let refresh = core.lock.lock().await;
                    core.migrate().await?;
                    let mut state = core.state.borrow().clone();
                    let index = position(&state.list, id)?;
                    if !refresh.current(request) {
                        return Ok(None);
                    }
                    let current = &mut state.list.profiles[index];
                    if !current.unread
                        && !state.list.update_failed.contains(id)
                        && core.store().cached_etag(id, url)?.is_some_and(|cached| {
                            cached.value == tag.value && cached.resource == tag.resource
                        })
                    {
                        if state.dropped_edits.remove(&current.id).is_some() {
                            let mut edits = core.store().node_edits(&current.id)?;
                            edits.dropped = None;
                            core.store().write_node_edits(&current.id, &edits)?;
                        }
                        current.updated_at = core.deps.clock.now();
                        if metadata.usage.is_some() {
                            current.usage = metadata.usage;
                        }
                        if let Some(website) = metadata.website {
                            current.website = website;
                        }
                        if let Some(support) = metadata.support {
                            current.support = support;
                        }
                        core.save(state)?;
                        return Ok(None);
                    }
                }
            }
        }
        core.deps.fetcher.fetch(&address).await.map(Some)
    }

    async fn fetch_content(&self, request: &Request) -> Result<Option<Content>, ProfileError> {
        let core = &self.core;
        let profile = &request.profile;
        let id = &profile.id;
        let mut download = None;
        let text = match &profile.kind {
            ProfileKind::Subscription { url } => {
                let Some(body) = self.download(request, url).await? else {
                    return Ok(None);
                };
                let text = decode_config(&body.body)?;
                download = Some(body);
                text
            }
            ProfileKind::Provider {
                provider_id,
                remote_id,
            } => {
                let body = core
                    .provider_download(provider_id, *remote_id, id, &request.source)
                    .await?;
                let text = decode_config(&body.body)?;
                download = Some(body);
                text
            }
            ProfileKind::File { .. } if request.restoring => core.store().read_config(id)?,
            ProfileKind::File { path: Some(path) } => {
                let path = path.clone();
                tokio::task::spawn_blocking(move || read_config_file(&path))
                    .await
                    .map_err(|_| {
                        ProfileError::new(ProfileCode::FileUnreadable, "could not read file")
                    })??
            }
            ProfileKind::File { path: None } => {
                return Err(ProfileError::new(ProfileCode::NoProfileSource, "no source"));
            }
        };
        Ok(Some(Content { text, download }))
    }

    async fn commit_update(
        &self,
        mut state: LibraryState,
        index: usize,
        content: Content,
        restoring: bool,
    ) -> Result<(bool, bool), ProfileError> {
        let core = &self.core;
        let profile = &mut state.list.profiles[index];
        let id = profile.id.clone();
        let Content { text, download } = content;
        let mut edits = core.store().node_edits(&id)?;
        let had_edits = !edits.proxies.is_empty() || edits.dropped.is_some();
        nodes::prune(&mut edits, &text);
        state.dropped_edits.remove(&id);
        if let Some(count) = edits.dropped {
            state.dropped_edits.insert(id.clone(), count);
        }
        let effective = nodes::apply(&text, &edits);
        let inspection = core.read(&state.routing, profile, &effective).await?;
        let failed = state.list.update_failed.remove(&id);
        let changed = inspection.is_none()
            || profile.unread
            || failed
            || match core.store().read_config(&id) {
                Ok(stored) => stored != text,
                Err(StoreError::ConfigMissing) => true,
                Err(error) => return Err(error.into()),
            };
        let extracted = inspection
            .as_ref()
            .map(|read| core.extracted(profile, read))
            .transpose()?
            .flatten();
        let selected = extracted
            .as_ref()
            .filter(|plan| Some(&plan.id) == state.routing.plan_id.as_ref());
        let applied = changed && inspection.is_some() && (profile.in_pool || selected.is_some());
        let tag = download.map(|body| {
            if matches!(profile.kind, ProfileKind::Provider { .. }) {
                if !restoring
                    && profile.updated_at <= 0.0
                    && profile.auto_update_hours > 0
                    && let Some(hours) = body
                        .interval
                        .and_then(|hours| i32::try_from(hours).ok())
                        .filter(|hours| *hours > 0)
                {
                    profile.auto_update_hours = hours;
                }
                if body.usage.is_some() {
                    profile.usage = body.usage;
                }
            } else {
                profile.usage = body.usage;
            }
            profile.website = body.website;
            profile.support = body.support;
            body.etag.unwrap_or(EntityTag {
                value: String::new(),
                resource: String::new(),
            })
        });
        profile.updated_at = core.deps.clock.now();
        profile.unread = inspection.is_none();
        profile.has_rules = inspection.as_ref().map(|value| value.has_rules);
        profile.proxy_count = inspection
            .as_ref()
            .map(|value| u32::try_from(value.node_count()))
            .transpose()
            .map_err(|_| ProfileError::new(ProfileCode::TooLarge, "too many nodes"))?;
        if changed && profile.in_pool {
            state.report = None;
        }
        if let Some(inspection) = inspection {
            state.inspections.insert(id.clone(), inspection);
            if applied {
                let plan = match selected {
                    Some(plan) => plan.clone(),
                    None => core.current_plan(&state.routing)?,
                };
                state.report = core
                    .check(&core.plan_config(&state, &plan, Some((&id, &effective)))?)
                    .await?;
            }
        } else {
            state.inspections.remove(&id);
        }
        if changed {
            core.store().write_config_and_edits(
                &id,
                &text,
                state.list.profiles[index].unread,
                had_edits.then_some(&edits),
            )?;
        } else if had_edits {
            core.store().write_node_edits(&id, &edits)?;
        }
        if state.routing.mode.is_none() && !state.list.profiles[index].unread {
            let plan = core.current_plan(&state.routing)?;
            Routing(&core.deps.db).put_plan(&plan)?;
            state.routing.mode = Some("plan".into());
            state.routing.plan_id = Some(plan.id);
        }
        if let Some(plan) = extracted {
            Routing(&core.deps.db).put_plan(&plan)?;
        } else if state.list.profiles[index].has_rules == Some(false) {
            core.unlink(&state.list.profiles[index])?;
        }
        let list = core.save(state)?;
        if applied && !restoring {
            let mut config = core.current_config(&core.state.borrow())?;
            core.reload_if_running(&mut config).await?;
        }
        if let (Some(tag), ProfileKind::Subscription { url }) = (tag, &list.profiles[index].kind) {
            core.store().accept_etag(&id, url, &text, &tag)?;
        }
        Ok((changed, applied))
    }
}
