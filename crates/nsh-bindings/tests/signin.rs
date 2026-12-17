use nsh_bindings::{SignInFlow, StepKind};
use nsh_core::prelude::Instance;
use std::sync::Arc;
use testkit::{FakeKernel, FakeProvider};

const EMAIL: &str = "user@example.com";
const PASSWORD: &str = "correct horse battery";

#[tokio::test]
async fn provider_sign_in_through_native_instances() {
    let dir = tempfile::tempdir().unwrap();
    let app = app::App::open(app::AppConfig {
        data_dir: dir.path().into(),
        platform: app::ClientPlatform::Ios,
        backend: Some(Arc::new(FakeKernel::new())),
        credentials: Arc::new(store::secrets::MemoryCredentials::default()),
        login_item: platform::autostart::system().into(),
        icloud: None,
        oauth: None,
        ui_languages: vec![],
        launched_at_login: false,
        elevated_helper: None,
    })
    .unwrap();
    app::App::install_global(app.clone());
    assert_eq!(
        nsh_bindings::Accounts::logo("file:///logo.png".into())
            .await
            .unwrap(),
        None
    );
    let logos = dir.path().join("providers/logos");
    std::fs::create_dir_all(&logos).unwrap();
    let cached = logos.join("ade00700322c74578386e4c846bbb1c7.svg");
    std::fs::write(
        &cached,
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><rect width="1" height="1"/></svg>"#,
    )
    .unwrap();
    let logo = || nsh_bindings::Accounts::logo("https://127.0.0.1:0/logo.svg".into());
    assert_eq!(
        logo().await.unwrap().as_deref(),
        Some(
            "data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSIxIiBoZWlnaHQ9IjEiPjxyZWN0IHdpZHRoPSIxIiBoZWlnaHQ9IjEiLz48L3N2Zz4="
        )
    );
    std::fs::write(cached, b"<html/>").unwrap();
    assert_eq!(logo().await.unwrap(), None);
    let provider =
        FakeProvider::with_config("proxies: [{name: Tokyo, type: ss}]\nrules: ['MATCH,DIRECT']\n")
            .await
            .unwrap();
    let flow = Instance::new(SignInFlow::new(Some(provider.address())));
    provider.respond_next(503, None);
    assert_eq!(
        SignInFlow::probe(flow.clone(), String::new())
            .await
            .err()
            .as_deref(),
        Some("provider_unreachable")
    );
    let site = SignInFlow::probe(flow.clone(), String::new())
        .await
        .unwrap();
    assert_eq!(site.origin, provider.address());
    assert_eq!(site.code_length, 6.);
    assert_eq!(
        SignInFlow::sign_in_password(flow.clone(), EMAIL.into(), "wrong".into())
            .await
            .err()
            .as_deref(),
        Some("provider_sign_in_failed")
    );
    provider.set_two_factor(true);
    let challenge = SignInFlow::sign_in_password(flow.clone(), EMAIL.into(), PASSWORD.into())
        .await
        .unwrap();
    assert_eq!(challenge.kind, StepKind::TwoFactor);
    assert_eq!(challenge.methods, ["totp"]);
    assert!(challenge.expires_at.is_some());
    assert!(app.accounts.view().borrow().rows.is_empty());
    let step = SignInFlow::verify_two_factor(flow.clone(), "246810".into())
        .await
        .unwrap();
    assert_eq!(step.kind, StepKind::Confirm);
    let signed = SignInFlow::complete(flow.clone(), false).await.unwrap();
    assert_eq!(signed.provider.account, EMAIL);
    assert_eq!(
        signed
            .provider
            .subscriptions
            .iter()
            .filter(|sub| sub.usable)
            .count(),
        1
    );
    assert_eq!(signed.provider.subscriptions.len(), 2);
    assert_eq!(signed.provider.active, Some(7.));
    assert!(
        signed
            .profiles
            .rows
            .iter()
            .any(|row| row.active && Some(&row.id) == signed.profiles.active.as_ref())
    );
    assert_eq!(app.accounts.view().borrow().rows[0].id, signed.provider.id);
    flow.dispose();

    let flow = Instance::new(SignInFlow::new(None));
    let site = SignInFlow::probe(flow.clone(), provider.address())
        .await
        .unwrap();
    assert_eq!(site.provider_id, Some(signed.provider.id.clone()));
    SignInFlow::send_email_code(flow.clone(), EMAIL.into())
        .await
        .unwrap();
    let step = SignInFlow::sign_in_email_code(flow.clone(), EMAIL.into(), "123456".into())
        .await
        .unwrap();
    assert_eq!(step.kind, StepKind::Confirm);
    assert_eq!(
        SignInFlow::complete(flow.clone(), false)
            .await
            .unwrap()
            .provider
            .id,
        signed.provider.id
    );
    flow.dispose();
    assert_eq!(
        SignInFlow::probe(flow, provider.address())
            .await
            .err()
            .as_deref(),
        Some("cancelled")
    );
    app.quit(app::QuitReason::Shutdown).await;
}
