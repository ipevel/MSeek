use crate::{
    BackupError, BackupProvider, Outcome, Target, export,
    provider::{blocking, newest},
};
use std::sync::{Arc, Mutex};
use store::{BackupTargets, Clock, Database, State};

pub struct Changes {
    db: Arc<Database>,
    seen: Mutex<(u64, u64)>,
}
impl Changes {
    fn version(db: &Database) -> (u64, u64) {
        (
            db.data_version(),
            db.read(|connection| Ok(connection.total_changes()))
                .unwrap_or_default(),
        )
    }
    pub fn new(db: Arc<Database>) -> Self {
        Self {
            seen: Mutex::new(Self::version(&db)),
            db,
        }
    }
    pub fn changed(&self) -> bool {
        let mut seen = self.seen.lock().unwrap();
        let current = Self::version(&self.db);
        std::mem::replace(&mut *seen, current) != current
    }
    fn record(&self, target: &Target, digest: Option<&str>) -> Result<bool, BackupError> {
        let mut seen = self.seen.lock().unwrap();
        let written = BackupTargets(&self.db).record(target, digest)?;
        seen.1 += written;
        Ok(written != 0)
    }
}

pub struct AutoBackup {
    db: Arc<Database>,
    clock: Arc<dyn Clock>,
    providers: Vec<Arc<dyn BackupProvider>>,
    schedule: Mutex<Schedule>,
    changes: Changes,
    lock: tokio::sync::Mutex<()>,
}
#[derive(Default)]
struct Schedule {
    due: Option<f64>,
    forgotten: std::collections::HashSet<String>,
}
impl AutoBackup {
    pub fn new(
        db: Arc<Database>,
        clock: Arc<dyn Clock>,
        providers: Vec<Arc<dyn BackupProvider>>,
    ) -> Self {
        Self {
            changes: Changes::new(db.clone()),
            db,
            clock,
            providers,
            schedule: Mutex::default(),
            lock: tokio::sync::Mutex::new(()),
        }
    }
    pub fn changed(&self) {
        let mut schedule = self.schedule.lock().unwrap();
        schedule.due = Some(self.clock.now() + 30.0);
        schedule.forgotten.clear();
    }
    pub fn due_at(&self) -> Option<f64> {
        self.schedule.lock().unwrap().due
    }
    pub fn poll_changes(&self) {
        if self.changes.changed() {
            self.changed()
        }
    }
    pub fn forget(&self, id: &str) -> Result<(), BackupError> {
        let mut seen = self.changes.seen.lock().unwrap();
        seen.1 += BackupTargets(&self.db).forget(id)?;
        let mut schedule = self.schedule.lock().unwrap();
        if schedule.due.is_some() {
            schedule.forgotten.insert(id.into());
        }
        Ok(())
    }
    pub async fn run_due(&self) -> Vec<Outcome> {
        self.try_run_due().await.unwrap_or_default()
    }
    pub async fn catch_up(&self) -> Vec<Outcome> {
        self.try_catch_up().await.unwrap_or_default()
    }
    pub async fn try_run_due(&self) -> Result<Vec<Outcome>, BackupError> {
        let forgotten = {
            let mut schedule = self.schedule.lock().unwrap();
            if schedule
                .due
                .take_if(|due| *due <= self.clock.now())
                .is_none()
            {
                return Ok(vec![]);
            }
            std::mem::take(&mut schedule.forgotten)
        };
        self.run(false, |target| {
            target.last_error.is_none() && !forgotten.contains(&target.id)
        })
        .await
    }
    pub async fn try_catch_up(&self) -> Result<Vec<Outcome>, BackupError> {
        let now = self.clock.now();
        self.run(false, |target| {
            target.last_error.is_some()
                || target.last_backup_at.is_none_or(|last| now - last > 86400.)
        })
        .await
    }
    pub async fn backup(&self, force: bool) -> Result<Vec<Outcome>, BackupError> {
        self.run(force, |_| true).await
    }
    pub async fn backup_target(&self, id: &str) -> Result<Vec<Outcome>, BackupError> {
        self.run(false, |target| target.id == id).await
    }
    pub async fn provider(&self, target: &Target) -> Option<Arc<dyn BackupProvider>> {
        for provider in &self.providers {
            if provider.kind() == target.provider
                && provider.account().await.as_deref() == Some(&target.account)
            {
                return Some(provider.clone());
            }
        }
        None
    }
    async fn run(
        &self,
        force: bool,
        select: impl Fn(&Target) -> bool,
    ) -> Result<Vec<Outcome>, BackupError> {
        let _guard = self.lock.lock().await;
        let mut chosen = vec![];
        for target in BackupTargets(&self.db).list()?.into_iter().filter(select) {
            if let Some(provider) = self.provider(&target).await {
                chosen.push((target, provider))
            }
        }
        if chosen.is_empty() {
            return Ok(vec![]);
        }
        let db = self.db.clone();
        let snapshot =
            blocking(move || export(&db, std::env::consts::OS, product::version())).await?;
        let digest = snapshot.digest();
        let mut outcomes = vec![];
        for (target, provider) in chosen {
            let mut outcome = Outcome {
                target,
                uploaded: false,
                error: None,
            };
            let attempt = async {
                let target = &mut outcome.target;
                if snapshot.empty()
                    || (!force
                        && target.last_error.is_none()
                        && State(&self.db)
                            .get::<String>(&format!("backup_digest:{}", target.id))?
                            .as_ref()
                            == Some(&digest))
                {
                    return Ok(());
                }
                if let Err(error) = provider.upload(&snapshot).await {
                    target.last_error = Some(error.code().into());
                    self.changes.record(target, None)?;
                    return Err(error);
                }
                outcome.uploaded = true;
                target.last_backup_at = Some(self.clock.now());
                target.last_error = None;
                if self.changes.record(target, Some(&digest))?
                    && let Ok(mut entries) = provider.list().await
                {
                    newest(&mut entries);
                    for entry in entries.into_iter().skip(10) {
                        if provider.delete(&entry.id).await.is_err() {
                            break;
                        }
                    }
                }
                Ok(())
            }
            .await;
            outcome.error = attempt.err();
            outcomes.push(outcome);
        }
        Ok(outcomes)
    }
}
