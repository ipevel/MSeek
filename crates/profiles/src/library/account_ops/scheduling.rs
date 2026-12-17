use super::*;

impl Accounts {
    pub async fn watch(&self, provider: &str) {
        if let Some(run) = self.core.lock.lock().await.runs.get_mut(provider) {
            run.watch_until = self.core.deps.clock.now() + 600.0;
        }
    }

    pub async fn sync(&self, provider: &str) -> Result<Updated, ProfileError> {
        self.sync_if_due(provider, None).await
    }

    pub async fn sync_all(&self, max_age: Duration) -> Updated {
        let mut changed = false;
        let mut applied = false;
        for account in self.summaries() {
            if let Ok(result) = self.sync_if_due(&account.provider.id, Some(max_age)).await {
                changed |= result.changed;
                applied |= result.applied;
            }
        }
        self.profiles().updated(changed, applied)
    }

    async fn sync_if_due(&self, id: &str, age: Option<Duration>) -> Result<Updated, ProfileError> {
        let core = &self.core;
        let profiles = self.profiles();
        let flight = Arc::new(());
        let session =
            {
                let mut refresh = core.lock.lock().await;
                let now = core.deps.clock.now();
                let run = refresh.runs.get_mut(id).ok_or_else(unknown)?;
                if now < run.limited {
                    return Err(failure(ProviderCode::RateLimited).into());
                }
                if run.syncing.upgrade().is_some()
                    || age.is_some_and(|age| {
                        !run.due(now, age)
                            || core.state.borrow().accounts.iter().any(|account| {
                                account.provider.id == id && signed_out(account.state)
                            })
                    })
                {
                    return Ok(profiles.updated(false, false));
                }
                run.tried = Some(now);
                run.syncing = Arc::downgrade(&flight);
                core.session(&mut refresh, id)
            };
        let mut retry_after = None;
        let reply = async {
            let (record, token) = session?;
            let origin = origin(&record.origin)?;
            let api = &core.deps.provider_api;
            let billing = api
                .subscriptions(&origin, &token)
                .await
                .inspect_err(|error| {
                    if error.code == ProviderCode::RateLimited {
                        retry_after = error.retry_after;
                    }
                })?;
            let subs = checked(&billing, &record.user_id)?;
            Ok::<_, ProfileError>((subs, api.site(&origin).await.ok()))
        }
        .await;
        let work = {
            let mut refresh = core.lock.lock().await;
            let run = refresh.runs.get(id).ok_or_else(unknown)?;
            if !run.syncing.ptr_eq(&Arc::downgrade(&flight)) {
                return Ok(profiles.updated(false, false));
            }
            let state = core.state.borrow().clone();
            let result = match reply {
                Ok((subs, site)) => core.reconcile(state, id, subs, site, &mut refresh).await,
                Err(error) => Err(error),
            };
            let run = refresh.runs.get_mut(id).ok_or_else(unknown)?;
            run.syncing = Weak::new();
            match result {
                Ok(work) => {
                    run.retry = None;
                    work
                }
                Err(error) => {
                    let now = core.deps.clock.now();
                    let delay = if run.retry.is_some() { 1800.0 } else { 300.0 };
                    run.limited = now + retry_after.unwrap_or_default().max(0.0);
                    run.retry = Some((now + delay).max(run.limited));
                    let mut state = core.state.borrow().clone();
                    let account = account_mut(&mut state, id)?;
                    account.error = error.code().into();
                    core.refuse(run, account, &error.code);
                    core.state.send_replace(state);
                    return Err(error);
                }
            }
        };
        let mut changed = false;
        let mut applied = false;
        for key in work {
            if let Ok(result) = profiles.update(&key).await {
                changed |= result.changed;
                applied |= result.applied;
            }
        }
        Ok(profiles.updated(changed, applied))
    }
}
