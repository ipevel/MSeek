use super::*;
use accounts::{ProviderCode, SignInOutcome, sync};
use tokio::sync::{Mutex, OwnedMutexGuard};

pub struct SignInFlow {
    shared: Arc<Shared>,
    address: Option<String>,
    state: Arc<Mutex<State>>,
    disposed: watch::Sender<bool>,
}

#[derive(Default)]
struct State {
    probe: Option<accounts::Probe>,
    answer: Option<SignInOutcome>,
}

fn cancelled() -> AppError {
    AppError::new("cancelled", "Sign-in cancelled", false)
}
fn invalid_step() -> AppError {
    AppError::new("provider_sign_in_required", "Invalid sign-in step", false)
}
fn expired() -> AppError {
    AppError::new("provider_two_factor_expired", "Challenge expired", false)
}

impl State {
    fn policy(&self) -> Result<&accounts::Probe, AppError> {
        if self.answer.is_some() {
            return Err(invalid_step());
        }
        self.probe.as_ref().ok_or_else(invalid_step)
    }

    fn accept(&mut self, answer: SignInOutcome) -> Result<Step, AppError> {
        let probe = self.probe.as_ref().ok_or_else(invalid_step)?;
        let valid = match &answer {
            SignInOutcome::TwoFactor(challenge) => {
                challenge.origin == probe.origin && challenge.expires_at.is_finite()
            }
            SignInOutcome::Session(session) => session.origin == probe.origin,
        };
        if !valid {
            return Err(AppError::new(
                "provider_bad_response",
                "Invalid sign-in response",
                false,
            ));
        }
        let step = match &answer {
            SignInOutcome::TwoFactor(challenge) => {
                if !challenge.methods.iter().any(|method| method == "totp") {
                    return Err(AppError::new(
                        "provider_sign_in_unsupported",
                        "Authenticator unavailable",
                        false,
                    ));
                }
                Step {
                    kind: StepKind::TwoFactor,
                    methods: challenge.methods.clone(),
                    account: None,
                    expires_at: Some(challenge.expires_at),
                }
            }
            SignInOutcome::Session(session) => {
                let old = probe
                    .provider
                    .as_ref()
                    .filter(|provider| provider.user_id != session.user_id());
                Step {
                    kind: if old.is_some() {
                        StepKind::Replace
                    } else {
                        StepKind::Confirm
                    },
                    methods: vec![],
                    account: Some(old.map_or_else(
                        || session.account.display().into(),
                        |provider| provider.account.clone(),
                    )),
                    expires_at: None,
                }
            }
        };
        self.answer = Some(answer);
        Ok(step)
    }
}

impl SignInFlow {
    pub(super) fn new(shared: Arc<Shared>, address: Option<String>) -> Self {
        Self {
            shared,
            address,
            state: Arc::default(),
            disposed: watch::Sender::new(false),
        }
    }

    async fn request<
        Output: Send + 'static,
        Task: Future<Output = Result<Output, AppError>> + Send + 'static,
    >(
        &self,
        operation: impl FnOnce(Arc<profiles::Library>, OwnedMutexGuard<State>) -> Task,
    ) -> Result<Output, AppError> {
        let mut disposed = self.disposed.subscribe();
        if *disposed.borrow() {
            return Err(cancelled());
        }
        let guard = self
            .state
            .clone()
            .try_lock_owned()
            .map_err(|_| AppError::new("busy", "Sign-in in progress", true))?;
        let task = operation(self.shared._library.clone(), guard);
        self.shared
            .run(async move {
                tokio::select! {
                    biased;
                    _ = disposed.changed() => Err(cancelled()),
                    result = task => if *disposed.borrow() {Err(cancelled())} else {result},
                }
            })
            .await
    }

    pub async fn probe(&self, address: String) -> Result<Probe, AppError> {
        let address = if address.is_empty() {
            self.address.clone().unwrap_or_default()
        } else {
            address
        };
        self.request(move |library, mut state| async move {
            *state = State::default();
            let probe = library.accounts.probe(&address).await?;
            if let Some(code) = probe.options.unavailable() {
                return Err(accounts::ProviderError {
                    code,
                    message: String::new(),
                    retry_after: None,
                }
                .into());
            }
            let public = Probe {
                origin: probe.origin.as_str().into(),
                name: probe.site.name.clone(),
                methods: probe.options.methods.clone(),
                captcha: probe.options.captcha.clone(),
                code_length: probe.options.code_length.try_into().map_err(|_| {
                    AppError::new("provider_bad_response", "Invalid code length", false)
                })?,
                provider_id: probe.provider.as_ref().map(|provider| provider.id.clone()),
            };
            state.probe = Some(probe);
            Ok(public)
        })
        .await
    }

    pub async fn sign_in_password(&self, identifier: String, pw: String) -> Result<Step, AppError> {
        self.request(move |library, mut state| async move {
            let answer = library
                .accounts
                .sign_in_password(state.policy()?, &identifier, &pw)
                .await?;
            state.accept(answer)
        })
        .await
    }

    pub async fn send_email_code(&self, email: String) -> Result<(), AppError> {
        self.request(move |library, state| async move {
            library
                .accounts
                .send_email_code(state.policy()?, email.trim())
                .await?;
            Ok(())
        })
        .await
    }

    pub async fn sign_in_email_code(&self, email: String, code: String) -> Result<Step, AppError> {
        self.request(move |library, mut state| async move {
            let answer = library
                .accounts
                .sign_in_email_code(state.policy()?, email.trim(), code.trim())
                .await?;
            state.accept(answer)
        })
        .await
    }

    pub async fn verify_two_factor(&self, code: String) -> Result<Step, AppError> {
        let clock = self.shared.clock.clone();
        self.request(move |library, mut state| async move {
            let Some(SignInOutcome::TwoFactor(challenge)) = &state.answer else {
                return Err(invalid_step());
            };
            if !challenge.expires_at.is_finite() || challenge.expires_at <= clock.now() {
                state.answer = None;
                return Err(expired());
            }
            match library
                .accounts
                .verify_two_factor(challenge, code.trim())
                .await
            {
                Ok(session) => state.accept(SignInOutcome::Session(session)),
                Err(error) => {
                    if error.code == ProviderCode::TwoFactorExpired {
                        state.answer = None;
                    }
                    Err(error.into())
                }
            }
        })
        .await
    }

    pub async fn complete(&self, replace: bool) -> Result<SignedIn, AppError> {
        let disposed = self.disposed.subscribe();
        let clock = self.shared.clock.clone();
        let state = self.state.clone();
        self.shared
            .command(move |library| async move {
                if *disposed.borrow() {
                    return Err(cancelled());
                }
                let mut state = state
                    .try_lock()
                    .map_err(|_| AppError::new("busy", "Sign-in in progress", true))?;
                let Some(SignInOutcome::Session(session)) = &state.answer else {
                    return Err(invalid_step());
                };
                let probe = state.probe.as_ref().ok_or_else(invalid_step)?;
                let replace = replace
                    && probe.provider.as_ref().is_some_and(|old| {
                        old.user_id != session.user_id()
                            && library.state().borrow().accounts.iter().any(|current| {
                                current.provider.id == old.id
                                    && current.provider.user_id == old.user_id
                            })
                    });
                let signed = library
                    .accounts
                    .complete(probe, session.clone(), replace)
                    .await?;
                *state = State::default();
                let id = signed.provider.id;
                if *disposed.borrow() {
                    let _ = library.accounts.sync(&id).await;
                    return Err(cancelled());
                }
                let now = clock.now();
                let mut usable = signed
                    .subscriptions
                    .iter()
                    .filter(|sub| sync::blocked(sub, now).is_none());
                if signed.profiles.active.is_none()
                    && let (Some(sub), None) = (usable.next(), usable.next())
                {
                    library.accounts.use_subscription(&id, sub.id).await?;
                }
                if *disposed.borrow() {
                    return Err(cancelled());
                }
                let receiver = library.state();
                let snapshot = receiver.borrow();
                Ok(SignedIn {
                    provider: account_service::account_row(&snapshot, &id, now)?,
                    profiles: ProfilesView::read(&snapshot, now),
                })
            })
            .await
    }

    pub fn dispose(&self) {
        if self.disposed.send_replace(true) {
            return;
        }
        if let Ok(mut state) = self.state.try_lock() {
            *state = State::default();
        } else {
            let state = self.state.clone();
            self.shared.handle.spawn(async move {
                *state.lock().await = State::default();
            });
        }
    }
}

impl Drop for SignInFlow {
    fn drop(&mut self) {
        self.dispose();
    }
}
