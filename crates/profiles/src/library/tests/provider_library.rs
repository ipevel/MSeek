use super::*;
use accounts::{Currency, ProviderCode, ProviderState, origin};
use std::sync::atomic::{AtomicBool, Ordering};
use store::{
    Providers,
    secrets::{CredentialError, ProviderTokens},
};

mod lifecycle;

const EMAIL: &str = "me@example.com";
const ADDRESS: &str = "https://provider.example";
const SESSION: &str = "private-session-marker";
const PRIMARY: &str = "https://example.org/secret-link-marker";
const MIRROR: &str = "https://mirror.example/secret-mirror-marker";

fn error(code: ProviderCode) -> ProviderError {
    ProviderError {
        code,
        message: "request failed".into(),
        retry_after: (code == ProviderCode::RateLimited).then_some(600.0),
    }
}

fn sub(id: i64) -> RemoteSubscription {
    let mut sub = RemoteSubscription::from_record(&serde_json::json!({
        "id":id,"plan_id":"plan","plan_name":if id==9 {"Basic"} else {"专业版"},"status":if id==9 {"expired"} else {"active"},"usable":id!=9,"user_id":if id==11 {"other"} else {"user"},"access":"both"
    })).unwrap();
    sub.url = Some(Secret::new(PRIMARY.into()));
    sub.urls = vec![Secret::new(PRIMARY.into()), Secret::new(MIRROR.into())];
    sub
}

fn session(other: bool) -> Session {
    Session {
        origin: origin(ADDRESS).unwrap(),
        token: Secret::new(if other { "other" } else { SESSION }.into()),
        account: Account {
            id: if other { "other" } else { "user" }.into(),
            email: if other { "other@example.com" } else { EMAIL }.into(),
            name: String::new(),
            username: "me".into(),
        },
    }
}

fn response() -> net::Response {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert("profile-update-interval", "24".parse().unwrap());
    net::Response {
        status: 200,
        headers,
        final_url: Url::parse(PRIMARY).unwrap(),
        body: RULES.into(),
        truncated: false,
    }
}

#[derive(Default)]
struct Api {
    subs: SyncMutex<Vec<RemoteSubscription>>,
    calls: SyncMutex<Vec<&'static str>>,
    failures: SyncMutex<BTreeMap<&'static str, ProviderCode>>,
    two_factor: AtomicBool,
    pause_config: AtomicBool,
    requested: tokio::sync::Notify,
    resume: tokio::sync::Notify,
}
impl Api {
    fn call(&self, route: &'static str) -> Result<(), ProviderError> {
        self.calls.lock().unwrap().push(route);
        if let Some(code) = self.failures.lock().unwrap().get(route) {
            return Err(error(*code));
        }
        Ok(())
    }
    fn count(&self, route: &str) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| **call == route)
            .count()
    }
    fn fail(&self, route: &'static str, code: ProviderCode) {
        self.failures.lock().unwrap().insert(route, code);
    }
    fn change(&self, change: impl FnOnce(&mut RemoteSubscription)) {
        change(&mut self.subs.lock().unwrap()[0]);
    }
}

#[async_trait::async_trait]
impl ProviderApi for Api {
    async fn site(&self, _origin: &Origin) -> Result<Site, ProviderError> {
        self.call("site")?;
        Ok(Site {
            name: "Provider".into(),
            currency: Currency {
                code: "USD".into(),
                symbol: "$".into(),
                digits: 2,
            },
            description: String::new(),
            default_locale: "en".into(),
        })
    }
    async fn sign_in_options(&self, _origin: &Origin) -> Result<SignInOptions, ProviderError> {
        self.call("options")?;
        Ok(SignInOptions {
            methods: vec![
                "email_password".into(),
                "email_otp".into(),
                "username".into(),
            ],
            ..Default::default()
        })
    }
    async fn sign_in_password(
        &self,
        origin: &Origin,
        identifier: &str,
        password: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        assert_eq!(password, "password");
        assert_eq!(identifier, identifier.trim());
        self.call(if identifier.contains('@') {
            "email"
        } else {
            "username"
        })?;
        if self.two_factor.load(Ordering::Relaxed) {
            return Ok(SignInOutcome::TwoFactor(TwoFactorChallenge {
                origin: origin.clone(),
                identifier: identifier.into(),
                methods: vec!["totp".into()],
                expires_at: 1e10,
                cookies: vec![("challenge".into(), Secret::new("cookie".into()))],
            }));
        }
        Ok(SignInOutcome::Session(session(
            identifier.starts_with("other"),
        )))
    }
    async fn send_email_code(&self, _origin: &Origin, email: &str) -> Result<(), ProviderError> {
        assert_eq!(email, EMAIL);
        self.call("send")
    }
    async fn sign_in_email_code(
        &self,
        _origin: &Origin,
        email: &str,
        code: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        self.call("code")?;
        assert_eq!((email, code), (EMAIL, "123456"));
        Ok(SignInOutcome::Session(session(false)))
    }
    async fn verify_totp(
        &self,
        challenge: &TwoFactorChallenge,
        code: &str,
    ) -> Result<Session, ProviderError> {
        self.call("totp")?;
        assert_eq!(challenge.cookies[0].1.expose(), "cookie");
        if code != "123456" {
            return Err(error(ProviderCode::TwoFactorInvalid));
        }
        Ok(session(false))
    }
    async fn account(&self, _origin: &Origin, _token: &Secret) -> Result<Account, ProviderError> {
        unreachable!()
    }
    async fn sign_out(&self, _origin: &Origin, token: &Secret) -> Result<(), ProviderError> {
        assert_eq!(token.expose(), SESSION);
        self.call("out")
    }
    async fn subscriptions(
        &self,
        _origin: &Origin,
        token: &Secret,
    ) -> Result<Vec<RemoteSubscription>, ProviderError> {
        self.call("list")?;
        if token.expose() == "other" {
            return Ok(vec![sub(11)]);
        }
        assert_eq!(token.expose(), SESSION);
        Ok(self.subs.lock().unwrap().clone())
    }
    async fn subscription(
        &self,
        _origin: &Origin,
        token: &Secret,
        id: i64,
    ) -> Result<RemoteSubscription, ProviderError> {
        self.call("detail")?;
        assert_eq!(token.expose(), SESSION);
        self.subs
            .lock()
            .unwrap()
            .iter()
            .find(|sub| sub.id == id)
            .cloned()
            .ok_or_else(|| error(ProviderCode::SubscriptionMissing))
    }
    async fn config(
        &self,
        _origin: &Origin,
        token: &Secret,
        id: i64,
    ) -> Result<net::Response, ProviderError> {
        self.call("config")?;
        if self.pause_config.swap(false, Ordering::Relaxed) {
            self.requested.notify_one();
            self.resume.notified().await;
            return Err(error(ProviderCode::SignInRequired));
        }
        assert_eq!(token.expose(), SESSION);
        assert_ne!(id, 9);
        Ok(response())
    }
    async fn link(&self, url: &Secret) -> Result<net::Response, ProviderError> {
        self.call(match url.expose() {
            PRIMARY => "link",
            MIRROR => "mirror",
            _ => unreachable!(),
        })?;
        Ok(response())
    }
}

#[derive(Default)]
struct Vault {
    locked: AtomicBool,
    inner: MemoryCredentials,
}
impl CredentialStore for Vault {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
        if self.locked.load(Ordering::Relaxed) {
            Err(CredentialError::Unavailable)
        } else {
            self.inner.read(key)
        }
    }
    fn write(&self, key: &str, value: &str) -> Result<(), CredentialError> {
        self.inner.write(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), CredentialError> {
        self.inner.delete(key)
    }
}

struct Fixture {
    scene: Scene,
    api: Arc<Api>,
    vault: Arc<Vault>,
}
impl Fixture {
    fn new() -> Self {
        let mut scene = Scene::new(RULES, "en");
        let api = Arc::new(Api::default());
        *api.subs.lock().unwrap() = vec![sub(7), sub(9)];
        let vault = Arc::new(Vault::default());
        let deps = &scene.core().deps;
        scene.library = Library::new(LibraryDeps {
            db: deps.db.clone(),
            backend: deps.backend.clone(),
            settings: deps.settings.clone(),
            clock: deps.clock.clone(),
            fetcher: deps.fetcher.clone(),
            provider_api: api.clone(),
            credentials: vault.clone(),
            plan_locale: deps.plan_locale.clone(),
        })
        .unwrap();
        Self { scene, api, vault }
    }
    fn accounts(&self) -> &Accounts {
        &self.scene.library.accounts
    }
    fn profiles(&self) -> &Profiles {
        &self.scene.library.profiles
    }
    fn summary(&self) -> AccountSummary {
        self.accounts().summaries().remove(0)
    }
    fn seven(&self) -> Profile {
        self.scene
            .state()
            .list
            .profiles
            .into_iter()
            .find(|profile| matches!(profile.kind, ProfileKind::Provider { remote_id: 7, .. }))
            .unwrap()
    }
    fn token(&self, id: &str) -> Option<Secret> {
        ProviderTokens(self.vault.as_ref()).read(id).unwrap()
    }
    fn store(&self) -> Providers<'_> {
        Providers(&self.scene.core().deps.db)
    }
    async fn probe(&self) -> Probe {
        self.accounts().probe(ADDRESS).await.unwrap()
    }
    async fn sign(&self) -> String {
        self.accounts()
            .complete(&self.probe().await, session(false), false)
            .await
            .unwrap()
            .provider
            .id
    }
    async fn sync(&self) -> String {
        let id = self.sign().await;
        self.accounts().sync(&id).await.unwrap();
        id
    }
    fn config(&self) -> String {
        self.scene
            .core()
            .store()
            .read_config(&self.seven().id)
            .unwrap()
    }
}

#[tokio::test]
async fn a_late_refusal_cannot_invalidate_a_new_session_or_mark_its_profile_failed() {
    let fixture = Fixture::new();
    let provider = fixture.sync().await;
    let profile = fixture.seven().id;
    fixture.api.pause_config.store(true, Ordering::Relaxed);
    let (result, ()) = tokio::join!(fixture.profiles().update(&profile), async {
        fixture.api.requested.notified().await;
        assert_eq!(fixture.sign().await, provider);
        fixture.api.resume.notify_one();
    });
    assert!(!result.unwrap().changed);
    assert_eq!(fixture.summary().state, ProviderState::SignedIn);
    assert!(fixture.token(&provider).is_some());
    assert!(!fixture.scene.state().list.update_failed.contains(&profile));
}

#[tokio::test]
async fn probing_reads_the_site_and_how_to_sign_in() {
    let fixture = Fixture::new();
    let probe = fixture
        .accounts()
        .probe(" https://provider.example/login?next=1 ")
        .await
        .unwrap();
    assert_eq!(probe.origin.as_str(), ADDRESS);
    assert_eq!(probe.site.name, "Provider");
    assert!(probe.options.username() && probe.options.password() && probe.options.email_code());
    assert!(probe.provider.is_none());
    assert_eq!(fixture.api.count("email"), 0);
    let id = fixture.sign().await;
    assert_eq!(fixture.probe().await.provider.unwrap().id, id);
}

#[tokio::test]
async fn signing_in_brings_the_subscriptions_in_as_profiles() {
    for (name, route) in [(EMAIL, "email"), (" me ", "username")] {
        let mut fixture = Fixture::new();
        let probe = fixture.probe().await;
        let SignInOutcome::Session(session) = fixture
            .accounts()
            .sign_in_password(&probe, name, "password")
            .await
            .unwrap()
        else {
            panic!()
        };
        let signed = fixture
            .accounts()
            .complete(&probe, session, false)
            .await
            .unwrap();
        assert_eq!(fixture.api.count(route), 1);
        assert_eq!(signed.provider.account, EMAIL);
        assert_eq!(signed.provider.origin, ADDRESS);
        assert_eq!(signed.provider.user_id, "user");
        assert_eq!(signed.profiles.profiles.len(), 2);
        assert_eq!(signed.profiles.profiles[1].name, "Basic");
        assert!(
            signed
                .profiles
                .profiles
                .iter()
                .all(|profile| profile.updated_at == 0.0 && profile.usage.is_some())
        );
        assert_eq!(fixture.api.count("config") + fixture.api.count("link"), 0);
        assert!(fixture.token(&signed.provider.id).is_some());
        assert_eq!(
            fixture.store().providers().unwrap()[0].id,
            signed.provider.id
        );
        assert_eq!(fixture.summary().site.unwrap().name, "Provider");
        fixture.scene.reopen();
        let later = fixture.summary();
        assert_eq!(later.state, ProviderState::SignedIn);
        assert!(later.synced_at.is_none());
        assert_eq!(later.subscriptions.len(), 2);
        assert!(later.notices.is_empty());
    }
}

#[tokio::test]
async fn signing_in_with_an_email_code() {
    let fixture = Fixture::new();
    let probe = fixture.probe().await;
    let accounts = fixture.accounts();
    accounts.send_email_code(&probe, EMAIL).await.unwrap();
    let SignInOutcome::Session(session) = accounts
        .sign_in_email_code(&probe, EMAIL, "123456")
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        accounts
            .complete(&probe, session, false)
            .await
            .unwrap()
            .provider
            .user_id,
        "user"
    );
}

#[tokio::test]
async fn signing_in_with_two_factor() {
    let fixture = Fixture::new();
    fixture.api.two_factor.store(true, Ordering::Relaxed);
    let probe = fixture.probe().await;
    let accounts = fixture.accounts();
    let SignInOutcome::TwoFactor(mut challenge) = accounts
        .sign_in_password(&probe, EMAIL, "password")
        .await
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(
        accounts
            .verify_two_factor(&challenge, "000000")
            .await
            .unwrap_err()
            .code,
        ProviderCode::TwoFactorInvalid
    );
    let session = accounts
        .verify_two_factor(&challenge, "123456")
        .await
        .unwrap();
    assert_eq!(
        accounts
            .complete(&probe, session, false)
            .await
            .unwrap()
            .profiles
            .profiles
            .len(),
        2
    );
    challenge.methods.clear();
    assert_eq!(
        accounts
            .verify_two_factor(&challenge, "123456")
            .await
            .unwrap_err()
            .code,
        ProviderCode::SignInUnsupported
    );
}

#[tokio::test]
async fn a_sign_in_captcha_leaves_password_sign_in_to_the_app() {
    let fixture = Fixture::new();
    let mut probe = fixture.probe().await;
    probe.options.captcha = vec!["sign_in".into(), "send_code".into()];
    fixture
        .accounts()
        .sign_in_password(&probe, EMAIL, "password")
        .await
        .unwrap();
    assert_eq!(fixture.api.count("email"), 1);
}

#[tokio::test]
async fn methods_the_app_cannot_use_are_refused_before_any_request() {
    let fixture = Fixture::new();
    let mut probe = fixture.probe().await;
    let accounts = fixture.accounts();
    probe.options.captcha.push("sign_in".into());
    accounts.send_email_code(&probe, EMAIL).await.unwrap();
    probe.options.captcha.push("send_code".into());
    assert_eq!(
        accounts
            .send_email_code(&probe, EMAIL)
            .await
            .unwrap_err()
            .code,
        ProviderCode::CaptchaRequired
    );
    assert_eq!(
        accounts
            .sign_in_email_code(&probe, EMAIL, "123456")
            .await
            .err()
            .unwrap()
            .code,
        ProviderCode::CaptchaRequired
    );
    probe.options.methods.clear();
    assert_eq!(
        accounts
            .sign_in_password(&probe, EMAIL, "password")
            .await
            .err()
            .unwrap()
            .code,
        ProviderCode::SignInUnsupported
    );
    probe.options.methods.push("email_password".into());
    assert_eq!(
        accounts
            .sign_in_password(&probe, "me", "password")
            .await
            .err()
            .unwrap()
            .code,
        ProviderCode::SignInFailed
    );
    assert_eq!(fixture.api.count("send"), 1);
    assert_eq!(
        fixture.api.count("code") + fixture.api.count("email") + fixture.api.count("username"),
        0
    );
}

#[tokio::test]
async fn a_sign_in_whose_billing_fails_stores_nothing() {
    let fixture = Fixture::new();
    fixture.api.fail("list", ProviderCode::Unreachable);
    assert_eq!(
        fixture
            .accounts()
            .complete(&fixture.probe().await, session(false), false)
            .await
            .err()
            .unwrap()
            .code,
        ProviderCode::Unreachable
    );
    assert!(fixture.accounts().summaries().is_empty());
    assert!(fixture.store().providers().unwrap().is_empty());
    assert!(fixture.scene.stored().profiles.is_empty());
}

#[tokio::test]
async fn signing_in_again_as_the_same_user_keeps_the_record_and_profiles() {
    let fixture = Fixture::new();
    let id = fixture.sync().await;
    let seven = fixture.seven();
    fixture.api.fail("list", ProviderCode::SignInRequired);
    assert!(fixture.accounts().sync(&id).await.is_err());
    assert!(fixture.token(&id).is_none());
    fixture.api.failures.lock().unwrap().clear();
    assert_eq!(fixture.sign().await, id);
    assert_eq!(fixture.seven().id, seven.id);
    assert!(fixture.token(&id).is_some());
    assert!(fixture.summary().error.is_empty());
}

#[tokio::test]
async fn another_user_of_the_same_provider_replaces_the_account_when_asked() {
    let fixture = Fixture::new();
    let id = fixture.sync().await;
    let probe = fixture.probe().await;
    let conflict = fixture
        .accounts()
        .complete(&probe, session(true), false)
        .await
        .err()
        .unwrap();
    assert_eq!(conflict.code, ProviderCode::AccountConflict);
    assert_eq!(conflict.message, EMAIL);
    assert!(fixture.token(&id).is_some());
    let replacement = fixture
        .accounts()
        .complete(&probe, session(true), true)
        .await
        .unwrap();
    assert_ne!(replacement.provider.id, id);
    assert_eq!(replacement.provider.user_id, "other");
    assert_eq!(replacement.profiles.profiles.len(), 1);
    assert_eq!(replacement.subscriptions[0].id, 11);
    assert!(fixture.token(&id).is_none());
    assert_eq!(fixture.api.count("out"), 1);
}
