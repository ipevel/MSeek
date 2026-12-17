#[test]
fn error_text_accepts_null_and_omitted_retry_delays() {
    for delay in [r#", "retryAfterS": null"#, ""] {
        let json =
            format!(r#"{{"code":"extension_busy","message":"Busy","retryable":true{delay}}}"#);
        let error = nsh_core::element::from_json(&json.parse().unwrap()).unwrap();
        assert_eq!(nsh_bindings::I18n::error_text(error), "Busy");
    }
}

#[test]
fn declarations() {
    let registry = nsh_bindings::registry();
    assert_eq!(registry.undocumented(), Vec::<String>::new());
    let actual = nsh_core::element::declarations(&registry, &[]);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mseek.d.ts");
    if std::env::var_os("UPDATE_NSH_SNAPSHOT").is_some() {
        std::fs::write(path, &actual).unwrap();
    }
    assert_eq!(actual, std::fs::read_to_string(path).unwrap());
}

#[tokio::test]
async fn profile_changes_require_an_open_library() {
    use nsh_bindings::Profiles;
    assert!(Profiles::set_enabled("test".into(), true).await.is_err());
    assert!(Profiles::set_in_pool("test".into(), false).await.is_err());
    assert!(Profiles::nodes("manual".into()).await.is_err());
    assert!(Profiles::add_manual_node("{}".into()).await.is_err());
    assert!(
        Profiles::edit_manual_node("old".into(), "{}".into())
            .await
            .is_err()
    );
    assert!(Profiles::remove_manual_node("old".into()).await.is_err());
    assert!(Profiles::check_template(false).await.is_err());
}

#[tokio::test]
async fn plans_require_an_open_library() {
    use nsh_bindings::Plans;
    assert!(Plans::list().await.is_err());
    assert!(Plans::get("default".into()).await.is_err());
    assert!(Plans::create("test".into(), String::new()).await.is_err());
    assert!(Plans::update("test".into(), String::new()).await.is_err());
    assert!(Plans::use_plan("default".into(), vec![]).await.is_err());
    assert!(Plans::delete("test".into()).await.is_err());
    assert!(Plans::restore().await.is_err());
}

#[tokio::test]
async fn app_calls_before_open_are_safe() {
    use nsh_bindings::{App, LinkKind, Page, QuitReason};
    assert!(!App::installed());
    App::set_foreground(true);
    App::set_page(Page::Profiles);
    assert_eq!(
        App::handle_link("mseek://install".into()).kind,
        LinkKind::Ignored
    );
    assert_eq!(
        App::quit(QuitReason::User).await.unwrap_err(),
        "unavailable"
    );
}
