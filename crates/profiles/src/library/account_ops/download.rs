use super::*;
use subscription::{Download, read_download};

impl Core {
    pub(in crate::library) async fn provider_download(
        &self,
        id: &str,
        key: i64,
        profile: &ProfileId,
        source: &Arc<()>,
    ) -> Result<Download, ProfileError> {
        let (record, token) = {
            let mut refresh = self.lock.lock().await;
            current(&refresh, profile, source)?;
            self.session(&mut refresh, id)?
        };
        let origin = origin(&record.origin)?;
        let api = &self.deps.provider_api;
        let result = async {
            let mut sub = api.subscription(&origin, &token, key).await?;
            if sub.user_id != record.user_id || sub.id != key {
                return Err(failure(ProviderCode::BadResponse).into());
            }
            let url = sub.url.take();
            let mirrors = std::mem::take(&mut sub.urls);
            let blocked = sync::blocked(&sub, self.deps.clock.now());
            let link_only = sub.access == "link";
            {
                let refresh = self.lock.lock().await;
                current(&refresh, profile, source)?;
                if !valid(&refresh, id, &token) {
                    return Err(unknown());
                }
                Providers(&self.deps.db).save_subscriptions(id, &[sub.record()])?;
                let mut state = self.state.borrow().clone();
                let billing = &mut account_mut(&mut state, id)?.subscriptions;
                match billing.binary_search_by_key(&key, |item| item.id) {
                    Ok(index) => billing[index] = sub,
                    Err(index) => billing.insert(index, sub),
                }
                self.state.send_replace(state);
            }
            if let Some(code) = blocked {
                return Err(failure(code).into());
            }
            if !link_only {
                match api.config(&origin, &token, key).await {
                    Ok(response) => return Ok(read_download(&response)),
                    Err(error) if error.code == ProviderCode::AppDisabled => (),
                    Err(error) => return Err(error.into()),
                }
            }
            let mut seen = std::collections::BTreeSet::new();
            let mut last = failure(ProviderCode::LinkUnavailable);
            for link in url.iter().chain(&mirrors) {
                if link.expose().is_empty() || !seen.insert(link.expose()) {
                    continue;
                }
                match api.link(link).await {
                    Ok(response) => return Ok(read_download(&response)),
                    Err(error) if error.code == ProviderCode::Unreachable => last = error,
                    Err(error) => return Err(error.into()),
                }
            }
            Err::<Download, ProfileError>(last.into())
        }
        .await;
        let mut refresh = self.lock.lock().await;
        current(&refresh, profile, source)?;
        if !valid(&refresh, id, &token) {
            return Err(unknown());
        }
        let mut state = self.state.borrow().clone();
        let account = account_mut(&mut state, id)?;
        match &result {
            Ok(_) => {
                account.notices.remove(&key);
            }
            Err(error) if keeps_config(&error.code) => {
                let run = refresh.runs.get_mut(id).ok_or_else(unknown)?;
                self.refuse(run, account, &error.code);
                if !signed_out(account.state) {
                    account.notices.insert(key, error.code().into());
                }
            }
            Err(_) => return result,
        }
        self.state.send_replace(state);
        result
    }
}

fn current(refresh: &RefreshState, id: &ProfileId, source: &Arc<()>) -> Result<(), ProfileError> {
    if refresh
        .sources
        .get(id)
        .is_some_and(|live| Arc::ptr_eq(live, source))
    {
        Ok(())
    } else {
        Err(unknown())
    }
}

fn valid(refresh: &RefreshState, id: &str, token: &Arc<Secret>) -> bool {
    refresh
        .runs
        .get(id)
        .and_then(|run| run.token.as_ref())
        .is_some_and(|live| Arc::ptr_eq(live, token))
}
