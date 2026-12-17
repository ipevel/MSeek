use super::*;
use testkit::DevService;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const PROFILE: &str = "proxies:
  - {name: first, type: direct}
  - {name: second, type: direct}
proxy-groups:
  - {name: Route, type: select, proxies: [first, second, REJECT]}
rules: ['MATCH,Route']\n";

async fn listener() -> TcpListener {
    TcpListener::bind(("127.0.0.1", 0)).await.unwrap()
}

async fn subscription(yaml: String) -> String {
    let server = listener().await;
    let url = format!("http://{}/profile", server.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut stream, _) = server.accept().await.unwrap();
        let mut request = [0; 4096];
        assert!(stream.read(&mut request).await.unwrap() > 0);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/yaml\r\nSubscription-Userinfo: upload=23; download=42; total=1024\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{yaml}",
            yaml.len()
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    });
    url
}

async fn proxy(port: u16, target: &TcpListener) -> (TcpStream, TcpStream) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let address = target.local_addr().unwrap();
    stream
        .write_all(format!("CONNECT {address} HTTP/1.1\r\nHost: {address}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut response = Vec::new();
    while !response.ends_with(b"\r\n\r\n") {
        response.push(stream.read_u8().await.unwrap());
        assert!(response.len() < 4096);
    }
    assert!(response.starts_with(b"HTTP/1.1 200"));
    (stream, target.accept().await.unwrap().0)
}

async fn transfer(stream: &mut TcpStream, peer: &mut TcpStream) {
    let payload = vec![42; 32768];
    stream.write_all(&payload).await.unwrap();
    let mut bytes = vec![0; payload.len()];
    peer.read_exact(&mut bytes).await.unwrap();
    assert_eq!(bytes, payload);
}

fn profile(yaml: String, port: u16) -> TunnelConfig {
    TunnelConfig {
        source: client::ConfigSource::Yaml(yaml),
        overrides: vec![],
        options: RunOptions {
            tun_enabled: false,
            system_proxy_enabled: false,
            mixed_port: port,
            allow_lan: false,
            tun_stack: client::TunStack::Profile,
            platform: client::PlatformTunnelOptions {
                include_all_networks: false,
                per_app: None,
            },
        },
    }
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn development_mode_opens_the_mixed_port_only() {
    let service = DevService::start().await.unwrap();
    let backend = service.backend();
    assert_eq!(backend.get_info().await.unwrap().state, RunState::Stopped);
    let inspection = backend.inspect_source(PROFILE, "").await.unwrap();
    assert_eq!(inspection.nodes.len(), 2);
    assert!(inspection.has_rules);
    let extra = listener().await;
    let other = extra.local_addr().unwrap();
    let port = listener().await.local_addr().unwrap().port();
    let mut input = profile(
        format!(
            "external-controller: {other}\nallow-lan: true\ntun: {{enable: true, auto-route: true}}\n{PROFILE}"
        ),
        port,
    );
    input.options.tun_enabled = true;
    input.options.system_proxy_enabled = true;
    backend.validate(&input).await.unwrap();
    drop(extra);
    backend.start(&input).await.unwrap();
    let status = backend.get_status().await.unwrap();
    assert!(!status.tun_enabled && !status.system_proxy_enabled);
    assert!(TcpStream::connect(other).await.is_err());
    let target = listener().await;
    timeout(Duration::from_secs(5), proxy(port, &target))
        .await
        .unwrap();
    backend.stop().await.unwrap();
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn reloads_keep_connections() {
    let service = DevService::start().await.unwrap();
    let backend = service.backend();
    let port = listener().await.local_addr().unwrap().port();
    let mut input = profile(PROFILE.into(), port);
    backend.start(&input).await.unwrap();
    let target = listener().await;
    timeout(Duration::from_secs(10), async {
        let (mut stream, mut peer) = proxy(port, &target).await;
        transfer(&mut stream, &mut peer).await;
        input.options.mixed_port = listener().await.local_addr().unwrap().port();
        input.options.allow_lan = true;
        backend.reload(&input).await.unwrap();
        transfer(&mut peer, &mut stream).await;
        assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
        proxy(input.options.mixed_port, &target).await;
    })
    .await
    .unwrap();
    backend.stop().await.unwrap();
    assert!(
        TcpStream::connect(("127.0.0.1", input.options.mixed_port))
            .await
            .is_err()
    );
}

async fn select_route(service: &DevService, app: &App, node: &str) {
    let backend = service.backend();
    app.home
        .select_proxy("Route".into(), node.into())
        .await
        .unwrap();
    assert!(
        backend
            .list_groups()
            .await
            .unwrap()
            .iter()
            .any(|group| group.name == "Route" && group.now == node)
    );
}

async fn connected() -> (DevService, TempDir, Arc<App>, u16) {
    let service = DevService::start().await.unwrap();
    let dir = TempDir::new();
    let backend = service.backend();
    let mut options = config(&dir, backend.clone());
    options.platform = ClientPlatform::MacOs;
    options.launched_at_login = false;
    let app = App::open(options).unwrap();
    app.set_foreground(true);
    let port = listener().await.local_addr().unwrap().port();
    app.settings
        .update(SettingsPatch {
            mixed_port: Some(port),
            ..Default::default()
        })
        .await
        .unwrap();
    import(&app, PROFILE).await;
    app.shared
        ._library
        .profiles
        .use_plan("subscription", &[])
        .await
        .unwrap();
    app.tunnel.connect().await.unwrap();
    wait(&app, |state| state.phase == Phase::Connected).await;
    select_route(&service, &app, "first").await;
    (service, dir, app, port)
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn mixed_port_and_lan() {
    let (_service, _dir, app, port) = connected().await;
    let busy = listener().await;
    assert!(
        app.settings
            .update(SettingsPatch {
                mixed_port: Some(busy.local_addr().unwrap().port()),
                ..Default::default()
            })
            .await
            .is_err()
    );
    assert_eq!(app.shared._settings.current().mixed_port, port);
    let next = listener().await.local_addr().unwrap().port();
    app.settings
        .update(SettingsPatch {
            mixed_port: Some(next),
            allow_lan: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    let target = listener().await;
    for lan in [true, false] {
        assert_eq!(app.shared._settings.current().allow_lan, lan);
        timeout(Duration::from_secs(5), proxy(next, &target))
            .await
            .unwrap();
        if lan {
            app.settings
                .update(SettingsPatch {
                    allow_lan: Some(false),
                    ..Default::default()
                })
                .await
                .unwrap();
            app.tunnel.disconnect().await.unwrap();
            app.tunnel.connect().await.unwrap();
        }
    }
    app.tunnel.disconnect().await.unwrap();
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn mode_and_node_steer_traffic() {
    let (service, _dir, app, port) = connected().await;
    let backend = service.backend();
    let check = async |expected: &str| {
        let target = listener().await;
        let (mut stream, mut peer) = proxy(port, &target).await;
        transfer(&mut stream, &mut peer).await;
        app.activity
            .connections()
            .wait_for(|rows| {
                rows.iter()
                    .any(|row| row.chains.iter().any(|name| name == expected))
            })
            .await
            .unwrap();
    };
    timeout(Duration::from_secs(15), async {
        check("first").await;
        app.tunnel.set_mode(Mode::Direct).await.unwrap();
        assert_eq!(backend.get_status().await.unwrap().mode, Mode::Direct);
        check("DIRECT").await;
        app.tunnel.set_mode(Mode::Rule).await.unwrap();
        select_route(&service, &app, "second").await;
        check("second").await;
    })
    .await
    .unwrap();
    app.tunnel.disconnect().await.unwrap();
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn import_check_connect_and_proxy() {
    let (service, _dir, app, port) = connected().await;
    select_route(&service, &app, "second").await;
    timeout(Duration::from_secs(15), async {
        let mut flows = app.activity.connections();
        let target = listener().await;
        let (mut stream, mut peer) = proxy(port, &target).await;
        transfer(&mut stream, &mut peer).await;
        transfer(&mut peer, &mut stream).await;
        flows
            .wait_for(|rows| {
                rows.iter()
                    .any(|row| row.chains.iter().any(|name| name == "second"))
            })
            .await
            .unwrap();
        app.tunnel
            .state()
            .wait_for(|state| state.traffic.up_total > 0 && state.traffic.down_total > 0)
            .await
            .unwrap();
    })
    .await
    .unwrap();
    app.tunnel.disconnect().await.unwrap();
    wait(&app, |state| state.phase == Phase::Idle).await;
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn reconnect_and_service_restart() {
    let (mut service, _dir, app, port) = connected().await;
    app.tunnel.disconnect().await.unwrap();
    app.tunnel.connect().await.unwrap();
    service.stop();
    assert!(app.tunnel.refresh().await.is_err());
    service.restart().await.unwrap();
    app.tunnel.refresh().await.unwrap();
    wait(&app, |state| state.phase == Phase::Idle).await;
    app.tunnel.connect().await.unwrap();
    let target = listener().await;
    timeout(Duration::from_secs(5), proxy(port, &target))
        .await
        .unwrap();
    app.tunnel.disconnect().await.unwrap();
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn login_connection_with_real_core() {
    let (service, dir, app, _port) = connected().await;
    app.tunnel.disconnect().await.unwrap();
    app.quit(QuitReason::Shutdown).await;
    drop(app);
    let mut login = config(&dir, service.backend());
    login.login_item = Arc::new(Item(Some(true)));
    let app = App::open(login).unwrap();
    wait(&app, |state| state.phase == Phase::Connected).await;
    app.tunnel.disconnect().await.unwrap();
    app.quit(QuitReason::Shutdown).await;
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn simulated_host_judges_configs_as_the_core() {
    let service = DevService::start().await.unwrap();
    let backend = service.backend();
    let simulated = FakeKernel::new();
    for (yaml, patch) in [
        (PROFILE, ""),
        ("rules: ['MATCH,DIRECT']", ""),
        ("{}", ""),
        (PROFILE, "proxies: []"),
        ("rules: ['MATCH,NOWHERE']", ""),
        (
            "proxy-groups: [{name: G, type: select, proxies: [NOWHERE]}]\nrules: ['MATCH,G']",
            "",
        ),
        ("Your subscription has expired\nRenew it\n", ""),
        ("mode: rule", ""),
        ("rules: [\n", ""),
        ("proxies: []", "rules: ['MATCH,nowhere']"),
        (PROFILE, "prepend-rules: ['MATCH,REJECT']"),
    ] {
        let mut candidate = profile(yaml.into(), 7890);
        if !patch.is_empty() {
            candidate.overrides.push(patch.into());
        }
        let verdict = |error: KernelError| (error.code, error.message);
        assert_eq!(
            backend.validate(&candidate).await.err().map(verdict),
            simulated.validate(&candidate).await.err().map(verdict),
            "{yaml} {patch}"
        );
    }
}

async fn import(app: &App, yaml: &str) {
    app.profiles
        .import_url(subscription(yaml.into()).await, None, Some(false), None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn a_providers_mseek_template_reads_whole() {
    let service = DevService::start().await.unwrap();
    let dir = TempDir::new();
    let provider = testkit::FakeProvider::with_config(PROFILE).await.unwrap();
    provider.set_access("app");
    let options = config(&dir, service.backend());
    let fetcher = profiles::subscription::UrlFetcher::new(
        net::HttpClient::new(),
        product::config_user_agent(options.platform),
    );
    let shared = Shared::open_with(
        options,
        Arc::new(testkit::FakeClock::new(1_800_000_000.)),
        Arc::new(fetcher),
        None,
    )
    .unwrap();
    let app = App::from_shared(Arc::new(shared));
    let flow = app.accounts.sign_in_flow(None);
    flow.probe(provider.address()).await.unwrap();
    flow.sign_in_password("user@example.com".into(), "correct horse battery".into())
        .await
        .unwrap();
    let signed = flow.complete(false).await.unwrap();
    app.accounts.sync(signed.provider.id).await.unwrap();
    assert!(
        provider
            .requests()
            .iter()
            .any(|request| request.ends_with("/config"))
    );
    let snapshot = app.shared._library.state().borrow().clone();
    let row = snapshot
        .list
        .profiles
        .iter()
        .find(|row| matches!(row.kind, store::ProfileKind::Provider { remote_id: 7, .. }))
        .unwrap();
    assert_eq!(
        store::Profiles(&app.shared._library.dependencies().db)
            .read_config(&row.id)
            .unwrap(),
        PROFILE
    );
    let usage = row.usage.as_ref().unwrap();
    assert_eq!(
        (usage.upload, usage.download, usage.total, usage.expire),
        (1 << 30, 9 << 30, 100 << 30, 1_802_592_000)
    );
    assert_eq!(row.auto_update_hours, 24);
    assert_eq!(row.proxy_count, Some(2));
    assert!(!row.unread && row.has_rules == Some(true));
    let inspection = &snapshot.inspections[&row.id];
    assert_eq!((inspection.group_count, inspection.rule_count), (1, 1));
    assert!(inspection.warnings.is_empty());
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn plan_routes_a_nodes_only_subscription() {
    let service = DevService::start().await.unwrap();
    let dir = TempDir::new();
    let app = App::open(config(&dir, service.backend())).unwrap();
    let port = listener().await.local_addr().unwrap().port();
    app.settings
        .update(SettingsPatch {
            mixed_port: Some(port),
            ..Default::default()
        })
        .await
        .unwrap();
    import(&app, PROFILE.split_once("proxy-groups:").unwrap().0).await;
    let snapshot = app.shared._library.state().borrow().clone();
    assert_eq!(snapshot.routing.mode.as_deref(), Some("plan"));
    assert_eq!(snapshot.report.unwrap().nodes.len(), 2);
    app.tunnel.connect().await.unwrap();
    let target = listener().await;
    let (mut stream, mut peer) = timeout(Duration::from_secs(5), proxy(port, &target))
        .await
        .unwrap();
    timeout(Duration::from_secs(5), transfer(&mut stream, &mut peer))
        .await
        .unwrap();
    app.tunnel.disconnect().await.unwrap();
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn reimport_keeps_the_global_plan() {
    let service = DevService::start().await.unwrap();
    {
        let dir = TempDir::new();
        let app = App::open(config(&dir, service.backend())).unwrap();
        import(&app, PROFILE).await;
        let state = app.shared._library.state();
        let id = state.borrow().list.active.clone().unwrap();
        app.profiles.remove(id.as_str().into()).await.unwrap();
        drop(app);
        let app = App::open(config(&dir, service.backend())).unwrap();
        import(&app, PROFILE).await;
        let state = app.shared._library.state();
        assert_eq!(state.borrow().routing.mode.as_deref(), Some("plan"));
    }
}

#[tokio::test]
#[ignore = "starts the Go dev service; run with --ignored"]
async fn the_kernel_answers_the_rule_tester_and_lists_its_rules() {
    let (_service, _dir, app, _port) = connected().await;
    let library = app.binding_handles().1;
    let found = timeout(
        Duration::from_secs(10),
        library.tunnel.match_rule("www.example.com", 443, "tcp"),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(found.matched);
    assert_eq!(found.index, 0);
    assert_eq!(found.chain.first().map(String::as_str), Some("Route"));
    let rules = library.tunnel.rules().await.unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].proxy, "Route");
    assert!(library.tunnel.mesh_status().await.unwrap().is_empty());
    app.settings
        .update(SettingsPatch {
            tunnel_settings: Some(r#"{"ipStack":"ipv4"}"#.into()),
            ..Default::default()
        })
        .await
        .unwrap();
    let rules = library.tunnel.rules().await.unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].proxy, "Route");
    let found = library
        .tunnel
        .match_rule("www.example.com", 443, "tcp")
        .await
        .unwrap();
    assert_eq!((found.matched, found.index), (true, 0));
    let rejected = library
        .tunnel
        .match_rule("2001:db8::1", 443, "tcp")
        .await
        .unwrap();
    assert!(!rejected.matched);
    assert_eq!(rejected.chain, ["REJECT"]);
    app.tunnel.disconnect().await.unwrap();
    wait(&app, |state| state.phase == Phase::Idle).await;
    assert!(library.tunnel.rules().await.unwrap().is_empty());
    assert!(
        library
            .tunnel
            .match_rule("10.0.0.1", 80, "udp")
            .await
            .unwrap()
            .matched
    );
}
