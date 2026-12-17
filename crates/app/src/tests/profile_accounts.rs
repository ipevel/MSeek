use super::*;
use accounts::{self as api, Origin, ProviderError, RemoteSubscription, SignInOutcome};
use profiles::subscription::{self, Download, Fetched};
use std::sync::{Mutex, atomic::AtomicBool};
use store::secrets::Secret;
use tokio::sync::Notify;
use url::Url;

const NOW: f64 = 1_700_000_000.;
const ADDRESS: &str = "https://example.com";
const EMAIL: &str = "me@example.com";
const RULES: &str = "proxies: [{name: Tokyo, type: ss}]\nrules: ['MATCH,DIRECT']\n";

fn sub(id: i64) -> RemoteSubscription {
    let mut sub = RemoteSubscription::from_record(&serde_json::json!({
        "id":id,"plan_id":"plan","plan_name":format!("Plan {id}"),
        "status":if id==9 {"expired"} else {"active"},"usable":id!=9,
        "user_id":if id==11 {"other"} else {"user"},"access":"both","total":100
    }))
    .unwrap();
    sub.url = Some(Secret::new("https://example.com/private-config".into()));
    sub
}

fn session(origin: &Origin, email: &str) -> api::Session {
    api::Session {
        origin: origin.clone(),
        token: Secret::new(format!("private-session-{email}")),
        account: api::Account {
            id: if email == EMAIL { "user" } else { "other" }.into(),
            email: email.into(),
            name: String::new(),
            username: String::new(),
        },
    }
}

fn response() -> net::Response {
    net::Response {
        status: 200,
        headers: Default::default(),
        final_url: Url::parse(ADDRESS).unwrap(),
        body: RULES.into(),
        truncated: false,
    }
}

#[derive(Default)]
struct Offline {
    subs: Mutex<Vec<RemoteSubscription>>,
    fail: AtomicBool,
    revoked: AtomicBool,
    totp: AtomicBool,
    pause_password: AtomicBool,
    pause_complete: AtomicBool,
    entered: Notify,
    release: Notify,
    lists: AtomicUsize,
}

impl Offline {
    async fn pause(&self, flag: &AtomicBool) {
        if flag.swap(false, Ordering::SeqCst) {
            self.entered.notify_one();
            self.release.notified().await;
        }
    }

    async fn cancel(&self, flow: &SignInFlow) {
        self.entered.notified().await;
        flow.dispose();
        self.release.notify_one();
    }
}

#[async_trait::async_trait]
impl subscription::Fetcher for Offline {
    async fn fetch(&self, url: &Url) -> Result<Download, profiles::ProfileError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(profiles::ProfileError {
                code: profiles::ProfileCode::HttpError,
                message: String::new(),
            });
        }
        let mut data = response();
        if url.path() == "/nodes" {
            data.body="vless://7c8c8c0e-0000-4000-8000-000000000001@a.example:443#Tokyo%2001\ntg://proxy?server=203.0.113.1&port=443&secret=abc\ntrojan://secret@b.example:443#Singapore%2001\n".into();
        }
        let mut download = subscription::read_download(&data);
        download.usage = Some(store::Usage {
            upload: 1,
            download: 37,
            total: 200,
            expire: 1_800_000_000,
        });
        Ok(download)
    }
    async fn fetch_if_changed(
        &self,
        url: &Url,
        _tag: &store::EntityTag,
    ) -> Result<Fetched, profiles::ProfileError> {
        self.fetch(url).await.map(Fetched::Download)
    }
}

#[async_trait::async_trait]
impl api::ProviderApi for Offline {
    async fn site(&self, _origin: &Origin) -> Result<api::Site, ProviderError> {
        Ok(api::Site {
            name: "Provider".into(),
            currency: api::Currency {
                code: "USD".into(),
                symbol: "$".into(),
                digits: 2,
            },
            description: String::new(),
            default_locale: "en".into(),
        })
    }
    async fn sign_in_options(&self, _origin: &Origin) -> Result<api::SignInOptions, ProviderError> {
        Ok(api::SignInOptions {
            methods: vec!["email_password".into(), "email_otp".into()],
            captcha: vec![],
            code_length: 6,
        })
    }
    async fn sign_in_password(
        &self,
        origin: &Origin,
        email: &str,
        _password: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        self.pause(&self.pause_password).await;
        Ok(if self.totp.load(Ordering::SeqCst) {
            SignInOutcome::TwoFactor(api::TwoFactorChallenge {
                origin: origin.clone(),
                identifier: email.into(),
                methods: vec!["totp".into()],
                expires_at: NOW + 600.,
                cookies: vec![("challenge".into(), Secret::new("private-cookie".into()))],
            })
        } else {
            SignInOutcome::Session(session(origin, email))
        })
    }
    async fn send_email_code(&self, _origin: &Origin, _email: &str) -> Result<(), ProviderError> {
        Ok(())
    }
    async fn sign_in_email_code(
        &self,
        origin: &Origin,
        email: &str,
        _code: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        Ok(SignInOutcome::Session(session(origin, email)))
    }
    async fn verify_totp(
        &self,
        challenge: &api::TwoFactorChallenge,
        _code: &str,
    ) -> Result<api::Session, ProviderError> {
        assert_eq!(challenge.cookies[0].1.expose(), "private-cookie");
        Ok(session(&challenge.origin, &challenge.identifier))
    }
    async fn account(
        &self,
        origin: &Origin,
        _token: &Secret,
    ) -> Result<api::Account, ProviderError> {
        Ok(session(origin, EMAIL).account)
    }
    async fn sign_out(&self, _origin: &Origin, _token: &Secret) -> Result<(), ProviderError> {
        Ok(())
    }
    async fn subscriptions(
        &self,
        _origin: &Origin,
        token: &Secret,
    ) -> Result<Vec<RemoteSubscription>, ProviderError> {
        self.lists.fetch_add(1, Ordering::SeqCst);
        self.pause(&self.pause_complete).await;
        if self.revoked.load(Ordering::SeqCst) {
            return Err(ProviderError {
                code: api::ProviderCode::SignInRequired,
                message: String::new(),
                retry_after: None,
            });
        }
        Ok(if token.expose().ends_with(EMAIL) {
            self.subs.lock().unwrap().clone()
        } else {
            vec![sub(11)]
        })
    }
    async fn subscription(
        &self,
        _origin: &Origin,
        _token: &Secret,
        id: i64,
    ) -> Result<RemoteSubscription, ProviderError> {
        if id == 11 {
            return Ok(sub(11));
        }
        Ok(self
            .subs
            .lock()
            .unwrap()
            .iter()
            .find(|sub| sub.id == id)
            .unwrap()
            .clone())
    }
    async fn config(
        &self,
        _origin: &Origin,
        _token: &Secret,
        _id: i64,
    ) -> Result<net::Response, ProviderError> {
        Ok(response())
    }
    async fn link(&self, _url: &Secret) -> Result<net::Response, ProviderError> {
        Ok(response())
    }
}

struct Scene {
    app: Arc<App>,
    api: Arc<Offline>,
    kernel: Arc<FakeKernel>,
    clock: Arc<testkit::FakeClock>,
    dir: TempDir,
}

impl Scene {
    fn new() -> Self {
        let dir = TempDir::new();
        let api = Arc::new(Offline {
            subs: Mutex::new(vec![sub(7), sub(9)]),
            ..Default::default()
        });
        let kernel = Arc::new(FakeKernel::new());
        let clock = Arc::new(testkit::FakeClock::new(NOW));
        let shared = Shared::open_with(
            config(&dir, kernel.clone()),
            clock.clone(),
            api.clone(),
            Some(api.clone()),
        )
        .unwrap();
        Self {
            app: App::from_shared(Arc::new(shared)),
            api,
            kernel,
            clock,
            dir,
        }
    }
    fn profiles(&self) -> ProfilesView {
        self.app.profiles.view().borrow().clone()
    }
    fn account(&self) -> AccountRow {
        self.app.accounts.view().borrow().rows[0].clone()
    }
    async fn import(&self, name: &str) {
        self.app
            .profiles
            .import_url(format!("{ADDRESS}/{name}"), Some(name.into()), None, None)
            .await
            .unwrap();
    }
    async fn flow(&self) -> SignInFlow {
        let flow = self.app.accounts.sign_in_flow(Some(ADDRESS.into()));
        flow.probe(String::new()).await.unwrap();
        flow
    }
    async fn signed(&self) -> SignedIn {
        let flow = self.flow().await;
        assert_eq!(password(&flow).await.unwrap().kind, StepKind::Confirm);
        flow.complete(false).await.unwrap()
    }
}

async fn password(flow: &SignInFlow) -> Result<Step, AppError> {
    flow.sign_in_password(EMAIL.into(), "pw".into()).await
}

#[tokio::test]
async fn profiles_page_lists_the_samples() {
    let scene = Scene::new();
    scene.import("示例订阅 A").await;
    scene.import("示例订阅 B").await;
    let path = scene.dir.file("config.yaml", RULES);
    scene
        .app
        .profiles
        .import_file(path.display().to_string())
        .await
        .unwrap();
    let rows = scene.profiles().rows;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].name, "示例订阅 A");
    assert!(rows[0].active && !rows[1].active && !rows[2].active);
    assert_eq!(rows[0].usage.as_ref().unwrap().total, 200);
    assert_eq!(rows[2].kind, ProfileKind::File);
    assert!(rows[2].usage.is_none());
}

#[tokio::test]
async fn switching_profiles_reloads_the_tunnel() {
    let scene = Scene::new();
    scene.import("first").await;
    scene.import("second").await;
    scene.app.shared._library.tunnel.start().await.unwrap();
    let id = scene.profiles().rows[1].id.clone();
    scene.app.profiles.activate(id.clone()).await.unwrap();
    assert_eq!(scene.profiles().active, Some(id.clone()));
    assert_eq!(
        scene
            .kernel
            .recorder()
            .calls()
            .iter()
            .filter(|call| *call == "reload")
            .count(),
        1
    );
    scene.clock.advance(60.);
    scene.app.profiles.update(id).await.unwrap();
    assert_eq!(scene.profiles().rows[1].updated_at, NOW + 60.);
}

#[tokio::test]
async fn importing_from_a_link() {
    let scene = Scene::new();
    scene.import("first").await;
    let mut view = scene.app.profiles.view();
    scene
        .app
        .profiles
        .import_url(
            format!("{ADDRESS}/sub"),
            Some("新订阅".into()),
            Some(true),
            None,
        )
        .await
        .unwrap();
    view.changed().await.unwrap();
    let row = view.borrow().rows[1].clone();
    assert_eq!(row.name, "新订阅");
    assert!(row.auto_update && !row.active);
    assert_eq!(row.hours, 12.);
    scene
        .app
        .profiles
        .set_auto_update(row.id.clone(), false)
        .await
        .unwrap();
    assert!(!scene.profiles().rows[1].auto_update);
    scene
        .app
        .profiles
        .edit(
            row.id,
            ProfileEdit {
                name: Some("Renamed".into()),
                hours: Some(6.),
                auto_update: Some(true),
                url: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(scene.profiles().rows[1].hours, 6.);
}

#[tokio::test]
async fn a_subscription_imports_what_the_core_reads() {
    let scene = Scene::new();
    scene.import("nodes").await;
    let row = &scene.profiles().rows[0];
    assert_eq!(row.proxy_count, Some(2));
    assert_eq!(row.nodes_left_out, 1);
}

#[tokio::test]
async fn import_failures() {
    let scene = Scene::new();
    let profiles = &scene.app.profiles;
    assert_eq!(
        profiles
            .import_url("not a link".into(), None, None, None)
            .await
            .unwrap_err()
            .code,
        "invalid_url"
    );
    let path = scene.dir.file("bad.yaml", "mode: rule\n");
    assert!(
        profiles
            .import_file(path.display().to_string())
            .await
            .is_err()
    );
    assert!(
        profiles
            .import_url(ADDRESS.into(), None, None, Some(f64::NAN))
            .await
            .is_err()
    );
    assert!(scene.profiles().rows.is_empty());
}

#[tokio::test]
async fn removing_the_profile_in_use() {
    let scene = Scene::new();
    scene.import("first").await;
    scene.import("second").await;
    scene.import("third").await;
    scene.app.shared._library.tunnel.start().await.unwrap();
    let id = scene.profiles().active.unwrap();
    let removal = scene.app.profiles.removal(id.clone()).await.unwrap();
    assert!(removal.active);
    let successor = removal.successor.unwrap();
    assert_eq!(successor.name, "second");
    scene.app.profiles.remove(id).await.unwrap();
    assert_eq!(scene.profiles().active, Some(successor.id));
    assert_eq!(scene.profiles().rows.len(), 2);
    assert!(scene.kernel.recorder().calls().contains(&"reload".into()));
}

#[tokio::test]
async fn a_failed_update_is_a_warning_of_its_own() {
    let scene = Scene::new();
    scene.import("first").await;
    let id = scene.profiles().active.unwrap();
    scene.api.fail.store(true, Ordering::SeqCst);
    assert!(scene.app.profiles.update(id.clone()).await.is_err());
    assert!(scene.profiles().rows[0].update_failed);
    assert_eq!(scene.profiles().rows[0].updated_at, NOW);
    scene.api.fail.store(false, Ordering::SeqCst);
    scene.app.profiles.update(id).await.unwrap();
    assert!(!scene.profiles().rows[0].update_failed);
}

#[tokio::test]
async fn billing_says_one_status() {
    let scene = Scene::new();
    scene.signed().await;
    let mut state = scene.app.shared._library.state().borrow().clone();
    for (status, usable, expiry, start, used, expected) in [
        ("active", true, None, 0., 0, ""),
        ("active", true, Some(NOW + 216000.), 0., 92, "expiring"),
        ("active", true, Some(NOW + 18000.), 0., 0, "expiring"),
        ("active", true, Some(NOW + 60.), 0., 0, "expiring"),
        ("active", true, None, 0., 92, "traffic_low"),
        ("expired", false, None, 0., 0, "expired"),
        ("active", false, Some(NOW - 86400.), 0., 0, "expired"),
        ("active", false, None, 0., 100, "traffic_used_up"),
        ("active", false, None, NOW + 86400., 0, "not_started"),
        ("disabled", true, None, 0., 0, "disabled"),
        ("active", false, None, 0., 0, "unusable"),
    ] {
        let billing = &mut state.accounts[0].subscriptions[0];
        billing.status = status.into();
        billing.usable = usable;
        billing.expire_at = expiry;
        billing.start_at = start;
        billing.download = used;
        assert_eq!(ProfilesView::read(&state, NOW).rows[0].status, expected);
    }
}

#[tokio::test]
async fn the_account_comes_before_its_subscriptions() {
    use api::ProviderState::*;
    let scene = Scene::new();
    scene.signed().await;
    let mut state = scene.app.shared._library.state().borrow().clone();
    for (account, notice, expected) in [
        (SignInRequired, "", "provider_sign_in_required"),
        (AccountDisabled, "", "provider_account_disabled"),
        (
            SignInRequired,
            "provider_subscription_expired",
            "provider_sign_in_required",
        ),
        (
            SignedIn,
            "provider_subscription_missing",
            "provider_subscription_missing",
        ),
        (
            SignedIn,
            "provider_link_unavailable",
            "provider_link_unavailable",
        ),
        (
            SignedIn,
            "provider_subscription_expired",
            "provider_subscription_expired",
        ),
        (
            SignedIn,
            "provider_subscription_disabled",
            "provider_subscription_disabled",
        ),
        (
            SignedIn,
            "provider_subscription_unusable",
            "provider_subscription_unusable",
        ),
        (CredentialsUnavailable, "", ""),
    ] {
        state.accounts[0].state = account;
        state.accounts[0].notices.clear();
        if !notice.is_empty() {
            state.accounts[0].notices.insert(7, notice.into());
        }
        assert_eq!(ProfilesView::read(&state, NOW).rows[0].status, expected);
    }
}

fn expire(scene: &Scene) {
    let mut subs = scene.api.subs.lock().unwrap();
    subs[0].status = "expired".into();
    subs[0].usable = false;
    subs[0].expire_at = Some(NOW - 86400.);
}

#[tokio::test]
async fn a_status_takes_the_place_of_a_failed_update() {
    let scene = Scene::new();
    let id = scene.signed().await.profiles.active.unwrap();
    expire(&scene);
    let _ = scene.app.profiles.update(id).await;
    let row = &scene.profiles().rows[0];
    assert_eq!(row.status, "expired");
    assert!(!row.update_failed);
    assert_eq!(row.updated_at, NOW);
}

#[tokio::test]
async fn signing_in_again_is_offered_once_the_session_ends() {
    let scene = Scene::new();
    let id = scene.signed().await.provider.id;
    scene.api.revoked.store(true, Ordering::SeqCst);
    assert!(scene.app.accounts.sync(id.clone()).await.is_err());
    assert_eq!(scene.account().state, ProviderState::SignInRequired);
    assert_eq!(scene.profiles().rows[0].status, "provider_sign_in_required");
    let flow = scene
        .app
        .accounts
        .sign_in_flow(Some(scene.account().origin));
    assert_eq!(
        flow.probe(String::new()).await.unwrap().provider_id,
        Some(id)
    );
}

#[tokio::test]
async fn only_a_subscription_the_account_lost_can_be_deleted() {
    let scene = Scene::new();
    let signed = scene.signed().await;
    assert_eq!(
        scene
            .app
            .profiles
            .remove(signed.profiles.rows[0].id.clone())
            .await
            .unwrap_err()
            .code,
        "account_profile"
    );
    scene.api.subs.lock().unwrap().pop();
    scene.app.accounts.sync(signed.provider.id).await.unwrap();
    let lost = &scene.profiles().rows[1];
    assert_eq!(lost.status, "provider_subscription_missing");
    scene.app.profiles.remove(lost.id.clone()).await.unwrap();
    assert_eq!(scene.profiles().rows.len(), 1);
}

#[tokio::test]
async fn signing_out_names_what_goes_and_who_takes_over() {
    let scene = Scene::new();
    scene.import("first").await;
    let signed = scene.signed().await;
    assert_eq!(signed.provider.active, None);
    let id = signed.provider.id;
    let accounts = &scene.app.accounts;
    accounts.r#use(id.clone(), 7).await.unwrap();
    let removal = accounts.sign_out_removal(id.clone()).await.unwrap();
    assert!(removal.active);
    assert_eq!(removal.profiles.len(), 2);
    assert_eq!(removal.successor.unwrap().name, "first");
    accounts.sign_out(id).await.unwrap();
    assert_eq!(scene.profiles().active, signed.profiles.active);
    assert!(accounts.view().borrow().rows.is_empty());
}

#[tokio::test]
async fn the_overview_tells_how_the_subscription_in_use_runs_out() {
    let scene = Scene::new();
    let id = scene.signed().await.provider.id;
    scene.api.subs.lock().unwrap()[0].expire_at = Some(NOW + 172800.);
    scene.app.accounts.sync(id.clone()).await.unwrap();
    let row = &scene.profiles().rows[0];
    assert!(row.active);
    assert_eq!(row.condition, Some(Condition::Expiring));
    assert_eq!(row.usage.as_ref().unwrap().expire, NOW + 172800.);
    expire(&scene);
    scene.app.accounts.sync(id).await.unwrap();
    assert_eq!(scene.profiles().rows[0].condition, Some(Condition::Expired));
}

async fn alternative(scene: &Scene) -> String {
    let id = scene.signed().await.provider.id;
    expire(scene);
    scene.api.subs.lock().unwrap().push(sub(12));
    scene.app.accounts.sync(id.clone()).await.unwrap();
    id
}

#[tokio::test]
async fn the_overview_suggests_another_subscription_of_the_account() {
    let scene = Scene::new();
    let id = alternative(&scene).await;
    let view = scene.profiles();
    assert!(view.rows[0].active);
    assert_eq!(view.suggested, Some(view.rows[2].id.clone()));
    scene.app.accounts.r#use(id, 12).await.unwrap();
    assert_eq!(scene.profiles().active, view.suggested);
    assert!(scene.profiles().suggested.is_none());
}

#[tokio::test]
async fn nothing_is_suggested_while_the_account_needs_signing_in() {
    let scene = Scene::new();
    let id = alternative(&scene).await;
    assert!(scene.profiles().suggested.is_some());
    scene.api.revoked.store(true, Ordering::SeqCst);
    assert!(scene.app.accounts.sync(id).await.is_err());
    assert!(scene.profiles().suggested.is_none());
}

#[tokio::test]
async fn a_link_fills_in_the_import_form() {
    let scene = Scene::new();
    let mut events = scene.app.events();
    let action = scene.app.handle_link(
        "mseek://install-config?url=https%3A%2F%2Fexample.com%2Fsecret&name=%E6%9C%BA%E5%9C%BA",
    );
    assert_eq!(action.kind, LinkKind::Install);
    assert_eq!(action.name.as_deref(), Some("机场"));
    assert!(!format!("{action:?}").contains("secret"));
    assert!(matches!(events.try_recv(), Ok(AppEvent::ShowWindow)));
    assert!(matches!(events.try_recv(),Ok(AppEvent::LinkReceived(received)) if received==action));
    let handle = action.handle.unwrap();
    scene
        .app
        .profiles
        .import_url(handle.clone(), action.name, None, None)
        .await
        .unwrap();
    assert_eq!(scene.profiles().rows[0].name, "机场");
    assert!(
        scene
            .app
            .profiles
            .import_url(handle, None, None, None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_provider_link_opens_the_sign_in_steps_filled_in() {
    let scene = Scene::new();
    let action = scene
        .app
        .handle_link("mseek://provider?url=https%3A%2F%2Fexample.com%2F");
    assert_eq!(action.kind, LinkKind::Provider);
    assert_eq!(action.origin.as_deref(), Some(ADDRESS));
    let flow = scene.app.accounts.sign_in_flow(action.origin);
    assert_eq!(flow.probe(String::new()).await.unwrap().origin, ADDRESS);
}

#[test]
fn an_unknown_link_says_so() {
    let scene = Scene::new();
    let mut events = scene.app.events();
    let action = scene.app.handle_link("mseek://unknown");
    assert_eq!(action.kind, LinkKind::Ignored);
    assert!(matches!(events.try_recv(),Ok(AppEvent::LinkReceived(received)) if received==action));
}

#[test]
fn nothing_is_sold_in_the_app() {
    let methods: Vec<_> = include_str!("../account_service.rs")
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("pub ")?
                .split_once("fn ")?
                .1
                .split_once('(')
                .map(|pair| pair.0)
        })
        .collect();
    assert_eq!(
        methods,
        [
            "sign_in_flow",
            "view",
            "directory",
            "logo",
            "sync",
            "sync_all",
            "sign_out_removal",
            "sign_out",
            "r#use",
            "security_url",
            "devices_url"
        ]
    );
}

#[tokio::test]
async fn no_session_or_cookie_is_serializable_to_the_bindings() {
    static_assertions::assert_not_impl_any!(SignInFlow: serde::Serialize);
    static_assertions::assert_not_impl_any!(api::Session: serde::Serialize);
    static_assertions::assert_not_impl_any!(api::TwoFactorChallenge: serde::Serialize);
    static_assertions::assert_not_impl_any!(Secret: serde::Serialize);
    let scene = Scene::new();
    scene.api.totp.store(true, Ordering::SeqCst);
    let flow = scene.app.accounts.sign_in_flow(None);
    let probe = flow.probe(ADDRESS.into()).await.unwrap();
    let challenge = password(&flow).await.unwrap();
    let answer = flow.verify_two_factor("123456".into()).await.unwrap();
    let signed = flow.complete(false).await.unwrap();
    let public = format!("{probe:?}{challenge:?}{answer:?}{signed:?}");
    for marker in ["private-session", "private-cookie", "private-config"] {
        assert!(!public.contains(marker));
    }
    let Probe {
        origin: _,
        name: _,
        methods: _,
        captcha: _,
        code_length: _,
        provider_id: _,
    } = probe;
    let Step {
        kind: _,
        methods: _,
        account: _,
        expires_at: _,
    } = challenge;
    let SignedIn {
        provider,
        profiles: _,
    } = signed;
    let AccountRow {
        id: _,
        name: _,
        origin: _,
        account: _,
        state: _,
        subscriptions,
        active: _,
        synced_at: _,
        error: _,
    } = provider;
    let Subscription {
        id: _,
        plan_id: _,
        name: _,
        status: _,
        usable: _,
        condition: _,
        usage: _,
        notice: _,
    } = &subscriptions[0];
}

#[tokio::test]
async fn a_cancelled_sign_in_drops_its_answer() {
    let scene = Scene::new();
    let flow = scene.flow().await;
    scene.api.pause_password.store(true, Ordering::SeqCst);
    let (result, ()) = tokio::join!(password(&flow), scene.api.cancel(&flow));
    assert_eq!(result.unwrap_err().code, "cancelled");
    assert_eq!(flow.complete(false).await.unwrap_err().code, "cancelled");
    assert!(scene.app.accounts.view().borrow().rows.is_empty());
}

#[tokio::test]
async fn a_sign_in_that_completes_after_cancelling_is_synced() {
    let scene = Scene::new();
    let flow = scene.flow().await;
    password(&flow).await.unwrap();
    scene.api.pause_complete.store(true, Ordering::SeqCst);
    let (result, ()) = tokio::join!(flow.complete(false), scene.api.cancel(&flow));
    assert_eq!(result.unwrap_err().code, "cancelled");
    assert_eq!(scene.api.lists.load(Ordering::SeqCst), 2);
    assert!(scene.profiles().active.is_none());
    assert!(scene.profiles().rows[0].updated_at > 0.);
}

#[tokio::test]
async fn the_one_usable_subscription_is_used_when_nothing_is_in_use() {
    let scene = Scene::new();
    let signed = scene.signed().await;
    assert_eq!(signed.provider.active, Some(7));
    assert!(signed.profiles.rows[0].active);
    assert_eq!(signed.profiles, scene.profiles());
}

#[tokio::test]
async fn replacement_cannot_be_preapproved_before_a_conflict_exists() {
    let scene = Scene::new();
    let flow = scene.flow().await;
    let step = flow
        .sign_in_password("other@example.com".into(), "pw".into())
        .await
        .unwrap();
    assert_eq!(step.kind, StepKind::Confirm);
    let first = scene.signed().await;
    assert_eq!(
        flow.complete(true).await.unwrap_err().code,
        "provider_account_conflict"
    );
    assert_eq!(scene.account(), first.provider);
}

#[tokio::test]
async fn another_account_of_the_provider_is_replaced_once_confirmed() {
    let scene = Scene::new();
    let first = scene.signed().await;
    let flow = scene.flow().await;
    let email = "other@example.com".to_string();
    flow.send_email_code(email.clone()).await.unwrap();
    let step = flow
        .sign_in_email_code(email.clone(), "123456".into())
        .await
        .unwrap();
    assert_eq!(step.kind, StepKind::Replace);
    assert_eq!(step.account.as_deref(), Some(EMAIL));
    assert!(flow.complete(false).await.is_err());
    assert_eq!(scene.account(), first.provider);
    let second = flow.complete(true).await.unwrap();
    assert_eq!(second.provider.account, email);
    assert_eq!(second.profiles.rows.len(), 1);
    assert!(flow.complete(true).await.is_err());
}

#[tokio::test]
async fn a_two_factor_step_that_timed_out_goes_back_to_signing_in() {
    let scene = Scene::new();
    scene.api.totp.store(true, Ordering::SeqCst);
    let flow = scene.flow().await;
    assert_eq!(password(&flow).await.unwrap().kind, StepKind::TwoFactor);
    scene.clock.advance(600.);
    assert_eq!(
        flow.verify_two_factor("123456".into())
            .await
            .unwrap_err()
            .code,
        "provider_two_factor_expired"
    );
    scene.api.totp.store(false, Ordering::SeqCst);
    assert_eq!(password(&flow).await.unwrap().kind, StepKind::Confirm);
}

#[tokio::test]
async fn only_effective_ip_stack_changes_reload_the_tunnel() {
    let scene = Scene::new();
    scene.import("first").await;
    scene.app.shared._library.tunnel.start().await.unwrap();
    for (document, count) in [
        (r#"{"ipv6":true}"#, 0),
        (r#"{"ipv6":false}"#, 1),
        (r#"{"ipStack":"ipv4"}"#, 1),
        (r#"{"ipStack":"prefer-ipv6"}"#, 2),
        (r#"{"ipStack":"auto"}"#, 3),
    ] {
        scene
            .app
            .settings
            .update(SettingsPatch {
                tunnel_settings: Some(document.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(
            scene
                .kernel
                .recorder()
                .calls()
                .iter()
                .filter(|call| *call == "reload")
                .count(),
            count
        );
    }
}
