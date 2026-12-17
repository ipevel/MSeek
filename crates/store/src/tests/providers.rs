use super::*;
use serde_json::Value;

fn account(key: &str) -> ProviderRecord {
    ProviderRecord {
        id: key.into(),
        origin: format!("https://{key}.example"),
        name: "示例服务商".into(),
        account: "user@example.com".into(),
        user_id: "user-1".into(),
        position: 99,
        created_at: 5.,
        updated_at: 6.,
    }
}

#[test]
fn providers_in_order() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    assert!(repo.providers().unwrap().is_empty());
    repo.add(&account("first")).unwrap();
    fixture.time(2000);
    repo.add(&account("second")).unwrap();
    let rows = repo.providers().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (
            &*rows[0].id,
            &*rows[0].name,
            &*rows[0].account,
            &*rows[0].user_id,
            rows[0].position
        ),
        ("first", "示例服务商", "user@example.com", "user-1", 0)
    );
    assert_eq!((&*rows[1].id, rows[1].position), ("second", 1));
    fixture.time(3000);
    let mut moved = rows[0].clone();
    moved.position = 2;
    repo.update(&moved).unwrap();
    let rows = repo.providers().unwrap();
    assert_eq!(
        (
            &*rows[0].id,
            &*rows[1].id,
            rows[1].created_at,
            rows[1].updated_at
        ),
        ("second", "first", 1000., 3000.)
    );
    moved.position = u64::MAX;
    assert_eq!(repo.update(&moved).unwrap_err().code(), "storage_failed");
}

#[test]
fn one_provider_per_origin() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    let first = account("first");
    let other = ProviderRecord {
        origin: first.origin.clone(),
        account: "other".into(),
        ..account("other")
    };
    repo.add(&first).unwrap();
    assert_eq!(
        repo.add(&other).unwrap_err().code(),
        "provider_account_conflict"
    );
    assert_eq!(repo.providers().unwrap().len(), 1);
    repo.delete(&first.id).unwrap();
    repo.add(&other).unwrap();
    let rows = repo.providers().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, other.id);
    assert_eq!(rows[0].position, 1);
}

#[test]
fn a_provider_changes_only_when_its_values_do() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    repo.add(&account("first")).unwrap();
    let mut record = repo.providers().unwrap().remove(0);
    fixture.time(2000);
    repo.update(&record).unwrap();
    assert_eq!(repo.providers().unwrap()[0].updated_at, 1000.);
    record.name = "Example".into();
    record.origin = "https://elsewhere".into();
    record.created_at = 5.;
    repo.update(&record).unwrap();
    let saved = repo.providers().unwrap().remove(0);
    assert_eq!(
        (
            &*saved.name,
            &*saved.origin,
            saved.created_at,
            saved.updated_at
        ),
        ("Example", "https://first.example", 1000., 2000.)
    );
}

#[test]
fn signing_out_marks_the_provider_deleted() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    let record = account("first");
    repo.add(&record).unwrap();
    fixture.time(2000);
    repo.delete(&record.id).unwrap();
    fixture.time(3000);
    repo.delete(&record.id).unwrap();
    assert!(repo.providers().unwrap().is_empty());
    assert_eq!(repo.update(&record).unwrap_err().code(), "provider_unknown");
    assert!(fixture.scalar::<bool>("SELECT updated_at=2000 AND deleted_at=2000 FROM providers"));
}

fn plan(key: &str, remote_id: i64) -> Profile {
    Profile {
        id: id(key),
        kind: ProfileKind::Provider {
            provider_id: "prov1".into(),
            remote_id,
        },
        ..provider()
    }
}

fn remote(key: &str, remote_id: i64) -> Value {
    json!({"profile_id":key,"id":remote_id,"plan_id":"basic","status":"active","usable":true,
        "url":"secret-token","urls":["secret-token"],"token":"secret-token","later":{"link":"secret-token"}})
}

#[test]
fn what_billing_said_is_stored_without_links() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    Profiles(&fixture.db)
        .save(&list(vec![provider(), plan("d4", 3), subscription()], "c3"))
        .unwrap();
    assert!(repo.subscriptions("prov1").unwrap().is_empty());
    let mut expired = remote("d4", 3);
    expired["status"] = json!("expired");
    repo.save_subscriptions("prov1", &[remote("c3", 7), expired])
        .unwrap();
    let rows = repo.subscriptions("prov1").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"], 3);
    assert_eq!(rows[0]["status"], "expired");
    assert_eq!(rows[1]["id"], 7);
    assert!(fixture.scalar::<bool>("SELECT count(*)=2 FROM provider_subscriptions WHERE synced_at=1000 AND data NOT LIKE '%secret-token%' AND data NOT LIKE '%url%'"));
    fixture.time(2000);
    let mut renewed = remote("c3", 7);
    renewed["auto_renew"] = json!(true);
    repo.save_subscriptions("prov1", &[renewed]).unwrap();
    assert_eq!(repo.subscriptions("prov1").unwrap()[1]["auto_renew"], true);
    assert_eq!(
        fixture.scalar::<f64>("SELECT synced_at FROM provider_subscriptions WHERE profile_id='c3'"),
        2000.
    );
    assert!(repo.subscriptions("prov2").unwrap().is_empty());
    repo.forget("c3").unwrap();
    assert_eq!(repo.subscriptions("prov1").unwrap().len(), 1);
}

#[test]
fn only_a_live_provider_profile_takes_its_subscription() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    let profiles = Profiles(&fixture.db);
    profiles
        .save(&list(vec![provider(), subscription()], "a1"))
        .unwrap();
    repo.save_subscriptions(
        "prov1",
        &[remote("a1", 7), remote("c3", 8), remote("missing", 7)],
    )
    .unwrap();
    repo.save_subscriptions("prov2", &[remote("c3", 7)])
        .unwrap();
    profiles.save(&list(vec![subscription()], "a1")).unwrap();
    repo.save_subscriptions("prov1", &[remote("c3", 7)])
        .unwrap();
    assert_eq!(
        fixture.scalar::<i64>("SELECT count(*) FROM provider_subscriptions"),
        0
    );
}

#[test]
fn the_billing_cache_goes_with_its_profile() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    repo.add(&account("prov1")).unwrap();
    let profiles = Profiles(&fixture.db);
    profiles
        .save(&list(vec![provider(), plan("d4", 3), plan("e5", 9)], "c3"))
        .unwrap();
    repo.save_subscriptions(
        "prov1",
        &[remote("c3", 7), remote("d4", 3), remote("e5", 9)],
    )
    .unwrap();
    profiles
        .save(&list(vec![provider(), plan("e5", 9)], "c3"))
        .unwrap();
    profiles.delete_config(&id("d4")).unwrap();
    assert_eq!(repo.subscriptions("prov1").unwrap().len(), 2);
    profiles.save(&list(vec![provider()], "c3")).unwrap();
    assert_eq!(repo.subscriptions("prov1").unwrap().len(), 1);
    let fixture = fixture.reopen();
    assert_eq!(
        fixture.scalar::<String>("SELECT group_concat(profile_id) FROM provider_subscriptions"),
        "c3"
    );
    Providers(&fixture.db).delete("prov1").unwrap();
    assert_eq!(
        fixture.scalar::<i64>("SELECT count(*) FROM provider_subscriptions"),
        0
    );
}

#[test]
fn a_billing_row_this_version_cannot_read_is_left_out() {
    let fixture = Fixture::new();
    Profiles(&fixture.db)
        .save(&list(vec![provider(), plan("d4", 3)], "c3"))
        .unwrap();
    let repo = Providers(&fixture.db);
    repo.save_subscriptions("prov1", &[remote("c3", 7), remote("d4", 3)])
        .unwrap();
    fixture.execute("UPDATE provider_subscriptions SET data='[]' WHERE profile_id='d4'");
    let rows = repo.subscriptions("prov1").unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], 7);
    fixture.execute(r#"UPDATE provider_subscriptions SET data='{"id":3}' WHERE profile_id='d4'; UPDATE provider_subscriptions SET data='{' WHERE profile_id='c3'"#);
    assert!(repo.subscriptions("prov1").unwrap().is_empty());
}

#[test]
fn sign_out_rolls_back_if_billing_cleanup_fails() {
    let fixture = Fixture::new();
    let repo = Providers(&fixture.db);
    repo.add(&account("prov1")).unwrap();
    Profiles(&fixture.db)
        .save(&list(vec![provider()], "c3"))
        .unwrap();
    let record = json!({"id":7,"plan_id":"basic","status":"active","usable":true});
    repo.save_subscriptions("prov1", std::slice::from_ref(&record))
        .unwrap();
    fixture.execute(
        "CREATE TRIGGER refuse BEFORE DELETE ON provider_subscriptions
                     BEGIN SELECT RAISE(ABORT,'refused'); END",
    );
    assert_eq!(repo.delete("prov1").unwrap_err().code(), "storage_failed");
    assert_eq!(repo.providers().unwrap()[0].id, "prov1");
    assert_eq!(repo.subscriptions("prov1").unwrap(), [record]);
}

#[test]
fn failed_provider_writes_are_profile_errors() {
    let fixture = Fixture::new();
    fixture.execute(
        "CREATE TRIGGER refuse BEFORE INSERT ON providers BEGIN SELECT RAISE(ABORT,'refused'); END",
    );
    let repo = Providers(&fixture.db);
    assert_eq!(
        repo.add(&account("first")).unwrap_err().code(),
        "storage_failed"
    );
    assert!(repo.providers().unwrap().is_empty());
}
