use super::*;

const SESSION: &str = r#"{"token":"bearer-secret-0123456789abcdef","user_id":"user-1"}"#;
const OTHER: &str = r#"{"token":"other","user_id":"user-9"}"#;

#[test]
fn a_provider_session_round_trips_under_its_provider() {
    let vault = MemoryCredentials::default();
    let tokens = ProviderTokens(&vault);
    assert!(tokens.read("p1").unwrap().is_none());
    tokens.write("p1", SESSION).unwrap();
    tokens.write("p2", OTHER).unwrap();
    let stored = vault.read("provider:p1").unwrap().unwrap();
    assert_eq!(stored.expose(), SESSION);
    assert!(stored.expose().encode_utf16().count() * 2 < 2560);
    assert_eq!(tokens.read("p1").unwrap().unwrap().expose(), SESSION);
    let renewed = r#"{"token":"renewed","user_id":"user-1"}"#;
    tokens.write("p1", renewed).unwrap();
    assert_eq!(tokens.read("p1").unwrap().unwrap().expose(), renewed);
    tokens.delete("p1").unwrap();
    tokens.delete("p1").unwrap();
    assert!(tokens.read("p1").unwrap().is_none());
    assert_eq!(tokens.read("p2").unwrap().unwrap().expose(), OTHER);
}

#[test]
fn a_provider_token_is_never_shown() {
    let vault = MemoryCredentials::default();
    let tokens = ProviderTokens(&vault);
    tokens.write("p1", SESSION).unwrap();
    assert_eq!(
        format!("{:?}", tokens.read("p1").unwrap()),
        "Some([REDACTED])"
    );
    let error = tokens.write("p1", "bearer-secret").unwrap_err();
    assert!(!format!("{error:?}").contains("bearer-secret"));
}

#[test]
fn a_session_this_version_cannot_read_is_none() {
    let vault = MemoryCredentials::default();
    for invalid in [
        "not json",
        "[]",
        "{}",
        r#"{"token":"t"}"#,
        r#"{"user_id":"u"}"#,
        r#"{"token":"","user_id":"u"}"#,
        r#"{"token":"t","user_id":""}"#,
        r#"{"token":1,"user_id":"u"}"#,
    ] {
        vault.write("provider:p1", invalid).unwrap();
        assert!(ProviderTokens(&vault).read("p1").unwrap().is_none());
    }
}

#[test]
fn later_fields_of_a_session_are_ignored() {
    let vault = MemoryCredentials::default();
    vault
        .write(
            "provider:p1",
            r#"{"token":"other", "later":true, "user_id":"user-9"}"#,
        )
        .unwrap();
    assert_eq!(
        ProviderTokens(&vault).read("p1").unwrap().unwrap().expose(),
        OTHER
    );
}

#[test]
fn an_empty_session_is_not_stored() {
    let vault = MemoryCredentials::default();
    for empty in [
        r#"{"token":"","user_id":"u"}"#,
        r#"{"token":"t","user_id":""}"#,
    ] {
        assert!(ProviderTokens(&vault).write("p1", empty).is_err());
        assert!(vault.read("provider:p1").unwrap().is_none());
    }
}

#[test]
fn a_locked_store_is_unavailable_not_signed_out() {
    struct Lockable(Option<MemoryCredentials>);
    impl Lockable {
        fn vault(&self) -> Result<&MemoryCredentials, CredentialError> {
            self.0.as_ref().ok_or(CredentialError::Unavailable)
        }
    }
    impl CredentialStore for Lockable {
        fn read(&self, key: &str) -> Result<Option<Secret>, CredentialError> {
            self.vault()?.read(key)
        }
        fn write(&self, key: &str, value: &str) -> Result<(), CredentialError> {
            self.vault()?.write(key, value)
        }
        fn delete(&self, key: &str) -> Result<(), CredentialError> {
            self.vault()?.delete(key)
        }
    }
    let mut vault = Lockable(Some(MemoryCredentials::default()));
    ProviderTokens(&vault).write("p1", SESSION).unwrap();
    let saved = vault.0.take();
    let tokens = ProviderTokens(&vault);
    for error in [
        tokens.read("p1").unwrap_err(),
        tokens.write("p1", OTHER).unwrap_err(),
        tokens.delete("p1").unwrap_err(),
    ] {
        assert_eq!(error.code(), "credentials_unavailable");
    }
    vault.0 = saved;
    assert_eq!(
        ProviderTokens(&vault).read("p1").unwrap().unwrap().expose(),
        SESSION
    );
}

#[test]
fn google_grants_are_separate_from_provider_sessions() {
    let vault = MemoryCredentials::default();
    let google = GoogleToken(&vault);
    ProviderTokens(&vault)
        .write("google-drive", SESSION)
        .unwrap();
    assert!(google.read().unwrap().is_none());
    google.write(&Secret::new("grant".into())).unwrap();
    assert_eq!(
        vault.read("google-drive").unwrap().unwrap().expose(),
        "grant"
    );
    google.delete().unwrap();
    assert!(google.read().unwrap().is_none());
    assert!(
        ProviderTokens(&vault)
            .read("google-drive")
            .unwrap()
            .is_some()
    );
}
