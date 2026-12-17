use super::*;
use client::ErrorCode;
use tokio::sync::OwnedMutexGuard;
use tokio::time::{Instant, timeout_at};

struct PreparedStart {
    backend: Arc<dyn KernelBackend>,
    guard: Option<OwnedMutexGuard<super::updates::RefreshState>>,
}

impl Drop for PreparedStart {
    fn drop(&mut self) {
        if let Some(guard) = self.guard.take() {
            let backend = self.backend.clone();
            tokio::spawn(async move {
                let _guard = guard;
                let _ = backend.stop().await;
            });
        }
    }
}

impl Core {
    async fn read_stored(
        &self,
        routing: &RoutingState,
        profile: &Profile,
    ) -> Result<SourceInspection, ProfileError> {
        let text = self.effective_text(&profile.id)?;
        self.read(routing, profile, &text)
            .await?
            .ok_or_else(|| ProfileError::new(ProfileCode::NotRunning, "no core answers"))
    }

    async fn read_unread(&self, state: &mut LibraryState) -> Result<(), ProfileError> {
        let mut refused = Vec::new();
        for profile in state
            .list
            .profiles
            .iter_mut()
            .filter(|profile| profile.unread)
        {
            let id = &profile.id;
            let inspection = match self.read_stored(&state.routing, profile).await {
                Ok(read) => {
                    state.list.update_failed.remove(id);
                    read
                }
                Err(error) if error.code == ProfileCode::InvalidConfig => {
                    state.list.update_failed.insert(id.clone());
                    if !self.store().fall_back(id)? {
                        refused.push((id.clone(), error));
                        continue;
                    }
                    self.read_stored(&state.routing, profile).await?
                }
                Err(error) => return Err(error),
            };
            profile.proxy_count = Some(
                u32::try_from(inspection.node_count())
                    .map_err(|_| ProfileError::new(ProfileCode::TooLarge, "too many nodes"))?,
            );
            profile.has_rules = Some(inspection.has_rules);
            profile.unread = false;
            if profile.in_pool && state.list.active.is_none() {
                state.list.active = Some(id.clone());
            }
            if let Some(plan) = self.extracted(profile, &inspection)? {
                Routing(&self.deps.db).put_plan(&plan)?;
            } else if !inspection.has_rules {
                self.unlink(profile)?;
            }
            state.inspections.insert(id.clone(), inspection);
        }
        let readable = state.list.profiles.iter().any(|p| !p.unread && p.in_pool);
        if state.routing.mode.is_none() && readable {
            let plan = self.current_plan(&state.routing)?;
            Routing(&self.deps.db).put_plan(&plan)?;
            state.routing.mode = Some("plan".into());
            state.routing.plan_id = Some(plan.id);
        }
        state.report = None;
        self.save(state.clone())?;
        if !readable && let Some((_, error)) = refused.into_iter().next() {
            return Err(error);
        }
        Ok(())
    }
}

fn choice_key(state: &LibraryState) -> Option<String> {
    (state.routing.plan_id.is_some() || !state.list.profiles.is_empty()).then(|| {
        format!(
            "choices:plan:{}",
            state.routing.plan_id.as_deref().unwrap_or("default")
        )
    })
}

impl Tunnel {
    pub async fn prepare_routing(&self) -> Result<(), ProfileError> {
        if self.core.state.borrow().routing.mode.as_deref() == Some("profile") {
            let _guard = self.core.lock.lock().await;
            self.core.migrate().await?;
        }
        Ok(())
    }

    pub fn choice_key(&self) -> Option<String> {
        choice_key(&self.core.state.borrow())
    }

    pub fn preview_config(&self) -> Result<TunnelConfig, ProfileError> {
        let mut state = self.core.state.borrow().clone();
        for profile in &mut state.list.profiles {
            profile.unread = false;
        }
        self.core.current_config(&state)
    }

    pub async fn choose(&self, key: &str, group: &str, member: &str) -> Result<(), ProfileError> {
        let _guard = self.core.lock.lock().await;
        if self.choice_key().as_deref() != Some(key) {
            return Ok(());
        }
        let store = store::State(&self.core.deps.db);
        let mut choices = store
            .get::<BTreeMap<String, String>>(key)?
            .unwrap_or_default();
        let backend = &self.core.deps.backend;
        if backend.core_available() && backend.get_status().await?.state == RunState::Running {
            backend.select_proxy(group, member).await?;
        }
        choices.insert(group.into(), member.into());
        Ok(store.set(key, &choices)?)
    }

    fn switch_error(&self, error: KernelError, tun: bool, proxy: bool) -> ProfileError {
        if error.system_proxy_unavailable() {
            self.proxy_unavailable.send_replace(true);
        }
        if error.code != ErrorCode::UnsupportedMethod {
            return error.into();
        }
        let code = match (tun, proxy) {
            (true, true) => ProfileCode::TunAndSystemProxyUnsupported,
            (true, false) => ProfileCode::TunUnsupported,
            (false, true) => ProfileCode::SystemProxyUnsupported,
            (false, false) => return error.into(),
        };
        ProfileError::new(code, error.message)
    }

    pub async fn start(&self) -> Result<(), ProfileError> {
        let core = &self.core;
        let guard = core.lock.clone().lock_owned().await;
        core.migrate().await?;
        let state = core.state.borrow().clone();
        let options = run_options(&core.deps.settings.current());
        if state.routing.mode.as_deref() != Some("profile")
            && !state.list.profiles.iter().any(|profile| profile.unread)
        {
            return self.start_config(state, options).await;
        }
        core.deps.backend.prepare_start(&options).await?;
        let mut prepared = PreparedStart {
            backend: core.deps.backend.clone(),
            guard: Some(guard),
        };
        let result = async {
            core.migrate().await?;
            let mut state = core.state.borrow().clone();
            core.read_unread(&mut state).await?;
            self.start_config(state, options).await
        }
        .await;
        if result.is_err() {
            let _ = prepared.backend.stop().await;
        }
        prepared.guard.take();
        result
    }

    async fn start_config(
        &self,
        state: LibraryState,
        options: RunOptions,
    ) -> Result<(), ProfileError> {
        let core = &self.core;
        let mut config = core.current_config(&state)?;
        apply_ip_stack(&mut config, &core.deps.settings.current());
        config.options = options;
        let report = core.deps.backend.start(&config).await.map_err(|error| {
            self.switch_error(
                error,
                config.options.tun_enabled,
                config.options.system_proxy_enabled,
            )
        })?;
        if let Some(key) = choice_key(&state)
            && let Ok(Some(choices)) =
                store::State(&core.deps.db).get::<BTreeMap<String, String>>(&key)
            && let Ok(groups) = core.deps.backend.list_groups().await
        {
            for group in groups.iter().filter(|group| group.selectable()) {
                if let Some(member) = choices.get(&group.name)
                    && group.proxies.iter().any(|proxy| &proxy.name == member)
                {
                    let _ = core.deps.backend.select_proxy(&group.name, member).await;
                }
            }
        }
        core.state.send_modify(|state| state.report = report);
        Ok(())
    }

    pub async fn stop(&self) -> Result<(), ProfileError> {
        let _guard = self.core.lock.lock().await;
        Ok(self.core.deps.backend.stop().await?)
    }

    pub async fn set_tun(&self, on: bool) -> Result<(), ProfileError> {
        self.reload(Some(on), None).await
    }

    pub async fn set_system_proxy(&self, on: bool) -> Result<(), ProfileError> {
        let _guard = self.core.lock.lock().await;
        let backend = &self.core.deps.backend;
        if backend.get_status().await?.state == RunState::Running {
            backend
                .set_system_proxy(on)
                .await
                .map_err(|error| self.switch_error(error, false, on))?;
        }
        Ok(())
    }

    pub async fn apply_settings(&self, settings: &Settings) -> Result<(), ProfileError> {
        self.reload(None, Some(settings)).await
    }

    pub async fn refresh_networks(&self) -> Result<(), ProfileError> {
        if self.core.state.borrow().routing.mode.as_deref() == Some("plan") {
            self.reload(None, None).await?;
        }
        Ok(())
    }

    async fn reload(
        &self,
        tun: Option<bool>,
        settings: Option<&Settings>,
    ) -> Result<(), ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        let status = core.deps.backend.get_status().await?;
        if status.state != RunState::Running {
            return Ok(());
        }
        let mut config = core.current_config(&core.state.borrow())?;
        let current = core.deps.settings.current();
        let settings = settings.unwrap_or(&current);
        apply_ip_stack(&mut config, settings);
        config.options = run_options(settings);
        config.options.tun_enabled = tun.unwrap_or(status.tun_enabled);
        config.options.system_proxy_enabled = status.system_proxy_enabled;
        let report = core.deps.backend.reload(&config).await.map_err(|error| {
            self.switch_error(
                error,
                config.options.tun_enabled,
                config.options.system_proxy_enabled,
            )
        })?;
        if matches!(config.source, ConfigSource::Composition(_)) {
            core.state.send_modify(|state| state.report = report);
        }
        Ok(())
    }

    pub async fn deactivate_extension(&self) -> Result<(), ProfileError> {
        let deadline = Instant::now() + Duration::from_secs(90);
        let expired = || {
            ProfileError::new(
                ProfileCode::Timeout,
                "extension maintenance did not finish in time",
            )
        };
        timeout_at(deadline, async {
            let _guard = self.core.lock.lock().await;
            let remaining =
                deadline.saturating_duration_since(Instant::now() + Duration::from_secs(2));
            if remaining.is_zero() {
                return Err(expired());
            }
            Ok(self
                .core
                .deps
                .backend
                .deactivate_extension(remaining.min(Duration::from_secs(60)))
                .await?)
        })
        .await
        .map_err(|_| expired())?
    }

    pub fn system_proxy_unavailable(&self) -> watch::Receiver<bool> {
        self.proxy_unavailable.subscribe()
    }

    fn routing_unavailable() -> ProfileError {
        ProfileError::new(ProfileCode::UnsupportedMethod, "routing calls unavailable")
    }

    pub async fn match_rule(
        &self,
        host: &str,
        port: u16,
        network: &str,
    ) -> Result<client::RuleMatch, ProfileError> {
        let core = &self.core;
        self.prepare_routing().await?;
        let mut config = self.preview_config()?;
        let backend = core.deps.backend.clone();
        let Some(routing) = backend.routing() else {
            return Ok(configured_rules::test(
                self.configured_rules(config).await,
                host,
                port,
                network,
                ip_stack(&core.deps.settings.current().tunnel_settings),
            ));
        };
        apply_ip_stack(&mut config, &core.deps.settings.current());
        Ok(routing.match_rule(&config, host, port, network).await?)
    }

    pub async fn rules(&self) -> Result<Vec<client::Rule>, ProfileError> {
        let backend = self.core.deps.backend.clone();
        let Some(routing) = backend.routing() else {
            self.prepare_routing().await?;
            return Ok(self.configured_rules(self.preview_config()?).await);
        };
        match routing.list_rules().await {
            Err(error) if error.code == ErrorCode::NotRunning => Ok(vec![]),
            other => Ok(other?),
        }
    }

    pub async fn mesh_status(&self) -> Result<Vec<client::MeshStatus>, ProfileError> {
        let backend = self.core.deps.backend.clone();
        let mesh = backend.mesh().ok_or_else(Self::routing_unavailable)?;
        match mesh.get_mesh_status().await {
            Err(error) if error.code == ErrorCode::NotRunning => Ok(vec![]),
            other => Ok(other?),
        }
    }

    pub async fn login_mesh(&self, name: &str) -> Result<String, ProfileError> {
        let backend = self.core.deps.backend.clone();
        let mesh = backend.mesh().ok_or_else(Self::routing_unavailable)?;
        Ok(mesh.login_mesh(name).await?)
    }
}
