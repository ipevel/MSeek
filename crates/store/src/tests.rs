use super::*;
mod backup_targets;
mod providers;
use rusqlite::types::FromSql;
use serde_json::json;
use std::{
    fs,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

struct TestClock(AtomicUsize);
impl Clock for TestClock {
    fn now(&self) -> f64 {
        self.0.load(Ordering::Relaxed) as f64
    }
}

struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    db: Database,
    clock: Arc<TestClock>,
    dir: Directory,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = Directory(std::env::temp_dir().join(format!(
            "repositories-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )));
        fs::create_dir(&dir.0).unwrap();
        let clock = Arc::new(TestClock(AtomicUsize::new(1000)));
        let db = Database::open(&dir.0, clock.clone()).unwrap();
        Self { db, clock, dir }
    }
    fn reopen(self) -> Self {
        drop(self.db);
        Self {
            db: Database::open(&self.dir.0, self.clock.clone()).unwrap(),
            ..self
        }
    }
    fn time(&self, now: usize) {
        self.clock.0.store(now, Ordering::Relaxed);
    }
    fn scalar<T: FromSql>(&self, sql: &str) -> T {
        self.db
            .read(|connection| Ok(connection.query_row(sql, [], |row| row.get(0))?))
            .unwrap()
    }
    fn execute(&self, sql: &str) {
        self.db
            .transaction(|transaction| Ok(transaction.execute_batch(sql)?))
            .unwrap();
    }
}

fn id(key: &str) -> ProfileId {
    ProfileId::new(key.into()).unwrap()
}
const URL: &str = "https://sub.example.com/s?token=x";
const YAML: &str = "proxies: []\n";
fn subscription() -> Profile {
    Profile {
        id: id("a1"),
        name: "示例订阅 A".into(),
        kind: ProfileKind::Subscription { url: URL.into() },
        auto_update_hours: 12,
        updated_at: 1_790_000_000.,
        usage: Some(Usage {
            upload: 1,
            download: 2,
            total: 300,
            expire: 1_800_000_000,
        }),
        proxy_count: Some(48),
        in_pool: true,
        has_override: false,
        has_rules: None,
        unread: false,
        website: String::new(),
        support: String::new(),
    }
}
fn local() -> Profile {
    Profile {
        id: id("b2"),
        name: "config".into(),
        kind: ProfileKind::File {
            path: Some("/tmp/config.yaml".into()),
        },
        auto_update_hours: 0,
        updated_at: 0.,
        usage: None,
        proxy_count: None,
        in_pool: false,
        ..subscription()
    }
}
fn provider() -> Profile {
    Profile {
        id: id("c3"),
        name: "标准套餐".into(),
        kind: ProfileKind::Provider {
            provider_id: "prov1".into(),
            remote_id: 7,
        },
        auto_update_hours: 24,
        usage: Some(Usage {
            upload: 1,
            download: 2,
            total: 300,
            expire: 0,
        }),
        proxy_count: None,
        ..subscription()
    }
}
fn list(profiles: Vec<Profile>, active: &str) -> ProfileList {
    ProfileList {
        profiles,
        active: Some(id(active)),
        update_failed: BTreeSet::new(),
        has_global_override: false,
    }
}

#[test]
fn profiles_round_trip() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let empty = store.load().unwrap();
    assert!(
        empty.profiles.is_empty()
            && empty.active.is_none()
            && !empty.has_global_override
            && empty.update_failed.is_empty()
    );
    store.write_config(&id("a1"), YAML, false).unwrap();
    store
        .write_config(&id("b2"), "mixed-port: 7735\n", false)
        .unwrap();
    let mut saved = list(vec![subscription(), local()], "a1");
    saved.update_failed.insert(id("a1"));
    store.save(&saved).unwrap();
    let fixture = fixture.reopen();
    let store = Profiles(&fixture.db);
    saved.update_failed.clear();
    assert!(store.load().unwrap() == saved);
    assert_eq!(store.read_config(&id("a1")).unwrap(), YAML);
    let reordered = list(vec![local(), subscription()], "b2");
    store.save(&reordered).unwrap();
    assert!(store.load().unwrap() == reordered);
    assert_eq!(
        Routing(&fixture.db).state().unwrap().profile_id,
        Some(id("b2"))
    );
}

#[test]
fn what_came_with_a_config_is_stored_with_it() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let mut saved = list(vec![subscription()], "a1");
    store.save(&saved).unwrap();
    assert!(
        store.load().unwrap().profiles[0]
            == Profile {
                updated_at: 0.,
                usage: None,
                proxy_count: None,
                ..subscription()
            }
    );
    store.write_config(&id("a1"), YAML, false).unwrap();
    saved.profiles[0].website = "https://example.com".into();
    saved.profiles[0].support = "support".into();
    store.save(&saved).unwrap();
    assert!(store.load().unwrap() == saved);
    assert!(fixture.scalar::<bool>("SELECT fetched_at=1790000000 AND upload=1 AND download=2 AND total=300 AND expire=1800000000 AND proxy_count=48 AND NOT unread FROM profile_contents"));
    saved.profiles[0].unread = true;
    saved.profiles[0].proxy_count = None;
    store.save(&saved).unwrap();
    assert!(store.load().unwrap() == saved);
    saved.profiles[0] = Profile {
        has_rules: Some(false),
        ..subscription()
    };
    store.save(&saved).unwrap();
    assert!(store.load().unwrap() == saved);
}

#[test]
fn an_unread_update_keeps_the_text_a_core_read() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let key = id("a1");
    store.write_config(&key, YAML, false).unwrap();
    store
        .save(&list(
            vec![Profile {
                has_rules: Some(false),
                ..subscription()
            }],
            "a1",
        ))
        .unwrap();
    assert!(!store.fall_back(&key).unwrap());
    let unread = list(
        vec![Profile {
            unread: true,
            ..subscription()
        }],
        "a1",
    );
    for text in ["# first\n", "# second\n"] {
        store.write_config(&key, text, true).unwrap();
        store.save(&unread).unwrap();
    }
    assert_eq!(store.read_config(&key).unwrap(), "# second\n");
    assert!(store.fall_back(&key).unwrap());
    assert_eq!(store.read_config(&key).unwrap(), YAML);
    store.write_config(&key, "# third\n", true).unwrap();
    store.save(&unread).unwrap();
    store.save(&list(vec![subscription()], "a1")).unwrap();
    assert!(!store.fall_back(&key).unwrap());
}

#[test]
fn records_change_only_when_their_values_do() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let mut saved = list(vec![subscription(), local()], "a1");
    store.write_config(&id("a1"), YAML, false).unwrap();
    store.save(&saved).unwrap();
    fixture.time(2000);
    store.save(&saved).unwrap();
    saved.profiles[1].name = "renamed".into();
    store.save(&saved).unwrap();
    assert!(fixture.scalar::<bool>("SELECT min(created_at=1000 AND deleted_at IS NULL AND updated_at=CASE id WHEN 'a1' THEN 1000 ELSE 2000 END) FROM profiles"));
    assert_eq!(
        fixture.scalar::<f64>("SELECT updated_at FROM profile_contents"),
        1000.
    );
    fixture.time(3000);
    store.write_config(&id("a1"), YAML, false).unwrap();
    saved.profiles[0].updated_at = 3000.;
    store.save(&saved).unwrap();
    assert_eq!(
        fixture.scalar::<f64>("SELECT updated_at FROM profiles WHERE id='a1'"),
        1000.
    );
    assert_eq!(
        fixture.scalar::<f64>("SELECT updated_at FROM profile_contents"),
        3000.
    );
}

#[test]
fn removed_profiles_are_marked_deleted() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let both = list(vec![subscription(), local()], "a1");
    for item in &both.profiles {
        store.write_config(&item.id, YAML, false).unwrap();
    }
    let key = id("b2");
    store.write_override(Some(&key), "mode: direct\n").unwrap();
    store.save(&both).unwrap();
    fixture.execute("INSERT INTO provider_subscriptions VALUES ('b2','{}',1000)");
    fixture.time(2000);
    let remaining = list(vec![subscription()], "a1");
    store.save(&remaining).unwrap();
    store.delete_config(&key).unwrap();
    assert!(store.load().unwrap() == remaining);
    assert!(
        fixture.scalar::<bool>(
            "SELECT updated_at=2000 AND deleted_at=2000 FROM profiles WHERE id='b2'"
        )
    );
    assert_eq!(
        fixture.scalar::<f64>("SELECT deleted_at FROM overrides WHERE scope='b2'"),
        2000.
    );
    assert_eq!(
        fixture.scalar::<i64>("SELECT count(*) FROM provider_subscriptions"),
        0
    );
    assert_eq!(
        store.read_config(&key).unwrap_err().code(),
        "config_missing"
    );
    assert_eq!(store.read_override(Some(&key)).unwrap(), "");
    fixture.time(3000);
    store.save(&both).unwrap();
    assert!(fixture.scalar::<bool>(
        "SELECT updated_at=3000 AND deleted_at IS NULL FROM profiles WHERE id='b2'"
    ));
}

#[test]
fn overrides() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    store
        .save(&list(vec![subscription(), local()], "a1"))
        .unwrap();
    assert_eq!(store.read_override(None).unwrap(), "");
    store.write_override(None, "mode: global\n").unwrap();
    let key = id("b2");
    let text = "prepend-rules: [MATCH,DIRECT]\n";
    store.write_override(Some(&key), text).unwrap();
    let loaded = Profiles(&Database::open(&fixture.dir.0, fixture.clock.clone()).unwrap())
        .load()
        .unwrap();
    assert!(
        loaded.has_global_override
            && !loaded.profiles[0].has_override
            && loaded.profiles[1].has_override
    );
    assert_eq!(store.read_override(None).unwrap(), "mode: global\n");
    assert_eq!(store.read_override(Some(&key)).unwrap(), text);
    fixture.time(2000);
    store.write_override(None, "\n  \n").unwrap();
    assert!(!store.load().unwrap().has_global_override);
    assert_eq!(store.read_override(None).unwrap(), "");
    assert!(fixture.scalar::<bool>(
        "SELECT updated_at=2000 AND deleted_at=2000 FROM overrides WHERE scope='global'"
    ));
    fixture.time(3000);
    store.write_override(None, "mode: rule\n").unwrap();
    assert_eq!(store.read_override(None).unwrap(), "mode: rule\n");
    assert!(fixture.scalar::<bool>(
        "SELECT updated_at=3000 AND deleted_at IS NULL FROM overrides WHERE scope='global'"
    ));
}

#[test]
fn active_must_name_a_profile() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    store.save(&list(vec![local()], "gone")).unwrap();
    assert!(store.load().unwrap().active.is_none());
}

#[test]
fn missing_config_is_a_profile_error() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    assert_eq!(
        store.read_config(&id("nope")).unwrap_err().code(),
        "config_missing"
    );
    store.delete_config(&id("nope")).unwrap();
}

#[test]
fn a_config_no_profile_names_goes_at_the_next_start() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    for key in ["a1", "new"] {
        store.write_config(&id(key), YAML, false).unwrap();
    }
    store.save(&list(vec![subscription()], "a1")).unwrap();
    let fixture = fixture.reopen();
    assert_eq!(
        fixture.scalar::<String>("SELECT group_concat(profile_id) FROM profile_contents"),
        "a1"
    );
}

#[test]
fn failed_writes_are_profile_errors() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    store.write_config(&id("a1"), YAML, false).unwrap();
    let saved = list(vec![subscription()], "a1");
    store.save(&saved).unwrap();
    fixture.execute("CREATE TRIGGER refuse BEFORE INSERT ON profiles BEGIN SELECT RAISE(ABORT,'disk is full'); END");
    let error = store
        .save(&list(
            vec![
                Profile {
                    name: "changed".into(),
                    ..subscription()
                },
                local(),
            ],
            "b2",
        ))
        .unwrap_err();
    assert_eq!(error.code(), "storage_failed");
    assert!(
        matches!(error,StoreError::Sqlite(source) if source.to_string().contains("disk is full"))
    );
    assert!(store.load().unwrap() == saved);
}

#[test]
fn threads_share_the_store() {
    let fixture = Fixture::new();
    let db = &fixture.db;
    let lock = &Mutex::new(());
    thread::scope(|scope| {
        for index in 0..8 {
            scope.spawn(move || {
                let store = Profiles(db);
                let key = id(&format!("p{index}"));
                for round in 0..20 {
                    store
                        .write_config(&key, &format!("# {round}\n{YAML}"), false)
                        .unwrap();
                    store
                        .write_override(
                            Some(&key),
                            if round % 2 == 0 {
                                "mode: direct\n"
                            } else {
                                "mode: rule\n"
                            },
                        )
                        .unwrap();
                    {
                        let _guard = lock.lock().unwrap();
                        let mut saved = store.load().unwrap();
                        saved.profiles.retain(|item| item.id != key);
                        saved.profiles.push(Profile {
                            id: key.clone(),
                            auto_update_hours: round,
                            ..subscription()
                        });
                        store.save(&saved).unwrap();
                    }
                    State(db).set("mixed_port", &(10000 + round)).unwrap();
                }
            });
        }
        for _ in 0..4 {
            scope.spawn(move || {
                let store = Profiles(db);
                for _ in 0..100 {
                    for item in store.load().unwrap().profiles {
                        assert!(store.read_config(&item.id).unwrap().ends_with(YAML));
                    }
                }
            });
        }
    });
    let fixture = fixture.reopen();
    let store = Profiles(&fixture.db);
    let saved = store.load().unwrap();
    assert_eq!(saved.profiles.len(), 8);
    for item in saved.profiles {
        assert_eq!(item.auto_update_hours, 19);
        assert_eq!(store.read_override(Some(&item.id)).unwrap(), "mode: rule\n");
    }
    assert_eq!(
        State(&fixture.db).get::<i32>("mixed_port").unwrap(),
        Some(10019)
    );
}

#[test]
fn manual_identity_and_membership_survive_reopen() {
    let fixture = Fixture::new();
    let mut manual = local();
    manual.id = id("manual");
    manual.kind = ProfileKind::File { path: None };
    manual.in_pool = false;
    let saved = list(vec![manual, provider()], "c3");
    let store = Profiles(&fixture.db);
    for profile in &saved.profiles {
        store.write_config(&profile.id, YAML, false).unwrap();
    }
    store.save(&saved).unwrap();
    let fixture = fixture.reopen();
    let rows = Profiles(&fixture.db).load().unwrap().profiles;
    assert!(rows[0].is_manual() && !rows[0].in_pool);
    assert_eq!(rows[1].provider_identity(), Some(("prov1", 7)));
}

#[test]
fn provider_profiles_round_trip() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let saved = list(vec![subscription(), provider(), local()], "c3");
    for item in &saved.profiles {
        store.write_config(&item.id, YAML, false).unwrap();
    }
    store.save(&saved).unwrap();
    let fixture = fixture.reopen();
    assert!(Profiles(&fixture.db).load().unwrap() == saved);
    assert!(fixture.scalar::<bool>("SELECT kind='provider' AND url IS NULL AND path IS NULL AND provider_id='prov1' AND remote_id=7 FROM profiles WHERE id='c3'"));
}

#[test]
fn only_a_provider_profile_names_a_provider_and_it_has_no_link() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let invalid = Profile {
        kind: ProfileKind::Provider {
            provider_id: String::new(),
            remote_id: 7,
        },
        ..provider()
    };
    assert!(store.save(&list(vec![invalid], "c3")).is_err());
    for change in [
        "provider_id=NULL",
        "provider_id=''",
        "remote_id=NULL",
        "url='link'",
        "path='/tmp/x'",
        "kind='subscription',url='link',remote_id=NULL",
        "kind='file',path='/tmp/x',provider_id=NULL",
    ] {
        store.save(&list(vec![provider()], "c3")).unwrap();
        fixture.execute(&format!("UPDATE profiles SET {change}"));
        assert!(store.load().is_err());
    }
}

#[test]
fn utf8_config_preserves_names_credentials_and_line_endings() {
    let fixture = Fixture::new();
    let text = "proxies:\r\n  - name: \"A / 中 / 繁 / 𠮷 / e\u{301} / 🇯🇵 / 👩🏽‍💻 / 👨‍👩‍👧‍👦 / ✈︎ / ✈️ / 1️⃣\"\r\n    password: \"e\u{301}\u{200d}\"\r\n";
    for prefix in ["", "\u{feff}"] {
        let config = format!("{prefix}{text}");
        let store = Profiles(&fixture.db);
        store.write_config(&id("b2"), &config, false).unwrap();
        assert_eq!(
            store.read_config(&id("b2")).unwrap().as_bytes(),
            config.as_bytes()
        );
    }
}

fn plan() -> Plan {
    let group = |key: &str, kind: &str, group_type: &str| PlanGroup {
        id: key.into(),
        kind: kind.into(),
        group_type: group_type.into(),
        name: String::new(),
        conditions: json!({}),
        options: json!({}),
        hidden: false,
    };
    let rule = |key: &str, kind: &str, content, target: &str| PlanRule {
        id: key.into(),
        kind: kind.into(),
        content,
        target: target.into(),
        enabled: true,
    };
    Plan {
        id: "plan-1".into(),
        name: "默认方案".into(),
        fallback: "select".into(),
        egress: json!({}),
        source_id: None,
        rule_providers: Default::default(),
        groups: vec![
            group("select", "builtin", "select"),
            PlanGroup {
                options: json!({"interval":300}),
                ..group("auto", "builtin", "url-test")
            },
            group("region:HK", "region", "url-test"),
            PlanGroup {
                name: "工作".into(),
                conditions: json!({"include":"香港|日本","exclude":"IPLC"}),
                ..group("6f1e0c2a", "custom", "select")
            },
        ],
        rules: vec![
            rule(
                "r-ads",
                "category",
                json!({"geosite":"category-ads-all"}),
                "REJECT",
            ),
            rule(
                "r-tg",
                "service",
                json!({"service":"telegram"}),
                "region:HK",
            ),
            PlanRule {
                enabled: false,
                ..rule(
                    "r-corp",
                    "domain",
                    json!({"suffix":"corp.example.com"}),
                    "DIRECT",
                )
            },
        ],
    }
}

fn other_plan() -> Plan {
    Plan {
        id: "plan-2".into(),
        name: "游戏".into(),
        fallback: "DIRECT".into(),
        groups: vec![],
        rules: vec![],
        egress: json!({}),
        source_id: None,
        rule_providers: Default::default(),
    }
}

#[test]
fn the_state_starts_unchosen() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    assert!(
        routing.state().unwrap()
            == RoutingState {
                mode: None,
                profile_id: None,
                plan_id: None,
                info_pattern: None,
            }
    );
    assert!(routing.plans().unwrap().is_empty());
}

#[test]
fn the_state_keeps_what_another_writer_stored() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    let profiles = Profiles(&fixture.db);
    profiles.save(&list(vec![subscription()], "a1")).unwrap();
    let mut expected = RoutingState {
        mode: Some("plan".into()),
        profile_id: Some(id("a1")),
        plan_id: Some("plan-1".into()),
        info_pattern: None,
    };
    assert!(
        routing
            .update_state(RoutingPatch {
                mode: Some(expected.mode.clone()),
                plan_id: Some(expected.plan_id.clone()),
                ..Default::default()
            })
            .unwrap()
            == expected
    );
    expected.info_pattern = Some("剩余|到期".into());
    assert!(
        routing
            .update_state(RoutingPatch {
                info_pattern: Some(expected.info_pattern.clone()),
                ..Default::default()
            })
            .unwrap()
            == expected
    );
    expected.mode = Some("profile".into());
    routing
        .update_state(RoutingPatch {
            mode: Some(expected.mode.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(profiles.load().unwrap().active, Some(id("a1")));
    assert!(
        routing
            .update_state(RoutingPatch {
                mode: Some(Some("mine".into())),
                ..Default::default()
            })
            .is_err()
    );
    assert!(routing.state().unwrap() == expected);
    expected.plan_id = None;
    assert!(
        routing
            .update_state(RoutingPatch {
                plan_id: Some(None),
                ..Default::default()
            })
            .unwrap()
            == expected
    );
    profiles.save(&list(vec![local()], "b2")).unwrap();
    expected.profile_id = Some(id("b2"));
    assert!(routing.state().unwrap() == expected);
}

#[test]
fn plans_round_trip() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    let first = plan();
    let mut second = other_plan();
    second.groups = vec![first.groups[0].clone(), first.groups[2].clone()];
    second.groups[0].conditions = serde_json::json!({"nodes":[{"source":"one","name":"Tokyo"}],"name":{"mode":"keyword","pattern":"JP"}});
    second.rules.push(PlanRule {
        id: "r-2".into(),
        ..first.rules[0].clone()
    });
    routing.put_plan(&first).unwrap();
    routing.put_plan(&second).unwrap();
    let loaded = routing.plans().unwrap();
    assert!(loaded == [first, second]);
    assert!(!loaded.iter().any(|item| item.id == "nope"));
    assert_eq!(
        fixture.scalar::<i64>("SELECT count(*) FROM plan_groups WHERE id='region:HK'"),
        2
    );
}

#[test]
fn the_exits_settings_are_stored_with_the_plan() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    let edited = Plan {
        egress: json!({"warp":{"enabled":true,"via":"region:HK"}}),
        ..plan()
    };
    routing.put_plan(&edited).unwrap();
    assert_eq!(routing.plans().unwrap()[0].egress, edited.egress);
    assert_eq!(
        fixture.scalar::<String>("SELECT egress FROM plans"),
        r#"{"warp":{"enabled":true,"via":"region:HK"}}"#
    );
    routing.put_plan(&plan()).unwrap();
    assert_eq!(routing.plans().unwrap()[0].egress, json!({}));
}

#[test]
fn a_plan_is_written_whole() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    routing.put_plan(&plan()).unwrap();
    fixture.time(2000);
    let mut edited = plan();
    edited.groups[3].hidden = true;
    edited.rules.pop();
    edited.rules.swap(0, 1);
    routing.put_plan(&edited).unwrap();
    assert!(routing.plans().unwrap() == [edited]);
    assert_eq!(fixture.scalar::<i64>("SELECT count(*) FROM plan_rules WHERE updated_at=2000 AND
        ((id='r-tg' AND position=0 AND deleted_at IS NULL) OR (id='r-ads' AND position=1 AND deleted_at IS NULL)
        OR (id='r-corp' AND position=2 AND deleted_at=2000))"),3);
    assert_eq!(fixture.scalar::<i64>("SELECT count(*) FROM plan_groups WHERE updated_at=CASE id WHEN '6f1e0c2a' THEN 2000 ELSE 1000 END"),4);
    fixture.time(3000);
    routing.put_plan(&plan()).unwrap();
    assert!(routing.plans().unwrap() == [plan()]);
    assert!(fixture.scalar::<bool>("SELECT deleted_at IS NULL FROM plan_rules WHERE id='r-corp'"));
    fixture.time(4000);
    routing.put_plan(&plan()).unwrap();
    assert_eq!(
        fixture.scalar::<f64>("SELECT max(updated_at) FROM plan_rules"),
        3000.
    );
    assert_eq!(fixture.scalar::<f64>("SELECT updated_at FROM plans"), 1000.);
}

#[test]
fn deleting_and_restoring_a_plan() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    routing.put_plan(&plan()).unwrap();
    routing.put_plan(&other_plan()).unwrap();
    routing.delete_plan("plan-1").unwrap();
    assert!(routing.plans().unwrap() == [other_plan()]);
    assert_eq!(
        fixture.scalar::<i64>("SELECT count(*) FROM plan_rules WHERE deleted_at IS NULL"),
        3
    );
    routing.put_plan(&plan()).unwrap();
    assert!(routing.plans().unwrap() == [plan(), other_plan()]);
}

#[test]
fn unknown_kinds_are_refused() {
    let fixture = Fixture::new();
    let routing = Routing(&fixture.db);
    let mut bad_group = plan();
    bad_group.groups[0].kind = "special".into();
    let mut bad_rule = plan();
    bad_rule.rules[0].kind = "regex".into();
    for invalid in [bad_group, bad_rule] {
        assert!(routing.put_plan(&invalid).is_err());
        assert_eq!(fixture.scalar::<i64>("SELECT count(*) FROM plans"), 0);
    }
}

#[test]
fn validators_follow_the_inspected_body_and_source() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    let key = id("a1");
    let tag = EntityTag {
        value: "abc".into(),
        resource: "digest".into(),
    };
    let mut saved = list(vec![subscription()], "a1");
    store.write_config(&key, YAML, false).unwrap();
    store.save(&saved).unwrap();
    for (url, body) in [("other", YAML), (URL, "old")] {
        store.accept_etag(&key, url, body, &tag).unwrap();
        assert!(store.cached_etag(&key, URL).unwrap().is_none());
    }
    saved.profiles[0].unread = true;
    store.save(&saved).unwrap();
    store.accept_etag(&key, URL, YAML, &tag).unwrap();
    assert!(store.cached_etag(&key, URL).unwrap().is_none());
    saved.profiles[0].unread = false;
    store.save(&saved).unwrap();
    let cached = store.cached_etag(&key, URL).unwrap().unwrap();
    assert_eq!(cached.value, tag.value);
    assert_eq!(cached.resource, tag.resource);
    assert!(store.cached_etag(&key, "other").unwrap().is_none());
    store.write_config(&key, "new", false).unwrap();
    assert!(store.cached_etag(&key, URL).unwrap().is_none());
    store.accept_etag(&key, URL, "new", &tag).unwrap();
    saved.profiles[0].kind = ProfileKind::Subscription {
        url: "other".into(),
    };
    store.save(&saved).unwrap();
    assert!(store.cached_etag(&key, "other").unwrap().is_none());
}

#[test]
fn typed_state_round_trips_and_rejects_invalid_json() {
    let fixture = Fixture::new();
    let state = State(&fixture.db);
    assert_eq!(state.get::<String>("key").unwrap(), None);
    state.set("key", &vec!["中文", "abc"]).unwrap();
    assert_eq!(
        state.get::<Vec<String>>("key").unwrap().unwrap(),
        ["中文", "abc"]
    );
    assert!(state.get::<bool>("key").is_err());
    state.set("key", &Option::<bool>::None).unwrap();
    assert_eq!(state.get::<Option<bool>>("key").unwrap(), Some(None));
    fixture.execute("UPDATE state SET value='invalid'");
    assert_eq!(
        state.get::<String>("key").unwrap_err().code(),
        "storage_failed"
    );
    state.delete("key").unwrap();
    state.delete("key").unwrap();
    assert_eq!(state.get::<bool>("key").unwrap(), None);
}

#[test]
fn keys_cannot_alias_paths_or_global_scope() {
    for key in ["", " ", ".", "..", "global", "a/b", "a\\b", "C:foo", "a\0b"] {
        assert!(matches!(
            ProfileId::new(key.into()),
            Err(StoreError::UnknownProfile)
        ));
    }
}

#[test]
fn invalid_usage_does_not_partially_replace_the_library() {
    let fixture = Fixture::new();
    let store = Profiles(&fixture.db);
    store.write_config(&id("a1"), YAML, false).unwrap();
    let mut item = subscription();
    item.usage.as_mut().unwrap().total = u64::MAX;
    assert!(store.save(&list(vec![item], "a1")).is_err());
    assert!(store.load().unwrap().profiles.is_empty());
}
