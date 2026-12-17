use super::*;
use client::{
    EasyTierSettings, Egress, MeshNetwork, MeshSettings, TailscaleSettings, VpnGateServer,
    WarpAccount, WarpProtocol, ZeroTierSettings,
};
use serde::Deserialize;
use serde_json::json;
use store::secrets::CredentialError;

const ACCOUNT: &str = "exits.warp.account";

#[derive(Default)]
pub(super) struct Exits {
    registration: Mutex<()>,
    servers: std::sync::RwLock<Vec<VpnGateServer>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Document {
    networks: Vec<Network>,
    warp: Option<Warp>,
    gate: Option<Gate>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Network {
    enabled: bool,
    id: String,
    kind: String,
    name: String,
    device: String,
    login: String,
    control: String,
    network: String,
    peers: String,
    via: String,
    tailscale: Options,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    accept_routes: Option<bool>,
    exit_node: String,
    always_derp: bool,
    low_power: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Warp {
    enabled: bool,
    via: String,
    protocol: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Gate {
    enabled: bool,
    via: String,
    countries: Vec<String>,
    count: Option<usize>,
    assign: String,
}

fn protocol(value: &str) -> Result<WarpProtocol, ProfileError> {
    match value {
        "" | "masque-h2" => Ok(WarpProtocol::MasqueH2),
        "masque-h3" => Ok(WarpProtocol::MasqueH3),
        "wireguard" => Ok(WarpProtocol::Wireguard),
        _ => Err(ProfileError::new(
            ProfileCode::InvalidConfig,
            "unknown WARP protocol",
        )),
    }
}

fn via(plan: &Plan, name: &str) -> String {
    match name {
        "" | "🚀 Proxy" | "Proxy" | "节点选择" => "proxy".into(),
        "♻️ Auto" | "Auto" | "自动选择" => "auto".into(),
        _ => plan
            .groups
            .iter()
            .find(|group| group.name == name || group.id == name)
            .map_or_else(|| name.into(), |group| group.id.clone()),
    }
}

fn credentials(error: CredentialError) -> ProfileError {
    ProfileError::new(ProfileCode::CredentialsUnavailable, error.code())
}

fn selected(servers: &[VpnGateServer], countries: &[String], count: usize) -> Vec<VpnGateServer> {
    servers
        .iter()
        .filter(|server| {
            countries.is_empty()
                || countries
                    .iter()
                    .any(|code| code.eq_ignore_ascii_case(&server.country))
        })
        .take(count.clamp(1, 10))
        .cloned()
        .collect()
}

impl Core {
    fn account(&self) -> Result<Option<WarpAccount>, ProfileError> {
        self.deps
            .credentials
            .read(ACCOUNT)
            .map_err(credentials)?
            .map(|secret| {
                serde_json::from_str(secret.expose()).map_err(|_| {
                    ProfileError::new(
                        ProfileCode::CredentialsUnavailable,
                        "invalid WARP credential",
                    )
                })
            })
            .transpose()
    }

    fn running_group(&self, name: &str) -> Result<String, ProfileError> {
        let state = self.state.borrow();
        if state.routing.mode.as_deref() != Some("plan") {
            return Ok(name.into());
        }
        let plan = self.current_plan(&state.routing)?;
        let english = (self.deps.plan_locale)() == "en";
        let id = via(&plan, name);
        Ok(match id.as_str() {
            "proxy" => if english { "Proxy" } else { "节点选择" }.into(),
            "auto" => if english { "Auto" } else { "自动选择" }.into(),
            _ => plan
                .groups
                .iter()
                .find(|group| group.id == id)
                .map_or_else(|| name.into(), |group| group.name.clone()),
        })
    }

    pub(super) fn networks(
        &self,
        plan: &Plan,
    ) -> Result<(Plan, Vec<MeshNetwork>, Egress), ProfileError> {
        let doc: Document = serde_json::from_str(&self.deps.settings.current().network_settings)
            .map_err(|_| {
                ProfileError::new(ProfileCode::InvalidConfig, "invalid network settings")
            })?;
        let mut mesh = Vec::new();
        for item in doc.networks.into_iter().filter(|item| item.enabled) {
            if cfg!(target_os = "ios") && item.kind != "tailscale" {
                continue;
            }
            let secret = || {
                self.deps
                    .credentials
                    .read(&format!("settings.network.{}.secret", item.id))
                    .map_err(credentials)
                    .map(|value| {
                        value
                            .map(|value| value.expose().to_owned())
                            .unwrap_or_default()
                    })
            };
            let settings = match item.kind.as_str() {
                "tailscale" => MeshSettings::Tailscale(TailscaleSettings {
                    hostname: item.device,
                    control_url: item.control,
                    auth_key: if item.login == "browser" {
                        String::new()
                    } else {
                        secret()?
                    },
                    accept_routes: item.tailscale.accept_routes.unwrap_or(true),
                    low_power: item.tailscale.low_power.unwrap_or(true),
                    exit_node: item.tailscale.exit_node,
                    always_derp: item.tailscale.always_derp,
                }),
                "zerotier" => MeshSettings::ZeroTier(ZeroTierSettings {
                    network: item.network,
                    identity_secret: String::new(),
                }),
                "easytier" => MeshSettings::EasyTier(EasyTierSettings {
                    network_name: item.network,
                    network_secret: secret()?,
                    hostname: item.device,
                    ipv4: String::new(),
                    peers: item
                        .peers
                        .split(',')
                        .map(str::trim)
                        .filter(|peer| !peer.is_empty())
                        .map(String::from)
                        .collect(),
                }),
                _ => continue,
            };
            mesh.push(MeshNetwork {
                id: item.id,
                name: item.name,
                settings,
                via: if matches!(item.via.as_str(), "" | "DIRECT") {
                    String::new()
                } else {
                    via(plan, &item.via)
                },
            });
        }
        let mut plan = plan.clone();
        let mut egress = Egress {
            warp: None,
            vpngate: vec![],
        };
        if let Some(warp) = doc.warp {
            plan.egress["warp"] = json!({"enabled":warp.enabled,"via":via(&plan,&warp.via)});
            if warp.enabled {
                let wanted = protocol(&warp.protocol)?;
                egress.warp = self.account()?.filter(|account| account.protocol == wanted);
            }
        }
        if let Some(gate) = doc.gate {
            let count = gate.count.unwrap_or(3).clamp(1, 10);
            let enabled = gate.enabled && !cfg!(target_os = "ios");
            plan.egress["vpngate"] = json!({"enabled":enabled,"via":via(&plan,&gate.via),"count":count,"countries":gate.countries,"mode":if gate.assign=="rotate" {"single"} else {"per-site"}});
            if enabled {
                egress.vpngate =
                    selected(&self.exits.servers.read().unwrap(), &gate.countries, count);
            }
        }
        Ok((plan, mesh, egress))
    }
}

impl Tunnel {
    pub async fn register_warp(
        &self,
        via: &str,
        transport: &str,
        reset: bool,
    ) -> Result<(String, i64), ProfileError> {
        let core = &self.core;
        let _guard = core.exits.registration.lock().await;
        let wanted = protocol(transport)?;
        let old = core.account()?;
        if !reset
            && let Some(account) = &old
            && account.protocol == wanted
        {
            return Ok((account.device_id.clone(), account.registered_at_unix_ms));
        }
        let backend = core.deps.backend.exits().ok_or_else(exits_unavailable)?;
        let account = backend
            .register_warp(
                &core.running_group(via)?,
                wanted,
                if reset { None } else { old.as_ref() },
            )
            .await?;
        core.deps
            .credentials
            .write(
                ACCOUNT,
                &serde_json::to_string(&account).expect("serializable WARP account"),
            )
            .map_err(credentials)?;
        Ok((account.device_id, account.registered_at_unix_ms))
    }

    pub async fn forget_exits(&self) -> Result<(), ProfileError> {
        let _guard = self.core.exits.registration.lock().await;
        self.core.exits.servers.write().unwrap().clear();
        self.core
            .deps
            .credentials
            .delete(ACCOUNT)
            .map_err(credentials)
    }

    pub async fn list_vpn_gate(
        &self,
        via: &str,
        countries: &[String],
        count: usize,
    ) -> Result<Vec<(String, String, u32)>, ProfileError> {
        let core = &self.core;
        let backend = core.deps.backend.exits().ok_or_else(exits_unavailable)?;
        let servers = backend.list_vpn_gate(&core.running_group(via)?).await?;
        let list = selected(&servers, countries, count)
            .into_iter()
            .map(|server| (server.host_name, server.country, server.ping_ms))
            .collect();
        *core.exits.servers.write().unwrap() = servers;
        Ok(list)
    }
}

fn exits_unavailable() -> ProfileError {
    ProfileError::new(ProfileCode::UnsupportedMethod, "exit calls unavailable")
}
