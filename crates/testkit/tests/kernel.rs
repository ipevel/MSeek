use client::*;
use serde_json::{Value, json};
use store::Clock;
use testkit::{FakeClock, FakeKernel, Op};

fn vectors(section: &str) -> Vec<Value> {
    let data: Value =
        serde_json::from_str(include_str!("../../../core/testdata/core-vectors.json")).unwrap();
    data[section].as_array().unwrap().clone()
}

fn config(source: ConfigSource) -> TunnelConfig {
    TunnelConfig {
        source,
        overrides: vec![],
        options: RunOptions {
            tun_enabled: false,
            system_proxy_enabled: true,
            mixed_port: 7890,
            allow_lan: false,
            tun_stack: TunStack::Profile,
            platform: PlatformTunnelOptions {
                include_all_networks: false,
                per_app: None,
            },
        },
    }
}

fn profile() -> TunnelConfig {
    config(ConfigSource::Yaml(
        "proxies: [{name: JP, type: ss}, {name: HK, type: trojan}]\n\
         proxy-groups: [{name: Pick, type: select, proxies: [HK, JP]}]\n\
         rules: ['MATCH,Pick']"
            .into(),
    ))
}

fn compose_input(value: &Value) -> Composition {
    Composition {
        plan_json: value["plan_json"].as_str().unwrap().into(),
        info_filter: value["info_filter"].as_str().unwrap_or_default().into(),
        sources: value["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|source| CompositionSource {
                id: source["id"].as_str().unwrap().into(),
                name: source["name"].as_str().unwrap().into(),
                yaml: source["yaml"].as_str().unwrap().into(),
            })
            .collect(),
        egress: Egress {
            warp: None,
            vpngate: vec![],
        },
        mesh: vec![],
    }
}

fn omit_defaults(mut value: Value) -> Value {
    value
        .as_object_mut()
        .unwrap()
        .retain(|_, field| field != "" && field != false && field != 0 && field != &json!([]));
    value
}

#[tokio::test]
async fn inspection() {
    let kernel = FakeKernel::new();
    let cases = vectors("inspect");
    assert!(!cases.is_empty());
    for case in cases {
        let answer = kernel
            .inspect_source(
                case["yaml"].as_str().unwrap(),
                case["info_filter"].as_str().unwrap(),
            )
            .await
            .unwrap();
        let nodes: Vec<_> = answer
            .nodes
            .iter()
            .map(|node| {
                omit_defaults(json!({
                    "name": node.name, "type": node.kind, "region": node.region,
                    "info": node.info, "mesh": node.mesh
                }))
            })
            .collect();
        let warnings: Vec<_> = answer
            .warnings
            .iter()
            .map(|warning| json!({"code":warning.code,"detail":warning.detail}))
            .collect();
        let actual = omit_defaults(json!({
            "nodes": nodes, "warnings": warnings, "has_rules": answer.has_rules,
            "group_count": answer.group_count, "rule_count": answer.rule_count
        }));
        assert_eq!(actual, case["inspection"], "{}", case["name"]);
    }
}

#[tokio::test]
async fn composition() {
    let kernel = FakeKernel::new();
    let mut checked = 0;
    for case in vectors("compose") {
        let input = &case["composition"];
        let plan: Value = serde_json::from_str(input["plan_json"].as_str().unwrap()).unwrap();
        if plan.get("egress").is_some()
            || input.get("mesh").is_some()
            || plan["groups"]
                .as_array()
                .is_some_and(|groups| groups.iter().any(|group| group["kind"] == "custom"))
        {
            continue;
        }
        checked += 1;
        let result = kernel
            .validate(&config(ConfigSource::Composition(Box::new(compose_input(
                input,
            )))))
            .await;
        if let Some(message) = case["error"].as_str() {
            let err = result.err().unwrap();
            assert_eq!(err.code, ErrorCode::InvalidConfig);
            assert_eq!(err.message, message);
            continue;
        }
        let report = result.unwrap().unwrap();
        assert!(report.mesh.is_empty());
        let groups: Vec<_> = report.groups.iter().map(|group| omit_defaults(json!({
            "id": group.id, "name": group.name, "region": group.region,
            "kind": format!("GROUP_KIND_{}",group.kind.to_uppercase()), "node_count": group.node_count
        }))).collect();
        let nodes: Vec<_> = report.nodes.iter().map(|node| json!({
            "name": node.name, "original_name": node.original_name, "source_id": node.source_id,
            "region": node.region, "type": node.kind
        })).collect();
        let rules: Vec<_> = report.rules.iter().map(|rule| omit_defaults(json!({
            "type": rule.kind, "payload": rule.payload, "proxy": rule.proxy, "entry_id": rule.entry_id
        }))).collect();
        let warnings: Vec<_> = report
            .warnings
            .iter()
            .map(|warning| {
                json!({
                    "entry_id": warning.entry_id, "reason": warning.reason, "target": warning.target
                })
            })
            .collect();
        assert_eq!(
            omit_defaults(json!({"groups":groups,"nodes":nodes,"rules":rules,"warnings":warnings})),
            case["report"],
            "{}",
            case["name"]
        );
    }
    assert!(checked >= 2);
}

#[tokio::test]
async fn pool_names_and_members() {
    let mut input = compose_input(&vectors("compose")[0]["composition"]);
    input.sources = (0..3)
        .map(|index| CompositionSource {
            id: index.to_string(),
            name: "Twin".into(),
            yaml: "proxies: [{name: JP, type: ss}, {name: 到期, type: ss}]".into(),
        })
        .collect();
    let kernel = FakeKernel::default();
    let report = kernel
        .start(&config(ConfigSource::Composition(Box::new(input))))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        report
            .nodes
            .iter()
            .map(|node| node.name.as_str())
            .collect::<Vec<_>>(),
        ["JP", "JP · Twin", "JP · Twin 2"]
    );
    let groups = kernel.list_groups().await.unwrap();
    assert_eq!(groups[2].proxies.len(), 3);
    kernel
        .select_proxy(&groups[0].name, &groups[2].name)
        .await
        .unwrap();
    assert!(kernel.select_proxy(&groups[1].name, "JP").await.is_err());
}

#[tokio::test]
async fn repair_precedes_overrides() {
    let kernel = FakeKernel::new();
    let mut input = config(ConfigSource::Yaml(
        "proxy-groups: [{name: Outer, proxies: [Inner]}, {name: Inner, proxies: [Missing]}]\n\
         rules: ['MATCH,Outer']"
            .into(),
    ));
    kernel.start(&input).await.unwrap();
    assert_eq!(kernel.list_groups().await.unwrap().len(), 1);
    input.overrides.push("append-rules: ['MATCH,Outer']".into());
    assert_eq!(
        kernel.validate(&input).await.err().unwrap().code,
        ErrorCode::InvalidConfig
    );
    for plan in ["{", r#"{"version":1,"rules":[{}]}"#] {
        let mut source = compose_input(&vectors("compose")[0]["composition"]);
        source.plan_json = plan.into();
        let result = kernel
            .validate(&config(ConfigSource::Composition(Box::new(source))))
            .await;
        assert_eq!(result.err().unwrap().code, ErrorCode::InvalidConfig);
    }
}

#[tokio::test]
async fn validation_and_atomic_reload() {
    let kernel = FakeKernel::new();
    let mut input = profile();
    assert_eq!(
        kernel.reload(&input).await.err().unwrap().code,
        ErrorCode::NotRunning
    );
    for bad in ["", "not a profile", "proxies: [", "proxies: wrong"] {
        assert_eq!(
            kernel
                .validate(&config(ConfigSource::Yaml(bad.into())))
                .await
                .err()
                .unwrap()
                .code,
            ErrorCode::InvalidConfig
        );
    }
    assert!(kernel.inspect_source("proxies: []", "[").await.is_err());
    kernel.start(&input).await.unwrap();
    assert_eq!(
        kernel.start(&input).await.err().unwrap().code,
        ErrorCode::AlreadyRunning
    );
    kernel.select_proxy("Pick", "JP").await.unwrap();
    assert!(kernel.select_proxy("Pick", "missing").await.is_err());
    input
        .overrides
        .push("prepend-rules: ['MATCH,Missing']".into());
    assert_eq!(
        kernel.reload(&input).await.err().unwrap().message,
        "rules[0] [MATCH,Missing] error: proxy [Missing] not found"
    );
    assert_eq!(kernel.list_groups().await.unwrap()[0].now, "JP");
    input
        .overrides
        .push("append-proxies: [{name: Missing, type: ss}]".into());
    kernel.reload(&input).await.unwrap();
    kernel.health_check("Pick", DelayTest::Tcp).await.unwrap();
    let groups = kernel.list_groups().await.unwrap();
    assert!(groups[0].proxies[0].tcp_delay_ms.is_some());
    assert!(groups[0].proxies[0].delay_ms.is_none());
    assert_eq!(groups.last().unwrap().name, "GLOBAL");
}

#[tokio::test]
async fn availability_and_capture_policy() {
    for (policy, tun, proxy) in [
        (Takeover::Settings, false, true),
        (Takeover::Tun, true, false),
        (Takeover::None, false, false),
    ] {
        let kernel = FakeKernel::new();
        let input = profile();
        kernel.set_takeover(policy);
        kernel.set_core_available(false);
        assert!(!kernel.core_available());
        assert_eq!(
            kernel.validate(&input).await.err().unwrap().code,
            ErrorCode::NotRunning
        );
        kernel.prepare_start(&input.options).await.unwrap();
        assert!(kernel.core_available());
        kernel.start(&input).await.unwrap();
        let status = kernel.get_status().await.unwrap();
        assert_eq!(
            (status.tun_enabled, status.system_proxy_enabled),
            (tun, proxy)
        );
        assert!(status.started_at_unix_ms > 0);
        kernel.stop().await.unwrap();
        assert!(!kernel.core_available());
        assert_eq!(kernel.get_status().await.unwrap().started_at_unix_ms, 0);
    }
}

#[tokio::test]
async fn scripted_errors_and_calls() {
    let kernel = FakeKernel::new();
    for (op, code) in [
        (Op::Start, ErrorCode::InboundFailed),
        (Op::GetInfo, ErrorCode::Timeout),
    ] {
        kernel.fail_next(
            op,
            KernelError {
                code,
                message: "script".into(),
                retryable: true,
            },
        );
    }
    assert!(kernel.start(&profile()).await.err().unwrap().retryable);
    assert_eq!(
        kernel.get_info().await.err().unwrap().code,
        ErrorCode::Timeout
    );
    assert_eq!(kernel.get_info().await.unwrap().state, RunState::Failed);
    kernel.close().await;
    assert_eq!(
        kernel.recorder().calls(),
        ["start", "get_info", "get_info", "close"]
    );
}

#[tokio::test]
async fn seeded_polling() {
    async fn trace(seed: u64) -> (u64, String, String) {
        let kernel = FakeKernel::seeded(seed);
        assert!(kernel.poll_traffic().await.unwrap().is_empty());
        kernel.start(&profile()).await.unwrap();
        let first = kernel.poll_traffic().await.unwrap().remove(0);
        let second = kernel.poll_traffic().await.unwrap().remove(0);
        assert_eq!(first.down_total + second.down_bps, second.down_total);
        let flows = kernel.poll_connections().await.unwrap();
        assert_eq!(
            flows.len(),
            kernel.get_status().await.unwrap().connection_count as usize
        );
        kernel.close_connection(&flows[0].id).await.unwrap();
        assert_eq!(
            kernel.poll_connections().await.unwrap().len(),
            flows.len() - 1
        );
        kernel.close_all_connections().await.unwrap();
        assert!(kernel.poll_connections().await.unwrap().is_empty());
        let logs = kernel.poll_logs(LogLevel::Debug).await.unwrap();
        assert!(kernel.poll_logs(LogLevel::Error).await.unwrap().is_empty());
        (
            first.up_bps,
            flows[0].host.clone(),
            logs.last().unwrap().message.clone(),
        )
    }
    assert_eq!(trace(0).await, trace(0).await);
    assert_ne!(trace(0).await, trace(1).await);
}

#[test]
fn clock_advances_without_sleeping() {
    let clock = FakeClock::new(100.0);
    clock.advance(0.5);
    assert_eq!(clock.now(), 100.5);
}
