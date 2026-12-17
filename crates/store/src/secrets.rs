use std::{collections::HashMap, sync::Mutex};

#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct Secret {
    value: String,
}
impl std::fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}
impl Secret {
    pub fn new(value: String) -> Self {
        Self { value }
    }

    pub fn expose(&self) -> &str {
        &self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialError {
    Unavailable,
    Denied,
    Failed(String),
}
impl CredentialError {
    pub fn code(&self) -> &str {
        match self {
            Self::Unavailable => "credentials_unavailable",
            Self::Denied => "credentials_denied",
            Self::Failed(_) => "credentials_failed",
        }
    }
}

pub trait CredentialStore: Send + Sync {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError>;
    fn write(&self, key: &str, s: &str) -> Result<(), CredentialError>;
    fn delete(&self, key: &str) -> Result<(), CredentialError>;
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Session {
    token: String,
    user_id: String,
}

fn session(text: &str) -> Option<Secret> {
    let value: Session = serde_json::from_str(text).ok()?;
    if value.token.is_empty() || value.user_id.is_empty() {
        return None;
    }
    serde_json::to_string(&value).ok().map(Secret::new)
}

pub struct ProviderTokens<'a>(pub &'a dyn CredentialStore);
impl ProviderTokens<'_> {
    pub fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
        Ok(self
            .0
            .read(&format!("provider:{key}"))?
            .and_then(|secret| session(secret.expose())))
    }

    pub fn write(&self, key: &str, s: &str) -> Result<(), CredentialError> {
        let grant =
            session(s).ok_or_else(|| CredentialError::Failed("invalid provider session".into()))?;
        self.0.write(&format!("provider:{key}"), grant.expose())
    }

    pub fn delete(&self, key: &str) -> Result<(), CredentialError> {
        self.0.delete(&format!("provider:{key}"))
    }
}

pub struct GoogleToken<'a>(pub &'a dyn CredentialStore);
impl GoogleToken<'_> {
    pub fn read(&self) -> Result<Option<Secret>, CredentialError> {
        self.0.read("google-drive")
    }
    pub fn write(&self, grant: &Secret) -> Result<(), CredentialError> {
        self.0.write("google-drive", grant.expose())
    }
    pub fn delete(&self) -> Result<(), CredentialError> {
        self.0.delete("google-drive")
    }
}

#[derive(Default)]
pub struct MemoryCredentials {
    values: Mutex<HashMap<String, Secret>>,
}
impl CredentialStore for MemoryCredentials {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
        Ok(self
            .values
            .lock()
            .map_err(|_| CredentialError::Unavailable)?
            .get(key)
            .cloned())
    }
    fn write(&self, key: &str, s: &str) -> Result<(), CredentialError> {
        self.values
            .lock()
            .map_err(|_| CredentialError::Unavailable)?
            .insert(key.into(), Secret::new(s.into()));
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), CredentialError> {
        self.values
            .lock()
            .map_err(|_| CredentialError::Unavailable)?
            .remove(key);
        Ok(())
    }
}
