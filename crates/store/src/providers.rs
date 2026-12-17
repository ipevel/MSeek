use crate::{ProviderRecord, Providers, StoreError, state::encode};
use rusqlite::{Connection, params};
use serde_json::Value;

fn clear_cache(connection: &Connection, provider_id: &str) -> Result<(), StoreError> {
    connection.execute(
        "DELETE FROM provider_subscriptions WHERE profile_id IN
         (SELECT id FROM profiles WHERE provider_id = ?)",
        [provider_id],
    )?;
    Ok(())
}

fn billing_record(mut value: Value) -> Option<Value> {
    let fields = value.as_object_mut()?;
    fields.get("id")?.as_i64()?;
    fields.get("plan_id")?.as_str()?;
    fields.get("status")?.as_str()?;
    fields.get("usable")?.as_bool()?;
    fields.retain(|key, field| match key.as_str() {
        "id" | "plan_id" | "status" | "usable" => true,
        "plan_name" | "user_id" | "reset_mode" | "access" => field.is_string(),
        "trial" | "auto_renew" => field.is_boolean(),
        "start_at" | "period_start" | "created_at" | "updated_at" => field.is_number(),
        "expire_at" => field.is_null() || field.is_number(),
        "traffic_limit" | "total" => field.is_null() || field.is_u64(),
        "extra_bytes" | "upload" | "download" | "speed_limit" | "device_limit"
        | "online_devices" => field.is_u64(),
        _ => false,
    });
    Some(value)
}

impl Providers<'_> {
    pub fn providers(&self) -> Result<Vec<ProviderRecord>, StoreError> {
        self.0.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT id,origin,name,account,user_id,position,created_at,updated_at
                 FROM providers WHERE deleted_at IS NULL ORDER BY position,created_at,id",
            )?;
            let rows = statement.query_map([], |row| {
                let position: i64 = row.get(5)?;
                Ok(ProviderRecord {
                    id: row.get(0)?,
                    origin: row.get(1)?,
                    name: row.get(2)?,
                    account: row.get(3)?,
                    user_id: row.get(4)?,
                    position: position
                        .try_into()
                        .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(5, position))?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    pub fn add(&self, provider: &ProviderRecord) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            if transaction
                .prepare("SELECT 1 FROM providers WHERE origin=? AND deleted_at IS NULL")?
                .exists([&provider.origin])?
            {
                return Err(StoreError::ProviderAccountConflict);
            }
            transaction.execute(
                "INSERT INTO providers(id,origin,name,account,user_id,position,created_at,updated_at)
                 SELECT ?1,?2,?3,?4,?5,COALESCE(MAX(position)+1,0),?6,?6 FROM providers",
                params![
                    provider.id, provider.origin, provider.name, provider.account,
                    provider.user_id, self.0.clock.now(),
                ],
            )?;
            Ok(())
        })
    }

    pub fn update(&self, provider: &ProviderRecord) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            let position = i64::try_from(provider.position)
                .map_err(|_| StoreError::Unusable("invalid provider position".into()))?;
            let changed = transaction.execute(
                "UPDATE providers SET name=?2,account=?3,user_id=?4,position=?5,updated_at=?6
                 WHERE id=?1 AND deleted_at IS NULL AND (name,account,user_id,position) != (?2,?3,?4,?5)",
                params![
                    provider.id, provider.name, provider.account, provider.user_id,
                    position, self.0.clock.now(),
                ],
            )?;
            if changed == 0 && !transaction
                .prepare("SELECT 1 FROM providers WHERE id=? AND deleted_at IS NULL")?
                .exists([&provider.id])?
            {
                return Err(StoreError::UnknownProvider);
            }
            Ok(())
        })
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "UPDATE providers SET deleted_at=?2,updated_at=?2 WHERE id=?1 AND deleted_at IS NULL",
                params![id, self.0.clock.now()],
            )?;
            clear_cache(transaction, id)
        })
    }

    pub fn subscriptions(&self, id: &str) -> Result<Vec<Value>, StoreError> {
        self.0.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT s.data,p.remote_id FROM provider_subscriptions s
                 JOIN profiles p ON p.id=s.profile_id
                 WHERE p.provider_id=? AND p.kind='provider' AND p.deleted_at IS NULL
                 ORDER BY p.remote_id,p.id",
            )?;
            let mut rows = statement.query([id])?;
            let mut records = Vec::new();
            while let Some(row) = rows.next()? {
                let data: String = row.get(0)?;
                let remote_id: Option<i64> = row.get(1)?;
                if let Some(record) = serde_json::from_str(&data).ok().and_then(billing_record)
                    && record["id"].as_i64() == remote_id
                {
                    records.push(record);
                }
            }
            Ok(records)
        })
    }

    pub fn save_subscriptions(&self, id: &str, records: &[Value]) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            let now = self.0.clock.now();
            let mut statement = transaction.prepare(
                "INSERT INTO provider_subscriptions(profile_id,data,synced_at)
                 SELECT id,?1,?2 FROM profiles WHERE provider_id=?3 AND kind='provider'
                 AND remote_id=?4 AND deleted_at IS NULL AND (?5 IS NULL OR id=?5)
                 ON CONFLICT(profile_id) DO UPDATE SET data=excluded.data,synced_at=excluded.synced_at",
            )?;
            for input in records {
                let profile_id = match input.get("profile_id") {
                    None => None,
                    Some(Value::String(key)) => Some(key),
                    _ => continue,
                };
                if let Some(record) = billing_record(input.clone()) {
                    statement.execute(params![
                        encode(&record)?, now, id, record["id"].as_i64(), profile_id,
                    ])?;
                }
            }
            Ok(())
        })
    }

    pub fn forget(&self, id: &str) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "DELETE FROM provider_subscriptions WHERE profile_id=?",
                [id],
            )?;
            Ok(())
        })
    }
}
