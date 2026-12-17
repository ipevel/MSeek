use CredentialError::{Failed, Unavailable};
pub use store::secrets::{CredentialError, CredentialStore, MemoryCredentials, Secret};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

pub trait ForeignKeystore: Send + Sync {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError>;
    fn write(&self, key: &str, s: &str) -> Result<(), CredentialError>;
    fn delete(&self, key: &str) -> Result<(), CredentialError>;
}

pub struct AndroidCredentials(pub std::sync::Arc<dyn ForeignKeystore>);
impl CredentialStore for AndroidCredentials {
    fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
        self.0.read(key)
    }
    fn write(&self, key: &str, s: &str) -> Result<(), CredentialError> {
        self.0.write(key, s)
    }
    fn delete(&self, key: &str) -> Result<(), CredentialError> {
        self.0.delete(key)
    }
}

pub struct SystemCredentials;
enum Operation<'a> {
    Read,
    Write(&'a str),
    Delete,
}
type Reply = Result<Option<Secret>, CredentialError>;

fn access(key: &str, operation: Operation<'_>) -> Reply {
    dispatch(key, operation, native)
}

fn dispatch<'a>(
    key: &str,
    operation: Operation<'a>,
    backend: impl FnOnce(&str, Operation<'a>) -> Reply,
) -> Reply {
    if key.is_empty()
        || key.contains('\0')
        || matches!(operation,Operation::Write(value) if value.contains('\0'))
    {
        return Err(Failed("invalid credential".into()));
    }
    backend(key, operation)
}

fn native(key: &str, operation: Operation<'_>) -> Reply {
    if cfg!(test) {
        return Err(Unavailable);
    }
    #[cfg(target_vendor = "apple")]
    return apple(key, operation);
    #[cfg(windows)]
    return windows::access(key, operation);
    #[cfg(target_os = "linux")]
    return linux::access(key, operation);
    #[cfg(not(any(target_vendor = "apple", windows, target_os = "linux")))]
    Err(Unavailable)
}

#[cfg(any(test, target_os = "linux"))]
fn secret_service(address: Option<String>, run: impl FnOnce() -> Reply) -> Reply {
    address
        .filter(|address| !address.is_empty())
        .ok_or(Unavailable)?;
    run()
}

impl CredentialStore for SystemCredentials {
    fn read(&self, key: &str) -> Reply {
        access(key, Operation::Read)
    }
    fn write(&self, key: &str, s: &str) -> Result<(), CredentialError> {
        access(key, Operation::Write(s)).map(drop)
    }
    fn delete(&self, key: &str) -> Result<(), CredentialError> {
        access(key, Operation::Delete).map(drop)
    }
}

#[cfg(target_vendor = "apple")]
fn apple(key: &str, operation: Operation<'_>) -> Reply {
    use security_framework::passwords::*;
    let service = if cfg!(target_os = "macos") {
        product::MACOS_BUNDLE_ID
    } else {
        product::DISPLAY_NAME
    };
    let response = match operation {
        Operation::Read => get_generic_password(service, key).map(Some),
        Operation::Write(value) => {
            set_generic_password(service, key, value.as_bytes()).map(|_| None)
        }
        Operation::Delete => delete_generic_password(service, key).map(|_| None),
    };
    match response {
        Ok(bytes) => bytes
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map(Secret::new)
                    .map_err(|_| Failed("invalid credential encoding".into()))
            })
            .transpose(),
        Err(error) if error.code() == -25300 && !matches!(operation, Operation::Write(_)) => {
            Ok(None)
        }
        Err(error) if matches!(error.code(), -128 | -25293) => Err(CredentialError::Denied),
        Err(_) => Err(Unavailable),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_system_store_goes_through_keyring() {
        let fake = MemoryCredentials::default();
        let backend = |key: &str, operation: Operation<'_>| match operation {
            Operation::Read => fake.read(key),
            Operation::Write(value) => fake.write(key, value).map(|_| None),
            Operation::Delete => fake.delete(key).map(|_| None),
        };
        dispatch("account", Operation::Write("secret"), backend).unwrap();
        let secret = dispatch("account", Operation::Read, backend)
            .unwrap()
            .unwrap();
        assert_eq!(secret.expose(), "secret");
        assert!(!format!("{secret:?}").contains("secret"));
        for _ in 0..2 {
            dispatch("account", Operation::Delete, backend).unwrap();
        }
        assert!(
            dispatch("account", Operation::Read, backend)
                .unwrap()
                .is_none()
        );
    }
    #[test]
    fn keyring_failures_become_credential_errors() {
        for operation in [
            Operation::Read,
            Operation::Write("value"),
            Operation::Delete,
        ] {
            assert_eq!(
                dispatch("key", operation, |_, _| Err(CredentialError::Denied))
                    .unwrap_err()
                    .code(),
                "credentials_denied"
            )
        }
    }
    #[test]
    fn a_locked_system_keyring_is_unavailable() {
        assert_eq!(
            dispatch("key", Operation::Read, |_, _| Err(Unavailable)).unwrap_err(),
            Unavailable
        )
    }
    #[test]
    fn no_session_bus_is_unavailable() {
        assert_eq!(secret_service(None, || panic!()).unwrap_err(), Unavailable)
    }
    #[test]
    fn secret_service_failures_are_unavailable() {
        assert_eq!(
            secret_service(Some("bus".into()), || Err(Unavailable)).unwrap_err(),
            Unavailable
        )
    }
    #[test]
    fn other_programming_errors_are_not_hidden() {
        assert!(matches!(
            dispatch("bad\0key", Operation::Read, |_, _| panic!()),
            Err(Failed(_))
        ))
    }
    #[test]
    fn outside_a_test_the_system_store_is_refused() {
        assert_eq!(SystemCredentials.read("account").unwrap_err(), Unavailable)
    }
}
