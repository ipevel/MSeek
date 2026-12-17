use super::*;
use backup::{BackupError, BackupProvider, GoogleDriveProvider, ICloudProvider};
use testkit::{FakeClock, FakeGoogle, FakeICloud};

struct Scene {
    app: Arc<App>,
    clock: Arc<FakeClock>,
    cloud: Arc<FakeICloud>,
    google: Arc<FakeGoogle>,
    dir: TempDir,
}
impl Scene {
    fn new() -> Self {
        Self::with_cloud(Arc::new(FakeICloud::default()))
    }
    fn with_cloud(cloud: Arc<FakeICloud>) -> Self {
        let dir = TempDir::new();
        let clock = Arc::new(FakeClock::new(1_800_000_000.));
        let config = config(&dir, Arc::new(FakeKernel::new()));
        let google = Arc::new(FakeGoogle::offline("test@example.org".into()));
        let drive = GoogleDriveProvider::new(
            google.client(),
            "fixture".into(),
            google.clone(),
            config.credentials.clone(),
        );
        let fetcher = profiles::subscription::UrlFetcher::new(
            net::HttpClient::new(),
            product::config_user_agent(config.platform),
        );
        let shared =
            Arc::new(Shared::open_with(config, clock.clone(), Arc::new(fetcher), None).unwrap());
        let mut app = App::from_shared(shared.clone());
        Arc::get_mut(&mut app).unwrap().backup = BackupService::with_providers(
            shared,
            Some(Arc::new(ICloudProvider::new(cloud.clone()))),
            Some(Arc::new(drive)),
        );
        Self {
            app,
            clock,
            cloud,
            google,
            dir,
        }
    }
    fn view(&self) -> BackupView {
        self.app.backup.view().borrow().clone()
    }
    fn id(&self) -> String {
        self.view().targets[0].id.clone()
    }
    async fn change(&self, appearance: Appearance) {
        self.clock.advance(1.);
        self.app
            .settings
            .update(SettingsPatch {
                appearance: Some(appearance),
                ..Default::default()
            })
            .await
            .unwrap();
    }
    async fn export(&self) -> String {
        let file = self.dir.file(
            "example.yaml",
            "proxies: [{name: Tokyo, type: ss}]\nrules: ['MATCH,DIRECT']\n",
        );
        self.app
            .profiles
            .import_file(file.display().to_string())
            .await
            .unwrap();
        self.change(Appearance::Dark).await;
        let path = self.dir.0.join("backup.json").display().to_string();
        self.app.backup.export_file(path.clone()).await.unwrap();
        path
    }
    async fn settle(&self) {
        self.app.backup.tick(false).await.unwrap();
        self.clock.advance(31.);
        self.app.backup.tick(false).await.unwrap();
    }
    async fn appearance(&self, desired: Appearance) {
        let mut settings = self.app.settings.settings();
        tokio::time::timeout(
            std::time::Duration::from_secs(3),
            settings.wait_for(|value| value.appearance == desired),
        )
        .await
        .unwrap()
        .unwrap();
    }
}

#[tokio::test]
async fn export_then_restore_on_an_empty_machine() {
    let source = Scene::new();
    let path = source.export().await;
    let dest = Scene::new();
    let mut events = dest.app.events();
    dest.app
        .backup
        .restore_file(path, RestoreMode::Replace)
        .await
        .unwrap();
    assert!(matches!(events.try_recv(), Ok(AppEvent::RestoreCompleted)));
    assert_eq!(dest.app.profiles.view().borrow().rows.len(), 1);
    dest.appearance(Appearance::Dark).await;
}
#[tokio::test]
async fn restore_asks_on_a_machine_with_profiles() {
    let scene = Scene::new();
    let path = scene.export().await;
    scene.change(Appearance::Light).await;
    assert_eq!(
        scene.app.backup.inspect_file(path).await.unwrap().profiles,
        1
    );
    scene.appearance(Appearance::Light).await;
}
#[tokio::test]
async fn merge_keeps_the_later_changes() {
    let scene = Scene::new();
    let path = scene.export().await;
    scene.change(Appearance::Light).await;
    scene
        .app
        .backup
        .restore_file(path, RestoreMode::Merge)
        .await
        .unwrap();
    scene.appearance(Appearance::Light).await;
}
#[tokio::test]
async fn files_that_are_no_backup() {
    let scene = Scene::new();
    let path = scene.dir.file("invalid", "not json").display().to_string();
    assert_eq!(
        scene
            .app
            .backup
            .inspect_file(path.clone())
            .await
            .unwrap_err()
            .code,
        "not_a_backup"
    );
    assert!(
        scene
            .app
            .backup
            .restore_file(path, RestoreMode::Replace)
            .await
            .is_err()
    );
    assert!(!scene.view().busy);
}
#[tokio::test]
async fn icloud_backs_up_when_turned_on_and_after_changes() {
    let scene = Scene::new();
    scene.change(Appearance::Dark).await;
    scene.app.backup.enable_i_cloud().await.unwrap();
    assert!(scene.view().targets[0].last_backup_at.is_some());
    scene.change(Appearance::Light).await;
    scene.settle().await;
    assert_eq!(scene.cloud.storage.list().await.unwrap().len(), 2);
}
#[tokio::test]
async fn icloud_restores_a_new_machine() {
    let source = Scene::new();
    source.export().await;
    source.app.backup.enable_i_cloud().await.unwrap();
    let dest = Scene::with_cloud(source.cloud.clone());
    dest.app.backup.enable_i_cloud().await.unwrap();
    let entries = dest.app.backup.list(dest.id()).await.unwrap();
    assert_eq!(entries.len(), 1);
    dest.app
        .backup
        .restore(dest.id(), entries[0].id.clone(), RestoreMode::Replace)
        .await
        .unwrap();
    dest.appearance(Appearance::Dark).await;
    assert_eq!(dest.app.profiles.view().borrow().rows.len(), 1);
}
#[tokio::test]
async fn icloud_needs_the_systems_account() {
    let scene = Scene::new();
    scene.cloud.storage.sign_out().await.unwrap();
    assert_eq!(
        scene.app.backup.enable_i_cloud().await.unwrap_err().code,
        "not_signed_in"
    );
    assert!(scene.view().targets.is_empty());
}
#[tokio::test]
async fn icloud_failures_wait_for_the_hourly_catch_up() {
    let scene = Scene::new();
    scene.app.backup.tick(true).await.unwrap();
    scene.change(Appearance::Dark).await;
    *scene.cloud.failure.lock().unwrap() = Some(BackupError::Full);
    assert!(scene.app.backup.enable_i_cloud().await.is_err());
    assert_eq!(
        scene.view().targets[0].last_error.as_deref(),
        Some("cloud_full")
    );
    *scene.cloud.failure.lock().unwrap() = None;
    scene.settle().await;
    assert!(scene.cloud.storage.list().await.unwrap().is_empty());
    scene.clock.advance(3600.);
    scene.app.backup.tick(true).await.unwrap();
    assert!(scene.view().targets[0].last_error.is_none());
    assert!(scene.view().targets[0].last_backup_at.is_some());
}
#[tokio::test]
async fn icloud_waits_while_the_system_is_signed_out() {
    let scene = Scene::new();
    scene.app.backup.enable_i_cloud().await.unwrap();
    scene.cloud.storage.sign_out().await.unwrap();
    scene.change(Appearance::Light).await;
    scene.settle().await;
    assert!(!scene.view().icloud_available);
    assert!(scene.view().targets[0].last_error.is_none());
    scene.cloud.storage.sign_in().await.unwrap();
    scene.settle().await;
    assert_eq!(scene.cloud.storage.list().await.unwrap().len(), 1);
}
#[tokio::test]
async fn icloud_off_or_deleted_waits_for_an_upload_in_flight() {
    let scene = Scene::new();
    scene.change(Appearance::Dark).await;
    scene.app.backup.enable_i_cloud().await.unwrap();
    for delete in [true, false] {
        let gate = scene.cloud.gate.lock().await;
        let app = scene.app.clone();
        let mut view = scene.app.backup.view();
        let upload = tokio::spawn(async move { app.backup.backup_now().await });
        view.wait_for(|value| value.busy).await.unwrap();
        let operation = async {
            if delete {
                scene.app.backup.delete_all(scene.id()).await
            } else {
                scene.app.backup.disable_target(scene.id()).await
            }
        };
        tokio::pin!(operation);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), &mut operation)
                .await
                .is_err()
        );
        drop(gate);
        upload.await.unwrap().unwrap();
        operation.await.unwrap();
        if delete {
            scene.settle().await;
            assert!(scene.cloud.storage.list().await.unwrap().is_empty());
        }
    }
    assert!(scene.view().targets.is_empty());
}
#[tokio::test]
async fn icloud_needs_the_signed_app() {
    let dir = TempDir::new();
    let app = App::open(config(&dir, Arc::new(FakeKernel::new()))).unwrap();
    assert_eq!(
        app.backup.enable_i_cloud().await.unwrap_err().code,
        "cloud_unavailable"
    );
    assert!(!app.backup.view().borrow().icloud_available);
}
#[tokio::test]
async fn google_drive_signs_in_backs_up_and_signs_out() {
    let scene = Scene::new();
    scene.change(Appearance::Dark).await;
    scene.app.backup.sign_in_google().await.unwrap();
    assert_eq!(scene.app.backup.list(scene.id()).await.unwrap().len(), 1);
    scene.app.backup.sign_out_google().await.unwrap();
    assert!(scene.view().google_account.is_none());
    assert!(scene.view().targets.is_empty());
}
#[tokio::test]
async fn google_drive_sign_in_cancelled_or_declined() {
    let scene = Scene::new();
    let browser = scene.google.browser.lock().await;
    let app = scene.app.clone();
    let mut view = app.backup.view();
    let task = tokio::spawn(async move { app.backup.sign_in_google().await });
    view.wait_for(|view| view.busy).await.unwrap();
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        view.wait_for(|view| !view.busy),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(scene.view().targets.is_empty());
    drop(browser);
    scene.google.grant_scope("other");
    assert_eq!(
        scene.app.backup.sign_in_google().await.unwrap_err().code,
        "not_authorized"
    );
    assert!(scene.view().targets.is_empty());
    assert!(!scene.view().busy);
}
#[tokio::test]
async fn google_drive_asks_to_sign_in_again() {
    let scene = Scene::new();
    scene.change(Appearance::Dark).await;
    scene.app.backup.sign_in_google().await.unwrap();
    scene.google.revoke_all();
    assert_eq!(
        scene.app.backup.backup_now().await.unwrap_err().code,
        "not_signed_in"
    );
    assert!(scene.view().google_account.is_none());
    assert!(scene.view().targets[0].last_error.is_some());
    scene.app.backup.sign_in_google().await.unwrap();
    assert!(scene.view().targets[0].last_error.is_none());
}
#[tokio::test]
async fn icloud_and_google_drive_together() {
    let scene = Scene::new();
    scene.change(Appearance::Light).await;
    scene.app.backup.sign_in_google().await.unwrap();
    scene.app.backup.enable_i_cloud().await.unwrap();
    assert_eq!(scene.view().targets.len(), 2);
    scene.app.backup.backup_now().await.unwrap();
    for target in scene.view().targets {
        assert_eq!(scene.app.backup.list(target.id).await.unwrap().len(), 2)
    }
}
#[tokio::test]
async fn the_group_and_the_restore_dialog() {
    let scene = Scene::new();
    let path = scene.export().await;
    let preview = scene.app.backup.inspect_file(path).await.unwrap();
    assert!(!preview.legacy);
    assert_eq!(preview.plans, 2);
    assert!(!preview.device.is_empty());
}
#[tokio::test]
async fn the_icloud_row_and_its_dialogs() {
    let scene = Scene::new();
    scene.change(Appearance::Dark).await;
    scene.app.backup.enable_i_cloud().await.unwrap();
    assert!(scene.view().icloud_available);
    scene.app.backup.delete_all(scene.id()).await.unwrap();
    assert!(scene.view().targets[0].last_backup_at.is_none());
}
#[tokio::test]
async fn the_google_drive_row_and_its_menu() {
    let scene = Scene::new();
    assert!(scene.view().google_available);
    scene.app.backup.sign_in_google().await.unwrap();
    assert_eq!(
        scene.view().google_account.as_deref(),
        Some("test@example.org")
    );
    assert_eq!(scene.view().targets[0].provider, "google_drive");
}
