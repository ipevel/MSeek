#[cfg(test)]
use std::sync::Arc;
use std::{collections::BTreeSet, path::PathBuf};

pub trait Clock: Send + Sync {
    fn now(&self) -> f64;
}

mod backup_targets;
mod db;
mod profiles;
mod providers;
mod routing;
mod settings;
mod state;
#[cfg(test)]
mod tests;
pub use db::Database;
pub use settings::{Settings, SettingsPatch, SettingsStore};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProfileId(String);
impl Profile {
    pub fn is_manual(&self) -> bool {
        self.id.as_str() == "manual" && matches!(self.kind, ProfileKind::File { path: None })
    }
    pub fn provider_identity(&self) -> Option<(&str, i64)> {
        match &self.kind {
            ProfileKind::Provider {
                provider_id,
                remote_id,
            } => Some((provider_id, *remote_id)),
            _ => None,
        }
    }
}
impl ProfileId {
    pub fn new(value: String) -> Result<Self, StoreError> {
        if value.trim().is_empty()
            || matches!(value.as_str(), "." | ".." | "global")
            || value.contains(['/', '\\', ':'])
            || value.chars().any(char::is_control)
        {
            return Err(StoreError::UnknownProfile);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub enum ProfileKind {
    Subscription { url: String },
    File { path: Option<PathBuf> },
    Provider { provider_id: String, remote_id: i64 },
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    pub kind: ProfileKind,
    pub auto_update_hours: i32,
    pub updated_at: f64,
    pub usage: Option<Usage>,
    pub proxy_count: Option<u32>,
    pub has_override: bool,
    pub in_pool: bool,
    pub has_rules: Option<bool>,
    pub unread: bool,
    pub website: String,
    pub support: String,
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Usage {
    pub upload: u64,
    pub download: u64,
    pub total: u64,
    pub expire: u64,
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct ProfileList {
    pub profiles: Vec<Profile>,
    pub active: Option<ProfileId>,
    pub update_failed: BTreeSet<ProfileId>,
    pub has_global_override: bool,
}

#[derive(Clone)]
pub struct EntityTag {
    pub value: String,
    pub resource: String,
}

#[derive(Clone)]
pub struct ProviderRecord {
    pub id: String,
    pub origin: String,
    pub name: String,
    pub account: String,
    pub user_id: String,
    pub position: u64,
    pub created_at: f64,
    pub updated_at: f64,
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct RoutingState {
    pub mode: Option<String>,
    pub profile_id: Option<ProfileId>,
    pub plan_id: Option<String>,
    pub info_pattern: Option<String>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub fallback: String,
    pub groups: Vec<PlanGroup>,
    pub rules: Vec<PlanRule>,
    pub egress: serde_json::Value,
    pub source_id: Option<String>,
    pub rule_providers: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct PlanGroup {
    pub id: String,
    pub kind: String,
    pub group_type: String,
    pub name: String,
    pub conditions: serde_json::Value,
    pub options: serde_json::Value,
    pub hidden: bool,
}

#[derive(Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct PlanRule {
    pub id: String,
    pub kind: String,
    pub content: serde_json::Value,
    pub target: String,
    pub enabled: bool,
}

#[derive(Clone)]
pub struct Target {
    pub id: String,
    pub provider: String,
    pub account: String,
    pub last_backup_at: Option<f64>,
    pub last_error: Option<String>,
}

#[derive(Default, Clone)]
pub struct RoutingPatch {
    pub mode: Option<Option<String>>,
    pub profile_id: Option<Option<ProfileId>>,
    pub plan_id: Option<Option<String>>,
    pub info_pattern: Option<Option<String>>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct NodeEdits {
    pub proxies: std::collections::BTreeMap<String, serde_json::Value>,
    pub dropped: Option<u32>,
}

pub struct Profiles<'d>(pub &'d Database);

pub struct Routing<'d>(pub &'d Database);

pub struct Providers<'d>(pub &'d Database);
pub struct BackupTargets<'d>(pub &'d Database);
pub struct State<'d>(pub &'d Database);

pub mod secrets;
#[derive(Debug)]
pub enum StoreError {
    Unusable(String),
    ConfigMissing,
    UnknownProfile,
    ProviderAccountConflict,
    UnknownProvider,
    Unwritable(String),
    Sqlite(rusqlite::Error),
}
impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl StoreError {
    pub fn code(&self) -> &str {
        match self {
            Self::ConfigMissing => "config_missing",
            Self::UnknownProfile => "unknown_profile",
            Self::ProviderAccountConflict => "provider_account_conflict",
            Self::UnknownProvider => "provider_unknown",
            Self::Unwritable(_) => "settings_unwritable",
            Self::Unusable(_) | Self::Sqlite(_) => "storage_failed",
        }
    }
}
