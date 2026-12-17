use super::*;
use client::{
    Composition, CompositionSource, ConfigSource, KernelError, PerAppProxy, PlatformTunnelOptions,
    RunState, TunStack, TunnelConfig,
};
use store::{Plan, ProfileKind, Routing, RoutingPatch};
use tokio::sync::Mutex;

mod account_ops;
mod configured_rules;
mod imports;
mod manual;
mod networks;
mod nodes;
mod routing;
#[cfg(test)]
mod tests;
mod tunnel;
mod updates;

const INFO_PATTERN: &str = "(?i)剩余|到期|过期|流量|官网|套餐|expire|traffic|website";

impl ProfileError {
    fn new(code: ProfileCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<StoreError> for ProfileError {
    fn from(error: StoreError) -> Self {
        Self::new(ProfileCode::from_code(error.code()), error.code())
    }
}

impl From<KernelError> for ProfileError {
    fn from(error: KernelError) -> Self {
        Self::new(ProfileCode::from_code(error.code()), error.message)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IpStack {
    Auto,
    Ipv4,
    PreferIpv6,
}

pub fn ip_stack(document: &str) -> IpStack {
    let value = serde_json::from_str::<serde_json::Value>(document).unwrap_or_default();
    match value["ipStack"].as_str() {
        Some("auto") => IpStack::Auto,
        Some("ipv4") => IpStack::Ipv4,
        Some("prefer-ipv6") => IpStack::PreferIpv6,
        _ if value["ipv6"] == false => IpStack::Ipv4,
        _ => IpStack::Auto,
    }
}

fn apply_ip_stack(config: &mut TunnelConfig, settings: &Settings) {
    let stack = ip_stack(&settings.tunnel_settings);
    let version = match stack {
        IpStack::Auto => "ipv4-prefer",
        IpStack::Ipv4 => "ipv4",
        IpStack::PreferIpv6 => "ipv6-prefer",
    };
    let dual = stack != IpStack::Ipv4;
    let mut patch = format!("ipv6: true\ndns:\n  ipv6: {dual}\nmseek-ip-version: {version}");
    if !dual {
        patch.push_str("\nprepend-rules: ['IP-CIDR6,::/0,REJECT,no-resolve']");
    }
    config.overrides.push(patch);
}

pub fn run_options(settings: &Settings) -> RunOptions {
    RunOptions {
        tun_enabled: settings.tun,
        system_proxy_enabled: settings.system_proxy,
        mixed_port: settings.mixed_port,
        allow_lan: settings.allow_lan,
        tun_stack: match settings.tun_stack.as_str() {
            "system" => TunStack::System,
            "mips" => TunStack::Mips,
            "mixed" => TunStack::Mixed,
            "gvisor" => TunStack::Gvisor,
            _ => TunStack::Profile,
        },
        platform: PlatformTunnelOptions {
            include_all_networks: settings.include_all_networks,
            per_app: match settings.per_app_mode.as_str() {
                "include" => Some(PerAppProxy::Include(settings.per_app_packages.clone())),
                "exclude" => Some(PerAppProxy::Exclude(settings.per_app_packages.clone())),
                _ => None,
            },
        },
    }
}

pub(super) struct Core {
    exits: networks::Exits,
    deps: LibraryDeps,
    lock: Arc<Mutex<updates::RefreshState>>,
    state: watch::Sender<LibraryState>,
}

impl Library {
    pub fn dependencies(&self) -> &LibraryDeps {
        &self.profiles.core.deps
    }

    pub fn new(deps: LibraryDeps) -> Result<Self, ProfileError> {
        let list = store::Profiles(&deps.db).load()?;
        let mut routing = Routing(&deps.db).state()?;
        routing.profile_id = list.active.clone();
        if routing.mode.as_deref() == Some("profile")
            && let Some(active) = &list.active
            && let Some(plan) = Routing(&deps.db)
                .plans()?
                .into_iter()
                .find(|p| p.source_id.as_deref() == Some(active.as_str()))
        {
            routing = Routing(&deps.db).update_state(RoutingPatch {
                mode: Some(Some("plan".into())),
                plan_id: Some(Some(plan.id)),
                ..Default::default()
            })?;
        }
        let mut refresh = updates::RefreshState::default();
        let accounts = account_ops::load(&deps, &list, &[], &mut refresh)?;
        let dropped_edits = nodes::dropped(&store::Profiles(&deps.db), &list)?;
        let core = Arc::new(Core {
            exits: Default::default(),
            deps,
            lock: Arc::new(Mutex::new(refresh)),
            state: watch::Sender::new(LibraryState {
                list,
                routing,
                dropped_edits,
                inspections: BTreeMap::new(),
                report: None,
                accounts,
            }),
        });
        Ok(Self {
            profiles: Profiles { core: core.clone() },
            accounts: Accounts { core: core.clone() },
            tunnel: Tunnel {
                core,
                proxy_unavailable: watch::Sender::new(false),
            },
        })
    }

    pub fn state(&self) -> watch::Receiver<LibraryState> {
        self.profiles.core.state.subscribe()
    }
}

impl Core {
    fn store(&self) -> store::Profiles<'_> {
        store::Profiles(&self.deps.db)
    }

    fn info_filter(routing: &RoutingState) -> &str {
        routing.info_pattern.as_deref().unwrap_or(INFO_PATTERN)
    }

    async fn inspect_missing(&self, state: &mut LibraryState) {
        if !self.deps.backend.core_available() {
            return;
        }
        for profile in &state.list.profiles {
            if profile.unread || state.inspections.contains_key(&profile.id) {
                continue;
            }
            if let Ok(text) = self.effective_text(&profile.id)
                && let Ok(inspection) = self
                    .deps
                    .backend
                    .inspect_source(&text, Self::info_filter(&state.routing))
                    .await
            {
                state.inspections.insert(profile.id.clone(), inspection);
            }
        }
    }

    fn config(
        &self,
        source: ConfigSource,
        id: Option<&ProfileId>,
    ) -> Result<TunnelConfig, ProfileError> {
        let mut overrides = vec![self.store().read_override(None)?];
        if let Some(id) = id {
            overrides.push(self.store().read_override(Some(id))?);
        }
        overrides.retain(|text| !text.trim().is_empty());
        Ok(TunnelConfig {
            source,
            overrides,
            options: run_options(&self.deps.settings.current()),
        })
    }

    async fn read(
        &self,
        routing: &RoutingState,
        profile: &Profile,
        text: &str,
    ) -> Result<Option<SourceInspection>, ProfileError> {
        let backend = &self.deps.backend;
        if !backend.core_available() {
            return Ok(None);
        }
        let inspection = backend
            .inspect_source(text, Self::info_filter(routing))
            .await?;
        if matches!(profile.kind, ProfileKind::File { path: None }) {
            let expected = if profile.is_manual() {
                manual::parse(text)?.len()
            } else {
                text.lines().filter(|line| !line.trim().is_empty()).count()
            };
            if expected == 0 || inspection.nodes.len() != expected {
                let details = inspection
                    .warnings
                    .iter()
                    .filter(|warning| {
                        matches!(
                            warning.code.as_str(),
                            "unsupported_proxy"
                                | "unsupported_option"
                                | "invalid_proxy"
                                | "invalid_credential"
                        )
                    })
                    .map(|warning| warning.detail.as_str())
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(ProfileError::new(
                    ProfileCode::InvalidNodeLinks,
                    if details.is_empty() {
                        "not every link produced a node"
                    } else {
                        &details
                    },
                ));
            }
        }
        if inspection.has_rules {
            backend
                .validate(&self.config(ConfigSource::Yaml(text.into()), Some(&profile.id))?)
                .await?;
        }
        Ok(Some(inspection))
    }

    fn current_plan(&self, routing: &RoutingState) -> Result<Plan, ProfileError> {
        let id = routing.plan_id.as_deref().unwrap_or("default");
        if let Some(plan) = Routing(&self.deps.db)
            .plans()?
            .into_iter()
            .find(|plan| plan.id == id)
        {
            return Ok(plan);
        }
        Ok(plans::default_plan(if (self.deps.plan_locale)() == "en" {
            "Everyday"
        } else {
            "日常"
        }))
    }

    fn plan_config(
        &self,
        state: &LibraryState,
        plan: &Plan,
        pending: Option<(&ProfileId, &str)>,
    ) -> Result<TunnelConfig, ProfileError> {
        let mut sources = Vec::new();
        for profile in &state.list.profiles {
            if !profile.in_pool {
                continue;
            }
            let yaml = match pending {
                Some((id, text)) if id == &profile.id => text.into(),
                _ if profile.unread => continue,
                _ => match self.effective_text(&profile.id) {
                    Ok(text) => text,
                    Err(error) if error.code == ProfileCode::ConfigMissing => continue,
                    Err(error) => return Err(error),
                },
            };
            sources.push(CompositionSource {
                id: profile.id.as_str().into(),
                name: profile.name.clone(),
                yaml,
            });
        }
        let (plan, mesh, egress) = self.networks(plan)?;
        self.config(
            ConfigSource::Composition(Box::new(Composition {
                sources,
                plan_json: plans::plan_json(&plan, (self.deps.plan_locale)()),
                info_filter: Self::info_filter(&state.routing).into(),
                egress,
                mesh,
            })),
            None,
        )
    }

    async fn check(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, ProfileError> {
        if !self.deps.backend.core_available() {
            return Ok(None);
        }
        Ok(self.deps.backend.validate(config).await?)
    }

    fn current_config(&self, state: &LibraryState) -> Result<TunnelConfig, ProfileError> {
        if state.list.profiles.is_empty() && state.routing.mode.is_none() {
            return Err(ProfileError::new(
                ProfileCode::NoProfile,
                "no active profile",
            ));
        }
        self.plan_config(state, &self.current_plan(&state.routing)?, None)
    }

    async fn reload_if_running(&self, config: &mut TunnelConfig) -> Result<bool, ProfileError> {
        let status = self.deps.backend.get_status().await?;
        if status.state != RunState::Running {
            return Ok(false);
        }
        let settings = self.deps.settings.current();
        apply_ip_stack(config, &settings);
        config.options = run_options(&settings);
        config.options.tun_enabled = status.tun_enabled;
        config.options.system_proxy_enabled = status.system_proxy_enabled;
        let report = self.deps.backend.reload(config).await?;
        if matches!(config.source, ConfigSource::Composition(_)) {
            self.state.send_modify(|state| state.report = report);
        }
        Ok(true)
    }

    fn save(&self, mut state: LibraryState) -> Result<ProfileList, ProfileError> {
        account_ops::project(&mut state);
        let routing_changed = {
            let old = self.state.borrow();
            old.routing.mode != state.routing.mode || old.routing.plan_id != state.routing.plan_id
        };
        self.store().save(&state.list)?;
        state.routing.profile_id = state.list.active.clone();
        if routing_changed {
            state.routing = Routing(&self.deps.db).update_state(RoutingPatch {
                mode: Some(state.routing.mode),
                plan_id: Some(state.routing.plan_id),
                ..Default::default()
            })?;
        }
        let list = state.list.clone();
        self.state.send_replace(state);
        Ok(list)
    }
}
