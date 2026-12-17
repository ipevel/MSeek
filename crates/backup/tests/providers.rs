use backup::{
    AutoBackup, BackupError, BackupProvider, DirectoryProvider, ICloudProvider, MemoryProvider,
    Target, export,
};
use std::sync::Arc;
use store::{BackupTargets, Database, State};
use testkit::{FakeClock, FakeICloud};

struct Scene {
    db: Arc<Database>,
    clock: Arc<FakeClock>,
    cloud: Arc<FakeICloud>,
    memory: Arc<MemoryProvider>,
    auto: AutoBackup,
    dir: tempfile::TempDir,
}
impl Scene {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FakeClock::new(100_000.));
        let db = Arc::new(Database::open(dir.path(), clock.clone()).unwrap());
        let cloud = Arc::new(FakeICloud::default());
        let memory = Arc::new(MemoryProvider::new("local".into()));
        let auto = AutoBackup::new(
            db.clone(),
            clock.clone(),
            vec![Arc::new(ICloudProvider::new(cloud.clone())), memory.clone()],
        );
        let scene = Self {
            db,
            clock,
            cloud,
            memory,
            auto,
            dir,
        };
        scene.add("icloud", "cloud-account");
        scene.auto.poll_changes();
        scene
    }
    fn add(&self, kind: &str, account: &str) {
        BackupTargets(&self.db)
            .put(&Target {
                id: kind.into(),
                provider: kind.into(),
                account: account.into(),
                last_backup_at: None,
                last_error: None,
            })
            .unwrap();
    }
    fn change(&self) {
        self.clock.advance(1.);
        self.db
            .transaction(|tx| {
                tx.execute(
                    "INSERT INTO profiles(id,name,kind,url,position,created_at,updated_at)
                 VALUES ('a',?1,'subscription','https://example.org/s',0,10,?2)
                 ON CONFLICT(id) DO UPDATE SET name=excluded.name,updated_at=excluded.updated_at",
                    rusqlite::params![self.db.now().to_string(), self.db.now()],
                )?;
                Ok(())
            })
            .unwrap();
    }
    fn targets(&self) -> Vec<Target> {
        BackupTargets(&self.db).list().unwrap()
    }
    fn digest(&self) -> Option<String> {
        State(&self.db).get("backup_digest:icloud").unwrap()
    }
}

#[tokio::test]
async fn upload_list_download_delete() {
    let scene = Scene::new();
    scene.change();
    let directory = DirectoryProvider::new(scene.dir.path().join("files"));
    let snapshot = export(&scene.db, "desktop", "1").unwrap();
    for provider in [&directory as &dyn BackupProvider, scene.memory.as_ref()] {
        let entry = provider.upload(&snapshot).await.unwrap();
        assert_eq!(entry.size, snapshot.encode().len() as u64);
        assert_eq!(provider.list().await.unwrap()[0].id, entry.id);
        assert_eq!(
            provider.download(&entry.id).await.unwrap().encode(),
            snapshot.encode()
        );
        provider.delete(&entry.id).await.unwrap();
        provider.delete(&entry.id).await.unwrap();
        assert_eq!(
            provider.download(&entry.id).await.err(),
            Some(BackupError::NotFound)
        );
    }
}
#[tokio::test]
async fn memory_provider_needs_an_account() {
    let scene = Scene::new();
    scene.memory.sign_out().await.unwrap();
    assert!(scene.memory.account().await.is_none());
    assert_eq!(
        scene.memory.list().await.err(),
        Some(BackupError::NotSignedIn)
    );
    assert_eq!(scene.memory.sign_in().await.unwrap(), "local");
}
#[tokio::test]
async fn a_directory_lists_only_its_own_snapshots() {
    let scene = Scene::new();
    let path = scene.dir.path();
    let provider = DirectoryProvider::new(path.into());
    let snapshot = export(&scene.db, "desktop", "1").unwrap();
    std::fs::write(path.join("other.json"), snapshot.encode()).unwrap();
    std::fs::write(
        path.join("mseek-backup-11111111111111111111111111111111.json"),
        "invalid",
    )
    .unwrap();
    provider.upload(&snapshot).await.unwrap();
    assert_eq!(provider.list().await.unwrap().len(), 1);
    assert!(provider.delete("../other.json").await.is_err());
    assert!(provider.download("other.json").await.is_err());
}
#[tokio::test]
async fn uploads_once_the_data_stays_unchanged() {
    let scene = Scene::new();
    scene.change();
    scene.auto.poll_changes();
    scene.clock.advance(29.);
    scene.change();
    scene.auto.poll_changes();
    scene.clock.advance(29.);
    assert!(scene.auto.run_due().await.is_empty());
    scene.clock.advance(1.);
    assert!(scene.auto.run_due().await[0].uploaded);
    assert!(scene.auto.due_at().is_none());
}
#[tokio::test]
async fn an_unchanged_snapshot_is_not_uploaded_again() {
    let scene = Scene::new();
    scene.change();
    assert!(scene.auto.backup(false).await.unwrap()[0].uploaded);
    scene.clock.advance(500.);
    assert!(!scene.auto.backup(false).await.unwrap()[0].uploaded);
    assert!(scene.auto.backup(true).await.unwrap()[0].uploaded);
}
#[tokio::test]
async fn catching_up_after_a_day_or_a_failure() {
    let scene = Scene::new();
    scene.change();
    assert!(scene.auto.catch_up().await[0].uploaded);
    scene.change();
    scene.clock.advance(23. * 3600.);
    assert!(scene.auto.catch_up().await.is_empty());
    scene.clock.advance(3600.);
    assert!(scene.auto.catch_up().await[0].uploaded);
}
#[tokio::test]
async fn an_empty_database_is_uploaded_nowhere() {
    let scene = Scene::new();
    assert!(!scene.auto.backup(true).await.unwrap()[0].uploaded);
    assert!(scene.targets()[0].last_backup_at.is_none());
}
#[tokio::test]
async fn targets_without_a_provider_wait() {
    let scene = Scene::new();
    scene.add("unknown", "other");
    scene.add("memory", "wrong");
    scene.change();
    assert_eq!(scene.auto.catch_up().await.len(), 1);
    assert_eq!(
        scene
            .targets()
            .iter()
            .filter(|target| target.last_backup_at.is_none())
            .count(),
        2
    );
}
#[tokio::test]
async fn forgetting_what_a_target_took() {
    let scene = Scene::new();
    scene.change();
    scene.auto.catch_up().await;
    assert!(scene.digest().is_some());
    scene.auto.forget("icloud").unwrap();
    assert!(scene.digest().is_none());
    assert!(scene.auto.catch_up().await[0].uploaded);
}
#[tokio::test]
async fn changes_see_every_write_but_the_backups_own() {
    let scene = Scene::new();
    scene.clock.advance(30.);
    scene.auto.run_due().await;
    scene.change();
    scene.auto.backup(true).await.unwrap();
    scene.auto.poll_changes();
    assert_eq!(scene.auto.due_at(), Some(scene.db.now() + 30.));
}
#[tokio::test]
async fn a_success_starts_no_further_upload() {
    let scene = Scene::new();
    scene.change();
    scene.auto.poll_changes();
    scene.clock.advance(30.);
    assert!(scene.auto.run_due().await[0].uploaded);
    scene.auto.poll_changes();
    assert!(scene.auto.due_at().is_none());
}
#[tokio::test]
async fn a_failing_target_waits_for_the_catch_up() {
    let scene = Scene::new();
    scene.change();
    *scene.cloud.failure.lock().unwrap() = Some(BackupError::Full);
    assert_eq!(
        scene.auto.catch_up().await[0].error,
        Some(BackupError::Full)
    );
    assert_eq!(scene.targets()[0].last_error.as_deref(), Some("cloud_full"));
    *scene.cloud.failure.lock().unwrap() = None;
    scene.clock.advance(30.);
    assert!(scene.auto.run_due().await.is_empty());
    assert!(scene.auto.catch_up().await[0].uploaded);
    assert!(scene.targets()[0].last_error.is_none());
}
#[tokio::test]
async fn a_target_turned_off_during_an_upload_keeps_nothing() {
    let scene = Scene::new();
    scene.change();
    let gate = scene.cloud.gate.lock().await;
    let upload = scene.auto.backup(true);
    tokio::pin!(upload);
    tokio::select! {biased; _=&mut upload=>panic!(), _=tokio::task::yield_now()=>{}}
    BackupTargets(&scene.db).delete("icloud").unwrap();
    drop(gate);
    assert!(upload.await.unwrap()[0].uploaded);
    assert!(scene.targets().is_empty());
    assert!(scene.digest().is_none());
}
#[tokio::test]
async fn keeps_the_newest_ten() {
    let scene = Scene::new();
    for _ in 0..12 {
        scene.change();
        scene.auto.backup(false).await.unwrap();
    }
    let entries = scene.cloud.storage.list().await.unwrap();
    assert_eq!(entries.len(), 10);
    assert_eq!(entries[9].info.created_at, 100003.);
}
#[tokio::test]
async fn a_failing_target_does_not_stop_the_others() {
    let scene = Scene::new();
    scene.add("memory", "local");
    scene.change();
    *scene.cloud.failure.lock().unwrap() = Some(BackupError::Unreachable);
    let attempts = scene.auto.catch_up().await;
    assert!(attempts[0].error.is_some());
    assert!(attempts[1].uploaded);
}
#[tokio::test]
async fn pruning_failures_keep_the_upload() {
    let scene = Scene::new();
    scene.change();
    *scene.cloud.list_failure.lock().unwrap() = Some(BackupError::Unreachable);
    assert!(scene.auto.catch_up().await[0].uploaded);
    assert!(scene.digest().is_some());
    assert!(scene.targets()[0].last_error.is_none());
}
#[tokio::test]
async fn targets_turned_off() {
    let scene = Scene::new();
    scene.change();
    scene.auto.catch_up().await;
    BackupTargets(&scene.db).delete("icloud").unwrap();
    assert!(scene.digest().is_none());
    assert!(scene.auto.backup(true).await.unwrap().is_empty());
}
