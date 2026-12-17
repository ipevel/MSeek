use super::*;
use crate::ErrorCode;

#[test]
fn reversed_chains_and_rule_payload() {
    let chains = vec!["exit".into(), "auto".into(), "outer".into()];
    let connection = Connection::from(pb::Connection {
        chains: chains.clone(),
        rule: "DOMAIN".into(),
        rule_payload: "example.org".into(),
        upload_bytes: 11,
        download_bytes: 22,
        rule_entry_id: "entry".into(),
        ..Default::default()
    });
    assert_eq!(connection.chains, ["outer", "auto", "exit"]);
    assert_eq!(connection.rule, "DOMAIN,example.org");
    assert_eq!(connection.rule_entry_id, "entry");
    assert_eq!((connection.upload, connection.download), (11, 22));
    let bare = Connection::from(pb::Connection {
        rule: "MATCH".into(),
        ..Default::default()
    });
    assert_eq!(bare.rule, "MATCH");
    let matched = RuleMatch::from(pb::MatchRuleResponse {
        chain: chains,
        ..Default::default()
    });
    assert_eq!(matched.chain, connection.chains);
    assert!(matched.rule.is_none());
}

#[test]
fn optional_delays() {
    let mut group = ProxyGroup::from(pb::ProxyGroup {
        r#type: "Selector".into(),
        proxies: vec![
            pb::Proxy {
                delay_ms: Some(0),
                ..Default::default()
            },
            pb::Proxy {
                tcp_delay_ms: Some(24),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    assert!(group.selectable());
    group.kind = "URLTest".into();
    assert!(!group.selectable());
    assert_eq!(group.proxies[0].delay(DelayTest::Http), Some(0));
    assert_eq!(group.proxies[0].delay(DelayTest::Tcp), None);
    assert_eq!(group.proxies[1].delay(DelayTest::Http), None);
    assert_eq!(group.proxies[1].delay(DelayTest::Tcp), Some(24));
    assert_eq!(
        pb::DelayTest::from(DelayTest::Http),
        pb::DelayTest::Unspecified
    );
    assert_eq!(pb::DelayTest::from(DelayTest::Tcp), pb::DelayTest::Tcp);
}

#[test]
fn unknown_mesh_state_reads_as_starting() {
    for (state, expected) in [
        (0, MeshState::Starting),
        (999, MeshState::Starting),
        (pb::MeshState::NeedsLogin as i32, MeshState::NeedsLogin),
    ] {
        let status = MeshStatus::from(pb::MeshStatus {
            state,
            ..Default::default()
        });
        assert_eq!(status.state, expected);
    }
}

#[test]
fn mesh_settings_use_the_matching_network_arm() {
    use pb::mesh_network::Network;
    let encode = |settings| {
        pb::MeshNetwork::from(&MeshNetwork {
            id: "mesh".into(),
            name: "network".into(),
            via: "auto".into(),
            settings,
        })
        .network
    };
    let tailscale = encode(MeshSettings::Tailscale(TailscaleSettings {
        accept_routes: false,
        exit_node: "exit".into(),
        always_derp: true,
        low_power: true,
        hostname: "device".into(),
        control_url: "control".into(),
        auth_key: "key".into(),
    }));
    assert_eq!(
        tailscale,
        Some(Network::Tailscale(pb::TailscaleNetwork {
            accept_routes: Some(false),
            exit_node: "exit".into(),
            always_derp: true,
            low_power: true,
            hostname: "device".into(),
            control_url: "control".into(),
            auth_key: "key".into(),
        }))
    );
    let easytier = encode(MeshSettings::EasyTier(EasyTierSettings {
        network_name: "network".into(),
        network_secret: "secret".into(),
        peers: vec!["first".into(), "second".into()],
        ipv4: "192.0.2.1".into(),
        hostname: "device".into(),
    }));
    assert!(
        matches!(easytier, Some(Network::Easytier(network)) if network.peers == ["first", "second"] && network.ipv4 == "192.0.2.1")
    );
}

#[test]
fn warp_protocol_names() {
    for (protocol, name) in [
        (WarpProtocol::MasqueH2, "masque-h2"),
        (WarpProtocol::MasqueH3, "masque-h3"),
        (WarpProtocol::Wireguard, "wireguard"),
    ] {
        let wire = pb::WarpProtocol::from(protocol);
        assert_eq!(
            wire.as_str_name()
                .trim_start_matches("WARP_PROTOCOL_")
                .to_ascii_lowercase()
                .replace('_', "-"),
            name
        );
        let account = pb::WarpAccount {
            protocol: wire as i32,
            device_id: "device".into(),
            registered_at_unix_ms: -1,
            ..Default::default()
        };
        let decoded = WarpAccount::from(account.clone());
        assert_eq!(decoded.protocol, protocol);
        assert_eq!(pb::WarpAccount::from(&decoded), account);
    }
    assert_eq!(
        WarpAccount::from(pb::WarpAccount::default()).protocol,
        WarpProtocol::MasqueH2
    );
}

#[test]
fn config_sources_options_and_overrides() {
    let mut config = TunnelConfig {
        source: ConfigSource::Yaml(String::new()),
        overrides: vec!["first".into(), "second".into()],
        options: RunOptions {
            tun_enabled: true,
            system_proxy_enabled: false,
            mixed_port: 65535,
            allow_lan: true,
            tun_stack: TunStack::Profile,
            platform: PlatformTunnelOptions {
                include_all_networks: true,
                per_app: Some(PerAppProxy::Include(vec!["app".into()])),
            },
        },
    };
    let validation = pb::ValidateRequest::from(&config);
    assert_eq!(validation.overrides, config.overrides);
    assert_eq!(
        validation.source,
        Some(pb::validate_request::Source::ConfigYaml(String::new()))
    );
    let start = pb::StartRequest::from(&config);
    assert_eq!(
        start.options,
        Some(pb::RunOptions {
            tun_enabled: true,
            system_proxy_enabled: false,
            mixed_port: 65535,
            allow_lan: true,
            tun_stack: pb::TunStack::Unspecified as i32
        })
    );
    let server = pb::VpnGateServer {
        host_name: "host".into(),
        score: -5,
        openvpn: Some(pb::OpenVpnOptions {
            data_ciphers: vec!["one".into(), "two".into()],
            ..Default::default()
        }),
        ..Default::default()
    };
    config.source = ConfigSource::Composition(Box::new(Composition {
        sources: vec![CompositionSource {
            id: "profile".into(),
            name: "source".into(),
            yaml: "nodes".into(),
        }],
        info_filter: "filter".into(),
        plan_json: "{}".into(),
        egress: Egress {
            warp: None,
            vpngate: vec![server.clone().into()],
        },
        mesh: vec![MeshNetwork {
            id: "mesh".into(),
            name: "network".into(),
            via: "auto".into(),
            settings: MeshSettings::ZeroTier(ZeroTierSettings {
                network: "id".into(),
                identity_secret: "".into(),
            }),
        }],
    }));
    let reload = pb::ReloadRequest::from(&config);
    assert_eq!(reload.overrides, config.overrides);
    assert_eq!(reload.options, start.options);
    let Some(pb::reload_request::Source::Composition(composition)) = reload.source else {
        panic!("expected composition")
    };
    assert_eq!(composition.sources[0].yaml, "nodes");
    assert_eq!(
        composition.egress,
        Some(pb::Egress {
            warp: None,
            vpn_gate: vec![server]
        })
    );
    assert!(
        matches!(&composition.mesh[0].network,Some(pb::mesh_network::Network::Zerotier(network)) if network.network_id=="id")
    );
    assert_eq!(
        pb::match_rule_request::Source::from(&config.source),
        pb::match_rule_request::Source::Composition(composition)
    );
}

#[test]
fn composition_report_is_optional() {
    assert!(
        report(pb::Response {
            result: Some(pb::response::Result::Empty(pb::Empty {})),
            ..Default::default()
        })
        .is_none()
    );
    let composed = pb::CompositionReport {
        groups: vec![pb::ComposedGroup {
            kind: pb::GroupKind::Region as i32,
            ..Default::default()
        }],
        rules: vec![pb::Rule {
            r#type: "MATCH".into(),
            ..Default::default()
        }],
        warnings: vec![pb::CompositionWarning {
            reason: "region_empty".into(),
            ..Default::default()
        }],
        nodes: vec![pb::PoolNode {
            original_name: "original".into(),
            ..Default::default()
        }],
        mesh: vec![pb::MeshOutbound {
            source_id: "source".into(),
            ..Default::default()
        }],
    };
    let Some(mapped) = report(pb::Response {
        result: Some(pb::response::Result::Composition(composed)),
        ..Default::default()
    }) else {
        panic!("missing report")
    };
    assert_eq!(mapped.groups[0].kind, "region");
    assert_eq!(mapped.rules[0].kind, "MATCH");
    assert_eq!(mapped.warnings[0].reason, "region_empty");
    assert_eq!(mapped.nodes[0].original_name, "original");
    assert_eq!(mapped.mesh[0].source_id, "source");
}

#[test]
fn host_status_and_events() {
    let info = HostInfo::from(pb::GetInfoResponse {
        state: pb::RunState::Running as i32,
        ownership: pb::Ownership::Other as i32,
        ..Default::default()
    });
    assert_eq!(info.state, RunState::Running);
    assert_eq!(info.ownership, Ownership::Other);
    let status = HostStatus::from(pb::GetStatusResponse {
        mode: pb::Mode::from(Mode::Global) as i32,
        recovery_state: pb::RecoveryState::WaitingNetwork as i32,
        ..Default::default()
    });
    assert_eq!(status.mode, Mode::Global);
    assert_eq!(status.recovery_state, RecoveryState::WaitingNetwork);
    let sample = TrafficSample::from(pb::TrafficSample {
        up_bytes_per_second: 1,
        down_bytes_per_second: 2,
        up_total_bytes: 3,
        down_total_bytes: u64::MAX,
    });
    assert_eq!(
        (
            sample.up_bps,
            sample.down_bps,
            sample.up_total,
            sample.down_total
        ),
        (1, 2, 3, u64::MAX)
    );
    let log = LogEntry::from(pb::LogEntry {
        level: pb::LogLevel::from(LogLevel::Warning) as i32,
        ..Default::default()
    });
    assert_eq!(log.level, LogLevel::Warning);
}

#[test]
fn inspection_details() {
    let inspected = SourceInspection::from(pb::InspectSourceResponse {
        nodes: vec![pb::SourceNode {
            mesh: true,
            ..Default::default()
        }],
        warnings: vec![pb::SourceWarning {
            code: "template_applied".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    assert!(inspected.template());
    assert_eq!(inspected.node_count(), 0);
}

#[test]
fn known_and_unknown_errors_preserve_identifiers() {
    for (code, expected) in [
        ("take_over_failed", ErrorCode::TakeOverFailed),
        ("future_code", ErrorCode::Other("future_code".into())),
    ] {
        let error = KernelError::from(pb::Error {
            code: code.into(),
            message: "detail".into(),
            retryable: true,
        });
        assert_eq!(error.code, expected);
        assert_eq!(error.code(), code);
        assert_eq!(error.message, "detail");
        assert!(error.retryable);
    }
}
