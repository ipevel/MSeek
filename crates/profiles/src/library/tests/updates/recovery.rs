use super::*;

#[tokio::test]
async fn removing_profiles() {
    let scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    let second = scene.import().await;
    let third = scene.import().await;
    scene.start().await;
    scene.profiles().remove(&second).await.unwrap();
    assert!(matches!(
        scene.core().store().read_config(&second),
        Err(StoreError::ConfigMissing)
    ));
    assert_eq!(scene.reloads(), 1);
    scene.profiles().remove(&first).await.unwrap();
    assert_eq!(scene.stored().active, Some(third));
    assert_eq!(scene.reloads(), 2);
}

#[tokio::test]
async fn removal_states_what_removing_does() {
    let mut scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    let second = scene.import().await;
    scene.reopen();
    let other = scene.profiles().removal(&second).await.unwrap();
    assert!(!other.active && other.successor.is_none() && other.pool_nodes == Some(1));
    let active = scene.profiles().removal(&first).await.unwrap();
    assert!(active.active);
    assert_eq!(active.successor.unwrap().id, second);
    scene.profiles().remove(&second).await.unwrap();
    assert!(
        scene
            .profiles()
            .removal(&first)
            .await
            .unwrap()
            .successor
            .is_none()
    );
}

#[tokio::test]
async fn removing_a_source_detaches_only_the_selected_plan() {
    let scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    let second = scene.import().await;
    let profiles = scene.profiles();
    let plan = scene.core().linked(&first).unwrap().unwrap();
    let other = scene.core().linked(&second).unwrap().unwrap();
    let doc = profiles.get_plan(&plan.id).await.unwrap();
    let view: serde_json::Value = serde_json::from_str(&doc).unwrap();
    assert_eq!(view["source"]["id"], first.as_str());
    assert_eq!(view["readOnly"], true);
    assert!(profiles.update_plan(&plan.id, &doc).await.is_err());
    assert!(profiles.delete_plan(&plan.id).await.is_err());
    let copy = profiles.create_plan("Mine", &plan.id).await.unwrap();
    profiles.update_plan(&copy, &doc).await.unwrap();
    profiles.use_plan(&plan.id, &[]).await.unwrap();
    profiles.remove(&second).await.unwrap();
    assert!(profiles.get_plan(&other.id).await.is_err());
    profiles.remove(&first).await.unwrap();
    assert_eq!(scene.state().routing.plan_id.as_ref(), Some(&plan.id));
    profiles.update_plan(&plan.id, &doc).await.unwrap();
    let detached: serde_json::Value =
        serde_json::from_str(&profiles.get_plan(&plan.id).await.unwrap()).unwrap();
    assert!(detached["source"].is_null());
    assert_eq!(detached["readOnly"], false);
}

#[tokio::test]
async fn reimport_preserves_the_plan_across_restarts() {
    for running in [true, false] {
        for restart in [true, false] {
            let mut scene = Scene::new(RULES, "en");
            let first = scene.import().await;
            if running {
                scene.start().await;
            }
            scene.profiles().remove(&first).await.unwrap();
            let plan = scene.state().routing.plan_id.unwrap();
            if restart {
                scene.reopen();
            }
            let next = scene.import().await;
            assert_eq!(scene.stored().active, Some(next));
            assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
            assert_eq!(Routing(&scene.core().deps.db).plans().unwrap()[0].id, plan);
            assert_eq!(scene.reloads(), if running { 2 } else { 0 });
        }
    }
}

#[tokio::test]
async fn explicit_plan_choice_survives_an_empty_pool() {
    let mut scene = Scene::new(RULES, "en");
    scene.fallback().await;
    let selected = scene
        .profiles()
        .create_plan("Saved", "default")
        .await
        .unwrap();
    scene.profiles().use_plan(&selected, &[]).await.unwrap();
    scene.reopen();
    scene.kernel.start(&scene.plan_config()).await.unwrap();
    scene.import().await;
    assert_eq!(scene.state().routing.plan_id, Some(selected));
    assert!(matches!(
        scene.plan_config().source,
        ConfigSource::Composition(_)
    ));
    assert_eq!(scene.reloads(), 1);
}

#[tokio::test]
async fn an_existing_explicit_plan_is_not_reset_by_deletion() {
    let scene = Scene::new(NODES, "en");
    scene.import().await;
    scene.fetch.body(RULES);
    let id = scene.import().await;
    scene.profiles().remove(&id).await.unwrap();
    scene.import().await;
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn nodes_and_internal_recomposition_keep_the_default() {
    let scene = Scene::new(RULES, "en");
    scene.fallback().await;
    scene.fetch.body(NODES);
    let id = scene.import().await;
    scene
        .profiles()
        .edit(
            &id,
            ProfileEdit {
                name: Some("Nodes".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    scene.profiles().set_in_pool(&id, false).await.unwrap();
    let mut unused = plans::default_plan("Unused");
    unused.id = "unused".into();
    Routing(&scene.core().deps.db).put_plan(&unused).unwrap();
    scene.fetch.body(RULES);
    scene.import().await;
    assert_eq!(scene.state().routing.plan_id.as_deref(), Some("default"));
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn failed_import_keeps_the_running_config() {
    let scene = Scene::new(RULES, "en");
    scene.fallback().await;
    scene.kernel.start(&scene.plan_config()).await.unwrap();
    scene.fetch.body("not a profile");
    assert!(scene.profiles().import_url(request(URL)).await.is_err());
    assert!(scene.stored().profiles.is_empty());
    assert_eq!(scene.reloads(), 0);
    scene.fetch.body(RULES);
    scene.import().await;
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn deferred_import_keeps_the_plan_after_a_failed_start() {
    let mut scene = Scene::new(RULES, "en");
    scene.fallback().await;
    scene.kernel.set_core_available(false);
    let id = scene.import().await;
    assert!(scene.first().unread);
    scene.reopen();
    scene
        .kernel
        .prepare_start(&scene.plan_config().options)
        .await
        .unwrap();
    scene.profiles().update(&id).await.unwrap();
    assert!(!scene.first().unread);
    let config = scene.plan_config();
    scene.kernel.fail_next(
        Op::Start,
        KernelError {
            code: client::ErrorCode::ApplyFailed,
            message: String::new(),
            retryable: false,
        },
    );
    assert!(scene.kernel.start(&config).await.is_err());
    scene.reopen();
    scene.kernel.start(&config).await.unwrap();
    scene.profiles().activate(&id).await.unwrap();
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn removal_changes_only_the_active_source() {
    let scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    let second = scene.import().await;
    scene.import().await;
    scene.profiles().remove(&first).await.unwrap();
    assert_eq!(scene.stored().active, Some(second));
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn failed_profile_edit_keeps_the_original_name() {
    let scene = Scene::new(RULES, "en");
    scene.fallback().await;
    scene.fetch.body(NODES);
    let id = scene.import().await;
    let before = scene.first().name;
    scene.kernel.fail_next(
        Op::Validate,
        KernelError {
            code: client::ErrorCode::InvalidConfig,
            message: String::new(),
            retryable: false,
        },
    );
    let result = scene
        .profiles()
        .edit(
            &id,
            ProfileEdit {
                name: Some("Refused".into()),
                ..Default::default()
            },
        )
        .await;
    assert_eq!(result.err().unwrap().code, ProfileCode::InvalidConfig);
    assert_eq!(scene.first().name, before);
}

#[tokio::test]
async fn invalid_deferred_import_keeps_waiting_for_valid_rules() {
    let scene = Scene::new(RULES, "en");
    scene.fallback().await;
    scene.kernel.set_core_available(false);
    scene.fetch.body("subscription expired");
    let id = scene.import().await;
    scene.kernel.set_core_available(true);
    assert!(scene.profiles().update(&id).await.is_err());
    scene.kernel.start(&scene.plan_config()).await.unwrap();
    assert!(scene.first().unread);
    scene.fetch.body(RULES);
    scene.import().await;
    assert_eq!(scene.state().routing.mode.as_deref(), Some("plan"));
}

#[tokio::test]
async fn rejected_successor_keeps_active_profile_and_content() {
    let scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    let second = scene.import().await;
    scene.start().await;
    scene
        .core()
        .store()
        .write_config(&second, "not a profile", false)
        .unwrap();
    assert!(scene.profiles().remove(&first).await.is_err());
    assert_eq!(scene.text(&first), RULES);
    assert_eq!(scene.stored().active, Some(first));
    assert_eq!(scene.state().list.profiles.len(), 2);
}

#[tokio::test]
async fn restore_rechecks_cached_files_refetches_subscriptions_and_reloads_once() {
    let scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    scene.start().await;
    let path = scene.dir.path().join("local.yaml");
    std::fs::write(&path, RULES).unwrap();
    let mut list = scene.profiles().import_file(&path).await.unwrap();
    std::fs::write(&path, "invalid").unwrap();
    let local = list.profiles[1].id.clone();
    list.active = None;
    scene.fetch.body(NODES);
    let db = scene.core().deps.db.clone();
    let result = scene
        .profiles()
        .restore(Box::new(move || store::Profiles(&db).save(&list)))
        .await
        .unwrap();
    assert_eq!(result.active.as_ref(), Some(&first));
    assert!(result.update_failed.is_empty());
    assert_eq!(scene.text(&local), RULES);
    assert_eq!(scene.text(&first), NODES);
    assert_eq!(scene.reloads(), 2);
    assert!(scene.fetch.tags.lock().unwrap().is_empty());
    scene.fetch.fail();
    let result = scene.profiles().restore(Box::new(|| Ok(()))).await.unwrap();
    assert!(result.update_failed.contains(&first));
    assert_eq!(scene.text(&first), NODES);
}

#[tokio::test]
async fn restore_invalidates_inflight_updates_even_for_the_same_address() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    let gate = scene.fetch.pause();
    scene.fetch.body(OTHER);
    let (result, ()) = tokio::join!(scene.profiles().update(&id), async {
        gate.arrived.notified().await;
        scene.fetch.body(NODES);
        scene.profiles().restore(Box::new(|| Ok(()))).await.unwrap();
        gate.release.notify_one();
    });
    assert!(!result.unwrap().changed);
    assert_eq!(scene.text(&id), NODES);
}
