use super::{BackupError, Counts, Database, RestoreMode, SnapshotInfo};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fmt::Write;
use store::{ProfileId, StoreError};
use unicode_segmentation::UnicodeSegmentation;

mod restore;
pub use restore::restore;
#[cfg(test)]
mod tests;

const FORMAT: &str = "mseek-backup";
const VERSION: u64 = 3;
pub(crate) const LIMIT: usize = 64 * 1024 * 1024;
const SYNCED: &[(&str, &[&str])] = &[
    ("language", &["system", "zh", "en"]),
    ("appearance", &["system", "light", "dark"]),
    ("delay_test", &["http", "tcp"]),
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    format: String,
    version: u64,
    created_at: f64,
    device: String,
    app_version: String,
    content: Content,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Content {
    profiles: Vec<Value>,
    providers: Vec<Value>,
    overrides: Vec<Value>,
    routing: Value,
    plans: Vec<Value>,
    groups: Vec<Value>,
    rules: Vec<Value>,
    mesh: Vec<Value>,
    settings: Vec<Value>,
}

pub struct Snapshot {
    document: Document,
    bytes: Vec<u8>,
    digest: String,
}

impl Snapshot {
    fn new(document: Document) -> Result<Self, BackupError> {
        if !valid_time(document.created_at) || !document.content.valid() {
            return Err(BackupError::InvalidData);
        }
        let bytes = serde_json::to_vec(&document).map_err(|_| BackupError::InvalidData)?;
        if bytes.len() > LIMIT {
            return Err(BackupError::TooLarge);
        }
        let mut canonical =
            serde_json::to_value(&document.content).map_err(|_| BackupError::InvalidData)?;
        canonical.sort_all_objects();
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(canonical.to_string()) {
            write!(digest, "{byte:02x}").map_err(|_| BackupError::InvalidData)?;
        }
        Ok(Self {
            document,
            bytes,
            digest,
        })
    }

    pub fn info(&self) -> SnapshotInfo {
        let doc = &self.document;
        let count = |rows: &[Value]| rows.iter().filter(|row| live(row)).count() as u64;
        SnapshotInfo {
            created_at: doc.created_at,
            device: doc.device.clone(),
            app_version: doc.app_version.clone(),
            counts: Counts {
                profiles: count(&doc.content.profiles),
                plans: count(&doc.content.plans),
            },
        }
    }

    pub fn empty(&self) -> bool {
        let data = &self.document.content;
        data.profiles.is_empty()
            && data.providers.is_empty()
            && data.overrides.is_empty()
            && data.plans.is_empty()
            && data.mesh.is_empty()
            && data.settings.is_empty()
            && data.routing["updated_at"].as_f64() == Some(0.0)
    }

    pub fn digest(&self) -> String {
        self.digest.clone()
    }

    pub fn encode(&self) -> Vec<u8> {
        self.bytes.clone()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, BackupError> {
        if bytes.len() > LIMIT {
            return Err(BackupError::TooLarge);
        }
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        #[derive(Deserialize)]
        struct Header {
            format: String,
            version: u64,
        }
        let header: Header =
            serde_json::from_slice(bytes).map_err(|_| BackupError::InvalidFormat)?;
        if header.format != FORMAT || header.version < VERSION {
            return Err(BackupError::InvalidFormat);
        }
        if header.version > VERSION {
            return Err(BackupError::UnsupportedVersion);
        }
        Self::new(serde_json::from_slice(bytes).map_err(|_| BackupError::InvalidData)?)
    }
}

pub(crate) fn fit<'a>(key: &str, text: &'a str) -> &'a str {
    let budget = 124usize.saturating_sub(key.len());
    let end = text
        .grapheme_indices(true)
        .find(|(start, cluster)| start + cluster.len() > budget)
        .map_or(text.len(), |(start, _)| start);
    &text[..end]
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Text,
    Nullable,
    Integer,
    Flag,
    Time,
    Json,
}
use Field::*;

struct Table {
    name: &'static str,
    keys: &'static [&'static str],
    fields: &'static [(&'static str, Field)],
}

const PROFILES: Table = Table {
    name: "profiles",
    keys: &["id"],
    fields: &[
        ("name", Text),
        ("kind", Text),
        ("url", Text),
        ("path", Nullable),
        ("provider_id", Text),
        ("remote_id", Integer),
        ("in_pool", Flag),
        ("auto_update_hours", Integer),
        ("position", Integer),
        ("created_at", Time),
    ],
};
const PROVIDERS: Table = Table {
    name: "providers",
    keys: &["id"],
    fields: &[
        ("origin", Text),
        ("name", Text),
        ("account", Text),
        ("user_id", Text),
        ("position", Integer),
        ("created_at", Time),
    ],
};
const OVERRIDES: Table = Table {
    name: "overrides",
    keys: &["scope"],
    fields: &[("yaml", Text)],
};
const PLANS: Table = Table {
    name: "plans",
    keys: &["id"],
    fields: &[
        ("name", Text),
        ("fallback", Text),
        ("egress", Json),
        ("source_id", Nullable),
        ("rule_providers", Json),
        ("position", Integer),
        ("created_at", Time),
    ],
};
const GROUPS: Table = Table {
    name: "plan_groups",
    keys: &["plan_id", "id"],
    fields: &[
        ("kind", Text),
        ("type", Text),
        ("name", Text),
        ("conditions", Json),
        ("options", Json),
        ("hidden", Flag),
        ("position", Integer),
    ],
};
const RULES: Table = Table {
    name: "plan_rules",
    keys: &["id"],
    fields: &[
        ("plan_id", Text),
        ("position", Integer),
        ("enabled", Flag),
        ("kind", Text),
        ("content", Json),
        ("target", Text),
    ],
};
const MESH: Table = Table {
    name: "mesh_networks",
    keys: &["id"],
    fields: &[
        ("kind", Text),
        ("name", Text),
        ("via", Text),
        ("settings", Json),
        ("position", Integer),
        ("created_at", Time),
    ],
};
const ROUTING: &[(&str, Field)] = &[
    ("mode", Nullable),
    ("profile_id", Nullable),
    ("plan_id", Nullable),
    ("info_pattern", Nullable),
    ("updated_at", Time),
];
const CONFIG: &[(&str, Field)] = &[("yaml", Text), ("updated_at", Time)];
const SETTING: &[(&str, Field)] = &[("key", Text), ("value", Json), ("updated_at", Time)];

fn live(row: &Value) -> bool {
    row.get("deleted_at").is_none()
}
fn valid_time(time: f64) -> bool {
    time.is_finite() && time >= 0.0
}
fn valid_id(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|id| ProfileId::new(id.into()).is_ok())
}

impl Field {
    fn valid(self, value: &Value) -> bool {
        match self {
            Text => value.is_string(),
            Nullable => value.is_null() || value.is_string(),
            Integer => value.is_i64(),
            Flag => value.is_boolean(),
            Time => value.as_f64().is_some_and(valid_time),
            Json => true,
        }
    }
    fn read(self, row: &rusqlite::Row<'_>, name: &str) -> Result<Value, StoreError> {
        Ok(match self {
            Text | Nullable => json!(row.get::<_, Option<String>>(name)?),
            Integer => json!(row.get::<_, i64>(name)?),
            Flag => json!(row.get::<_, bool>(name)?),
            Time => json!(row.get::<_, f64>(name)?),
            Json => serde_json::from_str(&row.get::<_, String>(name)?)
                .map_err(|_| StoreError::Unusable("invalid stored JSON".into()))?,
        })
    }
}

fn valid_fields(row: &Value, fields: &[(&str, Field)]) -> bool {
    row.as_object().is_some_and(|obj| obj.len() == fields.len())
        && fields
            .iter()
            .all(|&(name, field)| row.get(name).is_some_and(|value| field.valid(value)))
}

fn portable(kind: &str, name: &str) -> bool {
    match name {
        "url" => kind == "subscription",
        "path" => kind == "file",
        "provider_id" | "remote_id" => kind == "provider",
        _ => true,
    }
}

impl Table {
    fn valid(&self, rows: &[Value]) -> bool {
        let mut seen = HashSet::new();
        rows.iter().all(|row| {
            let Some(obj) = row.as_object() else {
                return false;
            };
            let Some(key) = self
                .keys
                .iter()
                .map(|name| row[name].as_str())
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            if !seen.insert(key) || !Time.valid(&row["updated_at"]) {
                return false;
            }
            let mut count = self.keys.len() + 1;
            if !live(row) {
                return obj.len() == count + 1 && Time.valid(&row["deleted_at"]);
            }
            let kind = row["kind"].as_str().unwrap_or_default();
            for &(name, field) in self.fields {
                if self.name == "profiles" && !portable(kind, name) {
                    continue;
                }
                if self.name == "plans"
                    && matches!(name, "source_id" | "rule_providers")
                    && !obj.contains_key(name)
                {
                    continue;
                }
                count += 1;
                if !obj.get(name).is_some_and(|value| field.valid(value)) {
                    return false;
                }
            }
            if self.name == "profiles"
                && let Some(config) = obj.get("config")
            {
                count += 1;
                if kind != "file" || !valid_fields(config, CONFIG) {
                    return false;
                }
            }
            obj.len() == count
                && match self.name {
                    "profiles" => {
                        row["auto_update_hours"]
                            .as_i64()
                            .is_some_and(|hours| i32::try_from(hours).is_ok())
                            && match kind {
                                "file" | "subscription" => true,
                                "provider" => row["provider_id"] != "",
                                _ => false,
                            }
                    }
                    "providers" => row["position"].is_u64() && row["id"] != "",
                    "plans" => {
                        !obj.contains_key("rule_providers") || row["rule_providers"].is_object()
                    }
                    "plan_groups" => matches!(kind, "builtin" | "region" | "custom"),
                    "plan_rules" => {
                        matches!(kind, "service" | "category" | "domain" | "ip" | "raw")
                    }
                    "mesh_networks" => {
                        matches!(kind, "tailscale" | "zerotier" | "easytier")
                            && row["settings"].is_object()
                    }
                    _ => true,
                }
        })
    }

    fn read(&self, db: &Connection) -> Result<Vec<Value>, StoreError> {
        let ordered = self.fields.contains(&("created_at", Time));
        let order = if ordered {
            "deleted_at IS NOT NULL, position, created_at, id"
        } else if self.name == "overrides" {
            "scope"
        } else {
            "plan_id, position, id"
        };
        let extra = match self.name {
            "profiles" => {
                "LEFT JOIN (SELECT profile_id,yaml,updated_at AS config_time FROM profile_contents) ON profile_id=id AND kind='file' AND deleted_at IS NULL"
            }
            "plan_groups" | "plan_rules" => {
                "WHERE plan_id IN (SELECT id FROM plans WHERE deleted_at IS NULL)"
            }
            _ => "",
        };
        let mut statement = db.prepare(&format!(
            "SELECT * FROM {} {extra} ORDER BY {order}",
            self.name
        ))?;
        let mut rows = statement.query([])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            let mut record = json!({"updated_at": row.get::<_,f64>("updated_at")?});
            for &key in self.keys {
                record[key] = Text.read(row, key)?;
            }
            if let Some(time) = row.get::<_, Option<f64>>("deleted_at")? {
                record["deleted_at"] = json!(time);
            } else {
                let profile = self.name == "profiles";
                let kind = if profile {
                    row.get::<_, String>("kind")?
                } else {
                    String::new()
                };
                for &(name, field) in self.fields {
                    if !profile || portable(&kind, name) {
                        record[name] = if profile && name == "path" {
                            Value::Null
                        } else {
                            field.read(row, name)?
                        };
                    }
                }
                if profile && let Some(yaml) = row.get::<_, Option<String>>("yaml")? {
                    record["config"] =
                        json!({"yaml":yaml,"updated_at":row.get::<_,f64>("config_time")?});
                }
            }
            result.push(record);
        }
        Ok(result)
    }
}

impl Content {
    fn valid(&self) -> bool {
        let plans: HashSet<_> = self
            .plans
            .iter()
            .filter(|row| live(row))
            .filter_map(|row| row["id"].as_str())
            .collect();
        let mut keys = HashSet::new();
        PROFILES.valid(&self.profiles)
            && self.profiles.iter().all(|row| valid_id(&row["id"]))
            && PROVIDERS.valid(&self.providers)
            && OVERRIDES.valid(&self.overrides)
            && self
                .overrides
                .iter()
                .all(|row| row["scope"] == "global" || valid_id(&row["scope"]))
            && PLANS.valid(&self.plans)
            && GROUPS.valid(&self.groups)
            && RULES.valid(&self.rules)
            && self
                .groups
                .iter()
                .chain(self.rules.iter().filter(|row| live(row)))
                .all(|row| row["plan_id"].as_str().is_some_and(|id| plans.contains(id)))
            && MESH.valid(&self.mesh)
            && valid_fields(&self.routing, ROUTING)
            && (self.routing["mode"].is_null()
                || matches!(self.routing["mode"].as_str(), Some("plan" | "profile")))
            && (self.routing["profile_id"].is_null() || valid_id(&self.routing["profile_id"]))
            && self
                .settings
                .iter()
                .all(|row| valid_fields(row, SETTING) && keys.insert(row["key"].as_str()))
    }
}

fn storage(error: StoreError) -> BackupError {
    BackupError::Storage(error.code().into())
}

pub fn export(db: &Database, device: &str, app_version: &str) -> Result<Snapshot, BackupError> {
    let document = db
        .read(|connection| {
            let tx = connection.unchecked_transaction()?;
            let mut routing = json!({});
            let mut statement = tx.prepare("SELECT * FROM routing_state WHERE id=1")?;
            let mut rows = statement.query([])?;
            let row = rows.next()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
            for &(name, field) in ROUTING {
                routing[name] = field.read(row, name)?;
            }
            let mut settings = Vec::new();
            let mut statement =
                tx.prepare("SELECT key,value,updated_at FROM settings WHERE key=?")?;
            for &(key, _) in SYNCED {
                if let Some(row) = statement.query(params![key])?.next()? {
                    settings.push(json!({
                        "key": key,
                        "value": Json.read(row, "value")?,
                        "updated_at": Time.read(row, "updated_at")?
                    }));
                }
            }
            Ok(Document {
                format: FORMAT.into(),
                version: VERSION,
                created_at: db.now(),
                device: device.into(),
                app_version: app_version.into(),
                content: Content {
                    profiles: PROFILES.read(&tx)?,
                    providers: PROVIDERS.read(&tx)?,
                    overrides: OVERRIDES.read(&tx)?,
                    routing,
                    plans: PLANS.read(&tx)?,
                    groups: GROUPS.read(&tx)?,
                    rules: RULES.read(&tx)?,
                    mesh: MESH.read(&tx)?,
                    settings,
                },
            })
        })
        .map_err(storage)?;
    Snapshot::new(document)
}
