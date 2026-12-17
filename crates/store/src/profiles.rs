use crate::{
    EntityTag, NodeEdits, Profile, ProfileId, ProfileKind, ProfileList, Profiles, StoreError,
    Usage, db::sync_rows,
};
use rusqlite::{Connection, OptionalExtension, Row, params, types::Value};

const GLOBAL: &str = "global";

fn counter(value: i64) -> Result<u64, StoreError> {
    value
        .try_into()
        .map_err(|_| StoreError::Unusable("negative usage counter".into()))
}

fn stored_counter(value: u64) -> Result<i64, StoreError> {
    value
        .try_into()
        .map_err(|_| StoreError::Unusable("usage counter exceeds SQLite integer range".into()))
}

fn profile(row: &Row<'_>) -> Result<Profile, StoreError> {
    let url = row.get::<_, Option<String>>("url")?;
    let path = row.get::<_, Option<String>>("path")?;
    let provider = row.get::<_, Option<String>>("provider_id")?;
    let remote = row.get::<_, Option<i64>>("remote_id")?;
    let kind = match (
        row.get::<_, String>("kind")?.as_str(),
        url,
        path,
        provider,
        remote,
    ) {
        ("subscription", Some(url), None, None, None) => ProfileKind::Subscription { url },
        ("file", None, path, None, None) => ProfileKind::File {
            path: path.map(Into::into),
        },
        ("provider", None, None, Some(provider_id), Some(remote_id)) if !provider_id.is_empty() => {
            ProfileKind::Provider {
                provider_id,
                remote_id,
            }
        }
        _ => return Err(StoreError::Unusable("invalid profile source".into())),
    };
    let usage = match row.get("upload")? {
        Some(upload) => Some(Usage {
            upload: counter(upload)?,
            download: counter(row.get("download")?)?,
            total: counter(row.get("total")?)?,
            expire: counter(row.get("expire")?)?,
        }),
        None => None,
    };
    Ok(Profile {
        id: ProfileId::new(row.get("id")?)?,
        name: row.get("name")?,
        kind,
        auto_update_hours: row.get("auto_update_hours")?,
        in_pool: row.get("in_pool")?,
        updated_at: row.get::<_, Option<f64>>("fetched_at")?.unwrap_or_default(),
        usage,
        proxy_count: row.get("proxy_count")?,
        has_rules: row.get("has_rules")?,
        has_override: row.get("has_override")?,
        unread: row.get::<_, Option<bool>>("unread")?.unwrap_or_default(),
        website: row.get::<_, Option<String>>("website")?.unwrap_or_default(),
        support: row.get::<_, Option<String>>("support")?.unwrap_or_default(),
    })
}

fn record(position: usize, profile: &Profile) -> Result<Vec<Value>, StoreError> {
    let (kind, url, path, provider, remote) = match &profile.kind {
        ProfileKind::Subscription { url } => ("subscription", Some(url.clone()), None, None, None),
        ProfileKind::File { path } => {
            let path = path
                .as_ref()
                .map(|path| {
                    path.to_str()
                        .map(String::from)
                        .ok_or_else(|| StoreError::Unusable("non-UTF-8 profile path".into()))
                })
                .transpose()?;
            ("file", None, path, None, None)
        }
        ProfileKind::Provider {
            provider_id,
            remote_id,
        } => {
            if provider_id.is_empty() {
                return Err(StoreError::Unusable("missing provider".into()));
            }
            (
                "provider",
                None,
                None,
                Some(provider_id.clone()),
                Some(*remote_id),
            )
        }
    };
    Ok(vec![
        profile.id.0.clone().into(),
        profile.name.clone().into(),
        Value::Text(kind.into()),
        url.into(),
        path.into(),
        provider.into(),
        remote.into(),
        profile.in_pool.into(),
        profile.auto_update_hours.into(),
        (position as i64).into(),
    ])
}

impl Profiles<'_> {
    pub fn load(&self) -> Result<ProfileList, StoreError> {
        self.0.read(|connection| {
            let snapshot = connection.unchecked_transaction()?;
            let mut query = snapshot.prepare(
                "SELECT p.*, c.fetched_at, c.upload, c.download, c.total, c.expire,
                        c.proxy_count, c.has_rules, c.unread, c.website, c.support,
                        o.scope IS NOT NULL AS has_override
                 FROM profiles p LEFT JOIN profile_contents c ON c.profile_id=p.id
                 LEFT JOIN overrides o ON o.scope=p.id AND o.deleted_at IS NULL
                 WHERE p.deleted_at IS NULL ORDER BY p.position, p.created_at",
            )?;
            let profiles = query
                .query_and_then([], profile)?
                .collect::<Result<Vec<_>, StoreError>>()?;
            let (selected, has_global_override) = snapshot.query_row(
                "SELECT profile_id,
                        EXISTS(SELECT 1 FROM overrides WHERE scope=? AND deleted_at IS NULL)
                 FROM routing_state WHERE id=1",
                [GLOBAL],
                |row| Ok((row.get::<_, Option<String>>(0)?, row.get(1)?)),
            )?;
            let active = profiles
                .iter()
                .find(|item| Some(item.id.as_str()) == selected.as_deref())
                .map(|item| item.id.clone());
            Ok(ProfileList {
                profiles,
                active,
                has_global_override,
                update_failed: Default::default(),
            })
        })
    }

    pub fn save(&self, list: &ProfileList) -> Result<(), StoreError> {
        let rows = list
            .profiles
            .iter()
            .enumerate()
            .map(|(index, item)| record(index, item))
            .collect::<Result<Vec<_>, _>>()?;
        self.0.transaction(|transaction| {
            let now = self.0.clock.now();
            sync_rows(
                transaction,
                "profiles",
                &[
                    "id",
                    "name",
                    "kind",
                    "url",
                    "path",
                    "provider_id",
                    "remote_id",
                    "in_pool",
                    "auto_update_hours",
                    "position",
                ],
                &rows,
                now,
                None,
                true,
            )?;
            let mut update = transaction.prepare(
                "UPDATE profile_contents SET
                    fetched_at=?1, upload=?2, download=?3, total=?4, expire=?5, proxy_count=?6,
                    has_rules=?7, unread=?8, website=?9, support=?10,
                    read_yaml=CASE WHEN ?8 THEN read_yaml END, updated_at=?11
                 WHERE profile_id=?12 AND (
                    (fetched_at, upload, download, total, expire, proxy_count, has_rules,
                     unread, website, support) IS NOT (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
                    OR (NOT ?8 AND read_yaml IS NOT NULL))",
            )?;
            for item in &list.profiles {
                let usage = item.usage.as_ref();
                update.execute(params![
                    item.updated_at,
                    usage
                        .map(|usage| stored_counter(usage.upload))
                        .transpose()?,
                    usage
                        .map(|usage| stored_counter(usage.download))
                        .transpose()?,
                    usage.map(|usage| stored_counter(usage.total)).transpose()?,
                    usage
                        .map(|usage| stored_counter(usage.expire))
                        .transpose()?,
                    item.proxy_count,
                    item.has_rules,
                    item.unread,
                    item.website,
                    item.support,
                    now,
                    item.id.as_str(),
                ])?;
            }
            transaction.execute(
                "UPDATE routing_state SET profile_id=?1, updated_at=?2 WHERE profile_id IS NOT ?1",
                params![list.active.as_ref().map(ProfileId::as_str), now],
            )?;
            Ok(())
        })
    }

    pub fn read_config(&self, id: &ProfileId) -> Result<String, StoreError> {
        self.0.read(|connection| {
            connection
                .query_row(
                    "SELECT yaml FROM profile_contents WHERE profile_id=?",
                    [id.as_str()],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(StoreError::ConfigMissing)
        })
    }

    pub fn write_config(
        &self,
        id: &ProfileId,
        text: &str,
        keep_read: bool,
    ) -> Result<(), StoreError> {
        self.write_config_and_edits(id, text, keep_read, None)
    }

    pub fn write_config_and_edits(
        &self,
        id: &ProfileId,
        text: &str,
        keep_read: bool,
        edits: Option<&NodeEdits>,
    ) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "INSERT INTO profile_contents(profile_id,yaml,updated_at) VALUES (?1,?2,?3)
                 ON CONFLICT(profile_id) DO UPDATE SET
                    read_yaml=CASE WHEN NOT ?4 THEN NULL WHEN unread THEN read_yaml ELSE yaml END,
                    yaml=excluded.yaml, updated_at=excluded.updated_at",
                params![id.as_str(), text, self.0.clock.now(), keep_read],
            )?;
            if let Some(edits) = edits {
                save_edits(transaction, id, edits, self.0.clock.now())?;
            }
            Ok(())
        })
    }

    pub fn fall_back(&self, id: &ProfileId) -> Result<bool, StoreError> {
        self.0.transaction(|transaction| {
            Ok(transaction.execute(
                "UPDATE profile_contents SET yaml=read_yaml, read_yaml=NULL, updated_at=?
                 WHERE profile_id=? AND read_yaml IS NOT NULL",
                params![self.0.clock.now(), id.as_str()],
            )? > 0)
        })
    }

    pub fn delete_config(&self, id: &ProfileId) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "DELETE FROM profile_contents WHERE profile_id=?",
                [id.as_str()],
            )?;
            transaction.execute(
                "DELETE FROM provider_subscriptions WHERE profile_id=?",
                [id.as_str()],
            )?;
            write_override(transaction, id.as_str(), "", self.0.clock.now())
        })
    }

    pub fn cached_etag(&self, id: &ProfileId, url: &str) -> Result<Option<EntityTag>, StoreError> {
        self.0.read(|connection| {
            Ok(connection
                .query_row(
                    "SELECT c.etag,c.tag_resource FROM profile_contents c
                     JOIN profiles p ON p.id=c.profile_id
                     WHERE p.id=? AND p.url=? AND p.deleted_at IS NULL
                       AND NOT c.unread AND c.yaml!='' AND c.etag!='' AND c.tag_resource!=''",
                    [id.as_str(), url],
                    |row| {
                        Ok(EntityTag {
                            value: row.get(0)?,
                            resource: row.get(1)?,
                        })
                    },
                )
                .optional()?)
        })
    }

    pub fn accept_etag(
        &self,
        id: &ProfileId,
        url: &str,
        text: &str,
        etag: &EntityTag,
    ) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            transaction.execute(
                "UPDATE profile_contents SET etag=?1, tag_resource=?2
                 WHERE profile_id=?3 AND yaml=?4 AND EXISTS(
                    SELECT 1 FROM profiles WHERE id=?3 AND url=?5 AND deleted_at IS NULL)",
                params![etag.value, etag.resource, id.as_str(), text, url],
            )?;
            Ok(())
        })
    }

    pub fn read_override(&self, id: Option<&ProfileId>) -> Result<String, StoreError> {
        self.0.read(|db| Ok(override_parts(db, id)?.1))
    }

    pub fn node_edits(&self, id: &ProfileId) -> Result<NodeEdits, StoreError> {
        self.0.read(|db| Ok(override_parts(db, Some(id))?.0))
    }

    pub fn write_node_edits(&self, id: &ProfileId, edits: &NodeEdits) -> Result<(), StoreError> {
        self.0
            .transaction(|db| save_edits(db, id, edits, self.0.clock.now()))
    }

    pub fn write_override(&self, id: Option<&ProfileId>, text: &str) -> Result<(), StoreError> {
        self.0.transaction(|transaction| {
            write_override(
                transaction,
                id.map_or(GLOBAL, ProfileId::as_str),
                &combine(&override_parts(transaction, id)?.0, text)?,
                self.0.clock.now(),
            )
        })?;
        self.0.policy_changes.send_replace(());
        Ok(())
    }
}

fn write_override(
    connection: &Connection,
    scope: &str,
    text: &str,
    now: f64,
) -> Result<(), StoreError> {
    if text.trim().is_empty() {
        connection.execute(
            "UPDATE overrides SET yaml='', deleted_at=?1, updated_at=?1 WHERE scope=?2 AND deleted_at IS NULL",
            params![now, scope],
        )?;
    } else {
        connection.execute(
            "INSERT INTO overrides(scope,yaml,updated_at) VALUES (?,?,?)
             ON CONFLICT(scope) DO UPDATE SET
                yaml=excluded.yaml, updated_at=excluded.updated_at, deleted_at=NULL
             WHERE yaml IS NOT excluded.yaml OR deleted_at IS NOT NULL",
            params![scope, text, now],
        )?;
    }
    Ok(())
}

const EDITS_PREFIX: &str = "# mseek-node-edits-v1 ";

fn override_parts(
    db: &Connection,
    id: Option<&ProfileId>,
) -> Result<(NodeEdits, String), StoreError> {
    let text: String = db
        .query_row(
            "SELECT yaml FROM overrides WHERE scope=? AND deleted_at IS NULL",
            [id.map_or(GLOBAL, ProfileId::as_str)],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_default();
    if id.is_some()
        && let Some((json, yaml)) = text
            .strip_prefix(EDITS_PREFIX)
            .and_then(|s| s.split_once('\n'))
        && let Ok(edits) = serde_json::from_str(json)
    {
        return Ok((edits, yaml.into()));
    }
    Ok((NodeEdits::default(), text))
}
fn combine(edits: &NodeEdits, yaml: &str) -> Result<String, StoreError> {
    if edits.proxies.is_empty() && edits.dropped.is_none() {
        return Ok(yaml.into());
    }
    let json = serde_json::to_string(edits).map_err(|e| StoreError::Unusable(e.to_string()))?;
    Ok(format!("{EDITS_PREFIX}{json}\n{yaml}"))
}
fn save_edits(
    db: &Connection,
    id: &ProfileId,
    edits: &NodeEdits,
    now: f64,
) -> Result<(), StoreError> {
    let (_, yaml) = override_parts(db, Some(id))?;
    write_override(db, id.as_str(), &combine(edits, &yaml)?, now)
}
