use store::Database;
pub use store::Target;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupError {
    InvalidFormat,
    UnsupportedVersion,
    TooLarge,
    InvalidData,
    Unavailable,
    NotSignedIn,
    NotFound,
    Conflict,
    Storage(String),
    Transfer(String),
    Cancelled,
    Full,
    Unreachable,
    NotAuthorized,
    SignInTimedOut,
    BrowserFailed,
    Credentials,
}
impl BackupError {
    pub fn code(&self) -> &str {
        match self {
            Self::InvalidFormat | Self::InvalidData => "not_a_backup",
            Self::UnsupportedVersion => "newer_backup",
            Self::TooLarge => "too_large",
            Self::Unavailable => "cloud_unavailable",
            Self::NotSignedIn => "not_signed_in",
            Self::NotFound => "backup_missing",
            Self::Conflict => "conflict",
            Self::Storage(_) => "storage_failed",
            Self::Transfer(_) => "cloud_failed",
            Self::Cancelled => "cancelled",
            Self::Full => "cloud_full",
            Self::Unreachable => "cloud_unreachable",
            Self::NotAuthorized => "not_authorized",
            Self::SignInTimedOut => "sign_in_timed_out",
            Self::BrowserFailed => "browser_failed",
            Self::Credentials => "credentials_unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum RestoreMode {
    Replace,
    Merge,
}

#[derive(Clone)]
pub struct Counts {
    pub profiles: u64,
    pub plans: u64,
}

#[derive(Clone)]
pub struct SnapshotInfo {
    pub created_at: f64,
    pub device: String,
    pub app_version: String,
    pub counts: Counts,
}

#[derive(Clone)]
pub struct BackupEntry {
    pub id: String,
    pub info: SnapshotInfo,
    pub size: u64,
}

#[derive(Clone)]
pub struct Outcome {
    pub target: Target,
    pub uploaded: bool,
    pub error: Option<BackupError>,
}

impl From<store::StoreError> for BackupError {
    fn from(error: store::StoreError) -> Self {
        Self::Storage(error.code().into())
    }
}
mod snapshot;
pub use snapshot::{Snapshot, export, restore};

pub mod auto;
pub mod google;
pub mod provider;
pub use auto::AutoBackup;
pub use google::{GoogleDriveProvider, LoopbackRedirect, OAuthRedirect};
pub use provider::{DirectoryProvider, ICloudProvider, MemoryProvider};
#[async_trait::async_trait]
pub trait BackupProvider: Send + Sync {
    fn kind(&self) -> &str;
    async fn sign_in(&self) -> Result<String, BackupError>;
    async fn sign_out(&self) -> Result<(), BackupError>;
    async fn account(&self) -> Option<String>;
    async fn upload(&self, s: &Snapshot) -> Result<BackupEntry, BackupError>;
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError>;
    async fn download(&self, id: &str) -> Result<Snapshot, BackupError>;
    async fn delete(&self, id: &str) -> Result<(), BackupError>;
}

#[async_trait::async_trait]
pub trait ICloudLibrary: Send + Sync {
    async fn status(&self) -> Result<Option<String>, BackupError>;
    async fn save(&self, data: Vec<u8>) -> Result<String, BackupError>;
    async fn list(&self) -> Result<Vec<BackupEntry>, BackupError>;
    async fn download(&self, id: &str) -> Result<Vec<u8>, BackupError>;
    async fn delete(&self, id: &str) -> Result<(), BackupError>;
}
