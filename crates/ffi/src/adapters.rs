use super::*;
use client::KernelBackend;
#[cfg(feature = "foreign")]
use foreign::{Controller, Transport};
use platform::credentials::{CredentialError, CredentialStore, Secret, SystemCredentials};
struct Vault(Arc<dyn ForeignCredentialStore>);

impl PlatformBridge {
    pub fn backend(&self) -> Result<Option<Arc<dyn KernelBackend>>, FfiError> {
        match (&self.transport, &self.tunnel) {
            #[cfg(feature = "foreign")]
            (Some(transport), Some(controller)) => {
                Ok(Some(Arc::new(client::ExtensionBackend::new(
                    Arc::new(Transport(transport.clone())),
                    Arc::new(Controller(controller.clone())),
                ))))
            }
            (None, None) => Ok(None),
            _ => Err(FfiError::NotConfigured),
        }
    }
    pub fn vault(&self) -> Arc<dyn CredentialStore> {
        match &self.credentials {
            Some(store) => Arc::new(Vault(store.clone())),
            None => Arc::new(SystemCredentials),
        }
    }
}

#[cfg(feature = "foreign")]
mod foreign {
    use super::*;
    use client::{KernelError, MessageTransport, TransportError, TunnelController};
    use std::time::Duration;
    pub(super) struct Controller(pub(super) Arc<dyn ForeignTunnelController>);
    pub(super) struct Transport(pub(super) Arc<dyn ForeignMessageTransport>);

    impl From<FfiError> for TransportError {
        fn from(error: FfiError) -> Self {
            match error {
                FfiError::Timeout => Self::Timeout,
                FfiError::Cancelled => Self::Cancelled,
                FfiError::NotConnected => Self::NotConnected,
                FfiError::NotConfigured => Self::NotConfigured,
                FfiError::Failed {
                    code, retryable, ..
                } => Self::Failed(KernelError {
                    message: code.clone(),
                    code: code.into(),
                    retryable,
                }),
            }
        }
    }

    fn millis(limit: Duration) -> u32 {
        limit.as_nanos().div_ceil(1_000_000).min(u32::MAX.into()) as u32
    }

    #[async_trait::async_trait]
    impl MessageTransport for Transport {
        async fn send(&self, request: Vec<u8>, limit: Duration) -> Result<Vec<u8>, TransportError> {
            Ok(self.0.send(request, millis(limit)).await?)
        }
    }

    #[async_trait::async_trait]
    impl TunnelController for Controller {
        async fn activate(&self, limit: Duration) -> Result<(), TransportError> {
            Ok(self.0.activate(millis(limit)).await?)
        }
        async fn start(
            &self,
            limit: Duration,
            options: &client::PlatformTunnelOptions,
        ) -> Result<(), TransportError> {
            let options = PlatformTunnelOptions {
                include_all_networks: options.include_all_networks,
                per_app: options.per_app.clone().map(|policy| match policy {
                    client::PerAppProxy::Include(packages) => PerAppProxy::Include { packages },
                    client::PerAppProxy::Exclude(packages) => PerAppProxy::Exclude { packages },
                }),
            };
            Ok(self.0.start(millis(limit), options).await?)
        }
        async fn stop(&self, limit: Duration) -> Result<(), TransportError> {
            Ok(self.0.stop(millis(limit)).await?)
        }
        async fn status(&self) -> Result<client::TunnelStatus, TransportError> {
            Ok(self.0.status().await?.into())
        }
        async fn deactivate(&self, limit: Duration) -> Result<(), TransportError> {
            Ok(self.0.deactivate(millis(limit)).await?)
        }
    }
}

fn credential_error(error: FfiError) -> CredentialError {
    match error.code() {
        "credentials_denied" => CredentialError::Denied,
        "credentials_unavailable" => CredentialError::Unavailable,
        _ => CredentialError::Failed("credentials_failed".into()),
    }
}
impl CredentialStore for Vault {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
        Ok(self
            .0
            .read(key.into())
            .map_err(credential_error)?
            .map(Secret::new))
    }
    fn write(&self, key: &str, value: &str) -> Result<(), CredentialError> {
        self.0
            .write(key.into(), value.into())
            .map_err(credential_error)
    }
    fn delete(&self, key: &str) -> Result<(), CredentialError> {
        self.0.delete(key.into()).map_err(credential_error)
    }
}
