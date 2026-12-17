//! The kernel's routing as the desktop's 规则 page reads it (D163), and the running
//! configuration's mesh networks (组网). Both go to the service through the profile library.
use super::*;

mirror! {
    /// One rule of the running core, as mihomo reports it.
    KernelRule {
        computed: bool,
        kind: String,
        payload: String,
        target: String,
    }
}

mirror! {
    /// The rule a destination meets first, and the way it takes from the rule's target to its node.
    RuleTest {
        computed: bool,
        needs_kernel: bool,
        matched: bool,
        index: f64,
        kind: String,
        payload: String,
        target: String,
        chain: Vec<String>,
        resolved_ip: String,
    }
}

/// Supported mesh state values.
#[derive(Debug, Clone, PartialEq, Eq, Copy, PropEnum)]
pub enum MeshState {
    Starting,
    NeedsLogin,
    Waiting,
    Online,
    Failed,
}

mirror! {
    /// A mesh network of the running configuration and where it stands.
    MeshNetwork {
        name: String,
        id: String,
        kind: String,
        state: MeshState,
        login_url: String,
        addresses: Vec<String>,
        peer_count: f64,
        node_id: String,
        network_name: String,
        error: String,
    }
}

/// Routing native API.
#[module]
pub struct Routing;
#[module]
impl Routing {
    /// List the running core's rules in order; none while it is stopped.
    pub async fn rules() -> Result<Vec<KernelRule>, String> {
        run(|host| async move {
            let rules = host.library.tunnel.rules().await?;
            Ok(rules
                .into_iter()
                .map(|rule| KernelRule {
                    computed: host.library.dependencies().backend.routing().is_none(),
                    kind: rule.kind,
                    payload: rule.payload,
                    target: rule.proxy,
                })
                .collect())
        })
        .await
    }

    /// Ask the kernel which rule of the active configuration a destination meets (a domain or an
    /// address; port 0 is 443; network "tcp" or "udp").
    pub async fn test(host: String, port: f64, network: String) -> Result<RuleTest, String> {
        if !port.is_finite() || port.fract() != 0.0 || !(0.0..=65535.0).contains(&port) {
            return Err("invalid_input".into());
        }
        run(move |services| async move {
            let found = services
                .library
                .tunnel
                .match_rule(&host, port as u16, &network)
                .await?;
            let rule = found.rule.unwrap_or(client::Rule {
                kind: String::new(),
                payload: String::new(),
                proxy: String::new(),
                entry_id: String::new(),
            });
            Ok(RuleTest {
                computed: services.library.dependencies().backend.routing().is_none(),
                needs_kernel: found
                    .chain
                    .iter()
                    .any(|step| step == "configuration: needs the kernel"),
                matched: found.matched,
                index: f64::from(found.index),
                kind: rule.kind,
                payload: rule.payload,
                target: rule.proxy,
                chain: found.chain,
                resolved_ip: found.resolved_ip,
            })
        })
        .await
    }
}

mirror! {
    /// Public details of this device's WARP registration.
    WarpRegistration {
        device: String,
        registered_at_ms: f64,
    }
}

mirror! {
    /// A selected volunteer server, without its OpenVPN credentials.
    GateServer {
        name: String,
        country: String,
        latency: f64,
    }
}

/// Networks native API.
#[module]
pub struct Networks;
#[module]
impl Networks {
    /// Register or reuse this device through a running group.
    pub async fn register_warp(
        via: String,
        protocol: String,
        reset: bool,
    ) -> Result<WarpRegistration, String> {
        run(|host| async move {
            let tunnel = &host.library.tunnel;
            let (device, time) = tunnel.register_warp(&via, &protocol, reset).await?;
            tunnel.refresh_networks().await?;
            Ok(WarpRegistration {
                device,
                registered_at_ms: time as f64,
            })
        })
        .await
    }

    /// Refresh the selected VPN Gate servers through a running group.
    pub async fn list_vpn_gate(
        via: String,
        countries: Vec<String>,
        count: f64,
    ) -> Result<Vec<GateServer>, String> {
        if !(1.0..=10.0).contains(&count) || count.fract() != 0.0 {
            return Err("invalid_input".into());
        }
        run(|host| async move {
            let tunnel = &host.library.tunnel;
            let servers = tunnel
                .list_vpn_gate(&via, &countries, count as usize)
                .await?;
            tunnel.refresh_networks().await?;
            Ok(servers
                .into_iter()
                .map(|(name, country, ping)| GateServer {
                    name,
                    country,
                    latency: f64::from(ping),
                })
                .collect())
        })
        .await
    }

    /// Erase local exit credentials and server configurations.
    pub async fn forget_exits() -> Result<(), String> {
        run(|host| async move { Ok(host.library.tunnel.forget_exits().await?) }).await
    }

    /// Read the running configuration's mesh networks; none while it is stopped.
    pub async fn status() -> Result<Vec<MeshNetwork>, String> {
        run(|host| async move {
            let list = host.library.tunnel.mesh_status().await?;
            Ok(list
                .into_iter()
                .map(|network| MeshNetwork {
                    state: match network.state {
                        client::MeshState::Starting => MeshState::Starting,
                        client::MeshState::NeedsLogin => MeshState::NeedsLogin,
                        client::MeshState::Waiting => MeshState::Waiting,
                        client::MeshState::Online => MeshState::Online,
                        client::MeshState::Failed => MeshState::Failed,
                    },
                    name: network.name,
                    id: network.id,
                    kind: network.kind,
                    login_url: network.login_url,
                    addresses: network.addresses,
                    peer_count: f64::from(network.peer_count),
                    node_id: network.node_id,
                    network_name: network.network_name,
                    error: network.error,
                })
                .collect())
        })
        .await
    }

    /// Get the sign-in page of a network that asks for one.
    pub async fn login(name: String) -> Result<String, String> {
        run(|host| async move { Ok(host.library.tunnel.login_mesh(&name).await?) }).await
    }
}

/// Ordered routing plans. Documents cross the bridge as JSON to retain arbitrary member conditions.
#[module]
pub struct Plans;
#[module]
impl Plans {
    /// Read plans with source and readOnly metadata, and the current plan id.
    pub async fn list() -> Result<String, String> {
        run(move |host| async move { Ok(host.library.profiles.list_plans().await?) }).await
    }
    /// Read a plan.
    pub async fn get(id: String) -> Result<String, String> {
        run(move |host| async move { Ok(host.library.profiles.get_plan(&id).await?) }).await
    }
    /// Create from the template with an empty source, use ":blank" for just the catch-all, or copy a plan by id.
    pub async fn create(name: String, source: String) -> Result<String, String> {
        run(move |host| async move { Ok(host.library.profiles.create_plan(&name, &source).await?) })
            .await
    }
    /// Save plan edits.
    pub async fn update(id: String, document: String) -> Result<(), String> {
        run(move |host| async move { Ok(host.library.profiles.update_plan(&id, &document).await?) })
            .await
    }
    /// Delete a user plan.
    pub async fn delete(id: String) -> Result<(), String> {
        run(move |host| async move { Ok(host.library.profiles.delete_plan(&id).await?) }).await
    }
    /// Select a plan and its sources. The legacy subscription alias uses the active source’s plan.
    pub async fn use_plan(id: String, sources: Vec<String>) -> Result<(), String> {
        run(move |host| async move { Ok(host.library.profiles.use_plan(&id, &sources).await?) })
            .await
    }
    /// Restore the bundled default.
    pub async fn restore() -> Result<(), String> {
        run(move |host| async move { Ok(host.library.profiles.restore_plan().await?) }).await
    }
}
