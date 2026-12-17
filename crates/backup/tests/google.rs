use backup::{
    AutoBackup, BackupError, BackupProvider, GoogleDriveProvider, LoopbackRedirect, OAuthRedirect,
    Snapshot, Target, export,
};
use serde_json::json;
use std::sync::Arc;
use store::{
    BackupTargets, Database,
    secrets::{CredentialError, CredentialStore, GoogleToken, MemoryCredentials, Secret},
};
use testkit::{FakeClock, FakeGoogle};

struct Scene {
    server: Arc<FakeGoogle>,
    drive: Arc<GoogleDriveProvider>,
    vault: Arc<MemoryCredentials>,
    db: Arc<Database>,
    clock: Arc<FakeClock>,
    dir: tempfile::TempDir,
}
impl Scene {
    fn new() -> Self {
        let server = Arc::new(FakeGoogle::offline("test@example.org".into()));
        let vault = Arc::new(MemoryCredentials::default());
        let drive = Arc::new(GoogleDriveProvider::new(
            server.client(),
            "fixture".into(),
            server.clone(),
            vault.clone(),
        ));
        let dir = tempfile::tempdir().unwrap();
        let clock = Arc::new(FakeClock::new(5000.));
        let db = Arc::new(Database::open(dir.path(), clock.clone()).unwrap());
        db.transaction(|tx| {
            tx.execute(
                "INSERT INTO profiles(id,name,kind,url,position,created_at,updated_at)
                 VALUES ('a','test','subscription','https://example.org/s',0,10,10)",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        Self {
            server,
            drive,
            vault,
            db,
            clock,
            dir,
        }
    }
    fn snapshot(&self) -> Snapshot {
        export(&self.db, "desktop", "1").unwrap()
    }
    async fn signed() -> Self {
        let scene = Self::new();
        assert_eq!(scene.drive.sign_in().await.unwrap(), "test@example.org");
        scene
    }
}
#[tokio::test]
async fn signing_in_through_the_browser() {
    let scene = Scene::signed().await;
    let reopened = GoogleDriveProvider::new(
        scene.server.client(),
        "fixture".into(),
        scene.server.clone(),
        scene.vault.clone(),
    );
    assert_eq!(
        reopened.account().await.as_deref(),
        Some("test@example.org")
    );
    assert!(reopened.list().await.unwrap().is_empty());
    assert_eq!(scene.server.refreshes(), 1);
}
#[tokio::test]
async fn declining_failing_or_walking_away() {
    let scene = Scene::new();
    scene.server.grant_scope("other");
    assert_eq!(scene.drive.sign_in().await, Err(BackupError::NotAuthorized));
    scene.server.fail_next(503, json!({}));
    assert_eq!(scene.drive.sign_in().await, Err(BackupError::Unreachable));
    assert!(scene.drive.account().await.is_none());
}
#[tokio::test]
async fn cancelling_the_sign_in_closes_the_listener() {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let sender = std::sync::Mutex::new(Some(sender));
    let redirect = LoopbackRedirect::new(move |url| {
        let uri = url
            .query_pairs()
            .find(|(key, _)| key == "redirect_uri")
            .unwrap()
            .1
            .into_owned();
        sender.lock().unwrap().take().unwrap().send(uri).unwrap();
        Ok(())
    });
    let task = tokio::spawn(async move {
        redirect
            .authorize("https://example.org".parse().unwrap(), "state")
            .await
    });
    let Ok(uri) = receiver.await else {
        panic!("loopback failed before browser launch: {:?}", task.await);
    };
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(
        tokio::net::TcpStream::connect(uri.strip_prefix("http://").unwrap())
            .await
            .is_err()
    );
}
struct Locked;
impl CredentialStore for Locked {
    fn read(&self, _: &str) -> Result<Option<Secret>, CredentialError> {
        Err(CredentialError::Denied)
    }
    fn write(&self, _: &str, _: &str) -> Result<(), CredentialError> {
        Err(CredentialError::Denied)
    }
    fn delete(&self, _: &str) -> Result<(), CredentialError> {
        Err(CredentialError::Denied)
    }
}
#[tokio::test]
async fn a_locked_credential_store() {
    let scene = Scene::new();
    let drive = GoogleDriveProvider::new(
        scene.server.client(),
        "fixture".into(),
        scene.server.clone(),
        Arc::new(Locked),
    );
    assert_eq!(drive.sign_in().await, Err(BackupError::Credentials));
    assert!(scene.server.revoked());
}
#[tokio::test]
async fn signing_out_revokes_the_grant() {
    let scene = Scene::signed().await;
    assert!(!scene.server.revoked());
    scene.drive.sign_out().await.unwrap();
    assert!(scene.server.revoked());
    assert!(scene.drive.account().await.is_none());
}
#[tokio::test]
async fn signing_out_offline_still_forgets() {
    let scene = Scene::signed().await;
    scene.server.fail_next(503, json!({}));
    scene.drive.sign_out().await.unwrap();
    assert!(!scene.server.revoked());
    assert!(GoogleToken(scene.vault.as_ref()).read().unwrap().is_none());
}
#[tokio::test]
async fn snapshots_carry_their_info() {
    let scene = Scene::signed().await;
    let snapshot = scene.snapshot();
    let entry = scene.drive.upload(&snapshot).await.unwrap();
    let listed = scene.drive.list().await.unwrap();
    assert_eq!(listed[0].info.counts.profiles, 1);
    assert_eq!(listed[0].info.device, "desktop");
    assert_eq!(listed[0].size, entry.size);
    assert_eq!(
        scene.drive.download(&entry.id).await.unwrap().encode(),
        snapshot.encode()
    );
    scene.drive.delete(&entry.id).await.unwrap();
    scene.drive.delete(&entry.id).await.unwrap();
    assert!(scene.drive.list().await.unwrap().is_empty());
}
#[tokio::test]
async fn listing_pages_and_skips_other_files() {
    let scene = Scene::signed().await;
    for _ in 0..4 {
        scene.server.add_file(json!({"name":"other"}), vec![]);
        scene.clock.advance(1.);
        scene.drive.upload(&scene.snapshot()).await.unwrap();
    }
    let listed = scene.drive.list().await.unwrap();
    assert_eq!(listed.len(), 4);
    assert_eq!(listed[0].info.created_at, 5004.);
}
#[tokio::test]
async fn drive_failures() {
    let scene = Scene::signed().await;
    scene.server.fail_next(
        403,
        json!({"error":{"errors":[{"reason":"storageQuotaExceeded"}]}}),
    );
    assert_eq!(
        scene.drive.upload(&scene.snapshot()).await.err(),
        Some(BackupError::Full)
    );
    scene.server.fail_next(429, json!({}));
    assert_eq!(
        scene.drive.list().await.err(),
        Some(BackupError::Unreachable)
    );
    assert_eq!(
        scene.drive.download("missing").await.err(),
        Some(BackupError::NotFound)
    );
}
#[tokio::test]
async fn an_expired_access_token_is_refreshed() {
    let scene = Scene::signed().await;
    scene.server.expire_access();
    scene.drive.upload(&scene.snapshot()).await.unwrap();
    assert_eq!(scene.server.refreshes(), 1);
    assert_eq!(scene.drive.list().await.unwrap().len(), 1);
}
#[tokio::test]
async fn a_revoked_grant_waits_for_a_new_sign_in() {
    let scene = Scene::signed().await;
    scene.server.revoke_all();
    assert_eq!(
        scene.drive.list().await.err(),
        Some(BackupError::NotSignedIn)
    );
    assert!(scene.drive.account().await.is_none());
    scene.drive.sign_in().await.unwrap();
    scene.drive.list().await.unwrap();
}
#[tokio::test]
async fn tokens_stay_out_of_the_database_and_the_snapshots() {
    let scene = Scene::signed().await;
    let grant = GoogleToken(scene.vault.as_ref()).read().unwrap().unwrap();
    assert!(grant.expose().contains("temporary-refresh-grant"));
    let mut data = scene.snapshot().encode();
    for file in std::fs::read_dir(scene.dir.path()).unwrap() {
        data.extend(std::fs::read(file.unwrap().path()).unwrap())
    }
    for secret in ["temporary-refresh-grant", "access-1"] {
        assert!(!String::from_utf8_lossy(&data).contains(secret));
    }
}
#[tokio::test]
async fn automatic_backup_keeps_the_newest_ten() {
    let scene = Scene::signed().await;
    BackupTargets(&scene.db)
        .put(&Target {
            id: "drive".into(),
            provider: scene.drive.kind().into(),
            account: scene.drive.account().await.unwrap(),
            last_error: None,
            last_backup_at: None,
        })
        .unwrap();
    let auto = AutoBackup::new(
        scene.db.clone(),
        scene.clock.clone(),
        vec![scene.drive.clone()],
    );
    for _ in 0..12 {
        scene.clock.advance(1.);
        assert!(auto.backup(true).await.unwrap()[0].uploaded);
    }
    let entries = scene.drive.list().await.unwrap();
    assert_eq!(entries.len(), 10);
    assert_eq!(entries[9].info.created_at, 5003.);
}
