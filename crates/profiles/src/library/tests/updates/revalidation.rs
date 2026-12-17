use super::*;

#[tokio::test]
async fn conditional_refresh_across_restart_redirect_and_source_edit() {
    let mut scene = Scene::new(RULES, "en");
    {
        let mut response = scene.fetch.response.lock().unwrap();
        let download = response.as_mut().unwrap();
        download.interval = Some(6);
        download.support = "https://example.com/help".into();
        download.etag.as_mut().unwrap().resource = "redirect-target".into();
    }
    let id = scene.import().await;
    scene.start().await;
    scene.reopen();
    scene.fetch.unchanged();
    let result = scene.due(21600.0).await;
    assert!(!result.changed && !result.applied);
    assert_eq!(
        scene.fetch.tags.lock().unwrap()[0].resource,
        "redirect-target"
    );
    let profile = scene.first();
    assert_eq!(profile.updated_at, scene.clock.now());
    assert_eq!(profile.usage.unwrap().download, 4);
    assert_eq!(profile.support, "https://example.com/help");
    assert_eq!(profile.website, NEXT);
    assert_eq!(scene.reloads(), 0);
    scene.due(0.0).await;
    assert_eq!(scene.fetch.count(), 2);
    scene
        .profiles()
        .edit(
            &id,
            ProfileEdit {
                name: Some("Mine".into()),
                ..hours(12, true)
            },
        )
        .await
        .unwrap();
    {
        let mut response = scene.fetch.response.lock().unwrap();
        let download = response.as_mut().unwrap();
        download.etag = Some(EntityTag {
            value: "second".into(),
            resource: "other-target".into(),
        });
        download.title = "Other".into();
        download.interval = Some(24);
    }
    scene.profiles().update(&id).await.unwrap();
    assert_eq!(scene.first().name, "Mine");
    assert_eq!(scene.first().auto_update_hours, 12);
    scene.fetch.body("not a profile");
    scene.fetch.response.lock().unwrap().as_mut().unwrap().etag = None;
    assert!(scene.profiles().update(&id).await.is_err());
    assert_eq!(scene.text(&id), RULES);
    assert_eq!(scene.tag(&id).unwrap().value, "second");
    scene.fetch.body(RULES);
    {
        let mut response = scene.fetch.response.lock().unwrap();
        let download = response.as_mut().unwrap();
        download.website.clear();
        download.support.clear();
    }
    scene.profiles().update(&id).await.unwrap();
    assert!(scene.tag(&id).is_none());
    assert!(scene.first().website.is_empty() && scene.first().support.is_empty());
    scene.fetch.response.lock().unwrap().as_mut().unwrap().etag = Some(EntityTag {
        value: "third".into(),
        resource: URL.into(),
    });
    scene.profiles().update(&id).await.unwrap();
    assert!(scene.tag(&id).is_some());
    scene
        .profiles()
        .edit(
            &id,
            ProfileEdit {
                auto_update: Some(false),
                ..address(NEXT)
            },
        )
        .await
        .unwrap();
    assert!(
        scene
            .core()
            .store()
            .cached_etag(&id, NEXT)
            .unwrap()
            .is_none()
    );
    scene.profiles().update(&id).await.unwrap();
    assert_eq!(scene.first().auto_update_hours, -12);
    assert_eq!(scene.fetch.requests.lock().unwrap().last().unwrap(), NEXT);
    scene.core().store().delete_config(&id).unwrap();
    scene.profiles().update(&id).await.unwrap();
    assert_eq!(scene.text(&id), RULES);
    assert_eq!(scene.fetch.tags.lock().unwrap().len(), 3);
}

fn download(fields: &[(&'static str, &str)]) -> Download {
    let mut headers = reqwest::header::HeaderMap::new();
    for &(key, value) in fields {
        headers.insert(
            key,
            reqwest::header::HeaderValue::from_bytes(value.as_bytes()).unwrap(),
        );
    }
    subscription::read_download(&net::Response {
        status: 200,
        headers,
        body: RULES.into(),
        final_url: Url::parse(URL).unwrap(),
        truncated: false,
    })
}

#[tokio::test]
async fn import_precedence_and_invalid_links() {
    for (title, interval, name, expected) in [
        ("", "", None, "sub.example.com"),
        ("Café", "", None, "Café"),
        ("名称", "", None, "名称"),
        ("base64:!", "0", None, "fallback"),
        ("plain", "2147483648", None, "plain"),
        ("ignored", "6", Some("Mine"), "Mine"),
    ] {
        let scene = Scene::new(RULES, "en");
        let mut fields = vec![
            ("profile-title", title),
            ("profile-update-interval", interval),
            ("support-url", "file:///bad"),
            ("profile-web-page-url", "https://[invalid"),
        ];
        if expected == "fallback" {
            fields.push(("content-disposition", "attachment; filename=fallback.yaml"));
        }
        *scene.fetch.response.lock().unwrap() = Ok(download(&fields));
        scene
            .profiles()
            .import_url(UrlImport {
                name: name.map(String::from),
                hours: name.map(|_| 12),
                ..request(URL)
            })
            .await
            .unwrap();
        let profile = scene.first();
        assert_eq!(profile.name, expected);
        assert_eq!(profile.auto_update_hours, 12);
        assert!(profile.website.is_empty() && profile.support.is_empty());
    }
}

#[tokio::test]
async fn late_304_from_old_source_does_not_redate_new_address() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    let gate = scene.fetch.pause();
    scene.fetch.unchanged();
    let (result, ()) = tokio::join!(scene.profiles().update(&id), async {
        gate.arrived.notified().await;
        scene.profiles().edit(&id, address(NEXT)).await.unwrap();
        gate.release.notify_one();
    });
    assert!(!result.unwrap().changed);
    assert_eq!(scene.fetch.count(), 2);
    assert_eq!(scene.first().updated_at, 0.0);
    assert!(scene.first().website.is_empty());
}

#[tokio::test]
async fn unsolicited_304_remains_a_download_error() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    scene.profiles().edit(&id, address(NEXT)).await.unwrap();
    *scene.fetch.response.lock().unwrap() =
        Err(ProfileError::new(ProfileCode::HttpError, "HTTP 304"));
    let error = scene.profiles().update(&id).await.err().unwrap();
    assert_eq!(error.code, ProfileCode::HttpError);
    assert_eq!(error.message, "HTTP 304");
    assert!(scene.fetch.tags.lock().unwrap().is_empty());
    assert!(scene.state().list.update_failed.contains(&id));
    assert_eq!(scene.first().updated_at, 0.0);
}

#[tokio::test]
async fn cache_removed_during_a_304_is_fetched_unconditionally() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    let gate = scene.fetch.pause();
    scene.fetch.unchanged();
    let (result, ()) = tokio::join!(scene.profiles().update(&id), async {
        gate.arrived.notified().await;
        scene.core().store().delete_config(&id).unwrap();
        gate.release.notify_one();
    });
    assert!(result.unwrap().changed);
    assert_eq!(scene.fetch.count(), 3);
    assert_eq!(scene.fetch.tags.lock().unwrap().len(), 1);
    assert_eq!(scene.text(&id), RULES);
}

#[tokio::test]
async fn import_form_honors_provider_defaults_and_exposes_links() {
    for typed in [None, Some(12)] {
        let scene = Scene::new(RULES, "en");
        *scene.fetch.response.lock().unwrap() = Ok(download(&[
            ("profile-title", "测试订阅"),
            ("profile-update-interval", "6"),
            ("profile-web-page-url", NEXT),
            ("support-url", URL),
        ]));
        scene
            .profiles()
            .import_url(UrlImport {
                hours: typed,
                ..request(URL)
            })
            .await
            .unwrap();
        let profile = scene.first();
        assert_eq!(profile.name, "测试订阅");
        assert_eq!(profile.auto_update_hours, typed.unwrap_or(6));
        assert_eq!(profile.website, NEXT);
        assert_eq!(profile.support, URL);
    }
}

#[tokio::test]
async fn incomplete_body_does_not_replace_accepted_config_or_etag() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    for message in ["incomplete response", "partial subscription response"] {
        *scene.fetch.response.lock().unwrap() =
            Err(ProfileError::new(ProfileCode::DownloadFailed, message));
        assert_eq!(
            scene.profiles().update(&id).await.err().unwrap().code,
            ProfileCode::DownloadFailed
        );
        assert_eq!(scene.text(&id), RULES);
        assert_eq!(scene.tag(&id).unwrap().value, "v1");
    }
}

#[tokio::test]
async fn offline_import_needs_validation_before_etag_is_reusable() {
    let scene = Scene::new(RULES, "en");
    scene.kernel.set_core_available(false);
    let id = scene.import().await;
    assert!(scene.first().unread && scene.tag(&id).is_none());
    scene.due(86400.0).await;
    assert_eq!(scene.fetch.count(), 1);
    scene.kernel.set_core_available(true);
    scene.profiles().update(&id).await.unwrap();
    assert!(scene.fetch.tags.lock().unwrap().is_empty());
    assert!(!scene.first().unread);
    scene.profiles().update(&id).await.unwrap();
    assert_eq!(scene.fetch.tags.lock().unwrap()[0].value, "v1");
}
