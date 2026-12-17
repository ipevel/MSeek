use super::*;
use accounts::{Account, RemoteSubscription, SignInOptions, Site};
use std::sync::Mutex as SyncMutex;
use store::{
    EntityTag,
    secrets::{MemoryCredentials, Secret},
};
use subscription::{Download, Fetched};
use testkit::{FakeClock, FakeKernel, Op};

mod provider_library;
mod tunnel;
mod updates;

struct Offline;

#[async_trait::async_trait]
impl ProviderApi for Offline {
    async fn site(&self, _o: &Origin) -> Result<Site, ProviderError> {
        unreachable!()
    }
    async fn sign_in_options(&self, _o: &Origin) -> Result<SignInOptions, ProviderError> {
        unreachable!()
    }
    async fn sign_in_password(
        &self,
        _o: &Origin,
        _identifier: &str,
        _password: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        unreachable!()
    }
    async fn send_email_code(&self, _o: &Origin, _email: &str) -> Result<(), ProviderError> {
        unreachable!()
    }
    async fn sign_in_email_code(
        &self,
        _o: &Origin,
        _email: &str,
        _code: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        unreachable!()
    }
    async fn verify_totp(
        &self,
        _c: &TwoFactorChallenge,
        _code: &str,
    ) -> Result<Session, ProviderError> {
        unreachable!()
    }
    async fn account(&self, _o: &Origin, _token: &Secret) -> Result<Account, ProviderError> {
        unreachable!()
    }
    async fn sign_out(&self, _o: &Origin, _token: &Secret) -> Result<(), ProviderError> {
        unreachable!()
    }
    async fn subscriptions(
        &self,
        _o: &Origin,
        _token: &Secret,
    ) -> Result<Vec<RemoteSubscription>, ProviderError> {
        unreachable!()
    }
    async fn subscription(
        &self,
        _o: &Origin,
        _token: &Secret,
        _id: i64,
    ) -> Result<RemoteSubscription, ProviderError> {
        unreachable!()
    }
    async fn config(
        &self,
        _o: &Origin,
        _token: &Secret,
        _id: i64,
    ) -> Result<net::Response, ProviderError> {
        unreachable!()
    }
    async fn link(&self, _url: &Secret) -> Result<net::Response, ProviderError> {
        unreachable!()
    }
}

const RULES: &str = "proxies: [{name: Tokyo, type: ss}]\nrules: ['MATCH,DIRECT']\n";
const NODES: &str = "proxies:\n  - {name: 香港 01, type: ss}\n  - {name: 日本 01, type: ss}\n  - {name: 剩余流量, type: ss}\n";
const LINK: &str = "vless://12345678-1234-1234-1234-123456789abc@node.example:443#Tokyo";
const URL: &str = "https://sub.example.com/x";

struct Fetch {
    tags: SyncMutex<Vec<EntityTag>>,
    not_modified: SyncMutex<Option<subscription::NotModified>>,
    pause: SyncMutex<Option<Arc<updates::Gate>>>,
    response: SyncMutex<Result<Download, ProfileError>>,
    requests: SyncMutex<Vec<String>>,
}

#[async_trait::async_trait]
impl Fetcher for Fetch {
    async fn resource(
        &self,
        url: &Url,
        _limit: usize,
        _timeout: Duration,
    ) -> Result<Vec<u8>, ProfileError> {
        if url.path().ends_with("/template.yaml") {
            return Ok(include_bytes!("../../../../resources/routing/template.yaml").to_vec());
        }
        Ok(self.fetch(url).await?.body)
    }
    async fn fetch(&self, url: &Url) -> Result<Download, ProfileError> {
        self.requests.lock().unwrap().push(url.to_string());
        let response = self.response.lock().unwrap().clone();
        self.wait().await;
        response
    }
    async fn fetch_if_changed(&self, url: &Url, tag: &EntityTag) -> Result<Fetched, ProfileError> {
        self.tags.lock().unwrap().push(tag.clone());
        let metadata = self.not_modified.lock().unwrap().take();
        if let Some(metadata) = metadata {
            self.requests.lock().unwrap().push(url.to_string());
            self.wait().await;
            return Ok(Fetched::NotModified(metadata));
        }
        self.fetch(url).await.map(Fetched::Download)
    }
}

fn request(url: &str) -> UrlImport {
    UrlImport {
        url: url.into(),
        name: None,
        auto_update: None,
        hours: None,
    }
}

struct Scene {
    clock: Arc<FakeClock>,
    library: Library,
    kernel: Arc<FakeKernel>,
    fetch: Arc<Fetch>,
    dir: tempfile::TempDir,
}

impl Scene {
    fn new(body: &str, locale: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FakeClock::new(1800000000.0));
        let db = Arc::new(Database::open(dir.path(), clock.clone()).unwrap());
        let kernel = Arc::new(FakeKernel::new());
        let fetch = Arc::new(Fetch {
            tags: Default::default(),
            not_modified: Default::default(),
            pause: Default::default(),
            requests: Default::default(),
            response: SyncMutex::new(Ok(Download {
                body: body.as_bytes().to_vec(),
                usage: Some(Usage {
                    upload: 1,
                    download: 2,
                    total: 3,
                    expire: 4,
                }),
                filename: None,
                interval: None,
                title: String::new(),
                website: "https://example.com".into(),
                support: String::new(),
                etag: Some(EntityTag {
                    value: "v1".into(),
                    resource: URL.into(),
                }),
            })),
        });
        let library = Library::new(LibraryDeps {
            settings: SettingsStore::new(db.clone()).unwrap(),
            db,
            clock: clock.clone(),
            backend: kernel.clone(),
            fetcher: fetch.clone(),
            provider_api: Arc::new(Offline),
            credentials: Arc::new(MemoryCredentials::default()),
            plan_locale: Arc::new(move || locale),
        })
        .unwrap();
        Self {
            clock,
            library,
            kernel,
            fetch,
            dir,
        }
    }
    fn core(&self) -> &Core {
        &self.library.profiles.core
    }
    fn state(&self) -> LibraryState {
        self.library.state().borrow().clone()
    }
    fn stored(&self) -> ProfileList {
        self.core().store().load().unwrap()
    }
    async fn import(&self) -> ProfileId {
        self.library
            .profiles
            .import_url(request(URL))
            .await
            .unwrap()
            .profiles
            .last()
            .unwrap()
            .id
            .clone()
    }
    fn plan_config(&self) -> TunnelConfig {
        self.core().current_config(&self.state()).unwrap()
    }
    async fn start(&self) {
        let config = self.core().current_config(&self.state()).unwrap();
        assert!(matches!(&config.source, ConfigSource::Composition(_)));
        self.kernel.start(&config).await.unwrap();
    }
    fn reopen(&mut self) {
        self.reopen_with(self.kernel.clone());
    }
    fn reopen_with(&mut self, backend: Arc<dyn KernelBackend>) {
        let deps = &self.core().deps;
        self.library = Library::new(LibraryDeps {
            db: deps.db.clone(),
            settings: deps.settings.clone(),
            clock: deps.clock.clone(),
            backend,
            fetcher: self.fetch.clone(),
            provider_api: deps.provider_api.clone(),
            credentials: deps.credentials.clone(),
            plan_locale: deps.plan_locale.clone(),
        })
        .unwrap();
    }
    fn reloads(&self) -> usize {
        self.kernel
            .recorder()
            .calls()
            .iter()
            .filter(|call| *call == "reload")
            .count()
    }
}

#[tokio::test]
async fn import_url_validates_and_stores() {
    let scene = Scene::new(RULES, "zh");
    scene
        .fetch
        .response
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .filename = Some("机场".into());
    let mut watch = scene.library.state();
    let list = scene
        .library
        .profiles
        .import_url(request(&format!(" {URL} ")))
        .await
        .unwrap();
    assert!(watch.has_changed().unwrap());
    let state = watch.borrow_and_update().clone();
    assert_eq!(state.routing.profile_id, list.active);
    let stored = scene.stored();
    let profile = &stored.profiles[0];
    assert_eq!(stored.active.as_ref(), Some(&profile.id));
    assert_eq!(profile.name, "机场");
    assert!(matches!(&profile.kind, ProfileKind::Subscription { url } if url == URL));
    assert_eq!(profile.auto_update_hours, 12);
    assert_eq!(profile.usage.as_ref().unwrap().download, 2);
    assert_eq!(profile.website, "https://example.com");
    assert_eq!(profile.proxy_count, Some(1));
    assert_eq!(profile.updated_at, 1800000000.0);
    assert_eq!(
        scene.core().store().read_config(&profile.id).unwrap(),
        RULES
    );
    assert_eq!(
        scene
            .core()
            .store()
            .cached_etag(&profile.id, URL)
            .unwrap()
            .unwrap()
            .value,
        "v1"
    );
    assert_eq!(
        scene.kernel.recorder().calls(),
        ["inspect_source", "validate", "validate"]
    );
}

#[tokio::test]
async fn import_names_the_profile() {
    let scene = Scene::new(RULES, "zh");
    let active = scene.import().await;
    let profiles = &scene.library.profiles;
    let list = profiles
        .import_url(UrlImport {
            name: Some(" 我的订阅 ".into()),
            auto_update: Some(false),
            ..request(URL)
        })
        .await
        .unwrap();
    assert_eq!(list.active, Some(active));
    assert_eq!(list.profiles[1].name, "我的订阅");
    assert_eq!(list.profiles[1].auto_update_hours, -12);
    let list = profiles
        .import_url(request("https://b.example.com/s"))
        .await
        .unwrap();
    assert_eq!(list.profiles[2].name, "b.example.com");
}

#[tokio::test]
async fn rejected_config_is_not_stored() {
    let scene = Scene::new("vmess://not-a-clash-config", "zh");
    let error = scene
        .library
        .profiles
        .import_url(request(URL))
        .await
        .err()
        .unwrap();
    assert_eq!(error.code, ProfileCode::InvalidConfig);
    assert!(scene.stored().profiles.is_empty());
    assert!(scene.state().routing.mode.is_none());
}

#[tokio::test]
async fn download_failure_is_reported() {
    let scene = Scene::new(RULES, "zh");
    *scene.fetch.response.lock().unwrap() =
        Err(ProfileError::new(ProfileCode::HttpError, "HTTP 403"));
    for (url, code) in [
        (URL, "http_error"),
        ("ftp://sub.example.com/x", "invalid_url"),
    ] {
        assert_eq!(
            scene
                .library
                .profiles
                .import_url(request(url))
                .await
                .err()
                .unwrap()
                .code(),
            code
        );
    }
    assert_eq!(*scene.fetch.requests.lock().unwrap(), [URL]);
}

#[tokio::test]
async fn import_file() {
    let scene = Scene::new(RULES, "zh");
    let path = scene.dir.path().join("work.yaml");
    std::fs::write(&path, RULES).unwrap();
    let list = scene.library.profiles.import_file(&path).await.unwrap();
    let profile = &list.profiles[0];
    assert_eq!(profile.name, "work");
    assert!(matches!(&profile.kind, ProfileKind::File { path: Some(source) } if source == &path));
    assert_eq!(profile.proxy_count, Some(1));
    assert_eq!(
        scene.core().store().read_config(&profile.id).unwrap(),
        RULES
    );
}

#[tokio::test]
async fn node_import_refuses_partial_conversion_without_saving() {
    let scene = Scene::new(RULES, "zh");
    let error = scene
        .library
        .profiles
        .import_links(&format!("{LINK}\nunknown://bad"), "Nodes")
        .await
        .err()
        .unwrap();
    assert_eq!(error.code(), "invalid_node_links");
    assert!(scene.stored().profiles.is_empty());
}

#[tokio::test]
async fn node_import_without_core_stores_original_links_for_later_validation() {
    let scene = Scene::new(RULES, "zh");
    scene.kernel.set_core_available(false);
    scene
        .library
        .profiles
        .import_links(&format!("{LINK}\n{LINK}"), "Nodes")
        .await
        .unwrap();
    let profile = &scene.stored().profiles[0];
    assert!(profile.unread);
    assert!(matches!(profile.kind, ProfileKind::File { path: None }));
    assert_eq!(profile.has_rules, Some(false));
    assert_eq!(profile.proxy_count, None);
    assert_eq!(
        scene.core().store().read_config(&profile.id).unwrap(),
        format!("{LINK}\n")
    );
    assert!(scene.state().routing.mode.is_none());
    assert!(scene.kernel.recorder().calls().is_empty());
    scene.kernel.set_core_available(true);
    let text = scene.core().store().read_config(&profile.id).unwrap();
    let inspection = scene
        .core()
        .read(&scene.state().routing, profile, &text)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(inspection.node_count(), 1);
}

#[tokio::test]
async fn switching_while_running_reloads_and_keeps_tun() {
    let scene = Scene::new(RULES, "zh");
    scene.import().await;
    scene.start().await;
    scene
        .core()
        .deps
        .settings
        .update(store::SettingsPatch {
            tun: Some(false),
            system_proxy: Some(false),
            ..Default::default()
        })
        .unwrap();
    let next = scene.import().await;
    scene.library.profiles.activate(&next).await.unwrap();
    let status = scene.kernel.get_status().await.unwrap();
    assert!(status.tun_enabled && status.system_proxy_enabled);
    assert_eq!(status.state, RunState::Running);
    assert_eq!(scene.reloads(), 2);
    assert_eq!(scene.stored().active, Some(next));
}

#[tokio::test]
async fn switching_while_stopped_only_stores() {
    let scene = Scene::new(RULES, "zh");
    scene.import().await;
    let next = scene.import().await;
    scene.library.profiles.activate(&next).await.unwrap();
    assert_eq!(scene.reloads(), 0);
    assert_eq!(scene.kernel.recorder().calls().last().unwrap(), "validate");
    assert_eq!(scene.stored().active, Some(next));
}

#[tokio::test]
async fn rejected_switch_keeps_the_old_profile() {
    let scene = Scene::new(RULES, "zh");
    let old = scene.import().await;
    let next = scene.import().await;
    scene.start().await;
    scene
        .core()
        .store()
        .write_config(&next, "just text", false)
        .unwrap();
    assert!(scene.library.profiles.activate(&next).await.is_err());
    assert_eq!(scene.stored().active.as_ref(), Some(&old));
    assert_eq!(scene.state().list.active, Some(old));
}

#[tokio::test]
async fn activating_nodes_keeps_the_selected_plan() {
    let scene = Scene::new(RULES, "zh");
    let first = scene.import().await;
    let profiles = &scene.library.profiles;
    profiles.use_plan("subscription", &[]).await.unwrap();
    let selected = scene.state().routing.plan_id;
    scene.fetch.response.lock().unwrap().as_mut().unwrap().body = NODES.into();
    let next = scene.import().await;
    profiles.activate(&next).await.unwrap();
    assert_eq!(scene.state().routing.plan_id, selected);
    assert!(profiles.use_plan("subscription", &[]).await.is_err());
    profiles.activate(&first).await.unwrap();
    assert_eq!(scene.state().routing.plan_id, selected);
}

#[tokio::test]
async fn network_document_composes_with_vault_and_exit_results() {
    use client::MeshSettings;
    use serde_json::json;
    let scene = Scene::new(NODES, "en");
    scene.import().await;
    scene.kernel.start(&scene.plan_config()).await.unwrap();
    let deps = scene.library.dependencies();
    let document = json!({"future":true,"networks":[
        {"id":"home","name":"Home","kind":"tailscale","device":"mac","enabled":true,"via":"DIRECT","control":"https://example.org","tailscale":{"acceptRoutes":false,"alwaysDerp":true,"exitNode":"exit"}},
        {"id":"office","name":"Office","kind":"zerotier","enabled":true,"network":"0123456789abcdef","via":"🚀 Proxy"},
        {"id":"lab","name":"Lab","kind":"easytier","enabled":true,"network":"lab","peers":"tcp://a, tcp://b, "},
        {"id":"off","kind":"tailscale","enabled":false}],
        "warp":{"enabled":true,"via":"🚀 Proxy","protocol":"masque-h3"},
        "gate":{"enabled":true,"via":"♻️ Auto","assign":"rotate","countries":["JP","US"],"count":1}});
    deps.settings
        .update(store::SettingsPatch {
            network_settings: Some(document.to_string()),
            ..Default::default()
        })
        .unwrap();
    deps.credentials
        .write("settings.network.home.secret", "auth")
        .unwrap();
    deps.credentials
        .write("settings.network.lab.secret", "shared")
        .unwrap();
    let tunnel = &scene.library.tunnel;
    for reset in [false, false, true] {
        tunnel
            .register_warp("🚀 Proxy", "masque-h3", reset)
            .await
            .unwrap();
    }
    assert_eq!(
        scene
            .kernel
            .recorder()
            .calls()
            .iter()
            .filter(|call| *call == "register_warp")
            .count(),
        2
    );
    assert_eq!(
        tunnel
            .list_vpn_gate("♻️ Auto", &["JP".into()], 1)
            .await
            .unwrap(),
        vec![("vpn-JP".into(), "JP".into(), 42)]
    );
    let ConfigSource::Composition(config) = scene.plan_config().source else {
        panic!()
    };
    assert_eq!(config.mesh.len(), 3);
    assert!(config.mesh[0].via.is_empty());
    assert!(
        matches!(&config.mesh[0].settings, MeshSettings::Tailscale(settings) if settings.auth_key=="auth" && settings.hostname=="mac" && settings.always_derp && !settings.accept_routes && settings.low_power && settings.exit_node=="exit")
    );
    assert_eq!(config.mesh[1].via, "proxy");
    assert!(
        matches!(&config.mesh[1].settings, MeshSettings::ZeroTier(settings) if settings.network=="0123456789abcdef")
    );
    assert!(
        matches!(&config.mesh[2].settings, MeshSettings::EasyTier(settings) if settings.network_secret=="shared" && settings.peers==["tcp://a","tcp://b"])
    );
    let plan: serde_json::Value = serde_json::from_str(&config.plan_json).unwrap();
    assert_eq!(
        plan["egress"],
        json!({"warp":{"via":"proxy"},"vpngate":{"via":"auto","countries":["JP","US"],"count":1,"mode":"single"}})
    );
    assert_eq!(config.egress.warp.unwrap().private_key, "private");
    assert_eq!(config.egress.vpngate.len(), 1);
    assert_eq!(config.egress.vpngate[0].openvpn.key, "vpn-key");
    assert!(!deps.settings.current().network_settings.contains("private"));
}

#[tokio::test]
async fn a_first_import_with_nodes_only_routes_with_the_default_plan() {
    let scene = Scene::new(NODES, "zh");
    scene.import().await;
    let state = scene.state();
    assert_eq!(state.list.active.as_ref(), Some(&state.list.profiles[0].id));
    assert_eq!(state.list.profiles[0].proxy_count, Some(2));
    let routing = Routing(&scene.core().deps.db);
    assert_eq!(routing.state().unwrap().mode.as_deref(), Some("plan"));
    let plans = routing.plans().unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(state.routing.plan_id.as_ref(), Some(&plans[0].id));
    assert_eq!(plans[0].name, "日常");
    assert_eq!(plans[0].fallback, "🐟 Others");
    let config = scene.plan_config();
    scene.kernel.start(&config).await.unwrap();
    let ConfigSource::Composition(source) = config.source else {
        panic!()
    };
    assert_eq!(source.sources.len(), 1);
    assert_eq!(source.sources[0].yaml, NODES);
    assert_eq!(source.info_filter, INFO_PATTERN);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&source.plan_json).unwrap()["locale"],
        "zh"
    );
    let report = state.report.unwrap();
    assert_eq!(
        report
            .nodes
            .iter()
            .map(|node| node.original_name.as_str())
            .collect::<Vec<_>>(),
        ["香港 01", "日本 01"]
    );
    assert!(source.plan_json.contains("AdBlock"));
}

#[tokio::test]
async fn a_first_import_with_rules_still_uses_default() {
    let scene = Scene::new(RULES, "zh");
    let active = scene.import().await;
    scene.start().await;
    scene.fetch.response.lock().unwrap().as_mut().unwrap().body = NODES.into();
    scene.import().await;
    assert_eq!(scene.stored().active, Some(active));
    assert_eq!(scene.state().routing.plan_id.as_deref(), Some("default"));
    assert_eq!(Routing(&scene.core().deps.db).plans().unwrap().len(), 2);
    assert_eq!(scene.reloads(), 1);
}

#[tokio::test]
async fn nodes_are_counted_without_info_nodes_and_mesh_outbounds() {
    let scene = Scene::new(
        &format!("{NODES}  - {{name: Home, type: tailscale}}\n"),
        "zh",
    );
    scene.import().await;
    assert_eq!(scene.stored().profiles[0].proxy_count, Some(2));
    assert_eq!(scene.state().report.unwrap().nodes.len(), 2);
}

#[tokio::test]
async fn the_pool_follows_the_profiles() {
    let scene = Scene::new(NODES, "zh");
    let first = scene.import().await;
    let second = scene.import().await;
    scene.kernel.start(&scene.plan_config()).await.unwrap();
    let third = scene.import().await;
    scene
        .library
        .profiles
        .set_in_pool(&second, false)
        .await
        .unwrap();
    assert!(!scene.stored().profiles[1].in_pool);
    let report = scene.state().report.unwrap();
    assert_eq!(
        report
            .nodes
            .iter()
            .map(|node| node.source_id.as_str())
            .collect::<Vec<_>>(),
        [
            first.as_str(),
            first.as_str(),
            third.as_str(),
            third.as_str()
        ]
    );
    assert_eq!(scene.reloads(), 2);
}

#[tokio::test]
async fn legacy_profile_mode_extracts_missing_routing_once() {
    let mut scene = Scene::new(RULES, "zh");
    let first = scene.import().await;
    let store = Routing(&scene.core().deps.db);
    store
        .delete_plan(&scene.core().linked(&first).unwrap().unwrap().id)
        .unwrap();
    store
        .update_state(RoutingPatch {
            mode: Some(Some("profile".into())),
            plan_id: Some(None),
            ..Default::default()
        })
        .unwrap();
    scene.reopen();
    let list: serde_json::Value =
        serde_json::from_str(&scene.library.profiles.list_plans().await.unwrap()).unwrap();
    let plan = scene.core().linked(&first).unwrap().unwrap();
    assert_eq!(list["current"], plan.id);
    scene.reopen();
    assert_eq!(scene.state().routing.plan_id, Some(plan.id));
}

#[tokio::test]
async fn refused_pool_change_preserves_report_and_membership() {
    let scene = Scene::new(NODES, "zh");
    let id = scene.import().await;
    scene.kernel.fail_next(
        Op::Validate,
        KernelError {
            code: client::ErrorCode::Other("future_error".into()),
            message: String::new(),
            retryable: false,
        },
    );
    let error = scene
        .library
        .profiles
        .set_in_pool(&id, false)
        .await
        .err()
        .unwrap();
    assert_eq!(error.code(), "future_error");
    assert!(scene.stored().profiles[0].in_pool);
    assert!(scene.state().list.profiles[0].in_pool);
    assert_eq!(scene.state().report.unwrap().nodes.len(), 2);
}

#[tokio::test]
async fn explicit_intervals_override_download_suggestions() {
    let scene = Scene::new(RULES, "zh");
    {
        let mut response = scene.fetch.response.lock().unwrap();
        let download = response.as_mut().unwrap();
        download.interval = Some(6);
        download.filename = Some("filename".into());
        download.title = "title".into();
    }
    scene.import().await;
    let profiles = &scene.library.profiles;
    profiles
        .import_url(UrlImport {
            hours: Some(9),
            ..request(URL)
        })
        .await
        .unwrap();
    let error = profiles
        .import_url(UrlImport {
            hours: Some(0),
            ..request(URL)
        })
        .await
        .err()
        .unwrap();
    assert_eq!(error.code(), "invalid_update_interval");
    assert_eq!(scene.fetch.requests.lock().unwrap().len(), 2);
    let stored = scene.stored();
    assert_eq!(stored.profiles[0].name, "title");
    assert_eq!(stored.profiles[0].auto_update_hours, 6);
    assert_eq!(stored.profiles[1].auto_update_hours, 9);
}

#[tokio::test]
async fn the_plan_uses_the_ui_locale() {
    let scene = Scene::new(NODES, "en");
    scene.import().await;
    let ConfigSource::Composition(source) = scene.plan_config().source else {
        panic!()
    };
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&source.plan_json).unwrap()["locale"],
        "en"
    );
}

#[tokio::test]
async fn manual_nodes_validate_edit_and_remove() {
    let mut scene = Scene::new(NODES, "zh");
    let node =
        r#"{"name":"Tokyo","type":"trojan","server":"example.org","port":443,"password":"secret"}"#;
    let profiles = &scene.library.profiles;
    assert!(
        profiles
            .change_manual_node(None, Some(&node.replace("443", "0")))
            .await
            .is_err()
    );
    profiles.change_manual_node(None, Some(node)).await.unwrap();
    assert!(profiles.change_manual_node(None, Some(node)).await.is_err());
    profiles
        .change_manual_node(Some("Tokyo"), Some(&node.replace("Tokyo", "Paris")))
        .await
        .unwrap();
    scene.reopen();
    let profiles = &scene.library.profiles;
    let id = ProfileId::new("manual".into()).unwrap();
    let summary = profiles.nodes(&id).await.unwrap();
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].name, "Paris");
    assert_eq!(summary[0].protocol, "trojan");
    assert!(!summary[0].edited);
    assert_eq!(
        profiles
            .edit_node(&id, "Paris", &node.replace("Tokyo", "Paris"))
            .await
            .unwrap_err()
            .code,
        ProfileCode::InvalidConfig
    );
    profiles
        .change_manual_node(Some("Paris"), None)
        .await
        .unwrap();
    assert!(scene.stored().profiles.is_empty());
}

#[tokio::test]
async fn toggling_sources_retains_one_and_composes_in_order() {
    let scene = Scene::new(RULES, "zh");
    let first = scene.import().await;
    let second = scene.import().await;
    let profiles = &scene.library.profiles;
    profiles.set_enabled(&second, true).await.unwrap();
    let ConfigSource::Composition(source) = scene.plan_config().source else {
        panic!()
    };
    assert_eq!(source.sources.len(), 2);
    assert_eq!(source.sources[0].id, first.as_str());
    profiles.set_enabled(&first, false).await.unwrap();
    assert!(profiles.set_enabled(&second, false).await.is_err());
    assert_eq!(scene.stored().active, Some(second));
}

#[tokio::test]
async fn template_checks_verify_before_installing() {
    let mut manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../../resources/routing/version.json")).unwrap();
    let mut entry = manifest["template"].take();
    entry["path"] = serde_json::json!("template.yaml");
    entry["kind"] = serde_json::json!("template");
    let mut manifest = serde_json::json!({"version":1800000001,"generated":"2027-01-15T08:00:01Z","files":[entry]});
    let mut scene = Scene::new(&manifest.to_string(), "zh");
    let profiles = &scene.library.profiles;
    assert_eq!(
        profiles.check_template(false).await.unwrap(),
        "available: 1800000001"
    );
    assert_eq!(scene.fetch.requests.lock().unwrap().len(), 6);
    let original = profiles.get_plan("default").await.unwrap();
    let mut edited: serde_json::Value = serde_json::from_str(&original).unwrap();
    edited["rules"] = serde_json::json!([{"kind":"MATCH","target":"DIRECT"}]);
    profiles
        .update_plan("default", &edited.to_string())
        .await
        .unwrap();
    let custom = profiles.get_plan("default").await.unwrap();
    assert_eq!(
        profiles.check_template(true).await.unwrap(),
        "updated to 1800000001"
    );
    assert_eq!(profiles.check_template(true).await.unwrap(), "up to date");
    assert_eq!(profiles.get_plan("default").await.unwrap(), custom);
    profiles.restore_plan().await.unwrap();
    assert_eq!(profiles.get_plan("default").await.unwrap(), original);
    scene.reopen();
    let mut stale = manifest.clone();
    stale["version"] = serde_json::json!(1800000000);
    scene.fetch.response.lock().unwrap().as_mut().unwrap().body = stale.to_string().into_bytes();
    assert!(scene.library.profiles.check_template(true).await.is_err());
    manifest["files"][0]["size"] = serde_json::json!(0);
    let bad = Scene::new(&manifest.to_string(), "zh");
    assert!(bad.library.profiles.check_template(true).await.is_err());
}

#[tokio::test]
async fn edited_plan_routes_a_pool_and_restores() {
    let scene = Scene::new(RULES, "zh");
    let first = scene.import().await;
    let second = scene.import().await;
    scene.start().await;
    let profiles = &scene.library.profiles;
    let original = profiles.get_plan("default").await.unwrap();
    let id = profiles.create_plan("Home", "default").await.unwrap();
    let doc=serde_json::json!({"name":"Office","groups":[{"name":"Tokyo","type":"fallback","nodes":false,"options":["DIRECT"],"members":{"nodes":[{"source":first.as_str(),"name":"Tokyo"}]}}],"rules":[{"kind":"IP-CIDR","value":"192.168.0.0/16","noResolve":true,"target":"DIRECT"},{"kind":"MATCH","target":"Tokyo"}]}).to_string();
    profiles.update_plan(&id, &doc).await.unwrap();
    profiles
        .use_plan(&id, &[first.as_str().into(), second.as_str().into()])
        .await
        .unwrap();
    let ConfigSource::Composition(source) = scene.plan_config().source else {
        panic!()
    };
    assert_eq!(source.sources.len(), 2);
    let plan: serde_json::Value = serde_json::from_str(&source.plan_json).unwrap();
    assert_eq!(plan["fallback"], "Tokyo");
    assert_eq!(plan["rules"][0]["items"][0]["no_resolve"], true);
    assert_eq!(plan["groups"][0]["members"]["nodes"][0]["name"], "Tokyo");
    profiles.update_plan("default", &doc).await.unwrap();
    profiles.restore_plan().await.unwrap();
    assert_eq!(profiles.get_plan("default").await.unwrap(), original);
    profiles.use_plan("subscription", &[]).await.unwrap();
    assert!(matches!(
        scene.plan_config().source,
        ConfigSource::Composition(_)
    ));
    profiles.delete_plan(&id).await.unwrap();
    assert!(profiles.get_plan(&id).await.is_err());
}

#[tokio::test]
async fn saved_nodes_match_the_inspection_after_reopening_without_a_core() {
    let mut scene = Scene::new(
        &format!(
            "{NODES}  - {{name: Home, type: tailscale}}\n  - {{name: Mesh, type: zerotier}}\n  - {{name: VPN, type: easytier}}\n"
        ),
        "zh",
    );
    let id = scene.import().await;
    assert!(scene.state().inspections.contains_key(&id));
    let nodes = scene.library.profiles.nodes(&id).await.unwrap();
    assert_eq!(
        nodes.len() as u32,
        scene.stored().profiles[0].proxy_count.unwrap()
    );
    assert_eq!(
        nodes
            .iter()
            .map(|n| (n.name.as_str(), n.protocol.as_str(), n.region.as_str()))
            .collect::<Vec<_>>(),
        [("香港 01", "ss", "HK"), ("日本 01", "ss", "JP")]
    );
    scene.kernel.set_core_available(false);
    scene.reopen();
    assert!(scene.state().inspections.is_empty());
    assert_eq!(scene.library.profiles.nodes(&id).await.unwrap(), nodes);
}

#[tokio::test]
async fn node_reads_all_fields_and_reports_missing_names() {
    let scene = Scene::new(
        "defaults: &base {server: a.test, port: 8080}\nproxies: [{<<: *base, name: A, type: http, headers: {Host: b.test}, tls: true}]",
        "en",
    );
    let id = scene.import().await;
    let profiles = &scene.library.profiles;
    let value: serde_json::Value =
        serde_json::from_str(&profiles.node(&id, "A").await.unwrap()).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"name":"A","type":"http","server":"a.test","port":8080,"headers":{"Host":"b.test"},"tls":true})
    );
    let missing = ProfileId::new("absent".into()).unwrap();
    assert_eq!(
        profiles.nodes(&missing).await.unwrap_err().code,
        ProfileCode::UnknownProfile
    );
    assert_eq!(
        profiles.node(&missing, "A").await.unwrap_err().code,
        ProfileCode::UnknownProfile
    );
    assert_eq!(
        profiles.node(&id, "B").await.unwrap_err().code,
        ProfileCode::NodeNotEditable
    );
    assert_eq!(
        profiles.restore_node(&id, "B").await.unwrap_err().code,
        ProfileCode::NodeNotEditable
    );
}

#[tokio::test]
async fn blank_plan_keeps_only_the_catch_all_and_reachable_groups() {
    let scene = Scene::new(NODES, "en");
    let profiles = &scene.library.profiles;
    let id = profiles.create_plan("Empty", ":blank").await.unwrap();
    let copy = profiles.create_plan("Template", "").await.unwrap();
    let mut blank: serde_json::Value =
        serde_json::from_str(&profiles.get_plan(&id).await.unwrap()).unwrap();
    let template: serde_json::Value =
        serde_json::from_str(&profiles.get_plan(&copy).await.unwrap()).unwrap();
    let rules = template["rules"].as_array().unwrap();
    assert!(rules.len() > 1);
    assert_eq!(blank["rules"], serde_json::json!([rules.last().unwrap()]));
    assert_eq!(blank["rules"][0]["kind"], "MATCH");
    assert_eq!(
        blank["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["name"].as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from(["🚀 Proxy", "🎯 Domestic", "🐟 Others", "♻️ Auto"])
    );
    blank["rules"][0]["target"] = serde_json::json!("DIRECT");
    profiles.update_plan(&id, &blank.to_string()).await.unwrap();
    let updated: serde_json::Value =
        serde_json::from_str(&profiles.get_plan(&id).await.unwrap()).unwrap();
    assert_eq!(updated["rules"][0]["target"], "DIRECT");
}
