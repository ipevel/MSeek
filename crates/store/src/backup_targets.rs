use crate::{BackupTargets, StoreError, Target};
use rusqlite::params;

fn clear_digest(connection: &rusqlite::Connection, id: &str) -> Result<(), StoreError> {
    connection.execute(
        "DELETE FROM state WHERE key=?",
        [format!("backup_digest:{id}")],
    )?;
    Ok(())
}

impl BackupTargets<'_> {
    pub fn record(&self, target: &Target, digest: Option<&str>) -> Result<u64, StoreError> {
        self.0.transaction(|transaction| {
            let before = transaction.total_changes();
            let now = self.0.now();
            let changed = transaction.execute(
                "UPDATE backup_targets SET last_backup_at=CASE WHEN ?1 IS NULL THEN ?2 ELSE last_backup_at END,
                 last_error=?1,updated_at=?3 WHERE id=?4 AND provider=?5 AND account=?6 AND deleted_at IS NULL",
                params![target.last_error,target.last_backup_at,now,target.id,target.provider,target.account],
            )?;
            if changed != 0 && let Some(digest) = digest {
                transaction.execute(
                    "INSERT INTO state(key,value,updated_at) VALUES (?,?,?) ON CONFLICT(key)
                     DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at",
                    params![format!("backup_digest:{}",target.id),crate::state::encode(&digest)?,now],
                )?;
            }
            Ok(transaction.total_changes() - before)
        })
    }

    pub fn forget(&self, id: &str) -> Result<u64, StoreError> {
        self.0.transaction(|transaction| {
            let before = transaction.total_changes();
            clear_digest(transaction, id)?;
            transaction.execute(
                "UPDATE backup_targets SET last_backup_at=NULL,last_error=NULL,updated_at=? WHERE id=? AND deleted_at IS NULL",
                params![self.0.now(),id],
            )?;
            Ok(transaction.total_changes() - before)
        })
    }

    pub fn list(&self) -> Result<Vec<Target>, StoreError> {
        self.0.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,provider,account,last_backup_at,last_error FROM backup_targets
                 WHERE deleted_at IS NULL ORDER BY created_at,id",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Target {
                    id: row.get(0)?,
                    provider: row.get(1)?,
                    account: row.get(2)?,
                    last_backup_at: row.get(3)?,
                    last_error: row.get(4)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    pub fn put(&self, target: &Target) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            let changed = transaction.execute(
                "INSERT INTO backup_targets(id,provider,account,last_backup_at,last_error,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?6)
                 ON CONFLICT(id) DO UPDATE SET provider=excluded.provider,account=excluded.account,
                 last_backup_at=CASE WHEN excluded.last_error IS NULL THEN excluded.last_backup_at
                                     ELSE backup_targets.last_backup_at END,
                 last_error=excluded.last_error,updated_at=excluded.updated_at WHERE deleted_at IS NULL",
                params![
                    target.id, target.provider, target.account, target.last_backup_at,
                    target.last_error, self.0.clock.now(),
                ],
            )?;
            if changed != 0 && target.last_backup_at.is_none() && target.last_error.is_none() {
                clear_digest(transaction, &target.id)?;
            }
            Ok(())
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "UPDATE backup_targets SET deleted_at=?2,updated_at=?2 WHERE id=?1 AND deleted_at IS NULL",
                params![id, self.0.clock.now()],
            )?;
            clear_digest(transaction, id)
        })
    }
}
