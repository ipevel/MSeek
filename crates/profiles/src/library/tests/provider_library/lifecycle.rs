use super::*;

#[tokio::test]
async fn a_sync_downloads_usable_subscriptions_without_a_config() {
    let fixture = Fixture::new();
    let id = fixture.sign().await;
    assert!(fixture.accounts().sync(&id).await.unwrap().changed);
    let seven = fixture.seven();
    assert_eq!(seven.auto_update_hours, 24);
    assert_eq!(seven.updated_at, fixture.scene.clock.now());
    assert!(seven.usage.is_some());
    assert_eq!(fixture.config(), RULES);
    assert_eq!(fixture.scene.stored().profiles[1].updated_at, 0.0);
    assert_eq!(fixture.summary().synced_at, Some(seven.updated_at));
    fixture.accounts().sync(&id).await.unwrap();
    assert_eq!(fixture.api.count("config"), 1);
    fixture.api.change(|sub| sub.updated_at += 1.0);
    fixture.accounts().sync(&id).await.unwrap();
    assert_eq!(fixture.api.count("config"), 2);
}

#[tokio::test]
async fn a_sync_adds_renames_and_marks_missing() {
    let fixture = Fixture::new();
    let id = fixture.sync().await;
    let local = fixture.scene.import().await;
    *fixture.api.subs.lock().unwrap() = vec![sub(12), sub(7)];
    let list = fixture
        .accounts()
        .sync(&id)
        .await
        .unwrap()
        .profiles
        .profiles;
    assert_eq!(list[0].name, "专业版 · #7");
    assert_eq!(list[1].name, "Basic");
    assert_eq!(list[2].name, "专业版 · #12");
    assert_eq!(list[3].id, local);
    assert!(list[2].updated_at > 0.0);
    assert_eq!(
        fixture.summary().notices[&9],
        "provider_subscription_missing"
    );
    assert_eq!(
        fixture
            .profiles()
            .remove(&list[0].id)
            .await
            .err()
            .unwrap()
            .code,
        ProfileCode::AccountProfile
    );
    fixture.profiles().remove(&list[1].id).await.unwrap();
    assert!(fixture.summary().notices.is_empty());
    assert_eq!(fixture.scene.stored().profiles.len(), 3);
}

#[tokio::test]
async fn the_language_follows_into_names() {
    let fixture = Fixture::new();
    fixture.sign().await;
    fixture.api.change(|sub| sub.plan_name = "Pro".into());
    fixture.accounts().sync_all(Duration::ZERO).await;
    assert_eq!(fixture.seven().name, "Pro");
    assert_eq!(fixture.summary().subscriptions[0].plan_name, "Pro");
}

#[tokio::test]
async fn a_config_comes_the_way_billing_says() {
    for access in ["both", "app", "link"] {
        let fixture = Fixture::new();
        fixture.api.change(|sub| sub.access = access.into());
        fixture.sync().await;
        assert_eq!(fixture.config(), RULES);
        assert_eq!(fixture.api.count("detail"), 1);
        assert_eq!(fixture.api.count("config"), usize::from(access != "link"));
        assert_eq!(fixture.api.count("link"), usize::from(access == "link"));
    }
}

#[tokio::test]
async fn the_link_serves_when_the_app_may_not() {
    let fixture = Fixture::new();
    fixture.api.fail("config", ProviderCode::AppDisabled);
    fixture.sync().await;
    assert_eq!(fixture.api.count("config"), 1);
    assert_eq!(fixture.api.count("link"), 1);
    assert_eq!(fixture.config(), RULES);
}

#[tokio::test]
async fn a_link_that_cannot_be_reached_falls_back_to_its_mirrors() {
    let fixture = Fixture::new();
    fixture.api.change(|sub| sub.access = "link".into());
    fixture.api.fail("link", ProviderCode::Unreachable);
    fixture.sync().await;
    assert_eq!(fixture.api.count("link"), 1);
    assert_eq!(fixture.api.count("mirror"), 1);
    assert_eq!(fixture.config(), RULES);
}

#[tokio::test]
async fn billing_that_refuses_a_download_keeps_the_last_config() {
    for code in [
        ProviderCode::SubscriptionExpired,
        ProviderCode::SubscriptionDisabled,
        ProviderCode::SubscriptionUnusable,
        ProviderCode::SubscriptionMissing,
        ProviderCode::LinkUnavailable,
    ] {
        let fixture = Fixture::new();
        fixture.sync().await;
        let seven = fixture.seven();
        match code {
            ProviderCode::SubscriptionMissing => {
                fixture.api.subs.lock().unwrap().remove(0);
            }
            ProviderCode::LinkUnavailable => {
                fixture.api.fail("config", ProviderCode::AppDisabled);
                fixture.api.fail("link", code);
            }
            _ => fixture.api.change(|sub| {
                sub.usable = false;
                sub.status = match code {
                    ProviderCode::SubscriptionExpired => "expired",
                    ProviderCode::SubscriptionDisabled => "disabled",
                    _ => "active",
                }
                .into();
            }),
        }
        let refused = fixture.profiles().update(&seven.id).await.err().unwrap();
        assert_eq!(refused.code(), error(code).code());
        assert_eq!(fixture.summary().notices[&7], refused.code());
        assert!(fixture.scene.state().list.update_failed.is_empty());
        assert_eq!(fixture.seven().updated_at, seven.updated_at);
        let details = fixture.api.count("detail");
        fixture.scene.clock.advance(25.0 * 3600.0);
        fixture.profiles().update_due().await;
        assert_eq!(fixture.api.count("detail"), details);
        assert_eq!(fixture.config(), RULES);
    }
}

#[tokio::test]
async fn a_renewal_seen_by_a_sync_updates_a_held_profile() {
    let fixture = Fixture::new();
    let id = fixture.sync().await;
    fixture.api.change(|sub| sub.usable = false);
    assert!(
        fixture
            .profiles()
            .update(&fixture.seven().id)
            .await
            .is_err()
    );
    fixture.accounts().sync(&id).await.unwrap();
    assert_eq!(fixture.api.count("config"), 1);
    fixture.scene.clock.advance(60.0);
    fixture.api.change(|sub| {
        sub.usable = true;
        sub.updated_at += 1.0;
    });
    fixture.accounts().sync(&id).await.unwrap();
    assert_eq!(fixture.api.count("config"), 2);
    assert_eq!(fixture.seven().updated_at, fixture.scene.clock.now());
    assert!(fixture.summary().notices.is_empty());
}

#[tokio::test]
async fn a_refused_session_needs_signing_in_and_keeps_the_profiles() {
    let mut fixture = Fixture::new();
    let id = fixture.sync().await;
    fixture.api.fail("detail", ProviderCode::SignInRequired);
    assert_eq!(
        fixture
            .profiles()
            .update(&fixture.seven().id)
            .await
            .err()
            .unwrap()
            .code,
        ProfileCode::ProviderSignInRequired
    );
    assert!(fixture.token(&id).is_none());
    assert_eq!(fixture.summary().state, ProviderState::SignInRequired);
    let calls = fixture.api.calls.lock().unwrap().len();
    fixture.scene.clock.advance(90000.0);
    fixture.profiles().update_due().await;
    assert!(
        fixture
            .profiles()
            .update(&fixture.seven().id)
            .await
            .is_err()
    );
    assert_eq!(fixture.api.calls.lock().unwrap().len(), calls);
    assert_eq!(fixture.config(), RULES);
    assert!(fixture.scene.state().list.update_failed.is_empty());
    fixture.scene.reopen();
    assert_eq!(fixture.summary().state, ProviderState::SignInRequired);
}

#[tokio::test]
async fn a_disabled_account_keeps_the_profiles() {
    let fixture = Fixture::new();
    let id = fixture.sync().await;
    fixture.api.fail("list", ProviderCode::AccountDisabled);
    assert_eq!(
        fixture.accounts().sync(&id).await.err().unwrap().code,
        ProfileCode::ProviderAccountDisabled
    );
    assert!(fixture.token(&id).is_none());
    assert_eq!(fixture.summary().state, ProviderState::AccountDisabled);
    assert_eq!(fixture.summary().error, "provider_account_disabled");
    assert_eq!(fixture.config(), RULES);
    assert_eq!(
        fixture
            .profiles()
            .update(&fixture.seven().id)
            .await
            .err()
            .unwrap()
            .code,
        ProfileCode::ProviderAccountDisabled
    );
}

#[tokio::test]
async fn a_locked_credential_store_is_read_again_at_the_next_sync() {
    let mut fixture = Fixture::new();
    let id = fixture.sync().await;
    fixture.vault.locked.store(true, Ordering::Relaxed);
    fixture.scene.reopen();
    assert_eq!(
        fixture.accounts().sync(&id).await.err().unwrap().code,
        ProfileCode::CredentialsUnavailable
    );
    assert_eq!(fixture.summary().error, "credentials_unavailable");
    assert_eq!(
        fixture.summary().state,
        ProviderState::CredentialsUnavailable
    );
    fixture.scene.clock.advance(90000.0);
    assert!(!account_ops::eligible(
        &fixture.seven(),
        &fixture.accounts().summaries(),
        fixture.scene.clock.now()
    ));
    fixture.vault.locked.store(false, Ordering::Relaxed);
    fixture.profiles().update_due().await;
    assert_eq!(fixture.summary().state, ProviderState::SignedIn);
}

#[tokio::test]
async fn a_rate_limit_waits_as_long_as_the_provider_asks() {
    let fixture = Fixture::new();
    let id = fixture.sign().await;
    fixture.api.fail("list", ProviderCode::RateLimited);
    for _ in 0..2 {
        assert_eq!(
            fixture.accounts().sync(&id).await.err().unwrap().code,
            ProfileCode::ProviderRateLimited
        );
    }
    fixture.api.failures.lock().unwrap().clear();
    fixture.accounts().watch(&id).await;
    fixture.scene.clock.advance(599.0);
    fixture.accounts().sync_all(Duration::ZERO).await;
    assert_eq!(fixture.api.count("list"), 2);
    fixture.scene.clock.advance(1.0);
    fixture.profiles().update_due().await;
    assert_eq!(fixture.api.count("list"), 3);
    assert!(fixture.summary().error.is_empty());
}

#[tokio::test]
async fn when_syncs_happen() {
    let mut fixture = Fixture::new();
    let id = fixture.sign().await;
    async fn tick(fixture: &Fixture, elapsed: f64, age: u64, count: usize) {
        fixture.scene.clock.advance(elapsed);
        fixture.accounts().sync_all(Duration::from_secs(age)).await;
        assert_eq!(fixture.api.count("list"), count);
    }
    tick(&fixture, 1799.0, 1800, 1).await;
    tick(&fixture, 1.0, 1800, 2).await;
    fixture.api.fail("list", ProviderCode::Unreachable);
    tick(&fixture, 1800.0, 1800, 3).await;
    assert_eq!(fixture.summary().error, "provider_unreachable");
    for (elapsed, count) in [(299.0, 3), (1.0, 4), (1799.0, 4), (1.0, 5)] {
        tick(&fixture, elapsed, 1800, count).await;
    }
    fixture.api.failures.lock().unwrap().clear();
    tick(&fixture, 1800.0, 1800, 6).await;
    assert!(fixture.summary().error.is_empty());
    fixture.accounts().watch(&id).await;
    tick(&fixture, 59.0, 1800, 6).await;
    tick(&fixture, 1.0, 1800, 7).await;
    for count in 8..=15 {
        tick(&fixture, 60.0, 1800, count).await;
    }
    tick(&fixture, 60.0, 1800, 15).await;
    tick(&fixture, 0.0, 0, 16).await;
    tick(&fixture, 0.0, 60, 16).await;
    tick(&fixture, 60.0, 60, 17).await;
    fixture.scene.reopen();
    tick(&fixture, 0.0, 1800, 18).await;
}

#[tokio::test]
async fn the_profiles_timer_drives_the_sync() {
    let mut fixture = Fixture::new();
    fixture.sign().await;
    fixture.scene.reopen();
    fixture.scene.kernel.set_core_available(false);
    fixture.profiles().update_due().await;
    assert_eq!(fixture.api.count("list"), 2);
    assert_eq!(fixture.summary().synced_at, Some(fixture.scene.clock.now()));
}

#[tokio::test]
async fn using_a_subscription_downloads_and_activates_it() {
    let fixture = Fixture::new();
    let id = fixture.sign().await;
    let list = fixture.accounts().use_subscription(&id, 7).await.unwrap();
    assert_eq!(list.active, Some(fixture.seven().id));
    assert_eq!(fixture.config(), RULES);
    assert_eq!(fixture.summary().active, Some(7));
    assert!(
        fixture
            .scene
            .core()
            .linked(&fixture.seven().id)
            .unwrap()
            .is_some()
    );
    assert_eq!(fixture.scene.state().routing.mode.as_deref(), Some("plan"));
    for (key, code) in [
        (9, ProfileCode::ProviderSubscriptionExpired),
        (13, ProfileCode::ProviderSubscriptionMissing),
    ] {
        assert_eq!(
            fixture
                .accounts()
                .use_subscription(&id, key)
                .await
                .err()
                .unwrap()
                .code,
            code
        );
    }
}

#[tokio::test]
async fn a_providers_profile_keeps_its_name_and_has_no_link() {
    let fixture = Fixture::new();
    fixture.sign().await;
    let key = fixture.seven().id;
    for edit in [
        ProfileEdit {
            name: Some("rename".into()),
            ..Default::default()
        },
        ProfileEdit {
            url: Some(URL.into()),
            ..Default::default()
        },
    ] {
        assert_eq!(
            fixture
                .profiles()
                .edit(&key, edit)
                .await
                .err()
                .unwrap()
                .code,
            ProfileCode::AccountProfile
        );
    }
    fixture
        .profiles()
        .edit(
            &key,
            ProfileEdit {
                hours: Some(6),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(fixture.seven().auto_update_hours, 6);
    for (enabled, hours) in [(false, -6), (true, 6)] {
        fixture
            .profiles()
            .set_auto_update(&key, enabled)
            .await
            .unwrap();
        assert_eq!(fixture.seven().auto_update_hours, hours);
    }
}

#[tokio::test]
async fn a_rejected_successor_keeps_the_config_but_not_the_revoked_session() {
    let fixture = Fixture::new();
    fixture.scene.import().await;
    let id = fixture.sign().await;
    fixture.accounts().use_subscription(&id, 7).await.unwrap();
    fixture.scene.start().await;
    fixture
        .scene
        .core()
        .store()
        .write_override(None, "invalid: [")
        .unwrap();
    assert!(fixture.accounts().sign_out(&id).await.is_err());
    assert_eq!(fixture.summary().state, ProviderState::SignInRequired);
    assert!(fixture.token(&id).is_none());
    assert_eq!(fixture.scene.stored().active, Some(fixture.seven().id));
    assert_eq!(fixture.config(), RULES);
}

#[tokio::test]
async fn signing_out_removes_the_providers_profiles() {
    for online in [true, false] {
        let fixture = Fixture::new();
        let local = fixture.scene.import().await;
        let id = fixture.sign().await;
        fixture.accounts().use_subscription(&id, 7).await.unwrap();
        fixture.scene.start().await;
        let seven = fixture.seven();
        let preview = fixture.accounts().sign_out_removal(&id).await.unwrap();
        assert!(preview.active);
        assert_eq!(preview.profiles.len(), 2);
        assert_eq!(preview.successor.unwrap().id, local);
        if !online {
            fixture.api.fail("out", ProviderCode::Unreachable);
        }
        let before = fixture.scene.reloads();
        let list = fixture.accounts().sign_out(&id).await.unwrap();
        assert_eq!(list.active, Some(local));
        assert_eq!(fixture.scene.reloads(), before + 1);
        assert_eq!(fixture.scene.stored().profiles.len(), 1);
        assert!(fixture.scene.core().store().read_config(&seven.id).is_err());
        assert!(fixture.store().providers().unwrap().is_empty());
        assert!(fixture.store().subscriptions(&id).unwrap().is_empty());
        assert!(fixture.token(&id).is_none());
        assert!(fixture.accounts().summaries().is_empty());
        assert_eq!(fixture.api.count("out"), 1);
        assert_eq!(
            fixture.accounts().sync(&id).await.err().unwrap().code,
            ProfileCode::ProviderUnknown
        );
    }
}

#[tokio::test]
async fn a_restore_takes_up_the_providers_and_reads_their_configs_again() {
    let fixture = Fixture::new();
    fixture.sync().await;
    fixture
        .profiles()
        .restore(Box::new(|| Ok(())))
        .await
        .unwrap();
    assert_eq!(fixture.summary().state, ProviderState::SignedIn);
    assert_eq!(fixture.summary().subscriptions.len(), 2);
    assert_eq!(
        fixture.summary().notices[&9],
        "provider_subscription_expired"
    );
    assert_eq!(fixture.api.count("config"), 2);
    assert!(fixture.scene.state().list.update_failed.is_empty());
}

#[tokio::test]
async fn a_restored_provider_needs_signing_in_and_relinks_its_profiles() {
    let fixture = Fixture::new();
    let db = fixture.scene.core().deps.db.clone();
    let mut list = fixture.scene.stored();
    fixture
        .profiles()
        .restore(Box::new(move || {
            let record = store::ProviderRecord {
                id: "restored".into(),
                origin: ADDRESS.into(),
                name: "Provider".into(),
                account: EMAIL.into(),
                user_id: "user".into(),
                position: 0,
                created_at: 1.0,
                updated_at: 1.0,
            };
            Providers(&db).add(&record)?;
            list = accounts::sync::reconcile(&list, &record, &[sub(7), sub(9)], 1.0).profiles;
            for (profile, id) in list.profiles.iter_mut().zip([7, 9]) {
                profile.id = ProfileId::new(format!("restored-{id}"))?;
            }
            store::Profiles(&db).save(&list)
        }))
        .await
        .unwrap();
    assert_eq!(fixture.summary().state, ProviderState::SignInRequired);
    assert!(fixture.summary().notices.is_empty());
    assert!(fixture.api.calls.lock().unwrap().is_empty());
    assert!(fixture.scene.state().list.update_failed.is_empty());
    assert_eq!(fixture.sign().await, "restored");
    assert_eq!(fixture.seven().id.as_str(), "restored-7");
    assert_eq!(fixture.scene.stored().profiles[1].id.as_str(), "restored-9");
    fixture.accounts().sync("restored").await.unwrap();
    assert_eq!(fixture.config(), RULES);
}

#[tokio::test]
async fn a_restore_without_a_provider_deletes_its_session() {
    let fixture = Fixture::new();
    let empty = fixture.scene.stored();
    let id = fixture.sign().await;
    let db = fixture.scene.core().deps.db.clone();
    let removed = id.clone();
    fixture
        .profiles()
        .restore(Box::new(move || {
            store::Profiles(&db).save(&empty)?;
            Providers(&db).delete(&removed)
        }))
        .await
        .unwrap();
    assert!(fixture.accounts().summaries().is_empty());
    assert!(fixture.token(&id).is_none());
    assert!(fixture.scene.stored().profiles.is_empty());
}

#[tokio::test]
async fn sessions_and_links_reach_neither_the_database_nor_a_log() {
    let fixture = Fixture::new();
    fixture.api.change(|sub| sub.access = "link".into());
    let id = fixture.sync().await;
    assert!(fixture.token(&id).is_some());
    assert_eq!(fixture.config(), RULES);
    let summary = fixture.summary();
    assert!(
        summary
            .subscriptions
            .iter()
            .all(|sub| sub.url.is_none() && sub.urls.is_empty())
    );
    let debug = format!("{:?} {:?}", summary.subscriptions, session(false));
    for secret in [SESSION, PRIMARY, MIRROR] {
        assert!(!debug.contains(secret));
        for entry in std::fs::read_dir(fixture.scene.dir.path()).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                assert!(
                    !std::fs::read(path)
                        .unwrap()
                        .windows(secret.len())
                        .any(|bytes| bytes == secret.as_bytes())
                );
            }
        }
    }
}

#[tokio::test]
async fn a_provider_profile_updates_through_its_account() {
    let fixture = Fixture::new();
    fixture.sign().await;
    let key = fixture.seven().id;
    assert!(matches!(fixture.seven().kind, ProfileKind::Provider { .. }));
    fixture.profiles().update(&key).await.unwrap();
    assert_eq!(fixture.api.count("config"), 1);
    fixture.scene.clock.advance(86400.0);
    fixture.profiles().update_due().await;
    assert_eq!(fixture.api.count("config"), 2);
    assert!(fixture.scene.fetch.requests.lock().unwrap().is_empty());
}
