use std::collections::BTreeMap;
use store::{Profile, ProfileId, ProfileList, ProviderRecord, secrets::Secret};
use url::Url;
mod types;
pub use types::*;
#[cfg(test)]
mod tests;
#[async_trait::async_trait]
pub trait ProviderApi: Send + Sync {
    async fn site(&self, o: &Origin) -> Result<Site, ProviderError>;
    async fn sign_in_options(&self, o: &Origin) -> Result<SignInOptions, ProviderError>;
    async fn sign_in_password(
        &self,
        o: &Origin,
        identifier: &str,
        password: &str,
    ) -> Result<SignInOutcome, ProviderError>;
    async fn send_email_code(&self, o: &Origin, email: &str) -> Result<(), ProviderError>;
    async fn sign_in_email_code(
        &self,
        o: &Origin,
        email: &str,
        code: &str,
    ) -> Result<SignInOutcome, ProviderError>;
    async fn verify_totp(
        &self,
        c: &TwoFactorChallenge,
        code: &str,
    ) -> Result<Session, ProviderError>;
    async fn account(&self, o: &Origin, token: &Secret) -> Result<Account, ProviderError>;
    async fn sign_out(&self, o: &Origin, token: &Secret) -> Result<(), ProviderError>;
    async fn subscriptions(
        &self,
        o: &Origin,
        token: &Secret,
    ) -> Result<Vec<RemoteSubscription>, ProviderError>;
    async fn subscription(
        &self,
        o: &Origin,
        token: &Secret,
        id: i64,
    ) -> Result<RemoteSubscription, ProviderError>;
    async fn config(
        &self,
        o: &Origin,
        token: &Secret,
        id: i64,
    ) -> Result<net::Response, ProviderError>;
    async fn link(&self, url: &Secret) -> Result<net::Response, ProviderError>;
}

mod api;
pub use api::HttpProviderApi;
pub mod directory;
pub mod sync;
pub mod web;
