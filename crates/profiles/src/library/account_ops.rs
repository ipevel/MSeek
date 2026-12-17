use super::*;
use accounts::{ProviderCode, ProviderState, RemoteSubscription, Site, origin, sync};
use std::sync::Weak;
use store::{
    ProviderRecord, Providers,
    secrets::{ProviderTokens, Secret},
};
use updates::RefreshState;

mod download;
mod scheduling;

#[derive(Default)]
pub(super) struct Run {
    token: Option<Arc<Secret>>,
    tried: Option<f64>,
    retry: Option<f64>,
    limited: f64,
    watch_until: f64,
    syncing: Weak<()>,
}

impl Run {
    fn due(&self, now: f64, age: Duration) -> bool {
        let Some(tried) = self.tried else { return true };
        (now < self.watch_until && now - tried >= 60.0)
            || self
                .retry
                .map_or(now - tried >= age.as_secs_f64(), |retry| now >= retry)
    }
}

fn failure(code: ProviderCode) -> ProviderError {
    let mut error = ProviderError {
        code,
        message: String::new(),
        retry_after: None,
    };
    error.message = error.code().into();
    error
}

impl From<ProviderError> for ProfileError {
    fn from(error: ProviderError) -> Self {
        Self::new(ProfileCode::from_code(error.code()), error.code())
    }
}

fn unknown() -> ProfileError {
    failure(ProviderCode::Unknown).into()
}

fn account_mut<'a>(
    state: &'a mut LibraryState,
    id: &str,
) -> Result<&'a mut AccountSummary, ProfileError> {
    state
        .accounts
        .iter_mut()
        .find(|account| account.provider.id == id)
        .ok_or_else(unknown)
}

fn remote(profile: &Profile, id: &str) -> Option<i64> {
    match &profile.kind {
        ProfileKind::Provider {
            provider_id,
            remote_id,
        } if provider_id == id => Some(*remote_id),
        _ => None,
    }
}

fn signed_out(state: ProviderState) -> bool {
    matches!(
        state,
        ProviderState::SignInRequired | ProviderState::AccountDisabled
    )
}

pub(super) fn eligible(profile: &Profile, accounts: &[AccountSummary], now: f64) -> bool {
    match &profile.kind {
        ProfileKind::Subscription { .. } => true,
        ProfileKind::File { .. } => false,
        ProfileKind::Provider {
            provider_id,
            remote_id,
        } => accounts.iter().any(|account| {
            account.provider.id == *provider_id
                && account.state == ProviderState::SignedIn
                && !account.notices.contains_key(remote_id)
                && account
                    .subscriptions
                    .iter()
                    .any(|sub| sub.id == *remote_id && sync::blocked(sub, now).is_none())
        }),
    }
}

pub(super) fn keeps_config(code: &ProfileCode) -> bool {
    matches!(
        code,
        ProfileCode::ProviderSignInRequired
            | ProfileCode::ProviderAccountDisabled
            | ProfileCode::ProviderSubscriptionExpired
            | ProfileCode::ProviderSubscriptionUnusable
            | ProfileCode::ProviderSubscriptionDisabled
            | ProfileCode::ProviderSubscriptionMissing
            | ProfileCode::ProviderLinkUnavailable
    )
}

fn project_account(account: &mut AccountSummary, list: &ProfileList) {
    let id = &account.provider.id;
    account.active = None;
    account.notices.retain(|key, _| {
        list.profiles
            .iter()
            .any(|profile| remote(profile, id) == Some(*key))
    });
    for profile in &list.profiles {
        let Some(key) = remote(profile, id) else {
            continue;
        };
        if list.active.as_ref() == Some(&profile.id) {
            account.active = Some(key);
        }
        if !signed_out(account.state) && !account.subscriptions.iter().any(|sub| sub.id == key) {
            account
                .notices
                .entry(key)
                .or_insert_with(|| "provider_subscription_missing".into());
        }
    }
}

pub(super) fn project(state: &mut LibraryState) {
    for account in &mut state.accounts {
        project_account(account, &state.list);
    }
}

fn tokens(deps: &LibraryDeps) -> ProviderTokens<'_> {
    ProviderTokens(deps.credentials.as_ref())
}

fn read_token(deps: &LibraryDeps, record: &ProviderRecord) -> (ProviderState, Option<Arc<Secret>>) {
    let grant = match tokens(deps).read(&record.id) {
        Err(_) => return (ProviderState::CredentialsUnavailable, None),
        Ok(grant) => grant,
    };
    if let Some(grant) = grant
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(grant.expose())
        && value["user_id"] == record.user_id
        && let Some(token) = value["token"].as_str()
    {
        return (
            ProviderState::SignedIn,
            Some(Arc::new(Secret::new(token.into()))),
        );
    }
    (ProviderState::SignInRequired, None)
}

fn summary(provider: ProviderRecord, state: ProviderState) -> AccountSummary {
    AccountSummary {
        provider,
        state,
        subscriptions: vec![],
        site: None,
        synced_at: None,
        error: String::new(),
        active: None,
        notices: BTreeMap::new(),
    }
}

pub(super) fn load(
    deps: &LibraryDeps,
    list: &ProfileList,
    before: &[AccountSummary],
    refresh: &mut RefreshState,
) -> Result<Vec<AccountSummary>, StoreError> {
    let store = Providers(&deps.db);
    let records = store.providers()?;

    let mut loaded = Vec::new();
    for record in records {
        let billing = store
            .subscriptions(&record.id)?
            .iter()
            .filter_map(RemoteSubscription::from_record)
            .collect();
        loaded.push((record, billing));
    }
    let mut runs = BTreeMap::new();
    let mut accounts = Vec::new();
    for (record, billing) in loaded {
        let old = before
            .iter()
            .find(|account| account.provider.id == record.id);
        let mut account = if let Some(old) = old
            && old.provider.user_id == record.user_id
            && old.provider.origin == record.origin
            && let Some(mut run) = refresh.runs.remove(&record.id)
        {
            run.syncing = Weak::new();
            runs.insert(record.id.clone(), run);
            AccountSummary {
                provider: record,
                ..old.clone()
            }
        } else {
            let (state, token) = if old.is_some() {
                (ProviderState::SignInRequired, None)
            } else {
                read_token(deps, &record)
            };
            runs.insert(
                record.id.clone(),
                Run {
                    token,
                    ..Default::default()
                },
            );
            summary(record, state)
        };
        account.subscriptions = billing;
        account.notices.clear();
        project_account(&mut account, list);
        accounts.push(account);
    }
    for id in refresh.runs.keys() {
        let _ = tokens(deps).delete(id);
    }
    refresh.runs = runs;
    Ok(accounts)
}

impl Core {
    fn session(
        &self,
        refresh: &mut RefreshState,
        id: &str,
    ) -> Result<(ProviderRecord, Arc<Secret>), ProfileError> {
        let run = refresh.runs.get_mut(id).ok_or_else(unknown)?;
        let (record, mut status) = self
            .state
            .borrow()
            .accounts
            .iter()
            .find(|account| account.provider.id == id)
            .map(|account| (account.provider.clone(), account.state))
            .ok_or_else(unknown)?;
        if status == ProviderState::CredentialsUnavailable {
            (status, run.token) = read_token(&self.deps, &record);
            self.state.send_modify(|live| {
                if let Ok(current) = account_mut(live, id) {
                    current.state = status;
                }
            });
        }
        match status {
            ProviderState::CredentialsUnavailable => Err(ProfileError::new(
                ProfileCode::CredentialsUnavailable,
                "credentials unavailable",
            )),
            ProviderState::AccountDisabled => Err(failure(ProviderCode::AccountDisabled).into()),
            _ => Ok((
                record,
                run.token
                    .clone()
                    .ok_or_else(|| failure(ProviderCode::SignInRequired))?,
            )),
        }
    }

    fn refuse(&self, run: &mut Run, account: &mut AccountSummary, code: &ProfileCode) {
        account.state = match code {
            ProfileCode::ProviderAccountDisabled => ProviderState::AccountDisabled,
            ProfileCode::ProviderSignInRequired => ProviderState::SignInRequired,
            _ => return,
        };
        run.token = None;
        run.syncing = Weak::new();
        account
            .notices
            .retain(|_, code| code != "provider_subscription_missing");
        let _ = tokens(&self.deps).delete(&account.provider.id);
    }

    async fn reconcile(
        &self,
        mut state: LibraryState,
        id: &str,
        subs: Vec<RemoteSubscription>,
        site: Option<Site>,
        refresh: &mut RefreshState,
    ) -> Result<Vec<ProfileId>, ProfileError> {
        let now = self.deps.clock.now();
        let list = state.list.clone();
        let account = account_mut(&mut state, id)?;
        let result = sync::reconcile_with_stored(
            &list,
            &account.provider,
            &subs,
            &account.subscriptions,
            now,
        );
        let recompose = result.renamed.iter().any(|key| {
            list.profiles
                .iter()
                .any(|profile| profile.id == *key && profile.in_pool)
        });
        for key in &result.changed {
            if let Some(sub) = result.stored.get(key) {
                account.notices.remove(&sub.id);
            }
        }
        account.subscriptions = subs;
        account.synced_at = Some(now);
        account.error.clear();
        let store = Providers(&self.deps.db);
        if let Some(site) = site {
            if !site.name.is_empty() && site.name != account.provider.name {
                account.provider.name.clone_from(&site.name);
                account.provider.updated_at = now;
                store.update(&account.provider)?;
            }
            account.site = Some(site);
        }
        state.list = result.profiles;
        let config = if recompose && state.routing.mode.as_deref() == Some("plan") {
            let config = self.current_config(&state)?;
            state.report = self.check(&config).await?;
            Some(config)
        } else {
            None
        };
        self.save(state)?;
        for key in result.changed.iter().chain(&result.missing) {
            refresh.forget(key);
        }
        store.save_subscriptions(
            id,
            &result
                .stored
                .values()
                .map(RemoteSubscription::record)
                .collect::<Vec<_>>(),
        )?;
        for key in result.missing {
            store.forget(key.as_str())?;
        }
        if let Some(mut config) = config {
            self.reload_if_running(&mut config).await?;
        }
        Ok(result.refresh)
    }
}

fn check_code(probe: &Probe) -> Result<(), ProviderError> {
    if probe.options.email_code() {
        return Ok(());
    }
    Err(failure(
        if probe
            .options
            .methods
            .iter()
            .any(|method| method == "email_otp")
        {
            ProviderCode::CaptchaRequired
        } else {
            ProviderCode::SignInUnsupported
        },
    ))
}

fn checked(
    subs: &[RemoteSubscription],
    user: &str,
) -> Result<Vec<RemoteSubscription>, ProviderError> {
    let mut checked = sync::checked(subs, user)?;
    for sub in &mut checked {
        sub.url = None;
        sub.urls.clear();
    }
    Ok(checked)
}

impl Accounts {
    fn profiles(&self) -> Profiles {
        Profiles {
            core: self.core.clone(),
        }
    }

    pub fn summaries(&self) -> Vec<AccountSummary> {
        self.core.state.borrow().accounts.clone()
    }

    pub async fn probe(&self, address: &str) -> Result<Probe, ProviderError> {
        let origin = origin(address)?;
        let api = &self.core.deps.provider_api;
        let site = api.site(&origin).await?;
        let options = api.sign_in_options(&origin).await?;
        let _guard = self.core.lock.lock().await;
        let mut provider = None;
        self.core.state.send_if_modified(|state| {
            if let Some(account) = state
                .accounts
                .iter_mut()
                .find(|account| account.provider.origin == origin.as_str())
            {
                account.site = Some(site.clone());
                provider = Some(account.provider.clone());
                true
            } else {
                false
            }
        });
        Ok(Probe {
            origin,
            site,
            options,
            provider,
        })
    }

    pub async fn sign_in_password(
        &self,
        p: &Probe,
        id: &str,
        pw: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        if !p.options.password() {
            return Err(failure(ProviderCode::SignInUnsupported));
        }
        if !id.contains('@') && !p.options.username() {
            return Err(failure(ProviderCode::SignInFailed));
        }
        self.core
            .deps
            .provider_api
            .sign_in_password(&p.origin, id.trim(), pw)
            .await
    }

    pub async fn send_email_code(&self, p: &Probe, email: &str) -> Result<(), ProviderError> {
        check_code(p)?;
        self.core
            .deps
            .provider_api
            .send_email_code(&p.origin, email)
            .await
    }

    pub async fn sign_in_email_code(
        &self,
        p: &Probe,
        email: &str,
        code: &str,
    ) -> Result<SignInOutcome, ProviderError> {
        check_code(p)?;
        self.core
            .deps
            .provider_api
            .sign_in_email_code(&p.origin, email, code)
            .await
    }

    pub async fn verify_two_factor(
        &self,
        c: &TwoFactorChallenge,
        code: &str,
    ) -> Result<Session, ProviderError> {
        if !c.methods.iter().any(|method| method == "totp") {
            return Err(failure(ProviderCode::SignInUnsupported));
        }
        self.core.deps.provider_api.verify_totp(c, code).await
    }

    pub async fn complete(
        &self,
        p: &Probe,
        s: Session,
        replace: bool,
    ) -> Result<SignedIn, ProviderError> {
        if s.origin != p.origin || s.user_id().is_empty() || s.token.expose().is_empty() {
            return Err(failure(ProviderCode::BadResponse));
        }
        let core = &self.core;
        let subs = checked(
            &core
                .deps
                .provider_api
                .subscriptions(&p.origin, &s.token)
                .await?,
            s.user_id(),
        )?;
        let local = |_| failure(ProviderCode::Unknown);
        let mut refresh = core.lock.lock().await;
        let mut existing = self
            .summaries()
            .into_iter()
            .find(|account| account.provider.origin == p.origin.as_str());
        if let Some(old) = &existing
            && old.provider.user_id != s.user_id()
        {
            if !replace {
                return Err(ProviderError {
                    message: old.provider.account.clone(),
                    ..failure(ProviderCode::AccountConflict)
                });
            }
            drop(refresh);
            self.sign_out(&old.provider.id).await.map_err(local)?;
            refresh = core.lock.lock().await;
            existing = None;
        }
        let store = Providers(&core.deps.db);
        let storage = |_| failure(ProviderCode::Unknown);
        let mut state = core.state.borrow().clone();
        let mut record = existing
            .as_ref()
            .map(|account| account.provider.clone())
            .unwrap_or_else(|| ProviderRecord {
                id: uuid::Uuid::new_v4().simple().to_string(),
                origin: p.origin.as_str().into(),
                user_id: s.user_id().into(),
                account: String::new(),
                name: String::new(),
                position: 0,
                created_at: 0.0,
                updated_at: 0.0,
            });
        record.account = s.account.display().into();
        record.name.clone_from(&p.site.name);
        if existing.is_some() {
            store.update(&record).map_err(storage)?;
        } else {
            store.add(&record).map_err(storage)?;
        }
        let id = record.id;
        let provider = store
            .providers()
            .map_err(storage)?
            .into_iter()
            .find(|item| item.id == id)
            .ok_or_else(|| failure(ProviderCode::Unknown))?;
        if let Some(account) = state
            .accounts
            .iter_mut()
            .find(|account| account.provider.id == id)
        {
            account.provider = provider.clone();
            account.state = ProviderState::SignedIn;
        } else {
            state
                .accounts
                .push(summary(provider.clone(), ProviderState::SignedIn));
        }
        let now = core.deps.clock.now();
        for profile in &state.list.profiles {
            if remote(profile, &id).is_some() {
                refresh.forget(&profile.id);
            }
        }
        core.reconcile(state, &id, subs.clone(), Some(p.site.clone()), &mut refresh)
            .await
            .map_err(local)?;
        let grant = serde_json::json!({"user_id":s.user_id(),"token":s.token.expose()});
        let _ = tokens(&core.deps).write(&id, &grant.to_string());
        refresh.runs.insert(
            id,
            Run {
                token: Some(Arc::new(s.token)),
                tried: Some(now),
                ..Default::default()
            },
        );
        Ok(SignedIn {
            provider,
            subscriptions: subs,
            profiles: core.state.borrow().list.clone(),
        })
    }

    pub async fn use_subscription(
        &self,
        provider: &str,
        remote_id: i64,
    ) -> Result<ProfileList, ProfileError> {
        let (profile_id, needs_download) = {
            let state = self.core.state.borrow();
            let account = state
                .accounts
                .iter()
                .find(|account| account.provider.id == provider)
                .ok_or_else(unknown)?;
            let missing = || failure(ProviderCode::SubscriptionMissing);
            let sub = account
                .subscriptions
                .iter()
                .find(|sub| sub.id == remote_id)
                .ok_or_else(missing)?;
            if let Some(code) = sync::blocked(sub, self.core.deps.clock.now()) {
                return Err(failure(code).into());
            }
            let profile = state
                .list
                .profiles
                .iter()
                .find(|profile| remote(profile, provider) == Some(remote_id))
                .ok_or_else(missing)?;
            (
                profile.id.clone(),
                profile.updated_at <= 0.0 || account.notices.contains_key(&remote_id),
            )
        };
        let profiles = self.profiles();
        if needs_download {
            profiles.update(&profile_id).await?;
        }
        profiles.activate(&profile_id).await
    }

    pub async fn reload(&self) -> Result<(), ProfileError> {
        let core = &self.core;
        let mut refresh = core.lock.lock().await;
        let mut state = core.state.borrow().clone();
        state.accounts = load(&core.deps, &state.list, &state.accounts, &mut refresh)?;
        for profile in &state.list.profiles {
            if matches!(profile.kind, ProfileKind::Provider { .. }) {
                refresh.forget(&profile.id);
            }
        }
        core.state.send_replace(state);
        Ok(())
    }

    pub async fn sign_out_removal(&self, provider: &str) -> Result<ProviderRemoval, ProfileError> {
        let core = &self.core;
        let _guard = core.lock.lock().await;
        let mut state = core.state.borrow().clone();
        let record = account_mut(&mut state, provider)?.provider.clone();
        core.inspect_missing(&mut state).await;
        let profiles = take_profiles(&mut state, provider);
        let active = profiles
            .iter()
            .any(|profile| Some(&profile.id) == state.list.active.as_ref());
        let successor = if active {
            updates::successor(&state, None).cloned()
        } else {
            None
        };
        Ok(ProviderRemoval {
            provider: record,
            profiles,
            active,
            successor,
        })
    }

    pub async fn sign_out(&self, provider: &str) -> Result<ProfileList, ProfileError> {
        let core = &self.core;
        let (record, token) = {
            let refresh = core.lock.lock().await;
            let record = self
                .summaries()
                .into_iter()
                .find(|account| account.provider.id == provider)
                .ok_or_else(unknown)?
                .provider;
            let run = refresh.runs.get(provider).ok_or_else(unknown)?;
            (record, run.token.clone())
        };
        if let Some(token) = &token
            && let Ok(origin) = origin(&record.origin)
        {
            let _ = core.deps.provider_api.sign_out(&origin, token).await;
        }
        let mut refresh = core.lock.lock().await;
        core.migrate().await?;
        let run = refresh.runs.get_mut(provider).ok_or_else(unknown)?;
        let mut state = core.state.borrow().clone();
        let account = account_mut(&mut state, provider)?;
        if account.provider.user_id != record.user_id
            || account.provider.origin != record.origin
            || !same_session(&run.token, &token)
        {
            return Err(unknown());
        }
        core.refuse(run, account, &ProfileCode::ProviderSignInRequired);
        core.state.send_replace(state.clone());
        let removed = take_profiles(&mut state, provider);
        for profile in &removed {
            refresh.forget(&profile.id);
        }
        state
            .accounts
            .retain(|account| account.provider.id != provider);
        let list = core.discard(state, &removed, &mut refresh).await?;
        refresh.runs.remove(provider);
        Providers(&core.deps.db).delete(provider)?;
        Ok(list)
    }
}

fn same_session(current: &Option<Arc<Secret>>, previous: &Option<Arc<Secret>>) -> bool {
    match (current, previous) {
        (Some(current), Some(previous)) => Arc::ptr_eq(current, previous),
        (None, None) => true,
        _ => false,
    }
}

fn take_profiles(state: &mut LibraryState, provider: &str) -> Vec<Profile> {
    state
        .list
        .profiles
        .extract_if(.., |profile| remote(profile, provider).is_some())
        .collect()
}
