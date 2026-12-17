use super::*;
use prost::Message;
use protocol::frame::{self, Kind};
use std::{collections::VecDeque, sync::Mutex as StdMutex};
use tokio::io::AsyncWriteExt;

#[tokio::test(start_paused = true)]
async fn service_host_subscribes_again_on_a_new_connection() {
    let log = |message: &str| {
        events(vec![Payload::Log(pb::LogEntry {
            message: message.into(),
            ..Default::default()
        })])
    };
    let (host, server) = setup([
        subscribed(1),
        traffic(1),
        subscribed(2),
        log("2"),
        subscribed(3),
        traffic(3),
        error("unknown_subscription"),
        subscribed(4),
        traffic(4),
        subscribed(5),
        log("5"),
    ]);
    assert_eq!(host.poll_traffic().await.unwrap()[0].down_bps, 1);
    assert_eq!(
        host.poll_logs(LogLevel::Info).await.unwrap()[0].message,
        "2"
    );
    let mut closed = host.traffic.lock().await.as_ref().unwrap().closed.clone();
    server.lock().unwrap().streams[0].abort();
    closed.wait_for(|value| *value).await.unwrap();
    let stale = request(Method::PollEvents(pb::PollEventsRequest {
        subscription_id: 1,
        ..Default::default()
    }));
    let failure = host
        .connection
        .call_scoped(stale, Duration::from_secs(15), Some(&closed))
        .await
        .unwrap_err();
    assert_eq!(failure.code, ErrorCode::UnknownSubscription);
    assert_eq!(server.lock().unwrap().seen.len(), 4);
    for rate in [3, 4] {
        assert_eq!(host.poll_traffic().await.unwrap()[0].down_bps, rate);
    }
    assert_eq!(
        host.poll_logs(LogLevel::Info).await.unwrap()[0].message,
        "5"
    );
    let calls = methods(&server);
    assert!(matches!(
        &calls[4..],
        [
            Method::SubscribeTraffic(_),
            Method::PollEvents(_),
            Method::PollEvents(_),
            Method::SubscribeTraffic(_),
            Method::PollEvents(_),
            Method::SubscribeLogs(_),
            Method::PollEvents(_)
        ]
    ));
}

#[tokio::test(start_paused = true)]
async fn service_host_claims_before_acting_but_not_to_read() {
    let (host, server) = setup(std::iter::repeat_n(error("not_claimed"), 9).chain([
        error("service_restarting"),
        ok(),
        ok(),
    ]));
    let status = host.get_status().await.unwrap();
    assert_eq!(
        (status.state, status.mode, status.connection_count),
        (RunState::Stopped, Mode::Rule, 0)
    );
    assert!(!status.tun_enabled && !status.system_proxy_enabled);
    assert!(host.list_groups().await.unwrap().is_empty());
    assert!(host.poll_traffic().await.unwrap().is_empty());
    assert!(host.poll_connections().await.unwrap().is_empty());
    assert!(host.poll_logs(LogLevel::Info).await.unwrap().is_empty());
    host.stop().await.unwrap();
    host.close_connection("gone").await.unwrap();
    host.close_all_connections().await.unwrap();
    assert!(host.validate(&config()).await.unwrap().is_none());
    let calls = methods(&server);
    let [
        Method::Validate(first),
        Method::Claim(_),
        Method::Claim(_),
        Method::Validate(last),
    ] = &calls[8..]
    else {
        panic!("wrong claim sequence")
    };
    assert_eq!(first, last);
    let state = server.lock().unwrap();
    assert_eq!((state.seen[9].0, state.seen[10].0), (0, 1));
    assert_eq!(
        state.seen[8].1.timeout_ms - state.seen[11].1.timeout_ms,
        500
    );
}

#[tokio::test(start_paused = true)]
async fn background_updates_never_claim_an_owner() {
    let (host, server) = setup(std::iter::repeat_n(error("not_claimed"), 2));
    assert_eq!(
        host.get_info().await.err().unwrap().code,
        ErrorCode::NotClaimed
    );
    let method = Method::PollEvents(Default::default());
    assert!(request(method.clone()).encoded_len() < 64 * 1024);
    assert_eq!(
        host.read(method).await.unwrap_err().code,
        ErrorCode::NotClaimed
    );
    assert!(
        !methods(&server)
            .iter()
            .any(|call| matches!(call, Method::Claim(_)))
    );
}

#[tokio::test(start_paused = true)]
async fn service_host_leaves_another_users_tunnel_alone() {
    let (host, server) = setup([error("owned_by_other_user"), error("owned_by_other_user")]);
    assert_eq!(
        host.get_status().await.err().unwrap().code,
        ErrorCode::OwnedByOtherUser
    );
    assert_eq!(
        host.validate(&config()).await.err().unwrap().code,
        ErrorCode::OwnedByOtherUser
    );
    assert!(matches!(
        methods(&server).as_slice(),
        [Method::GetStatus(_), Method::Validate(_)]
    ));
}

struct Helper(bool);

#[async_trait::async_trait]
impl ElevatedHelper for Helper {
    async fn run(&self) -> Result<(), KernelError> {
        if self.0 {
            Ok(())
        } else {
            Err(KernelError {
                code: ErrorCode::Cancelled,
                message: String::new(),
                retryable: false,
            })
        }
    }
}

#[tokio::test(start_paused = true)]
async fn service_host_takes_over_through_the_helper() {
    let (host, server) = setup([error("owned_by_other_user"), ok(), ok()]);
    assert_eq!(
        host.validate(&config()).await.err().unwrap().code,
        ErrorCode::OwnedByOtherUser
    );
    assert_eq!(
        host.take_over(&Helper(false)).await.unwrap_err().code,
        ErrorCode::Cancelled
    );
    assert_eq!(server.lock().unwrap().seen.len(), 1);
    host.take_over(&Helper(true)).await.unwrap();
    assert!(host.validate(&config()).await.unwrap().is_none());
    let calls = methods(&server);
    let [
        Method::Validate(_),
        Method::Claim(claim),
        Method::Validate(_),
    ] = calls.as_slice()
    else {
        panic!("wrong takeover sequence")
    };
    assert!(!claim.take_over);
    assert_eq!(server.lock().unwrap().seen[1].0, 1);
}

#[tokio::test(start_paused = true)]
async fn service_host_gives_up_on_a_restart_that_does_not_end() {
    let (host, server) = setup(std::iter::repeat_n(error("service_restarting"), 40));
    let start = Instant::now();
    let failure = host.claim().await.unwrap_err();
    assert_eq!(failure.code, ErrorCode::Timeout);
    assert!(failure.retryable);
    assert_eq!(start.elapsed(), Duration::from_secs(20));
    assert_eq!(methods(&server).len(), 40);
}

#[tokio::test(start_paused = true)]
async fn service_host_forgets_a_client_whose_close_was_cut_short() {
    let (host, server) = setup([subscribed(1), traffic(1), subscribed(2), traffic(2)]);
    host.poll_traffic().await.unwrap();
    let closed = host.traffic.lock().await.as_ref().unwrap().closed.clone();
    host.close().await;
    assert!(*closed.borrow());
    host.close().await;
    assert_eq!(server.lock().unwrap().streams.len(), 1);
    assert_eq!(host.poll_traffic().await.unwrap()[0].down_bps, 2);
    assert_eq!(server.lock().unwrap().streams.len(), 2);
}

#[tokio::test(start_paused = true)]
async fn claim_error_at_deadline_keeps_timeout_and_ownership_distinct() {
    let deadline = Instant::now();
    for code in [
        ErrorCode::ServiceRestarting,
        ErrorCode::ConnectionClosed,
        ErrorCode::ServiceUnavailable,
        ErrorCode::OwnedByOtherUser,
    ] {
        let failure = retry_claim(
            KernelError {
                code: code.clone(),
                message: String::new(),
                retryable: false,
            },
            deadline,
        )
        .unwrap_err();
        if code == ErrorCode::OwnedByOtherUser {
            assert_eq!(failure.code, code);
        } else {
            assert_eq!(failure.code, ErrorCode::Timeout);
            assert!(failure.retryable);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn action_budget_caps_claim_and_retries_only_once() {
    let (host, server) = setup([error("not_claimed"), ok(), error("not_claimed")]);
    assert_eq!(
        host.set_mode(Mode::Direct).await.unwrap_err().code,
        ErrorCode::NotClaimed
    );
    assert_eq!(methods(&server).len(), 3);
    let (host, _) = setup(
        [error("not_claimed")]
            .into_iter()
            .chain(std::iter::repeat_n(error("service_unavailable"), 30)),
    );
    let start = Instant::now();
    assert_eq!(
        host.select_proxy("group", "proxy").await.unwrap_err().code,
        ErrorCode::Timeout
    );
    assert_eq!(start.elapsed(), Duration::from_secs(15));
}

#[tokio::test(start_paused = true)]
async fn capture_policy_and_composition_reports() {
    let (mut host, server) = setup([
        Reply::Composition(Default::default()),
        ok(),
        ok(),
        Reply::InspectSource(pb::InspectSourceResponse {
            group_count: 2,
            ..Default::default()
        }),
    ]);
    host.takeover = Takeover::None;
    let config = config();
    host.prepare_start(&config.options).await.unwrap();
    assert!(host.start(&config).await.unwrap().is_some());
    host.reload(&config).await.unwrap();
    host.set_system_proxy(true).await.unwrap();
    assert_eq!(
        host.inspect_source("a: 1", "filter")
            .await
            .unwrap()
            .group_count,
        2
    );
    assert!(config.options.tun_enabled);
    let calls = methods(&server);
    let [
        Method::Start(start),
        Method::Reload(reload),
        Method::SetSystemProxy(proxy),
        Method::InspectSource(inspect),
    ] = calls.as_slice()
    else {
        panic!("unexpected calls")
    };
    assert!(!start.options.as_ref().unwrap().tun_enabled);
    assert_eq!(reload.options, start.options);
    assert!(proxy.enabled);
    assert_eq!((&*inspect.yaml, &*inspect.info_filter), ("a: 1", "filter"));
}

#[derive(Default)]
struct Server {
    replies: VecDeque<Reply>,
    seen: Vec<(usize, pb::Request)>,
    streams: Vec<tokio::task::AbortHandle>,
}

struct Transport(Arc<StdMutex<Server>>);

#[async_trait::async_trait]
impl StreamTransport for Transport {
    async fn open(&self) -> Result<Box<dyn DuplexStream>, KernelError> {
        let (client, mut peer) = tokio::io::duplex(4096);
        let server = self.0.clone();
        let mut state = self.0.lock().unwrap();
        let session = state.streams.len();
        let task = tokio::spawn(async move {
            while let Ok(bytes) = frame::read_frame(&mut peer, Kind::Request).await {
                let request = pb::Request::decode(bytes.as_slice()).unwrap();
                let mut response = pb::Response {
                    protocol_version: request.protocol_version,
                    id: request.id,
                    ..Default::default()
                };
                {
                    let mut server = server.lock().unwrap();
                    server.seen.push((session, request));
                    response.result = server.replies.pop_front();
                }
                let bytes = frame::encode(Kind::Response, &response.encode_to_vec()).unwrap();
                if peer.write_all(&bytes).await.is_err() {
                    break;
                }
            }
        });
        state.streams.push(task.abort_handle());
        Ok(Box::new(client))
    }
}

fn setup(replies: impl IntoIterator<Item = Reply>) -> (ControlBackend, Arc<StdMutex<Server>>) {
    let server = Arc::new(StdMutex::new(Server {
        replies: replies.into_iter().collect(),
        ..Default::default()
    }));
    (
        ControlBackend::new(Arc::new(Transport(server.clone())), Takeover::Settings),
        server,
    )
}

fn methods(server: &StdMutex<Server>) -> Vec<Method> {
    let state = server.lock().unwrap();
    assert!(state.replies.is_empty());
    state
        .seen
        .iter()
        .map(|(_, request)| request.method.clone().unwrap())
        .collect()
}

fn ok() -> Reply {
    Reply::Empty(pb::Empty {})
}

#[tokio::test]
async fn exits_round_trip_through_control() {
    let account = pb::WarpAccount {
        device_id: "device".into(),
        token: "token".into(),
        private_key: "private".into(),
        protocol: pb::WarpProtocol::Wireguard as i32,
        ..Default::default()
    };
    let server = pb::VpnGateServer {
        host_name: "vpn1".into(),
        country: "JP".into(),
        openvpn: Some(pb::OpenVpnOptions {
            key: "key".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (backend, transport) = setup([
        Reply::RegisterWarp(pb::RegisterWarpResponse {
            account: Some(account.clone()),
        }),
        Reply::ListVpnGate(pb::ListVpnGateResponse {
            servers: vec![server.clone()],
        }),
    ]);
    let exits = backend.exits().unwrap();
    let old = WarpAccount::from(account.clone());
    let registered = exits
        .register_warp("Proxy", WarpProtocol::Wireguard, Some(&old))
        .await
        .unwrap();
    assert_eq!(pb::WarpAccount::from(&registered), account);
    let list = exits.list_vpn_gate("Auto").await.unwrap();
    assert_eq!(pb::VpnGateServer::from(&list[0]), server);
    assert!(
        matches!(methods(&transport).as_slice(), [Method::RegisterWarp(request), Method::ListVpnGate(list)] if request.via == "Proxy" && request.device_id == "device" && request.token == "token" && request.protocol == account.protocol && list.via == "Auto")
    );
}
fn error(code: &str) -> Reply {
    Reply::Error(pb::Error {
        code: code.into(),
        ..Default::default()
    })
}
fn subscribed(subscription_id: u64) -> Reply {
    Reply::Subscribe(pb::SubscribeResponse { subscription_id })
}
fn events(payloads: Vec<Payload>) -> Reply {
    Reply::PollEvents(pb::PollEventsResponse {
        events: payloads
            .into_iter()
            .map(|payload| pb::Event {
                payload: Some(payload),
            })
            .collect(),
        dropped: 0,
    })
}
fn traffic(rate: u64) -> Reply {
    events(vec![Payload::Traffic(pb::TrafficSample {
        up_bytes_per_second: 1,
        down_bytes_per_second: rate,
        ..Default::default()
    })])
}
fn config() -> TunnelConfig {
    TunnelConfig {
        source: ConfigSource::Yaml("proxies: []\n".into()),
        overrides: vec![
            "mode: global\n".into(),
            "prepend-rules: [MATCH,DIRECT]\n".into(),
        ],
        options: RunOptions {
            tun_enabled: true,
            system_proxy_enabled: false,
            mixed_port: 7735,
            allow_lan: false,
            tun_stack: TunStack::Mixed,
            platform: PlatformTunnelOptions {
                include_all_networks: true,
                per_app: None,
            },
        },
    }
}

#[tokio::test(start_paused = true)]
async fn service_host_get_info() {
    let (host, server) = setup([Reply::GetInfo(pb::GetInfoResponse {
        protocol_version: 1,
        service_version: "dev".into(),
        core_version: "unlinked".into(),
        state: pb::RunState::Stopped.into(),
        ownership: pb::Ownership::Available.into(),
    })]);
    let info = host.get_info().await.unwrap();
    assert_eq!(info.protocol_version, 1);
    assert_eq!(info.service_version, "dev");
    assert_eq!(info.core_version, "unlinked");
    assert_eq!(info.state, RunState::Stopped);
    assert_eq!(info.ownership, Ownership::Available);
    assert!(matches!(methods(&server).as_slice(), [Method::GetInfo(_)]));
}

#[tokio::test(start_paused = true)]
async fn service_host_maps_status_groups_and_traffic() {
    let group = pb::ProxyGroup {
        name: "节点选择".into(),
        r#type: "Selector".into(),
        now: "香港 01".into(),
        proxies: vec![
            pb::Proxy {
                name: "香港 01".into(),
                r#type: "VLESS".into(),
                delay_ms: Some(68),
                tcp_delay_ms: Some(0),
            },
            pb::Proxy {
                name: "X".into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let (host, server) = setup([
        Reply::GetStatus(pb::GetStatusResponse {
            state: pb::RunState::Running.into(),
            mode: pb::Mode::Global.into(),
            connection_count: 3,
            tun_enabled: true,
            recovery_state: pb::RecoveryState::WaitingNetwork.into(),
            ..Default::default()
        }),
        Reply::ListGroups(pb::ListGroupsResponse {
            groups: vec![group],
        }),
        ok(),
        ok(),
        subscribed(1),
        error("unknown_subscription"),
        subscribed(2),
        traffic(2),
    ]);
    let status = host.get_status().await.unwrap();
    assert_eq!(
        (
            status.state,
            status.mode,
            status.tun_enabled,
            status.connection_count
        ),
        (RunState::Running, Mode::Global, true, 3)
    );
    assert_eq!(status.recovery_state, RecoveryState::WaitingNetwork);
    assert!(status.recovery_error.is_empty());
    let groups = host.list_groups().await.unwrap();
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert!(group.selectable());
    assert_eq!(group.now, "香港 01");
    assert_eq!(
        group
            .proxies
            .iter()
            .map(|proxy| (proxy.delay_ms, proxy.tcp_delay_ms))
            .collect::<Vec<_>>(),
        [(Some(68), Some(0)), (None, None)]
    );
    host.health_check(&group.name, DelayTest::Http)
        .await
        .unwrap();
    host.health_check(&group.name, DelayTest::Tcp)
        .await
        .unwrap();
    let samples = host.poll_traffic().await.unwrap();
    assert_eq!((samples[0].up_bps, samples[0].down_bps), (1, 2));
    let calls = methods(&server);
    let [Method::HealthCheck(http), Method::HealthCheck(tcp)] = &calls[2..4] else {
        panic!("missing health checks")
    };
    assert_eq!(http.group, "节点选择");
    assert_eq!(tcp.group, http.group);
    assert_eq!(http.test(), pb::DelayTest::Unspecified);
    assert_eq!(tcp.test(), pb::DelayTest::Tcp);
    let [
        Method::SubscribeTraffic(_),
        Method::PollEvents(first),
        Method::SubscribeTraffic(_),
        Method::PollEvents(second),
    ] = &calls[4..]
    else {
        panic!("wrong resubscription sequence")
    };
    assert_eq!((first.subscription_id, second.subscription_id), (1, 2));
}

#[tokio::test(start_paused = true)]
async fn service_host_sends_the_config_with_validate_start_and_reload() {
    let (host, server) = setup([ok(), ok(), error("not_running")]);
    let config = config();
    host.validate(&config).await.unwrap();
    host.start(&config).await.unwrap();
    assert_eq!(
        host.reload(&config).await.err().unwrap().code,
        ErrorCode::NotRunning
    );
    let calls = methods(&server);
    let [
        Method::Validate(validate),
        Method::Start(start),
        Method::Reload(reload),
    ] = calls.as_slice()
    else {
        panic!("wrong config calls")
    };
    assert_eq!(
        validate.source,
        Some(pb::validate_request::Source::ConfigYaml(
            "proxies: []\n".into()
        ))
    );
    assert_eq!(
        start.source,
        Some(pb::start_request::Source::ConfigYaml(
            "proxies: []\n".into()
        ))
    );
    assert_eq!(
        reload.source,
        Some(pb::reload_request::Source::ConfigYaml(
            "proxies: []\n".into()
        ))
    );
    for overrides in [&validate.overrides, &start.overrides, &reload.overrides] {
        assert_eq!(overrides, &config.overrides);
    }
    assert_eq!(
        start.options,
        Some(pb::RunOptions {
            tun_enabled: true,
            mixed_port: 7735,
            tun_stack: pb::TunStack::Mixed.into(),
            ..Default::default()
        })
    );
    assert_eq!(reload.options, start.options);
}

#[tokio::test(start_paused = true)]
async fn service_host_shares_the_latest_connection_snapshot() {
    let flow = pb::Connection {
        id: "a".into(),
        chains: vec!["香港 01".into(), "节点选择".into()],
        rule: "DomainSuffix".into(),
        rule_payload: "github.com".into(),
        rule_entry_id: "dev".into(),
        destination: "140.82.112.3:443".into(),
        ..Default::default()
    };
    let blank = Payload::Connections(Default::default());
    let (host, server) = setup([
        subscribed(1),
        events(vec![blank.clone()]),
        events(vec![
            blank,
            Payload::Connections(pb::ConnectionSnapshot {
                connections: vec![flow],
            }),
        ]),
        events(vec![]),
        subscribed(1),
        events(vec![]),
    ]);
    assert!(host.poll_connections().await.unwrap().is_empty());
    let (first, second) = tokio::join!(host.poll_connections(), host.poll_connections());
    for snapshot in [first.unwrap(), second.unwrap()] {
        assert_eq!(snapshot.len(), 1);
        let flow = &snapshot[0];
        assert_eq!(flow.chains, ["节点选择", "香港 01"]);
        assert_eq!(flow.rule, "DomainSuffix,github.com");
        assert_eq!(flow.destination, "140.82.112.3:443");
        assert_eq!(flow.rule_entry_id, "dev");
    }
    host.close().await;
    assert!(host.poll_connections().await.unwrap().is_empty());
    assert!(matches!(
        methods(&server).as_slice(),
        [
            Method::SubscribeConnections(_),
            Method::PollEvents(_),
            Method::PollEvents(_),
            Method::PollEvents(_),
            Method::SubscribeConnections(_),
            Method::PollEvents(_)
        ]
    ));
}

#[tokio::test(start_paused = true)]
async fn service_host_closes_connections() {
    let (host, server) = setup([ok(), error("invalid_request"), error("not_running")]);
    host.close_connection("a").await.unwrap();
    host.close_connection("gone").await.unwrap();
    assert_eq!(
        host.close_all_connections().await.unwrap_err().code,
        ErrorCode::NotRunning
    );
    let calls = methods(&server);
    let [
        Method::CloseConnection(first),
        Method::CloseConnection(second),
        Method::CloseAllConnections(_),
    ] = calls.as_slice()
    else {
        panic!("wrong close sequence")
    };
    assert_eq!(first.id, "a");
    assert_eq!(second.id, "gone");
}

#[tokio::test(start_paused = true)]
async fn service_host_subscribes_to_logs_again_for_another_level() {
    let log = events(vec![Payload::Log(pb::LogEntry {
        level: pb::LogLevel::Warning.into(),
        message: "[TCP] dial".into(),
        time_unix_ms: 5,
    })]);
    let (host, server) = setup([
        subscribed(1),
        log.clone(),
        log.clone(),
        ok(),
        subscribed(2),
        log,
    ]);
    let entries = host.poll_logs(LogLevel::Info).await.unwrap();
    assert_eq!(
        (
            entries[0].level,
            entries[0].message.as_str(),
            entries[0].time_unix_ms
        ),
        (LogLevel::Warning, "[TCP] dial", 5)
    );
    host.poll_logs(LogLevel::Info).await.unwrap();
    host.poll_logs(LogLevel::Debug).await.unwrap();
    let calls = methods(&server);
    let [
        Method::SubscribeLogs(info),
        Method::PollEvents(_),
        Method::PollEvents(_),
        Method::Unsubscribe(old),
        Method::SubscribeLogs(debug),
        Method::PollEvents(_),
    ] = calls.as_slice()
    else {
        panic!("wrong log subscription sequence")
    };
    assert_eq!(info.level(), pb::LogLevel::Info);
    assert_eq!(debug.level(), pb::LogLevel::Debug);
    assert_eq!(old.subscription_id, 1);
}

#[tokio::test(start_paused = true)]
async fn service_host_reads_rules_matches_and_mesh_networks() {
    let (host, server) = setup([
        Reply::ListRules(pb::ListRulesResponse {
            rules: vec![pb::Rule {
                r#type: "DomainSuffix".into(),
                payload: "example.com".into(),
                proxy: "Media".into(),
                ..Default::default()
            }],
        }),
        error("not_claimed"),
        Reply::MatchRule(pb::MatchRuleResponse {
            matched: true,
            index: 3,
            rule: Some(pb::Rule {
                r#type: "Match".into(),
                proxy: "Proxy".into(),
                ..Default::default()
            }),
            chain: vec!["Tokyo".into(), "Proxy".into()],
            resolved_ip: String::new(),
        }),
        Reply::GetMeshStatus(pb::GetMeshStatusResponse {
            networks: vec![pb::MeshStatus {
                name: "home".into(),
                r#type: "Tailscale".into(),
                state: pb::MeshState::NeedsLogin.into(),
                login_url: "https://login.example/a".into(),
                ..Default::default()
            }],
        }),
        Reply::LoginMesh(pb::LoginMeshResponse {
            login_url: "https://login.example/b".into(),
        }),
    ]);
    let routing = host.routing().unwrap();
    let rules = routing.list_rules().await.unwrap();
    assert_eq!(
        (rules[0].payload.as_str(), rules[0].proxy.as_str()),
        ("example.com", "Media")
    );
    assert!(routing.list_rules().await.unwrap().is_empty());
    let found = routing
        .match_rule(&config(), "www.example.com", 443, "tcp")
        .await
        .unwrap();
    assert_eq!((found.matched, found.index), (true, 3));
    assert_eq!(found.chain, ["Proxy", "Tokyo"]);
    let mesh = host.mesh().unwrap();
    let networks = mesh.get_mesh_status().await.unwrap();
    assert_eq!(
        (networks[0].name.as_str(), networks[0].state),
        ("home", MeshState::NeedsLogin)
    );
    assert_eq!(
        mesh.login_mesh("home").await.unwrap(),
        "https://login.example/b"
    );
    let calls = methods(&server);
    let [
        Method::ListRules(_),
        Method::ListRules(_),
        Method::MatchRule(matched),
        Method::GetMeshStatus(_),
        Method::LoginMesh(login),
    ] = calls.as_slice()
    else {
        panic!("wrong routing sequence")
    };
    assert_eq!(
        (
            matched.host.as_str(),
            matched.port,
            matched.network.as_str()
        ),
        ("www.example.com", 443, "tcp")
    );
    assert_eq!(matched.overrides, config().overrides);
    assert_eq!(login.name, "home");
}
