use super::*;

#[test]
fn targets_keep_creation_order_and_last_success_until_forgotten() {
    let fixture = Fixture::new();
    let repo = BackupTargets(&fixture.db);
    let mut target = Target {
        id: "z".into(),
        provider: "drive".into(),
        account: "user".into(),
        last_backup_at: None,
        last_error: None,
    };
    repo.put(&target).unwrap();
    fixture.time(2000);
    repo.put(&Target {
        id: "a".into(),
        ..target.clone()
    })
    .unwrap();
    target.last_backup_at = Some(2000.);
    repo.put(&target).unwrap();
    let state = State(&fixture.db);
    state.set("backup_digest:z", &"digest").unwrap();
    target.last_backup_at = None;
    target.last_error = Some("offline".into());
    repo.put(&target).unwrap();
    let rows = repo.list().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, "z");
    assert_eq!(rows[0].last_backup_at, Some(2000.));
    assert_eq!(rows[0].last_error, target.last_error);
    assert_eq!(
        state.get::<String>("backup_digest:z").unwrap().as_deref(),
        Some("digest")
    );
    target.last_error = None;
    repo.put(&target).unwrap();
    assert!(repo.list().unwrap()[0].last_backup_at.is_none());
    assert!(state.get::<String>("backup_digest:z").unwrap().is_none());
    state.set("backup_digest:z", &"digest").unwrap();
    repo.delete("z").unwrap();
    fixture.time(3000);
    repo.delete("z").unwrap();
    target.last_backup_at = Some(3000.);
    repo.put(&target).unwrap();
    assert_eq!(repo.list().unwrap().len(), 1);
    assert!(state.get::<String>("backup_digest:z").unwrap().is_none());
    assert!(fixture.scalar::<bool>("SELECT deleted_at=2000 AND updated_at=2000 AND last_backup_at IS NULL FROM backup_targets WHERE id='z'"));
}
