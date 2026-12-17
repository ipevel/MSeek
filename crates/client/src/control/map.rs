use crate::{KernelError, model::*};
use protocol::pb;

impl From<pb::Error> for KernelError {
    fn from(error: pb::Error) -> Self {
        Self {
            code: error.code.into(),
            message: error.message,
            retryable: error.retryable,
        }
    }
}

impl From<Mode> for pb::Mode {
    fn from(value: Mode) -> Self {
        match value {
            Mode::Rule => Self::Rule,
            Mode::Global => Self::Global,
            Mode::Direct => Self::Direct,
        }
    }
}

impl From<pb::Mode> for Mode {
    fn from(value: pb::Mode) -> Self {
        match value {
            pb::Mode::Rule => Self::Rule,
            pb::Mode::Global => Self::Global,
            pb::Mode::Direct => Self::Direct,
            pb::Mode::Unspecified => Self::Rule,
        }
    }
}

impl From<LogLevel> for pb::LogLevel {
    fn from(value: LogLevel) -> Self {
        match value {
            LogLevel::Debug => Self::Debug,
            LogLevel::Info => Self::Info,
            LogLevel::Warning => Self::Warning,
            LogLevel::Error => Self::Error,
        }
    }
}

impl From<pb::LogLevel> for LogLevel {
    fn from(value: pb::LogLevel) -> Self {
        match value {
            pb::LogLevel::Debug => Self::Debug,
            pb::LogLevel::Info => Self::Info,
            pb::LogLevel::Warning => Self::Warning,
            pb::LogLevel::Error => Self::Error,
            pb::LogLevel::Unspecified => Self::Info,
        }
    }
}

impl From<DelayTest> for pb::DelayTest {
    fn from(value: DelayTest) -> Self {
        match value {
            DelayTest::Http => Self::Unspecified,
            DelayTest::Tcp => Self::Tcp,
        }
    }
}

impl From<TunStack> for pb::TunStack {
    fn from(value: TunStack) -> Self {
        match value {
            TunStack::Profile => Self::Unspecified,
            TunStack::System => Self::System,
            TunStack::Mips => Self::Mips,
            TunStack::Gvisor => Self::Gvisor,
            TunStack::Mixed => Self::Mixed,
        }
    }
}

impl From<WarpProtocol> for pb::WarpProtocol {
    fn from(value: WarpProtocol) -> Self {
        match value {
            WarpProtocol::MasqueH2 => Self::MasqueH2,
            WarpProtocol::MasqueH3 => Self::MasqueH3,
            WarpProtocol::Wireguard => Self::Wireguard,
        }
    }
}

impl From<pb::WarpProtocol> for WarpProtocol {
    fn from(value: pb::WarpProtocol) -> Self {
        match value {
            pb::WarpProtocol::MasqueH2 => Self::MasqueH2,
            pb::WarpProtocol::MasqueH3 => Self::MasqueH3,
            pb::WarpProtocol::Wireguard => Self::Wireguard,
            pb::WarpProtocol::Unspecified => Self::MasqueH2,
        }
    }
}

impl From<pb::RunState> for RunState {
    fn from(value: pb::RunState) -> Self {
        match value {
            pb::RunState::Unspecified => Self::Unspecified,
            pb::RunState::Stopped => Self::Stopped,
            pb::RunState::Starting => Self::Starting,
            pb::RunState::Running => Self::Running,
            pb::RunState::Stopping => Self::Stopping,
            pb::RunState::Failed => Self::Failed,
        }
    }
}

impl From<pb::Ownership> for Ownership {
    fn from(value: pb::Ownership) -> Self {
        match value {
            pb::Ownership::Unspecified => Self::Unspecified,
            pb::Ownership::Available => Self::Available,
            pb::Ownership::Caller => Self::Caller,
            pb::Ownership::Other => Self::Other,
        }
    }
}

impl From<pb::RecoveryState> for RecoveryState {
    fn from(value: pb::RecoveryState) -> Self {
        match value {
            pb::RecoveryState::None => Self::None,
            pb::RecoveryState::Sleeping => Self::Sleeping,
            pb::RecoveryState::WaitingNetwork => Self::WaitingNetwork,
            pb::RecoveryState::Connecting => Self::Connecting,
            pb::RecoveryState::Failed => Self::Failed,
        }
    }
}

impl From<pb::MeshState> for MeshState {
    fn from(value: pb::MeshState) -> Self {
        match value {
            pb::MeshState::Starting => Self::Starting,
            pb::MeshState::NeedsLogin => Self::NeedsLogin,
            pb::MeshState::Waiting => Self::Waiting,
            pb::MeshState::Online => Self::Online,
            pb::MeshState::Failed => Self::Failed,
            pb::MeshState::Unspecified => Self::Starting,
        }
    }
}

impl From<&RunOptions> for pb::RunOptions {
    fn from(value: &RunOptions) -> Self {
        Self {
            tun_enabled: value.tun_enabled,
            system_proxy_enabled: value.system_proxy_enabled,
            mixed_port: value.mixed_port.into(),
            allow_lan: value.allow_lan,
            tun_stack: pb::TunStack::from(value.tun_stack) as i32,
        }
    }
}

impl From<&CompositionSource> for pb::CompositionSource {
    fn from(value: &CompositionSource) -> Self {
        Self {
            id: value.id.clone(),
            name: value.name.clone(),
            yaml: value.yaml.clone(),
        }
    }
}

impl From<&OpenVpnOptions> for pb::OpenVpnOptions {
    fn from(value: &OpenVpnOptions) -> Self {
        Self {
            server: value.server.clone(),
            port: value.port,
            proto: value.proto.clone(),
            cipher: value.cipher.clone(),
            data_ciphers: value.data_ciphers.clone(),
            auth: value.auth.clone(),
            comp_lzo: value.comp_lzo.clone(),
            ca: value.ca.clone(),
            cert: value.cert.clone(),
            key: value.key.clone(),
            tls_auth: value.tls_auth.clone(),
            key_direction: value.key_direction.clone(),
        }
    }
}

impl From<pb::OpenVpnOptions> for OpenVpnOptions {
    fn from(value: pb::OpenVpnOptions) -> Self {
        Self {
            server: value.server,
            port: value.port,
            proto: value.proto,
            cipher: value.cipher,
            data_ciphers: value.data_ciphers,
            auth: value.auth,
            comp_lzo: value.comp_lzo,
            ca: value.ca,
            cert: value.cert,
            key: value.key,
            tls_auth: value.tls_auth,
            key_direction: value.key_direction,
        }
    }
}

impl From<&WarpAccount> for pb::WarpAccount {
    fn from(value: &WarpAccount) -> Self {
        Self {
            device_id: value.device_id.clone(),
            token: value.token.clone(),
            protocol: pb::WarpProtocol::from(value.protocol) as i32,
            private_key: value.private_key.clone(),
            peer_public_key: value.peer_public_key.clone(),
            endpoint: value.endpoint.clone(),
            address_v4: value.address_v4.clone(),
            address_v6: value.address_v6.clone(),
            client_id: value.client_id.clone(),
            registered_at_unix_ms: value.registered_at_unix_ms,
        }
    }
}

impl From<pb::WarpAccount> for WarpAccount {
    fn from(value: pb::WarpAccount) -> Self {
        Self {
            protocol: value.protocol().into(),
            device_id: value.device_id,
            token: value.token,
            private_key: value.private_key,
            peer_public_key: value.peer_public_key,
            endpoint: value.endpoint,
            address_v4: value.address_v4,
            address_v6: value.address_v6,
            client_id: value.client_id,
            registered_at_unix_ms: value.registered_at_unix_ms,
        }
    }
}

impl From<&VpnGateServer> for pb::VpnGateServer {
    fn from(value: &VpnGateServer) -> Self {
        Self {
            host_name: value.host_name.clone(),
            ip: value.ip.clone(),
            country: value.country.clone(),
            score: value.score,
            ping_ms: value.ping_ms,
            speed_bps: value.speed_bps,
            sessions: value.sessions,
            uptime_ms: value.uptime_ms,
            operator: value.operator.clone(),
            openvpn: Some((&value.openvpn).into()),
        }
    }
}

impl From<pb::VpnGateServer> for VpnGateServer {
    fn from(value: pb::VpnGateServer) -> Self {
        Self {
            openvpn: value.openvpn.unwrap_or_default().into(),
            host_name: value.host_name,
            ip: value.ip,
            country: value.country,
            score: value.score,
            ping_ms: value.ping_ms,
            speed_bps: value.speed_bps,
            sessions: value.sessions,
            uptime_ms: value.uptime_ms,
            operator: value.operator,
        }
    }
}

impl From<&MeshNetwork> for pb::MeshNetwork {
    fn from(value: &MeshNetwork) -> Self {
        use pb::mesh_network::Network;
        let network = match &value.settings {
            MeshSettings::Tailscale(settings) => Network::Tailscale(pb::TailscaleNetwork {
                accept_routes: Some(settings.accept_routes),
                exit_node: settings.exit_node.clone(),
                always_derp: settings.always_derp,
                low_power: settings.low_power,
                auth_key: settings.auth_key.clone(),
                control_url: settings.control_url.clone(),
                hostname: settings.hostname.clone(),
            }),
            MeshSettings::ZeroTier(settings) => Network::Zerotier(pb::ZeroTierNetwork {
                network_id: settings.network.clone(),
                identity_secret: settings.identity_secret.clone(),
            }),
            MeshSettings::EasyTier(settings) => Network::Easytier(pb::EasyTierNetwork {
                network_name: settings.network_name.clone(),
                network_secret: settings.network_secret.clone(),
                peers: settings.peers.clone(),
                ipv4: settings.ipv4.clone(),
                hostname: settings.hostname.clone(),
            }),
        };
        Self {
            id: value.id.clone(),
            name: value.name.clone(),
            via: value.via.clone(),
            network: Some(network),
        }
    }
}

impl From<&Composition> for pb::Composition {
    fn from(value: &Composition) -> Self {
        Self {
            sources: value.sources.iter().map(Into::into).collect(),
            plan_json: value.plan_json.clone(),
            info_filter: value.info_filter.clone(),
            egress: Some(pb::Egress {
                warp: value.egress.warp.as_ref().map(Into::into),
                vpn_gate: value.egress.vpngate.iter().map(Into::into).collect(),
            }),
            mesh: value.mesh.iter().map(Into::into).collect(),
        }
    }
}

macro_rules! config_source {
    ($request:ident) => {
        impl From<&ConfigSource> for pb::$request::Source {
            fn from(source: &ConfigSource) -> Self {
                match source {
                    ConfigSource::Yaml(yaml) => Self::ConfigYaml(yaml.clone()),
                    ConfigSource::Composition(composition) => {
                        Self::Composition(composition.as_ref().into())
                    }
                }
            }
        }
    };
}
config_source!(validate_request);
config_source!(start_request);
config_source!(reload_request);
config_source!(match_rule_request);
impl From<&TunnelConfig> for pb::ValidateRequest {
    fn from(value: &TunnelConfig) -> Self {
        Self {
            source: Some((&value.source).into()),
            overrides: value.overrides.clone(),
        }
    }
}

impl From<&TunnelConfig> for pb::StartRequest {
    fn from(value: &TunnelConfig) -> Self {
        Self {
            source: Some((&value.source).into()),
            overrides: value.overrides.clone(),
            options: Some((&value.options).into()),
        }
    }
}

impl From<&TunnelConfig> for pb::ReloadRequest {
    fn from(value: &TunnelConfig) -> Self {
        Self {
            source: Some((&value.source).into()),
            overrides: value.overrides.clone(),
            options: Some((&value.options).into()),
        }
    }
}

impl From<pb::Rule> for Rule {
    fn from(value: pb::Rule) -> Self {
        Self {
            kind: value.r#type,
            payload: value.payload,
            proxy: value.proxy,
            entry_id: value.entry_id,
        }
    }
}

impl From<pb::PoolNode> for PoolNode {
    fn from(value: pb::PoolNode) -> Self {
        Self {
            name: value.name,
            original_name: value.original_name,
            source_id: value.source_id,
            kind: value.r#type,
            region: value.region,
        }
    }
}

impl From<pb::MeshOutbound> for MeshOutbound {
    fn from(value: pb::MeshOutbound) -> Self {
        Self {
            id: value.id,
            name: value.name,
            kind: value.r#type,
            source_id: value.source_id,
        }
    }
}

impl From<pb::CompositionWarning> for CompositionWarning {
    fn from(value: pb::CompositionWarning) -> Self {
        Self {
            entry_id: value.entry_id,
            reason: value.reason,
            target: value.target,
        }
    }
}

impl From<pb::CompositionReport> for CompositionReport {
    fn from(value: pb::CompositionReport) -> Self {
        Self {
            warnings: value.warnings.into_iter().map(Into::into).collect(),
            groups: value.groups.into_iter().map(Into::into).collect(),
            rules: value.rules.into_iter().map(Into::into).collect(),
            nodes: value.nodes.into_iter().map(Into::into).collect(),
            mesh: value.mesh.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<pb::Proxy> for Proxy {
    fn from(value: pb::Proxy) -> Self {
        Self {
            name: value.name,
            kind: value.r#type,
            delay_ms: value.delay_ms,
            tcp_delay_ms: value.tcp_delay_ms,
        }
    }
}

impl From<pb::ProxyGroup> for ProxyGroup {
    fn from(value: pb::ProxyGroup) -> Self {
        Self {
            name: value.name,
            kind: value.r#type,
            now: value.now,
            proxies: value.proxies.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<pb::MeshStatus> for MeshStatus {
    fn from(value: pb::MeshStatus) -> Self {
        Self {
            state: value.state().into(),
            name: value.name,
            id: value.id,
            kind: value.r#type,
            login_url: value.login_url,
            addresses: value.addresses,
            peer_count: value.peer_count,
            node_id: value.node_id,
            network_name: value.network_name,
            error: value.error,
        }
    }
}

impl From<pb::LogEntry> for LogEntry {
    fn from(value: pb::LogEntry) -> Self {
        Self {
            level: value.level().into(),
            message: value.message,
            time_unix_ms: value.time_unix_ms,
        }
    }
}

impl From<pb::SourceNode> for SourceNode {
    fn from(value: pb::SourceNode) -> Self {
        Self {
            name: value.name,
            kind: value.r#type,
            region: value.region,
            info: value.info,
            mesh: value.mesh,
        }
    }
}

impl From<pb::SourceWarning> for SourceWarning {
    fn from(value: pb::SourceWarning) -> Self {
        Self {
            code: value.code,
            detail: value.detail,
        }
    }
}

impl From<pb::ComposedGroup> for ComposedGroup {
    fn from(value: pb::ComposedGroup) -> Self {
        Self {
            kind: value
                .kind()
                .as_str_name()
                .trim_start_matches("GROUP_KIND_")
                .to_ascii_lowercase(),
            id: value.id,
            name: value.name,
            region: value.region,
            node_count: value.node_count,
        }
    }
}

impl From<pb::Connection> for Connection {
    fn from(value: pb::Connection) -> Self {
        Self {
            id: value.id,
            host: value.host,
            network: value.network,
            rule: if value.rule_payload.is_empty() {
                value.rule
            } else {
                format!("{},{}", value.rule, value.rule_payload)
            },
            chains: value.chains.into_iter().rev().collect(),
            process: value.process,
            upload: value.upload_bytes,
            download: value.download_bytes,
            started_at_unix_ms: value.started_at_unix_ms,
            source: value.source,
            destination: value.destination,
            rule_entry_id: value.rule_entry_id,
        }
    }
}

impl From<pb::TrafficSample> for TrafficSample {
    fn from(value: pb::TrafficSample) -> Self {
        Self {
            up_bps: value.up_bytes_per_second,
            down_bps: value.down_bytes_per_second,
            up_total: value.up_total_bytes,
            down_total: value.down_total_bytes,
        }
    }
}

impl From<pb::GetInfoResponse> for HostInfo {
    fn from(value: pb::GetInfoResponse) -> Self {
        Self {
            state: value.state().into(),
            ownership: value.ownership().into(),
            protocol_version: value.protocol_version,
            service_version: value.service_version,
            core_version: value.core_version,
        }
    }
}

impl From<pb::GetStatusResponse> for HostStatus {
    fn from(value: pb::GetStatusResponse) -> Self {
        Self {
            state: value.state().into(),
            mode: value.mode().into(),
            recovery_state: value.recovery_state().into(),
            started_at_unix_ms: value.started_at_unix_ms,
            memory_bytes: value.memory_bytes,
            connection_count: value.connection_count,
            tun_enabled: value.tun_enabled,
            system_proxy_enabled: value.system_proxy_enabled,
            recovery_error: value.recovery_error,
        }
    }
}

impl From<pb::InspectSourceResponse> for SourceInspection {
    fn from(value: pb::InspectSourceResponse) -> Self {
        Self {
            nodes: value.nodes.into_iter().map(Into::into).collect(),
            has_rules: value.has_rules,
            routing_json: value.routing_json,
            group_count: value.group_count,
            rule_count: value.rule_count,
            warnings: value.warnings.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<pb::MatchRuleResponse> for RuleMatch {
    fn from(value: pb::MatchRuleResponse) -> Self {
        Self {
            matched: value.matched,
            index: value.index,
            rule: value.rule.map(Into::into),
            chain: value.chain.into_iter().rev().collect(),
            resolved_ip: value.resolved_ip,
        }
    }
}

pub(super) fn report(response: pb::Response) -> Option<CompositionReport> {
    match response.result {
        Some(pb::response::Result::Composition(report)) => Some(report.into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
