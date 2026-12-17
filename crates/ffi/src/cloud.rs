use super::{FfiError, ForeignICloud, ForeignOAuthRedirect, PlatformBridge};
use backup::{BackupEntry, BackupError, Counts, ICloudLibrary, OAuthRedirect, SnapshotInfo};
use std::sync::Arc;

struct NativeCloud(Arc<dyn ForeignICloud>);
struct NativeRedirect(Arc<dyn ForeignOAuthRedirect>, String);

impl PlatformBridge {
    pub fn icloud_library(&self) -> Option<Arc<dyn ICloudLibrary>> {
        Some(Arc::new(NativeCloud(self.icloud.clone()?)))
    }
    pub fn oauth_redirect(&self, redirect_uri: String) -> Option<Arc<dyn OAuthRedirect>> {
        Some(Arc::new(NativeRedirect(self.oauth.clone()?, redirect_uri)))
    }
}

fn failure(error: FfiError) -> BackupError {
    match error {
        FfiError::Cancelled => BackupError::Cancelled,
        FfiError::Timeout => BackupError::Unreachable,
        FfiError::Failed { code, .. } => match code.as_str() {
            "cloud_full" => BackupError::Full,
            "not_signed_in" => BackupError::NotSignedIn,
            "backup_missing" => BackupError::NotFound,
            "not_authorized" => BackupError::NotAuthorized,
            "cloud_unreachable" => BackupError::Unreachable,
            _ => BackupError::Unavailable,
        },
        _ => BackupError::Unavailable,
    }
}

#[async_trait::async_trait]
impl OAuthRedirect for NativeRedirect {
    fn redirect_uri(&self) -> String {
        self.1.clone()
    }
    async fn authorize(&self, url: url::Url, state: &str) -> Result<String, BackupError> {
        self.0
            .authorize(url.into(), state.into())
            .await
            .map_err(failure)
    }
}

#[async_trait::async_trait]
impl ICloudLibrary for NativeCloud {
    async fn status(&self) -> Result<Option<String>, BackupError> {
        self.0.status().await.map_err(failure)
    }
    async fn save(&self, data: Vec<u8>) -> Result<String, BackupError> {
        self.0.save(data).await.map_err(failure)
    }
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError> {
        Ok(self
            .0
            .list()
            .await
            .map_err(failure)?
            .into_iter()
            .map(|entry| BackupEntry {
                id: entry.id,
                size: entry.size,
                info: SnapshotInfo {
                    created_at: entry.created_at,
                    device: entry.device,
                    app_version: entry.app_version,
                    counts: Counts {
                        profiles: entry.profiles,
                        plans: entry.plans,
                    },
                },
            })
            .collect())
    }
    async fn download(&self, id: &str) -> Result<Vec<u8>, BackupError> {
        self.0.download(id.into()).await.map_err(failure)
    }
    async fn delete(&self, id: &str) -> Result<(), BackupError> {
        self.0.delete(id.into()).await.map_err(failure)
    }
}
