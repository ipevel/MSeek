use crate::{Database, StoreError, state::encode};
use product::ClientPlatform;
use rusqlite::{Connection, Transaction, params};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

#[cfg(test)]
mod tests;

type Changes = Vec<(&'static str, String)>;

macro_rules! preferences {
    ($($scope:ident $field:ident: $kind:ty = $default:expr $(, check $check:expr)?;)*) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct Settings {
            $(#[doc = concat!("Backup scope: ", stringify!($scope), ".")]
            pub $field: $kind,)*
        }

        impl Default for Settings {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }

        #[derive(Clone, Default)]
        pub struct SettingsPatch {
            $(pub $field: Option<$kind>,)*
        }

        impl Settings {
            #[cfg(test)]
            const SCOPES: &[(&str, &str)] = &[$((stringify!($field), stringify!($scope)),)*];

            fn load(&mut self, key: &str, json: &str) {
                match key {
                    $(stringify!($field) => {
                        if let Ok(value) = serde_json::from_str::<$kind>(json)
                            $(&& ($check)(&value))?
                        {
                            self.$field = value;
                        }
                    })*
                    _ => {}
                }
            }

            fn apply(&mut self, patch: SettingsPatch) -> Result<Changes, StoreError> {
                let mut changes = Vec::new();
                $(if let Some(value) = patch.$field && value != self.$field {
                    $(if !($check)(&value) {
                        return Err(StoreError::Unusable(concat!("invalid ", stringify!($field)).into()));
                    })?
                    changes.push((stringify!($field), encode(&value)?));
                    self.$field = value;
                })*
                Ok(changes)
            }
        }
    };
}

preferences! {
    synced language: String = "system".into(), check |value: &str| matches!(value, "system" | "zh" | "en");
    synced appearance: String = "system".into(), check |value: &str| matches!(value, "system" | "light" | "dark");
    local close_action: String = "tray".into(), check |value: &str| matches!(value, "tray" | "quit");
    local launch_at_login: bool = false;
    local mode: String = "rule".into(), check |value: &str| matches!(value, "rule" | "global" | "direct");
    local tun: bool = true;
    local system_proxy: bool = true;
    local mixed_port: u16 = 7735, check |value: &u16| *value >= 1024;
    local allow_lan: bool = false;
    local tun_stack: String = "mips".into(), check |value: &str| matches!(value, "profile" | "system" | "mips" | "gvisor" | "mixed");
    local include_all_networks: bool = false;
    local warp_protocol: String = "masque-h2".into(), check |value: &str| matches!(value, "masque-h2" | "masque-h3" | "wireguard");
    synced delay_test: String = "http".into(), check |value: &str| matches!(value, "http" | "tcp");
    local per_app_mode: String = "off".into(), check |value: &str| matches!(value, "off" | "include" | "exclude");
    local per_app_packages: Vec<String> = Vec::new(), check |packages: &[String]| packages.iter().all(|name| !name.trim().is_empty());
    local notifications: bool = true;
    local tunnel_settings: String = "{}".into(), check document;
    local network_settings: String = "{}".into(), check document;
    local desktop_settings: String = "{}".into(), check document;
}

fn document(value: &str) -> bool {
    value.len() <= 256 * 1024
        && serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(value).is_ok()
}

fn read(connection: &Connection) -> Result<Settings, StoreError> {
    let mut settings = Settings::default();
    let mut statement = connection.prepare("SELECT key, value FROM settings")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        if let (Ok(key), Ok(value)) = (row.get_ref(0)?.as_str(), row.get_ref(1)?.as_str()) {
            settings.load(key, value);
        }
    }
    Ok(settings)
}

fn write(
    transaction: &Transaction<'_>,
    changes: Changes,
    now: f64,
    keep: bool,
) -> Result<(), StoreError> {
    let mut statement = transaction.prepare(
        "INSERT INTO settings(key,value,updated_at) VALUES (?,?,?)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at
         WHERE NOT ?",
    )?;
    for (key, value) in changes {
        statement.execute(params![key, value, now, keep])?;
    }
    Ok(())
}

struct Inner {
    db: Arc<Database>,
    writer: Mutex<()>,
    current: watch::Sender<Settings>,
}

#[derive(Clone)]
pub struct SettingsStore(Arc<Inner>);

impl SettingsStore {
    pub fn new(db: Arc<Database>) -> Result<Self, StoreError> {
        let current = watch::Sender::new(db.read(read)?);
        Ok(Self(Arc::new(Inner {
            db,
            writer: Mutex::new(()),
            current,
        })))
    }

    pub fn current(&self) -> Settings {
        self.0.current.borrow().clone()
    }

    pub fn with<T>(&self, read: impl FnOnce(&Settings) -> T) -> T {
        read(&self.0.current.borrow())
    }

    fn change(
        &self,
        operation: impl FnOnce(&Database) -> Result<Settings, StoreError>,
    ) -> Result<Settings, StoreError> {
        let _guard = self
            .0
            .writer
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let after = operation(&self.0.db)?;
        if *self.0.current.borrow() != after {
            self.0.current.send_replace(after.clone());
        }
        Ok(after)
    }

    pub fn update(&self, patch: SettingsPatch) -> Result<Settings, StoreError> {
        self.change(|db| {
            let mut after = self.current();
            let changes = after.apply(patch)?;
            if !changes.is_empty() {
                db.transaction(|transaction| write(transaction, changes, db.clock.now(), false))
                    .map_err(|error| match error {
                        StoreError::Sqlite(error) => StoreError::Unwritable(error.to_string()),
                        other => other,
                    })?;
            }
            Ok(after)
        })
    }

    pub fn subscribe(&self) -> watch::Receiver<Settings> {
        self.0.current.subscribe()
    }

    pub fn reload(&self) -> Result<Settings, StoreError> {
        self.change(|db| db.read(read))
    }

    pub fn seed_new_install(&self, platform: ClientPlatform) {
        match platform {
            ClientPlatform::MacOs => return,
            ClientPlatform::Windows
            | ClientPlatform::Linux
            | ClientPlatform::Android
            | ClientPlatform::Ios => {}
        }
        let _ = self.change(|db| {
            db.transaction(|transaction| {
                write(
                    transaction,
                    vec![("system_proxy", encode(&false)?)],
                    db.clock.now(),
                    true,
                )?;
                read(transaction)
            })
        });
    }
}
