use super::*;
use subscription::NotModified;
use tokio::sync::Notify;

mod recovery;
mod revalidation;

const OTHER: &str = "proxies: [{name: Paris, type: ss}]\nrules: ['MATCH,REJECT']\n";
const NEXT: &str = "https://new.example/sub";

#[derive(Default)]
pub(super) struct Gate {
    arrived: Notify,
    release: Notify,
}

impl Fetch {
    pub(super) async fn wait(&self) {
        let gate = self.pause.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.arrived.notify_one();
            gate.release.notified().await;
        }
    }

    fn pause(&self) -> Arc<Gate> {
        let gate = Arc::new(Gate::default());
        *self.pause.lock().unwrap() = Some(gate.clone());
        gate
    }

    fn unchanged(&self) {
        *self.not_modified.lock().unwrap() = Some(NotModified {
            usage: Some(Usage {
                upload: 0,
                download: 4,
                total: 30,
                expire: 0,
            }),
            website: Some(NEXT.into()),
            support: None,
        });
    }

    fn body(&self, text: &str) {
        self.response.lock().unwrap().as_mut().unwrap().body = text.into();
    }

    fn fail(&self) {
        *self.response.lock().unwrap() =
            Err(ProfileError::new(ProfileCode::DownloadFailed, "offline"));
    }

    fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

impl Scene {
    fn profiles(&self) -> &Profiles {
        &self.library.profiles
    }
    fn text(&self, id: &ProfileId) -> String {
        self.core().store().read_config(id).unwrap()
    }
    fn tag(&self, id: &ProfileId) -> Option<EntityTag> {
        self.core().store().cached_etag(id, URL).unwrap()
    }
    fn first(&self) -> Profile {
        self.stored().profiles.remove(0)
    }
    async fn due(&self, seconds: f64) -> Updated {
        self.clock.advance(seconds);
        self.profiles().update_due().await
    }
    async fn fallback(&self) {
        let id = self.import().await;
        self.profiles().remove(&id).await.unwrap();
        assert_eq!(self.state().routing.mode.as_deref(), Some("plan"));
    }
}

fn address(url: &str) -> ProfileEdit {
    ProfileEdit {
        url: Some(url.into()),
        ..Default::default()
    }
}
fn hours(value: i32, enabled: bool) -> ProfileEdit {
    ProfileEdit {
        hours: Some(value),
        auto_update: Some(enabled),
        ..Default::default()
    }
}

#[tokio::test]
async fn custom_update_interval_is_persisted_and_controls_when_updates_are_due() {
    let mut scene = Scene::new(RULES, "en");
    let id = scene
        .profiles()
        .import_url(UrlImport {
            hours: Some(6),
            ..request(URL)
        })
        .await
        .unwrap()
        .active
        .unwrap();
    scene.reopen();
    scene.due(21599.0).await;
    assert_eq!(scene.fetch.count(), 1);
    scene.due(1.0).await;
    assert_eq!(scene.first().updated_at, scene.clock.now());
    scene
        .profiles()
        .edit(
            &id,
            ProfileEdit {
                name: Some("Mine".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    scene.profiles().set_auto_update(&id, true).await.unwrap();
    assert_eq!(scene.first().auto_update_hours, 6);
    scene.profiles().edit(&id, hours(24, true)).await.unwrap();
    scene.due(86399.0).await;
    assert_eq!(scene.fetch.count(), 2);
    scene.due(1.0).await;
    assert_eq!(scene.fetch.count(), 3);
    scene.profiles().edit(&id, hours(0, false)).await.unwrap();
    assert_eq!(scene.first().auto_update_hours, -24);
}

#[tokio::test]
async fn turning_automatic_updates_off_and_on_keeps_the_interval() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    scene.profiles().edit(&id, hours(6, true)).await.unwrap();
    scene.profiles().set_auto_update(&id, false).await.unwrap();
    assert_eq!(scene.first().auto_update_hours, -6);
    scene.due(8640000.0).await;
    assert_eq!(scene.fetch.count(), 1);
    scene.profiles().set_auto_update(&id, true).await.unwrap();
    assert_eq!(scene.first().auto_update_hours, 6);
    scene.profiles().edit(&id, hours(8, false)).await.unwrap();
    scene.profiles().set_auto_update(&id, true).await.unwrap();
    assert_eq!(scene.first().auto_update_hours, 8);
}

#[tokio::test]
async fn an_interval_turned_off_before_it_was_kept_comes_back_at_the_default() {
    let scene = Scene::new(RULES, "en");
    let list = scene
        .profiles()
        .import_url(UrlImport {
            auto_update: Some(false),
            hours: Some(0),
            ..request(URL)
        })
        .await
        .unwrap();
    assert_eq!(scene.first().auto_update_hours, 0);
    scene
        .profiles()
        .set_auto_update(&list.active.unwrap(), true)
        .await
        .unwrap();
    assert_eq!(scene.first().auto_update_hours, 12);
}

#[tokio::test]
async fn invalid_update_interval_neither_downloads_nor_changes_metadata() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    for value in [0, -1, i32::MIN] {
        let input = UrlImport {
            hours: Some(value),
            ..request(NEXT)
        };
        let edit = ProfileEdit {
            url: Some(NEXT.into()),
            ..hours(value, true)
        };
        for result in [
            scene.profiles().import_url(input).await,
            scene.profiles().edit(&id, edit).await,
        ] {
            assert_eq!(
                result.err().unwrap().code,
                ProfileCode::InvalidUpdateInterval
            );
        }
        assert_eq!(scene.fetch.count(), 1);
        assert_eq!(scene.first().auto_update_hours, 12);
        assert!(scene.tag(&id).is_some());
    }
}

#[tokio::test]
async fn edit_preserves_profile_content_identity_and_references() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    scene
        .core()
        .store()
        .write_override(Some(&id), "prepend-rules: []")
        .unwrap();
    scene.fetch.fail();
    assert!(scene.profiles().update(&id).await.is_err());
    let list = scene
        .profiles()
        .edit(
            &id,
            ProfileEdit {
                name: Some(" Mine ".into()),
                auto_update: Some(false),
                ..address(NEXT)
            },
        )
        .await
        .unwrap();
    assert!(list.update_failed.is_empty());
    assert_eq!(list.active.as_ref(), Some(&id));
    let profile = scene.first();
    assert_eq!(profile.id, id);
    assert!(profile.in_pool && profile.has_override);
    assert_eq!(profile.name, "Mine");
    assert!(matches!(profile.kind, ProfileKind::Subscription { url } if url == NEXT));
    assert_eq!(profile.auto_update_hours, -12);
    assert!(profile.usage.is_none() && profile.website.is_empty() && profile.support.is_empty());
    assert_eq!(profile.updated_at, 0.0);
    assert_eq!(scene.text(&id), RULES);
    assert_eq!(
        scene.core().store().read_override(Some(&id)).unwrap(),
        "prepend-rules: []"
    );
}

#[tokio::test]
async fn invalid_profile_edit_keeps_saved_metadata() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    for (name, url) in [(" ", NEXT), ("Mine", "file:///bad")] {
        assert!(
            scene
                .profiles()
                .edit(
                    &id,
                    ProfileEdit {
                        name: Some(name.into()),
                        ..address(url)
                    }
                )
                .await
                .is_err()
        );
        assert_eq!(scene.first().name, "sub.example.com");
        assert!(scene.tag(&id).is_some());
    }
}

#[tokio::test]
async fn edited_address_rejects_old_inflight_results_even_after_changing_back() {
    for automatic in [true, false] {
        for fails in [true, false] {
            let scene = Scene::new(RULES, "en");
            let id = scene.import().await;
            scene.fetch.body(OTHER);
            if fails {
                scene.fetch.fail();
            }
            let gate = scene.fetch.pause();
            let (result, ()) = tokio::join!(
                async {
                    if automatic {
                        scene.due(86400.0).await
                    } else {
                        scene.profiles().update(&id).await.unwrap()
                    }
                },
                async {
                    gate.arrived.notified().await;
                    scene.profiles().edit(&id, address(NEXT)).await.unwrap();
                    scene
                        .profiles()
                        .edit(
                            &id,
                            ProfileEdit {
                                name: Some("Final".into()),
                                ..address(URL)
                            },
                        )
                        .await
                        .unwrap();
                    gate.release.notify_one();
                }
            );
            assert!(!result.changed && result.profiles.update_failed.is_empty());
            assert_eq!(scene.text(&id), RULES);
            assert_eq!(scene.first().name, "Final");
            assert_eq!(scene.first().updated_at, 0.0);
        }
    }
}

#[tokio::test]
async fn updating_the_active_subscription_reloads_in_place() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    scene.start().await;
    scene.fetch.body(OTHER);
    scene.clock.advance(60.0);
    let result = scene.profiles().update(&id).await.unwrap();
    assert!(result.changed && result.applied);
    assert_eq!(scene.first().updated_at, scene.clock.now());
    assert_eq!(scene.first().proxy_count, Some(1));
    assert_eq!(scene.text(&id), OTHER);
    assert_eq!(scene.reloads(), 1);
}

#[tokio::test]
async fn an_update_with_the_text_stored_already_only_dates_it() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    scene.start().await;
    scene.clock.advance(60.0);
    scene
        .fetch
        .response
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .usage
        .as_mut()
        .unwrap()
        .download = 5;
    let result = scene.profiles().update(&id).await.unwrap();
    assert!(!result.changed && !result.applied);
    assert_eq!(scene.first().updated_at, scene.clock.now());
    assert_eq!(scene.first().usage.unwrap().download, 5);
    assert_eq!(scene.reloads(), 0);
}

#[tokio::test]
async fn a_text_the_tunnel_refused_reloads_at_the_next_update() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    scene.start().await;
    scene.fetch.body(NODES);
    scene
        .core()
        .store()
        .write_override(None, "invalid: [")
        .unwrap();
    assert!(
        scene
            .due(43200.0)
            .await
            .profiles
            .update_failed
            .contains(&id)
    );
    assert_eq!(scene.text(&id), RULES);
    assert_eq!(scene.reloads(), 0);
    scene.due(1799.0).await;
    assert_eq!(scene.fetch.count(), 2);
    scene.core().store().write_override(None, "").unwrap();
    let result = scene.due(1.0).await;
    assert!(result.changed && result.applied && result.profiles.update_failed.is_empty());
    assert_eq!(scene.reloads(), 1);
}

#[tokio::test]
async fn updating_any_pooled_profile_reloads() {
    let scene = Scene::new(RULES, "en");
    scene.import().await;
    scene.start().await;
    let other = scene.import().await;
    scene.fetch.body(OTHER);
    assert!(scene.profiles().update(&other).await.unwrap().applied);
    let path = scene.dir.path().join("local.yaml");
    std::fs::write(&path, RULES).unwrap();
    let list = scene.profiles().import_file(&path).await.unwrap();
    let id = &list.profiles.last().unwrap().id;
    std::fs::write(&path, OTHER).unwrap();
    let result = scene.profiles().update(id).await.unwrap();
    assert!(result.changed && result.applied);
    assert_eq!(scene.text(id), OTHER);
    assert_eq!(scene.reloads(), 4);
}

#[tokio::test]
async fn failed_update_is_marked_until_the_next_success() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    let saved = scene.fetch.response.lock().unwrap().clone();
    scene.fetch.fail();
    assert!(scene.profiles().update(&id).await.is_err());
    assert!(scene.state().list.update_failed.contains(&id));
    *scene.fetch.response.lock().unwrap() = saved;
    assert!(
        scene
            .profiles()
            .update(&id)
            .await
            .unwrap()
            .profiles
            .update_failed
            .is_empty()
    );
    assert_eq!(scene.fetch.tags.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn automatic_updates_follow_the_interval() {
    let scene = Scene::new(RULES, "en");
    let first = scene.import().await;
    scene.start().await;
    let second = scene
        .profiles()
        .import_url(UrlImport {
            auto_update: Some(false),
            ..request(NEXT)
        })
        .await
        .unwrap()
        .profiles
        .remove(1)
        .id;
    let after_import = scene.reloads();
    assert_eq!(after_import, 1);
    scene.fetch.body(OTHER);
    scene.due(43199.0).await;
    assert_eq!(scene.fetch.count(), 2);
    assert_eq!(scene.reloads(), after_import);
    let result = scene.due(1.0).await;
    assert!(result.changed && result.applied);
    let after_first = scene.reloads();
    assert_eq!(after_first - after_import, 1);
    scene
        .profiles()
        .set_auto_update(&first, false)
        .await
        .unwrap();
    scene
        .profiles()
        .set_auto_update(&second, true)
        .await
        .unwrap();
    assert_eq!(scene.reloads(), after_first);
    let result = scene.due(46800.0).await;
    assert!(result.changed && result.applied);
    assert_eq!(
        *scene.fetch.requests.lock().unwrap(),
        [URL, NEXT, URL, NEXT]
    );
    assert_eq!(scene.reloads() - after_first, 1);
}

#[tokio::test]
async fn automatic_updates_recheck_queued_profiles_after_downloads() {
    let scene = Scene::new(RULES, "en");
    scene.import().await;
    let second = scene.import().await;
    scene.clock.advance(43200.0);
    let gate = scene.fetch.pause();
    let profiles = Profiles {
        core: scene.profiles().core.clone(),
    };
    let pending = tokio::spawn(async move { profiles.update_due().await });
    gate.arrived.notified().await;
    scene
        .profiles()
        .set_auto_update(&second, false)
        .await
        .unwrap();
    gate.release.notify_one();
    let result = pending.await.unwrap();
    assert!(!result.changed && !result.applied);
    assert_eq!(scene.fetch.count(), 3);
    assert_eq!(result.profiles.profiles[1].auto_update_hours, -12);
}

#[tokio::test]
async fn failed_automatic_update_waits_before_retrying() {
    let scene = Scene::new(RULES, "en");
    let id = scene.import().await;
    let saved = scene.fetch.response.lock().unwrap().clone();
    scene.fetch.fail();
    assert!(
        scene
            .due(43200.0)
            .await
            .profiles
            .update_failed
            .contains(&id)
    );
    *scene.fetch.response.lock().unwrap() = saved;
    scene.due(1799.0).await;
    assert_eq!(scene.fetch.count(), 2);
    assert!(scene.due(1.0).await.profiles.update_failed.is_empty());
    assert_eq!(scene.fetch.count(), 3);
}

#[tokio::test]
async fn extracted_routing_travels_to_another_pool_and_refreshes_in_place() {
    let mut scene = Scene::new(
        r#"
proxies:
  - {name: JP-1, type: ss}
  - {name: JP-2, type: ss}
  - {name: HK-1, type: ss}
proxy-groups:
  - {name: East, type: url-test, proxies: [JP-1, JP-2], url: 'https://example.org/test', interval: 120, lazy: false}
  - {name: Choose, type: select, proxies: [East, JP-2, HK-1, DIRECT, REJECT]}
  - {name: Route, type: select, proxies: [JP-1, JP-2, REJECT]}
  - {name: Mixed, type: select, proxies: [East, HK-1, DIRECT]}
rules: ['RULE-SET,own,East', 'DOMAIN,example.org,REJECT', 'MATCH,Choose']
rule-providers:
  own: {type: inline, behavior: domain, payload: [example.com]}
"#,
        "en",
    );
    let source = scene.import().await;
    let plan = scene.core().linked(&source).unwrap().unwrap();
    let mut absent = scene.state().inspections[&source].clone();
    absent.routing_json = None;
    assert!(plans::extract(&scene.first(), &absent).is_none());
    scene.fetch.body(NODES);
    let pool = scene.import().await;
    scene.reopen();
    scene
        .profiles()
        .use_plan("subscription", &[pool.as_str().into()])
        .await
        .unwrap();
    assert_eq!(scene.state().routing.plan_id.as_ref(), Some(&plan.id));
    let ConfigSource::Composition(config) = scene.plan_config().source else {
        panic!()
    };
    assert_eq!(config.sources.len(), 1);
    assert_eq!(config.sources[0].id, pool.as_str());
    let data: serde_json::Value = serde_json::from_str(&config.plan_json).unwrap();
    let east = &data["groups"][0];
    assert_eq!(east["members"]["regions"], serde_json::json!(["JP"]));
    assert_eq!(
        data["groups"][2]["members"],
        serde_json::json!({"all":false,"regions":["JP"],"others":["REJECT"],
            "node_order":[{"name":"JP-1","after":0},{"name":"JP-2","after":0}]})
    );
    assert_eq!(
        data["groups"][3]["members"],
        serde_json::json!({"all":false,"regions":["HK"],"others":["East","DIRECT"],
            "node_order":[{"name":"HK-1","after":1}]})
    );
    assert_eq!(east["type"], "url-test");
    assert_eq!(east["options"]["interval"], 120);
    assert_eq!(east["options"]["lazy"], false);
    assert_eq!(data["groups"][1]["members"]["all"], true);
    assert_eq!(
        data["groups"][1]["members"]["others"],
        serde_json::json!(["East", "DIRECT", "REJECT"])
    );
    assert_eq!(data["rules"][0]["target"], "East");
    assert_eq!(data["rules"][1]["target"], "REJECT");
    assert_eq!(data["fallback"], "Choose");
    assert_eq!(data["rule_providers"]["own"]["behavior"], "domain");
    let copy = scene
        .profiles()
        .create_plan("Copy", &plan.id)
        .await
        .unwrap();
    let mut doc: serde_json::Value =
        serde_json::from_str(&scene.profiles().get_plan(&copy).await.unwrap()).unwrap();
    doc["rules"][0]["target"] = "DIRECT".into();
    scene
        .profiles()
        .update_plan(&copy, &doc.to_string())
        .await
        .unwrap();
    scene.start().await;
    scene.fetch.body(OTHER);
    assert!(scene.profiles().update(&source).await.unwrap().applied);
    assert_eq!(scene.reloads(), 1);
    let refreshed = scene.core().linked(&source).unwrap().unwrap();
    assert_eq!(refreshed.id, plan.id);
    assert_eq!(refreshed.fallback, "REJECT");
    assert_eq!(scene.state().routing.plan_id, Some(plan.id));
}

#[tokio::test]
async fn subscription_edits_overlay_the_source_until_restored_or_removed() {
    let mut scene = Scene::new(NODES, "zh");
    let id = scene.import().await;
    let name = "香港 01";
    let doc = serde_json::json!({"name":name,"type":"http","server":"local.test","port":443,"ip-version":"ipv4"});
    let text = doc.to_string();
    let profiles = scene.profiles();
    assert_eq!(
        profiles
            .edit_node(&id, name, &text.replace(name, "other"))
            .await
            .unwrap_err()
            .code,
        ProfileCode::InvalidConfig
    );
    assert_eq!(
        profiles
            .edit_node(&id, name, &text.replace("443", "0"))
            .await
            .unwrap_err()
            .code,
        ProfileCode::InvalidConfig
    );
    profiles.restore_node(&id, name).await.unwrap();
    scene
        .core()
        .store()
        .write_override(Some(&id), "ipv6: true")
        .unwrap();
    profiles.edit_node(&id, name, &text).await.unwrap();
    assert_eq!(scene.text(&id), NODES);
    assert_eq!(
        scene.core().store().read_override(Some(&id)).unwrap(),
        "ipv6: true"
    );
    scene
        .core()
        .store()
        .write_override(Some(&id), "ipv6: false")
        .unwrap();
    let ConfigSource::Composition(config) = scene.plan_config().source else {
        panic!()
    };
    let effective: serde_json::Value = serde_yaml_ng::from_str(&config.sources[0].yaml).unwrap();
    assert_eq!(effective["proxies"][0], doc);
    assert_eq!(effective["proxies"][1]["name"], "日本 01");
    scene.reopen();
    assert_eq!(scene.profiles().node(&id, name).await.unwrap(), text);
    let nodes = scene.profiles().nodes(&id).await.unwrap();
    assert!(nodes[0].edited && !nodes[1].edited);
    assert_eq!(nodes[0].protocol, "http");
    scene.fetch.body(&NODES.replace("type: ss", "type: vmess"));
    scene.profiles().update(&id).await.unwrap();
    assert_eq!(scene.profiles().node(&id, name).await.unwrap(), text);
    scene.profiles().restore_node(&id, name).await.unwrap();
    assert!(
        scene
            .profiles()
            .node(&id, name)
            .await
            .unwrap()
            .contains("vmess")
    );
    assert!(!scene.profiles().nodes(&id).await.unwrap()[0].edited);
    scene.profiles().edit_node(&id, name, &text).await.unwrap();
    scene.fetch.body(RULES);
    scene.profiles().update(&id).await.unwrap();
    assert_eq!(scene.state().dropped_edits.get(&id), Some(&1));
    assert!(
        scene
            .core()
            .store()
            .node_edits(&id)
            .unwrap()
            .proxies
            .is_empty()
    );
    scene.reopen();
    assert_eq!(scene.state().dropped_edits.get(&id), Some(&1));
    scene.profiles().update(&id).await.unwrap();
    assert!(!scene.state().dropped_edits.contains_key(&id));
    scene.fetch.body(NODES);
    scene.profiles().update(&id).await.unwrap();
    assert!(!scene.profiles().nodes(&id).await.unwrap()[0].edited);
    scene.profiles().edit_node(&id, name, &text).await.unwrap();
    scene.profiles().remove(&id).await.unwrap();
    assert!(
        scene
            .core()
            .store()
            .node_edits(&id)
            .unwrap()
            .proxies
            .is_empty()
    );
}

#[tokio::test]
async fn only_original_clash_names_are_editable() {
    for source in [
        LINK,
        "proxies: [{name: Tokyo, type: ss}, {name: Tokyo, type: http}]",
    ] {
        let scene = Scene::new(source, "en");
        let id = scene.import().await;
        let profiles = scene.profiles();
        let nodes = profiles.nodes(&id).await.unwrap();
        if source != LINK {
            assert_eq!(nodes.len(), 2);
            assert!(nodes[0].editable);
            assert!(profiles.node(&id, "Tokyo").await.unwrap().contains("ss"));
        }
        let node = nodes.last().unwrap();
        assert!(!node.editable && !node.edited);
        for error in [
            profiles.node(&id, &node.name).await.unwrap_err(),
            profiles.edit_node(&id, &node.name, "{}").await.unwrap_err(),
            profiles.restore_node(&id, &node.name).await.unwrap_err(),
        ] {
            assert_eq!(error.code, ProfileCode::NodeNotEditable);
        }
    }
}

#[tokio::test]
async fn provider_fields_and_saved_edits_survive_tolerant_updates() {
    let source =
        "proxies:\n  - {name: Tokyo, type: hysteria, up: '30 Mbps', port: '443', password: 123}\n";
    let scene = Scene::new(source, "en");
    let id = scene.import().await;
    let profiles = scene.profiles();
    let original = profiles.node(&id, "Tokyo").await.unwrap();
    let mut doc: serde_json::Value = serde_json::from_str(&original).unwrap();
    doc["ip-version"] = "ipv4".into();
    let edit = doc.to_string();
    for bad in [edit.replace("hysteria", ""), edit.replace("\"443\"", "0")] {
        assert_eq!(
            profiles
                .edit_node(&id, "Tokyo", &bad)
                .await
                .unwrap_err()
                .code,
            ProfileCode::InvalidConfig
        );
        assert!(
            scene
                .core()
                .store()
                .node_edits(&id)
                .unwrap()
                .proxies
                .is_empty()
        );
    }
    profiles.edit_node(&id, "Tokyo", &edit).await.unwrap();
    let tolerant = source.replace("  -", "\t-");
    scene.fetch.body(&tolerant);
    profiles.update(&id).await.unwrap();
    assert_eq!(scene.core().effective_text(&id).unwrap(), tolerant);
    let nodes = profiles.nodes(&id).await.unwrap();
    assert!(!nodes[0].editable && !nodes[0].edited);
    assert!(!scene.state().dropped_edits.contains_key(&id));
    assert_eq!(
        scene.core().store().node_edits(&id).unwrap().proxies["Tokyo"],
        doc
    );
    scene.fetch.body(source);
    profiles.update(&id).await.unwrap();
    let effective: serde_json::Value =
        serde_yaml_ng::from_str(&scene.core().effective_text(&id).unwrap()).unwrap();
    assert_eq!(effective["proxies"][0], doc);
}
