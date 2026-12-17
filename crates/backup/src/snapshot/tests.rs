use super::*;
use RestoreMode::{Merge, Replace};
use std::{fs, sync::Arc};
use tempfile::TempDir;

struct Clock(f64);
impl store::Clock for Clock {
    fn now(&self) -> f64 {
        self.0
    }
}
struct Machine {
    db: Database,
    dir: TempDir,
}
impl Machine {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path(), Arc::new(Clock(4000.0))).unwrap();
        Self { db, dir }
    }
    fn reopen(&mut self, now: f64) {
        self.db = Database::open(self.dir.path(), Arc::new(Clock(now))).unwrap();
    }
    fn run(&self, sql: &str) {
        self.db
            .transaction(|tx| Ok(tx.execute_batch(sql)?))
            .unwrap();
    }
    fn check(&self, sql: &str) {
        assert!(
            self.db
                .read(|db| Ok(db.query_row(sql, [], |row| row.get::<_, bool>(0))?))
                .unwrap(),
            "{sql}"
        );
    }
    fn snapshot(&self) -> Snapshot {
        export(&self.db, "laptop", "1.0").unwrap()
    }
    fn content(&self) -> Value {
        serde_json::to_value(self.snapshot().document.content).unwrap()
    }
    fn take(&self, source: &Machine, mode: RestoreMode) {
        restore(&self.db, &source.snapshot(), mode).unwrap();
    }
    fn populated() -> Self {
        let machine = Self::new();
        machine.run(r#"INSERT INTO profiles(id,name,kind,url,path,position,created_at,updated_at) VALUES
            ('a','订阅','subscription','https://example.org/secret',NULL,0,10,10),('b','文件','file',NULL,'/config',1,10,10);
            INSERT INTO profile_contents(profile_id,yaml,updated_at,etag,website,total) VALUES ('a','download',10,'tag-local','local-url',123456),('b','本地',11,'','',NULL);
            INSERT INTO overrides VALUES ('global','ipv6: true',10,NULL),('b','dns: {}',10,NULL);
            INSERT INTO plans(id,name,fallback,egress,position,created_at,updated_at,deleted_at) VALUES ('plan','日常','proxy','{"warp":true}',0,10,10,NULL);
            INSERT INTO plan_groups(plan_id,id,kind,type,conditions,position,updated_at) VALUES ('plan','work','custom','select','{"regions":["JP"]}',0,10);
            INSERT INTO plan_rules VALUES ('rule','plan',0,0,'ip','{"items":["10.0.0.0/8"]}','work',10,NULL);
            INSERT INTO mesh_networks(id,kind,name,position,created_at,updated_at) VALUES ('mesh','tailscale','home',0,10,10);
            UPDATE routing_state SET mode='plan',profile_id='a',plan_id='plan',info_pattern='到期',updated_at=10;
            INSERT INTO settings VALUES ('language','"en"',10),('mixed_port','1080',10);
            INSERT INTO state VALUES ('machine-only','1',10);
            INSERT INTO backup_targets(id,provider,created_at,updated_at) VALUES ('target-local','drive',10,10);"#);
        machine
    }
    fn delete(&self) {
        self.run("UPDATE profiles SET deleted_at=20,updated_at=20 WHERE id='b'; UPDATE overrides SET deleted_at=20,updated_at=20 WHERE scope='b'; UPDATE plan_rules SET deleted_at=20,updated_at=20; UPDATE overrides SET deleted_at=30,updated_at=30 WHERE scope='global'; UPDATE backup_targets SET deleted_at=20,updated_at=20;");
    }
    fn sign_in(&self, id: &str, user: &str, at: i64) {
        self.run(&format!("INSERT INTO providers VALUES ('{id}','https://example.org','账户','mail','{user}',0,{at},{at},NULL);
            INSERT INTO profiles(id,name,kind,provider_id,remote_id,position,created_at,updated_at) VALUES ('{id}-7','套餐','provider','{id}',7,2,{at},{at});
            INSERT INTO overrides VALUES ('{id}-7','override',{at},NULL);
            INSERT INTO provider_subscriptions VALUES ('{id}-7','billing',{at});
            INSERT INTO profile_contents(profile_id,yaml,updated_at) VALUES ('{id}-7','provider-cache',{at});
            UPDATE routing_state SET profile_id='{id}-7',updated_at={at};"));
    }
    fn sign_out(&self) {
        self.run("UPDATE providers SET deleted_at=30,updated_at=30; UPDATE profiles SET deleted_at=30,updated_at=30 WHERE kind='provider'; UPDATE overrides SET deleted_at=30,updated_at=30;");
    }
}

#[test]
fn a_snapshot_holds_the_users_data() {
    let source = Machine::populated();
    let snapshot = source.snapshot();
    let info = snapshot.info();
    assert_eq!(
        (
            info.created_at,
            info.device.as_str(),
            info.app_version.as_str(),
            info.counts.profiles,
            info.counts.plans
        ),
        (4000., "laptop", "1.0", 2, 1)
    );
    let data = source.content();
    assert_eq!(data["profiles"][0]["url"], "https://example.org/secret");
    assert_eq!(data["profiles"][1]["config"]["yaml"], "本地");
    assert_eq!(data["routing"]["info_pattern"], "到期");
    assert_eq!(data["groups"][0]["conditions"]["regions"], json!(["JP"]));
    assert_eq!(data["rules"][0]["enabled"], false);
    assert_eq!(data["plans"][0]["egress"]["warp"], true);
    assert_eq!(data["mesh"][0]["settings"], json!({}));
    assert_eq!(data["settings"].as_array().unwrap().len(), 1);
}
#[test]
fn nothing_of_this_machine_goes_into_a_snapshot() {
    let bytes = Machine::populated().snapshot().encode();
    let encoded = String::from_utf8(bytes).unwrap();
    for local in [
        "download",
        "123456",
        "tag-local",
        "local-url",
        "mixed_port",
        "/config",
        "machine-only",
        "target-local",
    ] {
        assert!(!encoded.contains(local));
    }
}
#[test]
fn deleted_records_are_tombstones() {
    let source = Machine::populated();
    source.run("UPDATE profiles SET updated_at=20,deleted_at=20; UPDATE plans SET updated_at=20,deleted_at=20;");
    let data = source.content();
    assert_eq!(
        data["profiles"][0],
        json!({"id":"a","updated_at":20.,"deleted_at":20.})
    );
    assert_eq!(data["groups"], json!([]));
    assert_eq!(data["rules"], json!([]));
    assert_eq!(source.snapshot().info().counts.plans, 0);
}
#[test]
fn the_digest_follows_the_content_only() {
    let mut source = Machine::populated();
    let digest = source.snapshot().digest();
    assert_eq!(digest.len(), 64);
    source.reopen(5000.);
    source.run("UPDATE profile_contents SET yaml='new' WHERE profile_id='a'; UPDATE settings SET value='1234' WHERE key='mixed_port';");
    assert_eq!(digest, export(&source.db, "phone", "2").unwrap().digest());
    source.run("UPDATE profiles SET name='other'");
    assert_ne!(digest, source.snapshot().digest());
}
#[test]
fn round_trip_through_a_file() {
    let source = Machine::populated();
    let snapshot = source.snapshot();
    let path = source.dir.path().join("backup.json");
    fs::write(&path, snapshot.encode()).unwrap();
    let bytes = fs::read(path).unwrap();
    assert_eq!(Snapshot::decode(&bytes).unwrap().encode(), bytes);
    assert_eq!(
        Snapshot::decode(&[b"\xef\xbb\xbf", bytes.as_slice()].concat())
            .unwrap()
            .digest(),
        snapshot.digest()
    );
}
#[test]
fn what_is_no_snapshot_is_refused() {
    let source = Machine::populated();
    source.sign_in("here", "user", 15);
    let original: Value = serde_json::from_slice(&source.snapshot().encode()).unwrap();
    for (pointer, value) in [
        ("/format", json!("other")),
        ("/version", json!("3")),
        ("/content/profiles", Value::Null),
        ("/content/profiles/0/in_pool", json!("yes")),
        ("/content/profiles/0/kind", json!("provider")),
        ("/content/profiles/1/id", json!("a")),
        ("/content/profiles/1/config/yaml", json!(1)),
        ("/content/rules/0/kind", json!("lua")),
        ("/content/routing/mode", json!("global")),
        ("/content/settings/0/updated_at", json!(-1)),
        (
            "/content/overrides/0",
            json!({"scope":"global","deleted_at":5}),
        ),
        ("/content/profiles/2/provider_id", json!("")),
        ("/content/profiles/2/remote_id", json!("7")),
        ("/content/providers", Value::Null),
        ("/content/providers/0/account", Value::Null),
        ("/version", json!(1)),
    ] {
        let mut doc = original.clone();
        *doc.pointer_mut(pointer).unwrap() = value;
        assert!(
            Snapshot::decode(doc.to_string().as_bytes()).is_err(),
            "{pointer}"
        );
    }
    for field in ["url", "path", "config"] {
        let mut doc = original.clone();
        doc["content"]["profiles"][2][field] = json!("secret");
        assert!(Snapshot::decode(doc.to_string().as_bytes()).is_err());
    }
    let mut doc = original;
    doc["content"]["profiles"][0]
        .as_object_mut()
        .unwrap()
        .remove("url");
    assert!(Snapshot::decode(doc.to_string().as_bytes()).is_err());
}
#[test]
fn other_files_are_refused() {
    for bytes in [b"".as_slice(), b"[]", b"{}", b"not json", b"\xff"] {
        assert!(matches!(
            Snapshot::decode(bytes),
            Err(BackupError::InvalidFormat)
        ));
    }
}
#[test]
fn a_newer_snapshot_is_refused() {
    assert!(matches!(
        Snapshot::decode(br#"{"format":"mseek-backup","version":4}"#),
        Err(BackupError::UnsupportedVersion)
    ));
}
#[test]
fn a_huge_file_is_refused() {
    assert!(matches!(
        Snapshot::decode(&vec![0; LIMIT + 1]),
        Err(BackupError::TooLarge)
    ));
}
#[test]
fn restored_file_profiles_keep_content_without_trusting_paths() {
    let mut snapshot = Machine::populated().snapshot();
    snapshot.document.content.profiles[1]["path"] = json!("/private/secret");
    let snapshot = Snapshot::decode(&serde_json::to_vec(&snapshot.document).unwrap()).unwrap();
    assert_eq!(
        snapshot.document.content.profiles[1]["path"],
        "/private/secret"
    );
    for mode in [Merge, Replace] {
        let target = Machine::new();
        restore(&target.db, &snapshot, mode).unwrap();
        target.check("SELECT path IS NULL AND yaml='本地' FROM profiles JOIN profile_contents ON id=profile_id WHERE id='b'");
    }
}
#[test]
fn replace_into_an_empty_database_restores_everything() {
    let source = Machine::populated();
    let target = Machine::new();
    target.take(&source, Replace);
    assert_eq!(source.content(), target.content());
    target.check("SELECT count(*)=1 FROM profile_contents");
}
#[test]
fn replace_makes_this_machine_hold_what_the_snapshot_holds() {
    let source = Machine::populated();
    let target = Machine::populated();
    target.run("UPDATE profiles SET name='other' WHERE id='a'; INSERT INTO profiles(id,name,kind,position,created_at,updated_at) VALUES ('x','extra','file',2,20,20); INSERT INTO settings VALUES ('appearance','\"dark\"',20); UPDATE routing_state SET mode='profile',updated_at=20;");
    target.take(&source, Replace);
    target.check("SELECT name='订阅' AND updated_at=4000 FROM profiles WHERE id='a'");
    target.check("SELECT deleted_at=4000 FROM profiles WHERE id='x'");
    target.check("SELECT updated_at=10 FROM plan_groups");
    target.check(
        "SELECT value='\"system\"' AND updated_at=4000 FROM settings WHERE key='appearance'",
    );
    target.check("SELECT mode='plan' AND updated_at=4000 FROM routing_state");
    target.check("SELECT value='1080' FROM settings WHERE key='mixed_port'");
}
#[test]
fn replace_brings_back_what_was_deleted() {
    let target = Machine::populated();
    target.delete();
    target.take(&Machine::populated(), Replace);
    target.check("SELECT deleted_at IS NULL AND updated_at=4000 FROM profiles WHERE id='b'");
}
#[test]
fn merge_keeps_the_later_change_of_each_record() {
    let first = Machine::populated();
    let second = Machine::populated();
    first.run("UPDATE profiles SET name='first',updated_at=15 WHERE id='a'; UPDATE plan_rules SET target='DIRECT',updated_at=15; UPDATE overrides SET yaml='first',updated_at=15; INSERT INTO settings VALUES ('appearance','\"dark\"',15);");
    second.delete();
    second.run("UPDATE settings SET value='\"zh\"',updated_at=20 WHERE key='language';");
    second.take(&first, Merge);
    second.check("SELECT name='first' AND updated_at=15 FROM profiles WHERE id='a'");
    second.check("SELECT deleted_at=20 FROM plan_rules");
    second.check("SELECT value='\"zh\"' FROM settings WHERE key='language'");
    second.check("SELECT value='\"dark\"' FROM settings WHERE key='appearance'");
    first.take(&second, Merge);
    assert_eq!(first.snapshot().digest(), second.snapshot().digest());
}
#[test]
fn merge_takes_a_deletion_that_is_later() {
    let source = Machine::populated();
    source.delete();
    let target = Machine::populated();
    target.take(&source, Merge);
    target.check("SELECT deleted_at=20 AND updated_at=20 FROM profiles WHERE id='b'");
    target.check("SELECT count(*)=0 FROM profile_contents WHERE profile_id='b'");
}
#[test]
fn merge_revives_what_was_changed_after_its_deletion() {
    let source = Machine::populated();
    source.run("UPDATE profiles SET name='revived',updated_at=25 WHERE id='b'");
    let target = Machine::populated();
    target.delete();
    target.take(&source, Merge);
    target.check(
        "SELECT deleted_at IS NULL AND name='revived' AND updated_at=25 FROM profiles WHERE id='b'",
    );
}
#[test]
fn merge_keeps_the_config_read_later() {
    let source = Machine::populated();
    let target = Machine::populated();
    source.run("UPDATE profile_contents SET yaml='later',updated_at=30");
    target.run("UPDATE profiles SET name='local',updated_at=40");
    let older_config = target.snapshot();
    target.take(&source, Merge);
    restore(&source.db, &older_config, Merge).unwrap();
    for machine in [source, target] {
        machine.check("SELECT name='local' AND yaml='later' FROM profiles JOIN profile_contents ON id=profile_id WHERE id='b'");
    }
}

#[test]
fn a_download_never_becomes_a_portable_file_config() {
    let source = Machine::populated();
    source.run(
        "DELETE FROM profile_contents WHERE profile_id='a';
                UPDATE profiles SET kind='file',url=NULL,path='/other',updated_at=20 WHERE id='a';",
    );
    for mode in [Merge, Replace] {
        let target = Machine::populated();
        target.take(&source, mode);
        target.check("SELECT NOT EXISTS (SELECT 1 FROM profile_contents WHERE profile_id='a')");
        assert!(!target.content().to_string().contains("download"));
    }
}
#[test]
fn merge_routing_state_and_new_records() {
    let source = Machine::populated();
    let target = Machine::new();
    target.take(&source, Merge);
    assert_eq!(source.content(), target.content());
}
#[test]
fn a_tombstone_of_something_never_here_adds_nothing() {
    let source = Machine::populated();
    source.delete();
    let target = Machine::new();
    target.take(&source, Merge);
    target.check("SELECT count(*)=0 FROM profiles WHERE id='b'");
    target.check("SELECT count(*)=0 FROM plan_rules");
}
#[test]
fn settings_this_version_does_not_accept_are_left_out() {
    let mut doc: Value = serde_json::from_slice(&Machine::populated().snapshot().encode()).unwrap();
    for (key, value) in [
        ("appearance", json!("sepia")),
        ("mixed_port", json!(1234)),
        ("unknown", json!(true)),
    ] {
        doc["content"]["settings"]
            .as_array_mut()
            .unwrap()
            .push(json!({"key":key,"value":value,"updated_at":10}));
    }
    let target = Machine::new();
    restore(
        &target.db,
        &Snapshot::decode(doc.to_string().as_bytes()).unwrap(),
        Replace,
    )
    .unwrap();
    target.check("SELECT count(*)=1 AND min(key)='language' FROM settings");
}
#[test]
fn tombstones_stay_their_time() {
    let mut machine = Machine::populated();
    machine.delete();
    let before = machine.snapshot();
    machine.reopen(20. + 90. * 86400.);
    assert_eq!(before.digest(), machine.snapshot().digest());
    machine.check("SELECT count(*)=1 FROM backup_targets");
}
#[test]
fn old_tombstones_are_purged_at_startup() {
    let mut machine = Machine::populated();
    machine.delete();
    machine.reopen(21. + 90. * 86400.);
    machine.check("SELECT count(*)=1 FROM profiles");
    machine.check("SELECT count(*)=0 FROM backup_targets");
    machine.check("SELECT count(*)=1 AND min(deleted_at)=30 FROM overrides");
}
#[test]
fn a_merge_brings_back_what_was_deleted_before_the_tombstones_went() {
    let mut machine = Machine::populated();
    let older = machine.snapshot();
    machine.delete();
    restore(&machine.db, &older, Merge).unwrap();
    machine.check("SELECT deleted_at=20 FROM profiles WHERE id='b'");
    machine.reopen(21. + 90. * 86400.);
    restore(&machine.db, &older, Merge).unwrap();
    machine.check("SELECT count(*)=2 FROM profiles WHERE deleted_at IS NULL");
    machine.check("SELECT deleted_at=30 FROM overrides WHERE scope='global'");
    machine.check("SELECT count(*)=1 FROM plan_rules");
}
#[test]
fn restore_changes_selection_only_when_accepting_routing() {
    for mode in [Replace, Merge] {
        for stamp in [5, 10, 15] {
            let source = Machine::populated();
            source.run(&format!(
                "UPDATE routing_state SET plan_id=NULL,updated_at={stamp}"
            ));
            let target = Machine::populated();
            target.take(&source, mode);
            assert_eq!(
                store::Routing(&target.db)
                    .state()
                    .unwrap()
                    .plan_id
                    .is_some(),
                mode == Merge && stamp <= 10
            );
        }
    }
}
#[test]
fn cloud_summary_keeps_sequence_and_original_text() {
    let family = "👨‍👩‍👧‍👦";
    let prefix = "x".repeat(116);
    let value = format!("{prefix}{family}");
    assert_eq!(fit("device", &value), prefix);
    assert!(value.ends_with(family));
    assert_eq!(fit("device", &format!("{prefix}e\u{301}")), prefix);
    assert_eq!(fit("device", "e\u{301}"), "e\u{301}");
}
#[test]
fn restore_rolls_back_on_storage_failure() {
    let target = Machine::new();
    target.run(
        "CREATE TRIGGER fail BEFORE INSERT ON settings BEGIN SELECT RAISE(ABORT,'secret'); END;",
    );
    let result = restore(&target.db, &Machine::populated().snapshot(), Replace);
    assert_eq!(result, Err(BackupError::Storage("storage_failed".into())));
    assert!(target.snapshot().empty());
}

#[test]
fn a_snapshot_holds_providers_without_sessions_or_billing() {
    let source = Machine::new();
    source.sign_in("here", "user", 10);
    let data = source.content();
    assert_eq!(
        data["providers"][0],
        json!({"id":"here","origin":"https://example.org","account":"mail","name":"账户","user_id":"user","position":0,"created_at":10.,"updated_at":10.})
    );
    let profile = &data["profiles"][0];
    assert_eq!(profile["provider_id"], "here");
    assert_eq!(profile["remote_id"], 7);
    for field in ["url", "path", "config"] {
        assert!(profile.get(field).is_none());
    }
    for private in ["billing", "provider-cache"] {
        assert!(!data.to_string().contains(private));
    }
}
#[test]
fn a_provider_signed_out_of_is_a_tombstone() {
    let source = Machine::new();
    source.sign_in("here", "user", 10);
    source.sign_out();
    assert_eq!(
        source.content()["providers"][0],
        json!({"id":"here","updated_at":30.,"deleted_at":30.})
    );
}
#[test]
fn a_version_3_snapshot_round_trips() {
    let source = Machine::populated();
    source.sign_in("shared", "user", 15);
    let snapshot = Snapshot::decode(&source.snapshot().encode()).unwrap();
    let target = Machine::new();
    for mode in [Replace, Merge, Replace] {
        restore(&target.db, &snapshot, mode).unwrap();
        assert_eq!(target.snapshot().digest(), snapshot.digest());
        target.check("SELECT count(*)=0 FROM provider_subscriptions");
        target.check("SELECT profile_id='shared-7' FROM routing_state");
    }
}
#[test]
fn signing_in_is_something_to_back_up() {
    let machine = Machine::new();
    assert!(machine.snapshot().empty());
    machine
        .run("INSERT INTO providers VALUES ('id','origin','name','account','user',0,10,10,NULL)");
    assert!(!machine.snapshot().empty());
}
#[test]
fn a_restore_drops_what_billing_said_of_the_profiles_it_removes() {
    let machine = Machine::new();
    machine.sign_in("here", "user", 10);
    machine.take(&machine, Replace);
    machine.check("SELECT count(*)=1 FROM provider_subscriptions");
    machine.take(&Machine::new(), Replace);
    machine.check("SELECT count(*)=0 FROM provider_subscriptions");
    machine.check("SELECT deleted_at=4000 FROM providers");
}
fn devices(user: &str) -> (Machine, Machine) {
    let laptop = Machine::new();
    laptop.sign_in("laptop", "user", 25);
    let desktop = Machine::new();
    desktop.sign_in("desktop", user, 20);
    (laptop, desktop)
}
#[test]
fn merging_another_devices_sign_in_at_the_same_origin_keeps_this_ones() {
    let (laptop, desktop) = devices("user");
    desktop.take(&laptop, Merge);
    desktop.check("SELECT count(*)=1 AND min(id)='desktop' FROM providers");
    desktop.check("SELECT count(*)=1 AND min(id)='desktop-7' FROM profiles");
    desktop.check("SELECT profile_id='desktop-7' FROM routing_state");
    desktop.check("SELECT count(*)=1 AND min(scope)='desktop-7' FROM overrides");
    desktop.check("SELECT count(*)=1 FROM provider_subscriptions");
    laptop.take(&desktop, Merge);
    laptop.check("SELECT count(*)=1 AND min(id)='laptop' FROM providers");
}
#[test]
fn another_account_at_the_same_origin_is_left_out_as_well() {
    let (laptop, desktop) = devices("other");
    desktop.take(&laptop, Merge);
    desktop.check("SELECT count(*)=1 AND min(user_id)='other' FROM providers");
    assert!(
        store::Profiles(&desktop.db)
            .load()
            .unwrap()
            .active
            .is_none()
    );
}
#[test]
fn a_provider_signed_in_to_again_elsewhere_replaces_the_one_signed_out_of() {
    let source = Machine::new();
    source.sign_in("first", "user", 10);
    let target = Machine::new();
    target.take(&source, Merge);
    source.sign_out();
    source.sign_in("again", "user", 31);
    target.take(&source, Merge);
    target.check("SELECT count(*)=1 AND min(id)='again' FROM providers WHERE deleted_at IS NULL");
    target.check("SELECT count(*)=1 AND min(id)='again-7' FROM profiles WHERE deleted_at IS NULL");
}
#[test]
fn replacing_takes_the_snapshots_provider() {
    let (laptop, desktop) = devices("user");
    desktop.take(&laptop, Replace);
    desktop.check("SELECT count(*)=1 AND min(id)='laptop' FROM providers WHERE deleted_at IS NULL");
    desktop.check("SELECT deleted_at=4000 FROM providers WHERE id='desktop'");
    desktop.check("SELECT profile_id='laptop-7' FROM routing_state");
    desktop.check("SELECT count(*)=0 FROM provider_subscriptions");
}
#[test]
fn one_profile_stands_for_a_subscription() {
    let source = Machine::new();
    source.sign_in("shared", "user", 10);
    let target = Machine::new();
    target.take(&source, Merge);
    source.run("UPDATE profiles SET id='elsewhere'; UPDATE routing_state SET profile_id='elsewhere',updated_at=20;");
    target.take(&source, Merge);
    target.check("SELECT count(*)=1 AND min(id)='shared-7' FROM profiles");
    target.check("SELECT profile_id='shared-7' FROM routing_state");
}
#[test]
fn a_sign_out_elsewhere_takes_the_providers_profiles_with_it() {
    let source = Machine::new();
    source.sign_in("shared", "user", 10);
    let target = Machine::new();
    target.take(&source, Merge);
    source.sign_out();
    target.run(
        "UPDATE profiles SET name='changed',updated_at=35; UPDATE overrides SET updated_at=35;",
    );
    target.take(&source, Merge);
    target.check("SELECT deleted_at=4000 FROM profiles");
    target.check("SELECT deleted_at=4000 FROM overrides");
    target.check("SELECT deleted_at=30 FROM providers");
}

#[test]
fn plan_sources_and_providers_survive_restore_and_older_snapshots_still_load() {
    let source = Machine::populated();
    source.run(r#"UPDATE plans SET source_id='a',rule_providers='{"news":{"behavior":"domain"}}'"#);
    let target = Machine::new();
    target.take(&source, Replace);
    let plan = store::Routing(&target.db).plans().unwrap().remove(0);
    assert_eq!(plan.source_id.as_deref(), Some("a"));
    assert_eq!(plan.rule_providers["news"]["behavior"], "domain");
    let mut old = source.snapshot().document;
    let row = old.content.plans[0].as_object_mut().unwrap();
    row.remove("source_id");
    row.remove("rule_providers");
    restore(&target.db, &Snapshot::new(old).unwrap(), Replace).unwrap();
    let plan = store::Routing(&target.db).plans().unwrap().remove(0);
    assert!(plan.source_id.is_none() && plan.rule_providers.is_empty());
}

#[test]
fn node_edits_round_trip_with_the_profile_override() {
    let source = Machine::populated();
    let id = store::ProfileId::new("a".into()).unwrap();
    let mut edits = store::NodeEdits::default();
    edits.proxies.insert(
        "A".into(),
        serde_json::json!({"name":"A","type":"http","server":"local.test","port":443}),
    );
    let profiles = store::Profiles(&source.db);
    profiles.write_override(Some(&id), "ipv6: true").unwrap();
    profiles.write_node_edits(&id, &edits).unwrap();
    let target = Machine::new();
    target.take(&source, Replace);
    let profiles = store::Profiles(&target.db);
    assert_eq!(profiles.read_override(Some(&id)).unwrap(), "ipv6: true");
    assert_eq!(profiles.node_edits(&id).unwrap().proxies, edits.proxies);
}
