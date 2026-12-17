use super::*;
use crate::subscription::{check_url, decode_config, node_links, read_config_file};
use store::EntityTag;
use uuid::Uuid;

pub(super) fn interval(enabled: bool, hours: i32) -> Result<i32, ProfileError> {
    if !enabled {
        return Ok(-hours.max(0));
    }
    if hours <= 0 {
        return Err(ProfileError::new(
            ProfileCode::InvalidUpdateInterval,
            "expected positive whole hours",
        ));
    }
    Ok(hours)
}

impl Profiles {
    pub(super) fn profile(&self, name: String, kind: ProfileKind) -> Result<Profile, ProfileError> {
        Ok(Profile {
            id: ProfileId::new(Uuid::new_v4().simple().to_string())?,
            name,
            kind,
            auto_update_hours: 0,
            updated_at: self.core.deps.clock.now(),
            usage: None,
            proxy_count: None,
            has_override: false,
            in_pool: true,
            has_rules: None,
            unread: false,
            website: String::new(),
            support: String::new(),
        })
    }

    pub async fn import_url(&self, input: UrlImport) -> Result<ProfileList, ProfileError> {
        self.import_url_in_pool(input, true).await
    }

    pub async fn import_url_in_pool(
        &self,
        input: UrlImport,
        in_pool: bool,
    ) -> Result<ProfileList, ProfileError> {
        let enabled = input.auto_update.unwrap_or(true);
        let mut hours = interval(enabled, input.hours.unwrap_or(12))?;
        let url = check_url(&input.url)?;
        let download = self.core.deps.fetcher.fetch(&url).await?;
        let text = decode_config(&download.body)?;
        if enabled
            && input.hours.is_none()
            && let Some(suggested) = download.interval
        {
            hours = interval(true, i32::try_from(suggested).unwrap_or_default())?;
        }
        let name = [
            input.name.as_deref().unwrap_or_default().trim(),
            &download.title,
            download.filename.as_deref().unwrap_or_default(),
        ]
        .into_iter()
        .find(|value| !value.is_empty())
        .or_else(|| url.host_str())
        .unwrap_or(url.as_str());
        let mut profile = self.profile(
            name.into(),
            ProfileKind::Subscription {
                url: url.to_string(),
            },
        )?;
        profile.auto_update_hours = hours;
        profile.in_pool = in_pool;
        profile.usage = download.usage;
        profile.website = download.website;
        profile.support = download.support;
        self.add(profile, text, download.etag).await
    }

    pub async fn import_file(&self, path: &Path) -> Result<ProfileList, ProfileError> {
        let source = path.to_owned();
        let text = tokio::task::spawn_blocking(move || read_config_file(&source))
            .await
            .map_err(|_| ProfileError::new(ProfileCode::FileUnreadable, "could not read file"))??;
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.add(
            self.profile(
                name,
                ProfileKind::File {
                    path: Some(path.into()),
                },
            )?,
            text,
            None,
        )
        .await
    }

    pub async fn import_links(&self, text: &str, name: &str) -> Result<ProfileList, ProfileError> {
        let text = node_links(text)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(ProfileError::new(
                ProfileCode::InvalidName,
                "a name is required",
            ));
        }
        let mut profile = self.profile(name.into(), ProfileKind::File { path: None })?;
        profile.has_rules = Some(false);
        self.add(profile, text, None).await
    }

    async fn add(
        &self,
        profile: Profile,
        text: String,
        etag: Option<EntityTag>,
    ) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        self.add_locked(profile, text, etag).await
    }

    pub(super) async fn add_locked(
        &self,
        mut profile: Profile,
        text: String,
        etag: Option<EntityTag>,
    ) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        core.migrate().await?;
        let mut state = core.state.borrow().clone();
        let id = profile.id.clone();
        let mut reload = None;
        if let Some(inspection) = core.read(&state.routing, &profile, &text).await? {
            let rules = inspection.has_rules;
            profile.has_rules = Some(rules);
            profile.proxy_count = Some(
                u32::try_from(inspection.node_count())
                    .map_err(|_| ProfileError::new(ProfileCode::TooLarge, "too many nodes"))?,
            );
            let extracted = core.extracted(&profile, &inspection)?;
            state.inspections.insert(id.clone(), inspection);
            if state.list.active.is_none() && profile.in_pool {
                state.list.active = Some(id.clone());
            }
            state.list.profiles.push(profile);
            let plan = core.current_plan(&state.routing)?;
            let config = core.plan_config(&state, &plan, Some((&id, &text)))?;
            state.report = core.check(&config).await?;
            if state.routing.mode.is_none() {
                Routing(&core.deps.db).put_plan(&plan)?;
                state.routing.mode = Some("plan".into());
                state.routing.plan_id = Some(plan.id);
            } else {
                reload = Some(config);
            }
            if let Some(plan) = extracted {
                Routing(&core.deps.db).put_plan(&plan)?;
            }
        } else {
            profile.unread = true;
            state.list.profiles.push(profile);
        }
        core.store().write_config(&id, &text, false)?;
        let list = core.save(state)?;
        if let Some(mut config) = reload {
            core.reload_if_running(&mut config).await?;
        }
        if let Some(tag) = etag
            && let Some(Profile {
                kind: ProfileKind::Subscription { url },
                ..
            }) = list.profiles.last()
        {
            core.store().accept_etag(&id, url, &text, &tag)?;
        }
        Ok(list)
    }

    pub async fn activate(&self, id: &ProfileId) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        if !core
            .state
            .borrow()
            .list
            .profiles
            .iter()
            .any(|p| &p.id == id)
        {
            return Err(StoreError::UnknownProfile.into());
        }
        core.select_plan(&core.selected(), &[id.as_str().into()])
            .await?;
        Ok(core.state.borrow().list.clone())
    }

    pub async fn set_in_pool(&self, id: &ProfileId, on: bool) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        core.migrate().await?;
        let mut state = core.state.borrow().clone();
        let profile = state
            .list
            .profiles
            .iter_mut()
            .find(|profile| &profile.id == id)
            .ok_or(StoreError::UnknownProfile)?;
        if profile.in_pool == on {
            return Ok(state.list);
        }
        profile.in_pool = on;
        let config = if state.routing.mode.as_deref() == Some("plan") {
            let config = core.current_config(&state)?;
            state.report = core.check(&config).await?;
            Some(config)
        } else {
            state.report = None;
            None
        };
        if let Some(mut config) = config {
            core.reload_if_running(&mut config).await?;
        }
        core.save(state)
    }
}
