use super::*;
use client::{
    Capabilities, Connection, DelayTest, ErrorCode, HostInfo, HostStatus, LogEntry, LogLevel, Mode,
    ProxyGroup, Takeover, TrafficSample,
};
use store::SettingsPatch;

const REFUSED: &str = "Your subscription has expired\n";

struct Host {
    kernel: Arc<FakeKernel>,
    config: SyncMutex<Option<TunnelConfig>>,
    development: bool,
    reject: SyncMutex<Option<ErrorCode>>,
    started: tokio::sync::Notify,
    maintenance: SyncMutex<Vec<Duration>>,
}

fn failure(code: ErrorCode) -> KernelError {
    KernelError {
        code,
        message: "host refused".into(),
        retryable: false,
    }
}

impl Host {
    fn attach(scene: &mut Scene, development: bool) -> Arc<Self> {
        let host = Arc::new(Self {
            kernel: scene.kernel.clone(),
            config: Default::default(),
            development,
            reject: Default::default(),
            started: Default::default(),
            maintenance: Default::default(),
        });
        scene.reopen_with(host.clone());
        host
    }
    fn config(&self) -> TunnelConfig {
        self.config.lock().unwrap().clone().unwrap()
    }
    fn check(&self, config: &TunnelConfig) -> Result<(), KernelError> {
        let options = &config.options;
        if let Some(code) = self.reject.lock().unwrap().take() {
            return Err(failure(code));
        }
        if self.development && (options.tun_enabled || options.system_proxy_enabled) {
            return Err(failure(ErrorCode::UnsupportedMethod));
        }
        if options.mixed_port == 1081 {
            return Err(failure(ErrorCode::InboundFailed));
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl KernelBackend for Host {
    async fn deactivate_extension(&self, limit: Duration) -> Result<(), KernelError> {
        self.maintenance.lock().unwrap().push(limit);
        Ok(())
    }
    async fn close(&self) {
        self.kernel.close().await;
    }
    fn capabilities(&self) -> Capabilities {
        self.kernel.capabilities()
    }
    fn core_available(&self) -> bool {
        self.kernel.core_available()
    }
    async fn get_info(&self) -> Result<HostInfo, KernelError> {
        self.kernel.get_info().await
    }
    async fn get_status(&self) -> Result<HostStatus, KernelError> {
        self.kernel.get_status().await
    }
    async fn prepare_start(&self, options: &RunOptions) -> Result<(), KernelError> {
        self.kernel.prepare_start(options).await
    }
    async fn validate(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.kernel.validate(config).await
    }
    async fn inspect_source(
        &self,
        yaml: &str,
        filter: &str,
    ) -> Result<SourceInspection, KernelError> {
        self.kernel.inspect_source(yaml, filter).await
    }
    async fn start(&self, config: &TunnelConfig) -> Result<Option<CompositionReport>, KernelError> {
        self.check(config)?;
        self.started.notify_one();
        tokio::task::yield_now().await;
        let report = self.kernel.start(config).await?;
        *self.config.lock().unwrap() = Some(config.clone());
        Ok(report)
    }
    async fn reload(
        &self,
        config: &TunnelConfig,
    ) -> Result<Option<CompositionReport>, KernelError> {
        self.check(config)?;
        let report = self.kernel.reload(config).await?;
        *self.config.lock().unwrap() = Some(config.clone());
        Ok(report)
    }
    async fn stop(&self) -> Result<(), KernelError> {
        self.kernel.stop().await
    }
    async fn set_system_proxy(&self, on: bool) -> Result<(), KernelError> {
        if self.development && on {
            return Err(failure(ErrorCode::UnsupportedMethod));
        }
        self.kernel.set_system_proxy(on).await
    }
    async fn set_mode(&self, mode: Mode) -> Result<(), KernelError> {
        self.kernel.set_mode(mode).await
    }
    async fn list_groups(&self) -> Result<Vec<ProxyGroup>, KernelError> {
        self.kernel.list_groups().await
    }
    async fn select_proxy(&self, group: &str, proxy: &str) -> Result<(), KernelError> {
        self.kernel.select_proxy(group, proxy).await
    }
    async fn health_check(&self, group: &str, test: DelayTest) -> Result<(), KernelError> {
        self.kernel.health_check(group, test).await
    }
    async fn poll_traffic(&self) -> Result<Vec<TrafficSample>, KernelError> {
        self.kernel.poll_traffic().await
    }
    async fn poll_connections(&self) -> Result<Vec<Connection>, KernelError> {
        self.kernel.poll_connections().await
    }
    async fn close_connection(&self, id: &str) -> Result<(), KernelError> {
        self.kernel.close_connection(id).await
    }
    async fn close_all_connections(&self) -> Result<(), KernelError> {
        self.kernel.close_all_connections().await
    }
    async fn poll_logs(&self, level: LogLevel) -> Result<Vec<LogEntry>, KernelError> {
        self.kernel.poll_logs(level).await
    }
}

async fn setup(body: &str, available: bool, development: bool) -> (Scene, Arc<Host>) {
    let mut scene = Scene::new(body, "en");
    scene.kernel.set_core_available(available);
    let host = Host::attach(&mut scene, development);
    scene.import().await;
    (scene, host)
}

async fn add(scene: &Scene, body: &str) {
    scene.fetch.response.lock().unwrap().as_mut().unwrap().body = body.as_bytes().to_vec();
    scene
        .library
        .profiles
        .import_url(request("https://other.example/b"))
        .await
        .unwrap();
}

#[tokio::test]
async fn an_import_without_a_core_is_stored_unread_and_read_at_connect() {
    let (mut scene, host) = setup(RULES, false, false).await;
    let before = scene.state();
    assert!(before.list.profiles[0].unread);
    assert_eq!(before.list.profiles[0].proxy_count, None);
    assert!(before.list.active.is_none() && before.routing.mode.is_none());
    assert!(scene.kernel.recorder().calls().is_empty());
    scene.library.tunnel.start().await.unwrap();
    assert_eq!(
        scene.kernel.recorder().calls(),
        ["prepare_start", "inspect_source", "validate", "start"]
    );
    assert!(
        matches!(host.config().source, ConfigSource::Composition(plan) if plan.sources[0].yaml == RULES)
    );
    scene.reopen();
    let state = scene.state();
    let profile = &state.list.profiles[0];
    assert!(!profile.unread);
    assert_eq!(profile.proxy_count, Some(1));
    assert_eq!(state.list.active.as_ref(), Some(&profile.id));
    assert_eq!(state.routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn a_profile_in_use_the_core_refuses_takes_the_tunnel_down() {
    let (scene, host) = setup(REFUSED, false, false).await;
    assert_eq!(
        scene.library.tunnel.start().await.unwrap_err().code,
        ProfileCode::InvalidConfig
    );
    assert!(!host.core_available());
    assert!(host.config.lock().unwrap().is_none());
    let list = scene.state().list;
    assert!(list.profiles[0].unread && list.update_failed.contains(&list.profiles[0].id));
}

#[tokio::test]
async fn another_refused_profile_is_marked_and_left_out() {
    let (scene, host) = setup(NODES, false, false).await;
    add(&scene, REFUSED).await;
    scene.library.tunnel.start().await.unwrap();
    let state = scene.state();
    assert_eq!(state.routing.mode.as_deref(), Some("plan"));
    let nodes = &state.list.profiles[0];
    let broken = &state.list.profiles[1];
    assert!(!nodes.unread && broken.unread);
    assert_eq!(nodes.proxy_count, Some(2));
    assert!(state.list.update_failed.contains(&broken.id));
    let ConfigSource::Composition(plan) = host.config().source else {
        panic!()
    };
    assert_eq!(plan.sources.len(), 1);
    assert_eq!(plan.sources[0].id, nodes.id.as_str());
}

#[tokio::test]
async fn without_a_core_changes_are_stored_and_start_checks_them() {
    let (scene, host) = setup(NODES, false, false).await;
    let tunnel = &scene.library.tunnel;
    tunnel.start().await.unwrap();
    tunnel.stop().await.unwrap();
    assert!(!scene.state().report.unwrap().nodes.is_empty());
    let routing = Routing(&scene.core().deps.db);
    let mut plan = routing.plans().unwrap().remove(0);
    plan.rules[0].enabled = false;
    routing.put_plan(&plan).unwrap();
    scene.core().state.send_modify(|state| state.report = None);
    let calls = scene.kernel.recorder().calls().len();
    tunnel.start().await.unwrap();
    assert_eq!(&scene.kernel.recorder().calls()[calls..], ["start"]);
    let ConfigSource::Composition(plan) = host.config().source else {
        panic!()
    };
    let json: serde_json::Value = serde_json::from_str(&plan.plan_json).unwrap();
    assert_eq!(json["rules"][0]["enabled"], false);
    assert!(scene.state().report.is_some());
}

#[tokio::test]
async fn after_a_restart_a_nodes_only_profile_never_takes_over_the_rules() {
    let (mut scene, host) = setup(RULES, true, false).await;
    add(&scene, NODES).await;
    scene.kernel.set_core_available(false);
    scene.reopen_with(host.clone());
    let mut state = scene.state();
    assert_eq!(state.list.profiles[0].has_rules, Some(true));
    assert_eq!(state.list.profiles[1].has_rules, Some(false));
    state.list.profiles.remove(0);
    state.list.active = None;
    state.routing.mode = Some("plan".into());
    scene.core().save(state).unwrap();
    scene.library.tunnel.start().await.unwrap();
    assert!(matches!(host.config().source, ConfigSource::Composition(_)));
    assert!(scene.state().list.active.is_none());
}

#[tokio::test]
async fn an_update_the_core_refuses_at_connect_falls_back() {
    let (mut scene, host) = setup(RULES, true, false).await;
    scene.kernel.set_core_available(false);
    scene.reopen_with(host.clone());
    let mut state = scene.state();
    let id = state.list.active.clone().unwrap();
    for text in [REFUSED, "Your subscription has expired\n# again\n"] {
        scene.core().store().write_config(&id, text, true).unwrap();
        state.list.profiles[0].unread = true;
        state.list.profiles[0].has_rules = None;
        scene.core().save(state.clone()).unwrap();
    }
    scene.library.tunnel.start().await.unwrap();
    assert!(
        matches!(host.config().source, ConfigSource::Composition(plan) if plan.sources[0].yaml == RULES)
    );
    let list = scene.state().list;
    assert!(!list.profiles[0].unread && list.update_failed.contains(&id));
    assert_eq!(list.profiles[0].has_rules, Some(true));
    assert_eq!(scene.core().store().read_config(&id).unwrap(), RULES);
}

#[tokio::test]
async fn start_tunnel_uses_the_active_profile() {
    let (scene, host) = setup(RULES, true, false).await;
    let tunnel = &scene.library.tunnel;
    tunnel.start().await.unwrap();
    assert_eq!(
        tunnel.start().await.unwrap_err().code,
        ProfileCode::AlreadyRunning
    );
    tunnel.stop().await.unwrap();
    scene
        .core()
        .deps
        .settings
        .update(SettingsPatch {
            tun: Some(false),
            mixed_port: Some(7897),
            allow_lan: Some(true),
            ..Default::default()
        })
        .unwrap();
    tunnel.start().await.unwrap();
    let config = host.config();
    assert!(
        matches!(config.source, ConfigSource::Composition(plan) if plan.sources[0].yaml == RULES)
    );
    let options = config.options;
    assert!(!options.tun_enabled && options.system_proxy_enabled && options.allow_lan);
    assert_eq!(
        (options.mixed_port, options.tun_stack),
        (7897, TunStack::Mips)
    );
    let empty = Scene::new(RULES, "en");
    assert_eq!(
        empty.library.tunnel.start().await.unwrap_err().code,
        ProfileCode::NoProfile
    );
}

#[tokio::test]
async fn ip_stack_follows_start_and_pending_settings() {
    let (scene, host) = setup(RULES, true, false).await;
    let tunnel = &scene.library.tunnel;
    tunnel.start().await.unwrap();
    let check = |version: &str| {
        let config = host.config();
        let patch: serde_yaml_ng::Value =
            serde_yaml_ng::from_str(config.overrides.last().unwrap()).unwrap();
        assert_eq!(patch["ipv6"].as_bool(), Some(true));
        assert_eq!(patch["dns"]["ipv6"].as_bool(), Some(version != "ipv4"));
        assert_eq!(patch["mseek-ip-version"], version);
        if version == "ipv4" {
            assert_eq!(patch["prepend-rules"][0], "IP-CIDR6,::/0,REJECT,no-resolve");
        } else {
            assert!(patch.get("prepend-rules").is_none());
        }
    };
    check("ipv4-prefer");
    for (document, expected) in [
        ("{}", "ipv4-prefer"),
        (r#"{"ipStack":"auto","ipv6":false}"#, "ipv4-prefer"),
        (r#"{"ipStack":"ipv4","ipv6":true}"#, "ipv4"),
        (r#"{"ipStack":"prefer-ipv6"}"#, "ipv6-prefer"),
        (r#"{"ipStack":"unknown","ipv6":false}"#, "ipv4"),
        (r#"{"ipv6":false}"#, "ipv4"),
        (r#"{"ipv6":true}"#, "ipv4-prefer"),
        (r#"{"ipv6":"true"}"#, "ipv4-prefer"),
        ("{", "ipv4-prefer"),
    ] {
        tunnel
            .apply_settings(&Settings {
                tunnel_settings: document.into(),
                ..Default::default()
            })
            .await
            .unwrap();
        check(expected);
    }
}

#[tokio::test]
async fn the_rule_tester_without_the_kernel_follows_the_ip_stack() {
    let (scene, _host) = setup(RULES, false, false).await;
    let tunnel = &scene.library.tunnel;
    let count = tunnel.rules().await.unwrap().len();
    let outcome = async |host: &str| {
        let found = tunnel.match_rule(host, 443, "tcp").await.unwrap();
        (
            found.matched,
            found.index,
            found.rule.map(|rule| rule.kind),
            found.chain,
        )
    };
    let domain = outcome("example.org").await;
    let ipv6 = outcome("2001:db8::1").await;
    assert_ne!(ipv6.3, ["REJECT"]);
    for (document, rejected) in [
        (r#"{"ipStack":"prefer-ipv6"}"#, false),
        (r#"{"ipStack":"ipv4"}"#, true),
        (r#"{"ipv6":false}"#, true),
        (r#"{"ipStack":"auto"}"#, false),
    ] {
        scene
            .core()
            .deps
            .settings
            .update(SettingsPatch {
                tunnel_settings: Some(document.into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(tunnel.rules().await.unwrap().len(), count, "{document}");
        assert_eq!(outcome("example.org").await, domain, "{document}");
        let found = outcome("2001:db8::1").await;
        if rejected {
            assert_eq!(found, (false, 0, None, vec!["REJECT".into()]), "{document}");
        } else {
            assert_eq!(found, ipv6, "{document}");
        }
    }
}

#[tokio::test]
async fn switches_reload_or_wait_for_the_next_start() {
    let (scene, host) = setup(RULES, true, false).await;
    let tunnel = &scene.library.tunnel;
    tunnel.start().await.unwrap();
    tunnel.set_tun(false).await.unwrap();
    assert_eq!(scene.reloads(), 1);
    assert!(!host.get_status().await.unwrap().tun_enabled);
    tunnel.set_system_proxy(false).await.unwrap();
    assert!(!host.get_status().await.unwrap().system_proxy_enabled);
    tunnel.set_system_proxy(true).await.unwrap();
    tunnel
        .apply_settings(&Settings {
            mixed_port: 1080,
            allow_lan: true,
            ..Default::default()
        })
        .await
        .unwrap();
    let options = host.config().options;
    assert!(!options.tun_enabled && options.system_proxy_enabled && options.allow_lan);
    assert_eq!(options.mixed_port, 1080);
    tunnel.stop().await.unwrap();
    tunnel.set_tun(true).await.unwrap();
    tunnel.set_system_proxy(false).await.unwrap();
    tunnel.apply_settings(&Settings::default()).await.unwrap();
    assert_eq!(scene.reloads(), 2);
    assert!(scene.kernel.recorder().calls().ends_with(&[
        "get_status".into(),
        "get_status".into(),
        "get_status".into()
    ]));
}

fn switches(scene: &Scene, tun: bool, proxy: bool) {
    scene
        .core()
        .deps
        .settings
        .update(SettingsPatch {
            tun: Some(tun),
            system_proxy: Some(proxy),
            ..Default::default()
        })
        .unwrap();
}

#[tokio::test]
async fn development_service_refuses_the_switches() {
    let (scene, _) = setup(RULES, true, true).await;
    for (tun, proxy, code) in [
        (true, false, ProfileCode::TunUnsupported),
        (false, true, ProfileCode::SystemProxyUnsupported),
        (true, true, ProfileCode::TunAndSystemProxyUnsupported),
    ] {
        switches(&scene, tun, proxy);
        assert_eq!(scene.library.tunnel.start().await.unwrap_err().code, code);
    }
}

#[tokio::test]
async fn connecting_takes_over_what_the_host_does() {
    for (policy, tun, expected) in [
        (Takeover::None, true, false),
        (Takeover::Tun, false, true),
        (Takeover::Tun, true, true),
    ] {
        let (scene, host) = setup(RULES, true, false).await;
        scene.kernel.set_takeover(policy);
        switches(&scene, tun, true);
        scene.library.tunnel.start().await.unwrap();
        scene
            .library
            .tunnel
            .apply_settings(&Settings {
                mixed_port: 1080,
                ..Default::default()
            })
            .await
            .unwrap();
        let options = host.config().options;
        assert_eq!(
            (
                options.tun_enabled,
                options.system_proxy_enabled,
                options.mixed_port
            ),
            (expected, false, 1080)
        );
    }
}

#[tokio::test]
async fn development_service_refuses_switching_on() {
    let (scene, _) = setup(RULES, true, true).await;
    switches(&scene, false, false);
    let tunnel = &scene.library.tunnel;
    tunnel.start().await.unwrap();
    assert_eq!(
        tunnel.set_tun(true).await.unwrap_err().code,
        ProfileCode::TunUnsupported
    );
    assert_eq!(
        tunnel.set_system_proxy(true).await.unwrap_err().code,
        ProfileCode::SystemProxyUnsupported
    );
    tunnel.set_system_proxy(false).await.unwrap();
    assert_eq!(
        tunnel
            .apply_settings(&Settings {
                mixed_port: 1081,
                ..Default::default()
            })
            .await
            .unwrap_err()
            .code,
        ProfileCode::InboundFailed
    );
}

async fn apply(scene: &Scene, port: u16, lan: bool) -> Result<(), ProfileError> {
    let settings = &scene.core().deps.settings;
    scene
        .library
        .tunnel
        .apply_settings(&Settings {
            mixed_port: port,
            allow_lan: lan,
            ..settings.current()
        })
        .await?;
    settings.update(SettingsPatch {
        mixed_port: Some(port),
        allow_lan: Some(lan),
        ..Default::default()
    })?;
    Ok(())
}

#[tokio::test]
async fn port_and_lan_reload_the_running_tunnel() {
    let (scene, host) = setup(RULES, true, false).await;
    scene.library.tunnel.start().await.unwrap();
    apply(&scene, 7897, false).await.unwrap();
    assert_eq!(scene.reloads(), 1);
    assert_eq!(host.config().options.mixed_port, 7897);
    apply(&scene, 7897, true).await.unwrap();
    let options = host.config().options;
    assert!(options.tun_enabled && options.system_proxy_enabled && options.allow_lan);
    assert_eq!(scene.core().deps.settings.current().mixed_port, 7897);
    assert_eq!(scene.reloads(), 2);
}

#[tokio::test]
async fn a_port_the_core_cannot_open_is_not_kept() {
    let (scene, host) = setup(RULES, true, false).await;
    scene.library.tunnel.start().await.unwrap();
    assert_eq!(
        apply(&scene, 1081, false).await.unwrap_err().code,
        ProfileCode::InboundFailed
    );
    assert_eq!(host.config().options.mixed_port, 7735);
    assert_eq!(scene.core().deps.settings.current().mixed_port, 7735);
}

#[tokio::test]
async fn failed_start_preserves_plan_across_restart() {
    let (mut scene, host) = setup(RULES, false, false).await;
    let mut state = scene.state();
    state.routing.mode = Some("plan".into());
    scene.core().save(state).unwrap();
    *host.reject.lock().unwrap() = Some(ErrorCode::ApplyFailed);
    assert_eq!(
        scene.library.tunnel.start().await.unwrap_err().code,
        ProfileCode::ApplyFailed
    );
    assert!(!host.core_available());
    scene.reopen_with(host.clone());
    assert!(!scene.state().list.profiles[0].unread);
    scene.library.tunnel.start().await.unwrap();
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
    assert!(
        matches!(host.config().source, ConfigSource::Composition(plan) if plan.sources[0].yaml == RULES)
    );
}

#[tokio::test]
async fn cancelling_a_prepared_start_stops_before_the_next_operation() {
    let (scene, host) = setup(RULES, false, false).await;
    tokio::select! {
        biased;
        () = host.started.notified() => (),
        result = scene.library.tunnel.start() => panic!("unexpected start: {result:?}"),
    }
    let _guard = scene.core().lock.lock().await;
    assert!(!host.core_available());
    assert_eq!(scene.kernel.recorder().calls().last().unwrap(), "stop");
}

#[tokio::test(start_paused = true)]
async fn extension_maintenance_includes_queue_time_and_retains_profiles() {
    let (scene, host) = setup(RULES, true, false).await;
    let tunnel = &scene.library.tunnel;
    tunnel.deactivate_extension().await.unwrap();
    let guard = scene.core().lock.lock().await;
    let (result, ()) = tokio::join!(tunnel.deactivate_extension(), async {
        tokio::time::advance(Duration::from_secs(50)).await;
        drop(guard);
    });
    result.unwrap();
    let _guard = scene.core().lock.lock().await;
    assert_eq!(
        tunnel.deactivate_extension().await.unwrap_err().code,
        ProfileCode::Timeout
    );
    assert_eq!(
        *host.maintenance.lock().unwrap(),
        [Duration::from_secs(60), Duration::from_secs(38)]
    );
    assert_eq!(scene.stored().profiles.len(), 1);
}

#[tokio::test]
async fn permanent_proxy_failure_notifies_observers() {
    let (scene, host) = setup(RULES, true, false).await;
    let tunnel = &scene.library.tunnel;
    let unavailable = tunnel.system_proxy_unavailable();
    assert!(!*unavailable.borrow());
    *host.reject.lock().unwrap() = Some(ErrorCode::SystemProxyUnavailable);
    assert_eq!(
        tunnel.start().await.unwrap_err().code,
        ProfileCode::SystemProxyUnavailable
    );
    assert!(*unavailable.borrow() && *tunnel.system_proxy_unavailable().borrow());
}
