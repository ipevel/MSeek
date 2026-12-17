use super::*;
use rusqlite::{params_from_iter, types::Value as Sql};
use std::collections::HashMap;

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_default()
}
fn time(row: &Value) -> f64 {
    row["updated_at"].as_f64().unwrap_or_default()
}

fn projected<'a>(
    local: &'a [Value],
    incoming: impl Iterator<Item = &'a Value>,
    mode: RestoreMode,
) -> HashMap<&'a str, &'a Value> {
    let mut rows = HashMap::new();
    if mode == RestoreMode::Merge {
        rows.extend(local.iter().map(|row| (text(row, "id"), row)));
    }
    for row in incoming {
        let id = text(row, "id");
        if rows.get(id).is_none_or(|old| time(old) < time(row)) {
            rows.insert(id, row);
        }
    }
    rows.retain(|_, row| live(row));
    rows
}

fn winners<'a, Key: Eq + std::hash::Hash>(
    local: &[Value],
    rows: impl Iterator<Item = &'a Value>,
    key: impl Fn(&'a Value) -> Key,
) -> HashMap<Key, &'a str> {
    let here: HashSet<_> = local
        .iter()
        .filter(|row| live(row))
        .map(|row| text(row, "id"))
        .collect();
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by(|left, right| {
        let order = |row: &&Value| (!here.contains(text(row, "id")), row["position"].as_i64());
        order(left)
            .cmp(&order(right))
            .then_with(|| {
                left["created_at"]
                    .as_f64()
                    .partial_cmp(&right["created_at"].as_f64())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| text(left, "id").cmp(text(right, "id")))
    });
    let mut result = HashMap::new();
    for row in rows {
        result.entry(key(row)).or_insert(text(row, "id"));
    }
    result
}

#[derive(Default)]
struct LeftOut {
    providers: HashSet<String>,
    profiles: HashSet<String>,
    moved: HashMap<String, String>,
    obsolete_caches: Vec<String>,
}

fn left_out(db: &Connection, data: &Content, mode: RestoreMode) -> Result<LeftOut, StoreError> {
    let local = PROVIDERS.read(db)?;
    let providers = projected(&local, data.providers.iter(), mode);
    let origins = winners(&local, providers.values().copied(), |row| {
        text(row, "origin")
    });
    let mut left = LeftOut::default();
    for (&id, row) in &providers {
        if origins.get(text(row, "origin")) != Some(&id) {
            left.providers.insert(id.into());
        }
    }
    let mut statement = db.prepare(
        "SELECT id, kind, provider_id, remote_id, position, created_at, updated_at, deleted_at FROM profiles",
    )?;
    let local_profiles = statement
        .query_and_then([], |row| {
            let mut profile = json!({});
            for (name, field) in [
                ("id", Text),
                ("kind", Text),
                ("provider_id", Nullable),
                ("position", Integer),
                ("created_at", Time),
                ("updated_at", Time),
            ] {
                profile[name] = field.read(row, name)?;
            }
            profile["remote_id"] = json!(row.get::<_, Option<i64>>("remote_id")?);
            if let Some(deleted) = row.get::<_, Option<f64>>("deleted_at")? {
                profile["deleted_at"] = json!(deleted);
            }
            Ok(profile)
        })?
        .collect::<Result<Vec<_>, StoreError>>()?;
    let accepted = data
        .profiles
        .iter()
        .filter(|row| !left.providers.contains(text(row, "provider_id")));
    let profiles = projected(&local_profiles, accepted, mode);
    let standing = winners(
        &local_profiles,
        profiles
            .values()
            .copied()
            .filter(|row| row["kind"] == "provider"),
        |row| (text(row, "provider_id"), row["remote_id"].as_i64()),
    );
    for row in data.profiles.iter().filter(|row| row["kind"] == "provider") {
        let id = text(row, "id");
        let provider = text(row, "provider_id");
        let mut owner = provider;
        if left.providers.contains(provider) {
            left.profiles.insert(id.into());
            let account = providers[provider];
            owner = origins[text(account, "origin")];
            if account["user_id"] == "" || account["user_id"] != providers[owner]["user_id"] {
                continue;
            }
        } else if profiles.get(id) != Some(&row) {
            continue;
        }
        if let Some(&winner) = standing.get(&(owner, row["remote_id"].as_i64()))
            && winner != id
        {
            left.profiles.insert(id.into());
            left.moved.insert(id.into(), winner.into());
        }
    }
    for old in &local_profiles {
        let id = text(old, "id");
        if !left.profiles.contains(id)
            && let Some(new) = profiles.get(id)
            && ["kind", "provider_id", "remote_id"]
                .iter()
                .any(|key| old[key] != new[key])
        {
            left.obsolete_caches.push(id.into());
        }
    }
    Ok(left)
}

struct Writer<'a> {
    db: &'a Connection,
    mode: RestoreMode,
    now: f64,
}

fn sql_value(field: Field, value: &Value) -> Sql {
    match field {
        Json => value.to_string().into(),
        Text | Nullable => value.as_str().map(String::from).into(),
        Integer => value.as_i64().into(),
        Flag => value.as_bool().into(),
        Time => value.as_f64().into(),
    }
}

impl Writer<'_> {
    fn apply<'a>(
        &self,
        table: Table,
        records: impl Iterator<Item = &'a Value>,
    ) -> Result<(), StoreError> {
        let name = table.name;
        let replace = self.mode == RestoreMode::Replace;
        let keys = table.keys.join(",");
        let predicate = table
            .keys
            .iter()
            .map(|key| format!("{key}=?"))
            .collect::<Vec<_>>()
            .join(" AND ");
        let columns = table
            .fields
            .iter()
            .map(|&(field, _)| field)
            .collect::<Vec<_>>();
        let changed = columns
            .iter()
            .filter(|&&field| field != "created_at")
            .copied()
            .collect::<Vec<_>>();
        let assignments = changed
            .iter()
            .map(|field| format!("{field}=excluded.{field}"))
            .collect::<Vec<_>>()
            .join(",");
        let differs = changed
            .iter()
            .map(|field| format!("{field} IS NOT excluded.{field}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        let placeholders = vec!["?"; table.keys.len() + columns.len() + 1].join(",");
        let (stamp, update_guard, delete_guard) = if replace {
            (
                "?",
                format!("deleted_at IS NOT NULL OR {differs}"),
                "deleted_at IS NULL",
            )
        } else {
            (
                "excluded.updated_at",
                "updated_at < excluded.updated_at".into(),
                "updated_at < ?2",
            )
        };
        let mut write = self.db.prepare(&format!(
            "INSERT INTO {name}({keys},{},updated_at) VALUES ({placeholders})
             ON CONFLICT({keys}) DO UPDATE SET {assignments},deleted_at=NULL,updated_at={stamp}
             WHERE {update_guard}",
            columns.join(",")
        ))?;
        let mut delete = self.db.prepare(&format!(
            "UPDATE {name} SET deleted_at=?1,updated_at=?2 WHERE {predicate} AND {delete_guard}"
        ))?;
        let mut keep = HashSet::new();
        for row in records {
            let key = table
                .keys
                .iter()
                .map(|field| text(row, field))
                .collect::<Vec<_>>();
            let mut values = key
                .iter()
                .map(|value| Sql::Text((*value).into()))
                .collect::<Vec<_>>();
            if live(row) {
                if replace {
                    keep.insert(key);
                }
                values.extend(table.fields.iter().map(|&(name, field)| {
                    if table.name == "profiles" && name == "path" {
                        Sql::Null
                    } else {
                        sql_value(field, &row[name])
                    }
                }));
                values.push(time(row).into());
                if replace {
                    values.push(self.now.into());
                }
                write.execute(params_from_iter(values))?;
            } else if !replace {
                let mut args = vec![sql_value(Time, &row["deleted_at"]), time(row).into()];
                args.extend(values);
                delete.execute(params_from_iter(args))?;
            }
        }
        if replace {
            let scope = if matches!(name, "plan_groups" | "plan_rules") {
                "AND plan_id IN (SELECT id FROM plans WHERE deleted_at IS NULL)"
            } else {
                ""
            };
            let mut query = self.db.prepare(&format!(
                "SELECT {keys} FROM {name} WHERE deleted_at IS NULL {scope}"
            ))?;
            let existing = query
                .query_map([], |row| {
                    (0..table.keys.len())
                        .map(|index| row.get::<_, String>(index))
                        .collect::<rusqlite::Result<Vec<_>>>()
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for key in existing {
                if keep.contains(&key.iter().map(String::as_str).collect::<Vec<_>>()) {
                    continue;
                }
                let mut args = vec![self.now.into(), self.now.into()];
                args.extend(key.into_iter().map(Sql::Text));
                delete.execute(params_from_iter(args))?;
            }
        }
        Ok(())
    }

    fn configs(&self, data: &Content) -> Result<(), StoreError> {
        let mut write = self.db.prepare(
            "INSERT INTO profile_contents(profile_id,yaml,updated_at,unread,has_rules)
            SELECT id,?2,?3,COALESCE(path,'')='',CASE WHEN COALESCE(path,'')='' THEN 0 END FROM profiles
            WHERE id=?1 AND kind='file' AND deleted_at IS NULL
            ON CONFLICT(profile_id) DO UPDATE SET yaml=?2,updated_at=CASE WHEN ?4 THEN ?5 ELSE ?3 END,
            unread=excluded.unread,has_rules=excluded.has_rules,proxy_count=NULL,read_yaml=NULL
            WHERE CASE WHEN ?4 THEN yaml<>?2 ELSE updated_at<?3 END",
        )?;
        for row in &data.profiles {
            if let Some(config) = row.get("config") {
                write.execute(params![
                    text(row, "id"),
                    text(config, "yaml"),
                    time(config),
                    self.mode == RestoreMode::Replace,
                    self.now
                ])?;
            }
        }
        Ok(())
    }

    fn routing(&self, row: &Value, left: &LeftOut) -> Result<(), StoreError> {
        let active = row["profile_id"]
            .as_str()
            .map(|id| left.moved.get(id).map_or(id, String::as_str));
        self.db.execute("UPDATE routing_state SET mode=?1,profile_id=?2,plan_id=?3,info_pattern=?4,
            updated_at=CASE WHEN NOT ?6 THEN ?5 WHEN (mode,profile_id,plan_id,info_pattern) IS (?1,?2,?3,?4) THEN updated_at
            WHEN updated_at=0 THEN ?5 ELSE ?7 END WHERE id=1 AND (?6 OR updated_at<?5)",
            params![
                row["mode"].as_str(), active, row["plan_id"].as_str(), row["info_pattern"].as_str(),
                time(row), self.mode == RestoreMode::Replace, self.now
            ],
        )?;
        Ok(())
    }

    fn settings(&self, data: &Content) -> Result<(), StoreError> {
        let replace = self.mode == RestoreMode::Replace;
        for &(key, choices) in SYNCED {
            let incoming = data.settings.iter().find(|row| {
                row["key"] == key
                    && row["value"]
                        .as_str()
                        .is_some_and(|value| choices.contains(&value))
            });
            if let Some(row) = incoming {
                self.db.execute("INSERT INTO settings(key,value,updated_at) VALUES (?1,?2,?3) ON CONFLICT(key) DO UPDATE SET value=?2,
                    updated_at=CASE WHEN ?4 THEN ?5 ELSE ?3 END WHERE CASE WHEN ?4 THEN value<>?2 ELSE updated_at<?3 END",
                    params![key, row["value"].to_string(), time(row), replace, self.now],
                )?;
            } else if replace {
                self.db.execute(
                    "UPDATE settings SET value=?2,updated_at=?3 WHERE key=?1 AND value<>?2",
                    params![key, json!(choices[0]).to_string(), self.now],
                )?;
            }
        }
        Ok(())
    }
}

/// Apply a replacement or per-record merge in one transaction.
///
/// ```compile_fail,E0308
/// fn an_unknown_mode_is_refused(db: &store::Database, snapshot: &backup::Snapshot) {
///     backup::restore(db, snapshot, "overwrite");
/// }
/// ```
pub fn restore(db: &Database, s: &Snapshot, mode: RestoreMode) -> Result<(), BackupError> {
    let data = &s.document.content;
    db.transaction(|tx| {
        let writer = Writer {
            db: tx,
            mode,
            now: db.now(),
        };
        let left = left_out(tx, data, mode)?;
        let providers = data
            .providers
            .iter()
            .filter(|row| !left.providers.contains(text(row, "id")));
        let profiles = data
            .profiles
            .iter()
            .filter(|row| !left.profiles.contains(text(row, "id")));
        let overrides = data
            .overrides
            .iter()
            .filter(|row| !left.profiles.contains(text(row, "scope")));
        writer.apply(PROVIDERS, providers)?;
        writer.apply(PROFILES, profiles)?;
        for id in &left.obsolete_caches {
            tx.execute("DELETE FROM profile_contents WHERE profile_id=?", [id])?;
            tx.execute(
                "DELETE FROM provider_subscriptions WHERE profile_id=?",
                [id],
            )?;
        }
        writer.configs(data)?;
        writer.apply(OVERRIDES, overrides)?;
        let mut plans = data.plans.clone();
        for plan in plans.iter_mut().filter(|p| live(p)) {
            if plan["rule_providers"].is_null() {
                plan["rule_providers"] = serde_json::json!({});
            }
            if let Some(id) = plan["source_id"].as_str().and_then(|id| left.moved.get(id)) {
                plan["source_id"] = Value::String(id.clone());
            }
        }
        writer.apply(PLANS, plans.iter())?;
        writer.apply(GROUPS, data.groups.iter())?;
        writer.apply(RULES, data.rules.iter())?;
        writer.apply(MESH, data.mesh.iter())?;
        writer.routing(&data.routing, &left)?;
        writer.settings(data)?;
        let orphans = "SELECT id FROM profiles WHERE kind='provider' AND deleted_at IS NULL
            AND NOT EXISTS (SELECT 1 FROM providers
                            WHERE id=profiles.provider_id AND deleted_at IS NULL)";
        for (table, key) in [("overrides", "scope"), ("profiles", "id")] {
            tx.execute(
                &format!(
                    "UPDATE {table} SET updated_at=?1,deleted_at=?1
                          WHERE deleted_at IS NULL AND {key} IN ({orphans})"
                ),
                [writer.now],
            )?;
        }
        tx.execute_batch(
            "DELETE FROM profile_contents WHERE profile_id NOT IN
                (SELECT id FROM profiles WHERE deleted_at IS NULL);
             DELETE FROM provider_subscriptions WHERE profile_id NOT IN
                (SELECT id FROM profiles WHERE kind='provider' AND deleted_at IS NULL);",
        )?;
        Ok(())
    })
    .map_err(storage)
}
