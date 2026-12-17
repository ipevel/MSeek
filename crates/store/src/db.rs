use crate::{Clock, StoreError};
use rusqlite::{
    Connection, ErrorCode, Transaction, TransactionBehavior, params_from_iter, types::Value,
};
use std::{
    collections::BTreeMap,
    fs, io,
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

const NAME: &str = "mseek-native.db";
const MIGRATIONS: &[&str] = &[include_str!("schema_v1.sql"), include_str!("schema_v2.sql")];
const RETENTION: f64 = 90.0 * 86_400.0;
const SOFT_DELETED: &[&str] = &[
    "profiles",
    "overrides",
    "plans",
    "plan_groups",
    "plan_rules",
    "backup_targets",
    "mesh_networks",
    "providers",
];

pub struct Database {
    pub(crate) policy_changes: tokio::sync::watch::Sender<()>,
    connection: Mutex<Connection>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl Database {
    pub fn policy_changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.policy_changes.subscribe()
    }

    pub fn now(&self) -> f64 {
        self.clock.now()
    }

    pub fn open(dir: &Path, clock: Arc<dyn Clock>) -> Result<Self, StoreError> {
        fs::create_dir_all(dir).map_err(unwritable)?;
        let path = dir.join(NAME);
        let connection = match connect(&path) {
            Ok(Some(connection)) => connection,
            Err(StoreError::Sqlite(error))
                if matches!(
                    error.sqlite_error_code(),
                    Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
                ) =>
            {
                recover(dir, clock.now())?
            }
            Ok(None) => recover(dir, clock.now())?,
            Err(error) => return Err(error),
        };
        let database = Self {
            policy_changes: tokio::sync::watch::Sender::new(()),
            connection: Mutex::new(connection),
            clock,
        };
        database.purge()?;
        Ok(database)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    pub fn transaction<T>(
        &self,
        f: impl FnOnce(&Transaction) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let mut connection = self.lock();
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::Sqlite)?;
        let value = f(&transaction)?;
        transaction.commit().map_err(StoreError::Sqlite)?;
        Ok(value)
    }

    pub fn read<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        f(&self.lock())
    }

    pub fn data_version(&self) -> u64 {
        self.lock()
            .query_row("PRAGMA data_version", [], |row| row.get::<_, u32>(0))
            .map(u64::from)
            .unwrap_or_default()
    }

    pub fn purge(&self) -> Result<usize, StoreError> {
        self.transaction(|transaction| {
            let cutoff = self.clock.now() - RETENTION;
            let mut removed = 0;
            for table in SOFT_DELETED {
                removed += transaction
                    .execute(
                        &format!("DELETE FROM {table} WHERE deleted_at < ?"),
                        [cutoff],
                    )
                    .map_err(StoreError::Sqlite)?;
            }
            for table in ["profile_contents", "provider_subscriptions"] {
                removed += transaction
                    .execute(
                        &format!(
                            "DELETE FROM {table} WHERE profile_id NOT IN
                    (SELECT id FROM profiles WHERE deleted_at IS NULL)"
                        ),
                        [],
                    )
                    .map_err(StoreError::Sqlite)?;
            }
            Ok(removed)
        })
    }
}

fn unwritable(error: io::Error) -> StoreError {
    StoreError::Unwritable(error.to_string())
}

fn recover(dir: &Path, now: f64) -> Result<Connection, StoreError> {
    let stamp = now as i64;
    let mut aside = format!("{NAME}.{stamp}.bad");
    let mut index = 0;
    while dir.join(&aside).try_exists().map_err(unwritable)? {
        index += 1;
        aside = format!("{NAME}.{stamp}.{index}.bad");
    }
    for suffix in ["", "-wal", "-shm"] {
        let from = dir.join(format!("{NAME}{suffix}"));
        let to = dir.join(format!("{aside}{suffix}"));
        match fs::rename(from, to) {
            Err(error) if !suffix.is_empty() && error.kind() == io::ErrorKind::NotFound => (),
            result => result.map_err(unwritable)?,
        }
    }
    connect(&dir.join(NAME))?
        .ok_or_else(|| StoreError::Unusable("unsupported schema version".into()))
}

fn connect(path: &Path) -> Result<Option<Connection>, StoreError> {
    let mut connection = Connection::open(path).map_err(StoreError::Sqlite)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(StoreError::Sqlite)?;
    let version = user_version(&connection).map_err(StoreError::Sqlite)?;
    if version > MIGRATIONS.len() {
        return Ok(None);
    }
    let occupied: bool = connection
        .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
            row.get(0)
        })
        .map_err(StoreError::Sqlite)?;
    if version != 0 || occupied {
        let marker: bool = connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema
            WHERE type = 'table' AND name = 'schema_owner')",
                [],
                |row| row.get(0),
            )
            .map_err(StoreError::Sqlite)?;
        if !marker
            || !connection
                .query_row(
                    "SELECT count(*) = 1 AND min(owner) = 'mseek-native'
            FROM schema_owner",
                    [],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(StoreError::Sqlite)?
        {
            return Err(StoreError::Unusable("unexpected schema owner".into()));
        }
    }
    connection
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")
        .map_err(StoreError::Sqlite)?;
    migrate(&mut connection, MIGRATIONS).map_err(StoreError::Sqlite)?;
    Ok(Some(connection))
}

fn user_version(connection: &Connection) -> rusqlite::Result<usize> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get::<_, u32>(0))
        .map(|version| version as usize)
}

fn migrate(connection: &mut Connection, migrations: &[&str]) -> rusqlite::Result<()> {
    loop {
        let step = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = user_version(&step)?;
        if version == migrations.len() {
            return Ok(());
        }
        let sql = migrations
            .get(version)
            .ok_or(rusqlite::Error::InvalidQuery)?;
        step.execute_batch(sql)?;
        step.pragma_update(None, "user_version", (version + 1) as i64)?;
        step.commit()?;
    }
}

pub(crate) fn sync_rows(
    transaction: &Transaction,
    table: &'static str,
    columns: &[&'static str],
    rows: &[Vec<Value>],
    now: f64,
    parent: Option<(&'static str, &str)>,
    created_at: bool,
) -> rusqlite::Result<()> {
    let (&key, fields) = columns.split_first().ok_or(rusqlite::Error::InvalidQuery)?;
    let scope = parent.map_or(String::new(), |(column, _)| format!(" AND {column} = ?"));
    let parent_value = parent.map(|(_, value)| Value::Text(value.into()));
    let mut names = parent.iter().map(|(column, _)| *column).collect::<Vec<_>>();
    names.extend_from_slice(columns);
    if created_at {
        names.push("created_at");
    }
    names.push("updated_at");
    let placeholders = vec!["?"; names.len()].join(", ");
    let mut insert = transaction.prepare(&format!(
        "INSERT INTO {table} ({}) VALUES ({placeholders})",
        names.join(", ")
    ))?;
    let mut select = transaction.prepare(&format!(
        "SELECT {}, deleted_at IS NULL FROM {table} WHERE 1{scope}",
        columns.join(", ")
    ))?;
    let mut stored = select
        .query_map(params_from_iter(parent_value.iter()), |row| {
            let values = (1..columns.len())
                .map(|index| row.get::<_, Value>(index))
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok((
                row.get::<_, String>(0)?,
                (values, row.get::<_, bool>(columns.len())?),
            ))
        })?
        .collect::<rusqlite::Result<BTreeMap<_, _>>>()?;
    let assignments = fields
        .iter()
        .map(|field| format!("{field} = ?, "))
        .collect::<String>();
    let mut update = transaction.prepare(&format!(
        "UPDATE {table} SET {assignments}updated_at = ?, deleted_at = NULL WHERE {key} = ?{scope}"
    ))?;
    let stamp = Value::Real(now);
    for row in rows {
        let [Value::Text(id), values @ ..] = row.as_slice() else {
            return Err(rusqlite::Error::InvalidQuery);
        };
        if let Some((old, live)) = stored.remove(id) {
            if !live || old != values {
                update.execute(params_from_iter(
                    values
                        .iter()
                        .chain([&stamp, &row[0]])
                        .chain(parent_value.iter()),
                ))?;
            }
        } else {
            insert.execute(params_from_iter(
                parent_value
                    .iter()
                    .chain(row)
                    .chain(std::iter::repeat_n(&stamp, if created_at { 2 } else { 1 })),
            ))?;
        }
    }
    let mut delete = transaction.prepare(&format!(
        "UPDATE {table} SET deleted_at = ?1, updated_at = ?1 WHERE {key} = ?2{scope}"
    ))?;
    for (id, (_, live)) in stored {
        if live {
            delete.execute(params_from_iter(
                [stamp.clone(), Value::Text(id)]
                    .iter()
                    .chain(parent_value.iter()),
            ))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
