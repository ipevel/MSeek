use super::*;
use accounts::{AccountSummary, RemoteSubscription, directory::ProviderListError, sync};
use std::time::Duration;

impl From<accounts::Condition> for Condition {
    fn from(value: accounts::Condition) -> Self {
        use accounts::Condition as Source;
        match value {
            Source::Active => Self::Active,
            Source::Expiring => Self::Expiring,
            Source::TrafficLow => Self::TrafficLow,
            Source::Expired => Self::Expired,
            Source::TrafficUsedUp => Self::TrafficUsedUp,
            Source::NotStarted => Self::NotStarted,
            Source::Disabled => Self::Disabled,
            Source::Unusable => Self::Unusable,
        }
    }
}

impl Usage {
    pub(super) fn billing(sub: &RemoteSubscription) -> Self {
        Self {
            expire: sub.expire_at.unwrap_or_default(),
            ..Self::from(&sub.usage())
        }
    }
}

impl AccountRow {
    pub(super) fn read(account: &AccountSummary, now: f64) -> Self {
        use accounts::ProviderState as Source;
        let names = sync::names(&account.subscriptions);
        let provider = &account.provider;
        let code = account.error.as_str();
        Self {
            id: provider.id.clone(),
            name: provider.name.clone(),
            origin: provider.origin.clone(),
            account: provider.account.clone(),
            state: match account.state {
                Source::SignedIn => ProviderState::SignedIn,
                Source::SignInRequired => ProviderState::SignInRequired,
                Source::AccountDisabled => ProviderState::AccountDisabled,
                Source::CredentialsUnavailable => ProviderState::CredentialsUnavailable,
            },
            subscriptions: account
                .subscriptions
                .iter()
                .map(|sub| Subscription {
                    id: sub.id,
                    plan_id: sub.plan_id.clone(),
                    name: names[&sub.id].clone(),
                    status: sub.status.clone(),
                    usable: sync::blocked(sub, now).is_none(),
                    condition: sub.condition(now).into(),
                    usage: Usage::billing(sub),
                    notice: account.notices.get(&sub.id).cloned(),
                })
                .collect(),
            active: account.active,
            synced_at: account.synced_at,
            error: (!code.is_empty()).then(|| {
                AppError::new(
                    code,
                    code,
                    matches!(code, "provider_unreachable" | "provider_rate_limited"),
                )
            }),
        }
    }
}

impl AccountsView {
    pub(super) fn read(state: &profiles::LibraryState, now: f64) -> Self {
        Self {
            rows: state
                .accounts
                .iter()
                .map(|account| AccountRow::read(account, now))
                .collect(),
        }
    }
}

pub(super) fn account_row(
    state: &profiles::LibraryState,
    id: &str,
    now: f64,
) -> Result<AccountRow, AppError> {
    state
        .accounts
        .iter()
        .find(|account| account.provider.id == id)
        .map(|account| AccountRow::read(account, now))
        .ok_or_else(|| AppError::new("provider_unknown", "Unknown provider", false))
}

impl AccountsService {
    pub fn sign_in_flow(&self, address: Option<String>) -> SignInFlow {
        SignInFlow::new(self._shared.clone(), address)
    }

    pub fn view(&self) -> watch::Receiver<AccountsView> {
        self._shared.views.accounts.subscribe()
    }

    pub async fn directory(&self) -> Result<Vec<ListedProvider>, AppError> {
        let directory = self._shared.directory.clone();
        self._shared
            .run(async move {
                let listed = directory.providers().await.map_err(|error| {
                    AppError::new(
                        error.code(),
                        error.code(),
                        error == ProviderListError::Unavailable,
                    )
                })?;
                Ok(listed
                    .into_iter()
                    .map(|entry| ListedProvider {
                        name: entry.name,
                        origin: entry.origin.as_str().into(),
                        logo: entry.logo.map(Into::into),
                    })
                    .collect())
            })
            .await
    }

    pub async fn logo(&self, url: String) -> Result<Option<String>, AppError> {
        let directory = self._shared.directory.clone();
        self._shared
            .run(async move {
                let Ok(url) = url::Url::parse(&url) else {
                    return Ok(None);
                };
                Ok(directory.logo(&url).await)
            })
            .await
    }

    pub async fn sync(&self, id: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.accounts.sync(&id).await?;
                Ok(())
            })
            .await
    }

    pub async fn sync_all(&self, max_age_s: Option<f64>) -> Result<(), AppError> {
        let age = Duration::try_from_secs_f64(max_age_s.unwrap_or(1800.0))
            .map_err(|_| AppError::new("invalid_update_interval", "Invalid maximum age", false))?;
        self._shared
            .command(move |library| async move {
                library.accounts.sync_all(age).await;
                Ok(())
            })
            .await
    }

    pub async fn sign_out_removal(&self, id: String) -> Result<ProviderRemoval, AppError> {
        let clock = self._shared.clock.clone();
        self._shared
            .command(move |library| async move {
                let removal = library.accounts.sign_out_removal(&id).await?;
                let receiver = library.state();
                let state = receiver.borrow();
                let now = clock.now();
                let row = |profile| ProfileRow::read(profile, &state, now);
                Ok(ProviderRemoval {
                    provider: account_row(&state, &id, now)?,
                    profiles: removal.profiles.iter().map(row).collect(),
                    active: removal.active,
                    successor: removal.successor.as_ref().map(row),
                })
            })
            .await
    }

    pub async fn sign_out(&self, id: String) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.accounts.sign_out(&id).await?;
                Ok(())
            })
            .await
    }

    pub async fn r#use(&self, id: String, remote_id: i64) -> Result<(), AppError> {
        self._shared
            .command(move |library| async move {
                library.accounts.use_subscription(&id, remote_id).await?;
                Ok(())
            })
            .await
    }

    fn origin(&self, id: String) -> Option<accounts::Origin> {
        self._shared
            ._library
            .state()
            .borrow()
            .accounts
            .iter()
            .find(|account| account.provider.id == id)
            .and_then(|account| accounts::origin(&account.provider.origin).ok())
    }

    pub fn security_url(&self, id: String) -> String {
        self.origin(id)
            .map(|origin| accounts::web::security(&origin).into())
            .unwrap_or_default()
    }

    pub fn devices_url(&self, id: String) -> String {
        self.origin(id)
            .map(|origin| accounts::web::devices(&origin).into())
            .unwrap_or_default()
    }
}
