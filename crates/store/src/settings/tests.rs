use super::*;
use crate::Clock;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> f64 {
        1000.0
    }
}

struct Directory(PathBuf);
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> (Directory, SettingsStore) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = Directory(std::env::temp_dir().join(format!(
        "settings-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )));
    fs::create_dir(&dir.0).unwrap();
    let db = Database::open(&dir.0, Arc::new(FixedClock)).unwrap();
    (dir, SettingsStore::new(Arc::new(db)).unwrap())
}

fn rows(store: &SettingsStore) -> BTreeMap<String, (String, f64)> {
    store
        .0
        .db
        .read(|connection| {
            let mut statement = connection.prepare("SELECT key,value,updated_at FROM settings")?;
            Ok(statement
                .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
                .collect::<rusqlite::Result<_>>()?)
        })
        .unwrap()
}

fn execute(store: &SettingsStore, sql: &str) {
    store
        .0
        .db
        .transaction(|transaction| Ok(transaction.execute_batch(sql)?))
        .unwrap();
}

fn persisted(store: &SettingsStore) -> Settings {
    SettingsStore::new(store.0.db.clone()).unwrap().current()
}

#[test]
fn every_setting_has_a_scope() {
    let scopes: BTreeMap<_, _> = Settings::SCOPES.iter().copied().collect();
    assert_eq!(scopes.len(), 19);
    for key in ["language", "appearance", "delay_test"] {
        assert_eq!(scopes[key], "synced");
    }
    for key in [
        "close_action",
        "launch_at_login",
        "mode",
        "tun",
        "system_proxy",
        "mixed_port",
        "allow_lan",
        "tun_stack",
        "include_all_networks",
        "warp_protocol",
        "per_app_mode",
        "per_app_packages",
        "notifications",
        "tunnel_settings",
        "network_settings",
        "desktop_settings",
    ] {
        assert_eq!(scopes[key], "local");
    }
}

#[test]
fn defaults_without_rows() {
    let (_dir, store) = fixture();
    let defaults = store.current();
    assert_eq!(defaults, Settings::default());
    assert!(defaults.tun && defaults.system_proxy && defaults.notifications);
    assert!(!defaults.allow_lan && !defaults.include_all_networks);
    assert_eq!(defaults.mixed_port, 7735);
    assert_eq!(defaults.tun_stack, "mips");
    assert_eq!(defaults.per_app_mode, "off");
    assert_eq!(defaults.mode, "rule");
    assert!(defaults.per_app_packages.is_empty());
    assert!(rows(&store).is_empty());
}

#[test]
fn update_writes_and_notifies() {
    let (_dir, store) = fixture();
    let mut receiver = store.subscribe();
    let changed = Settings {
        language: "en".into(),
        mixed_port: 7897,
        allow_lan: true,
        system_proxy: false,
        ..Settings::default()
    };
    let patch = SettingsPatch {
        language: Some("en".into()),
        mixed_port: Some(7897),
        allow_lan: Some(true),
        system_proxy: Some(false),
        tun: Some(true),
        ..SettingsPatch::default()
    };
    assert_eq!(store.update(patch.clone()).unwrap(), changed);
    assert_eq!(store.current(), changed);
    assert!(receiver.has_changed().unwrap());
    assert_eq!(*receiver.borrow_and_update(), changed);
    assert_eq!(persisted(&store), changed);
    assert_eq!(
        rows(&store),
        BTreeMap::from([
            ("language".into(), ("\"en\"".into(), 1000.0)),
            ("mixed_port".into(), ("7897".into(), 1000.0)),
            ("allow_lan".into(), ("true".into(), 1000.0)),
            ("system_proxy".into(), ("false".into(), 1000.0)),
        ])
    );
    execute(&store, "UPDATE settings SET updated_at=2000");
    store.update(patch).unwrap();
    assert!(!receiver.has_changed().unwrap());
    drop(receiver);
    store
        .update(SettingsPatch {
            language: Some("zh".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(store.current().language, "zh");
    assert_eq!(rows(&store)["language"], ("\"zh\"".into(), 1000.0));
    assert_eq!(rows(&store)["mixed_port"].1, 2000.0);
}

#[test]
fn run_options_carry_the_stack_and_all_networks() {
    let (_dir, store) = fixture();
    for stack in ["profile", "system", "mips", "gvisor", "mixed"] {
        let after = store
            .update(SettingsPatch {
                tun_stack: Some(stack.into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(after.tun_stack, stack);
        assert_eq!(persisted(&store), after);
    }
    let after = store
        .update(SettingsPatch {
            include_all_networks: Some(true),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        after,
        Settings {
            tun_stack: "mixed".into(),
            include_all_networks: true,
            ..Default::default()
        }
    );
}

#[test]
fn a_stack_never_picked_follows_the_default() {
    let (_dir, store) = fixture();
    assert_eq!(store.current().tun_stack, "mips");
    execute(
        &store,
        r#"INSERT INTO settings VALUES ('tun_stack','"profile"',2000)"#,
    );
    assert_eq!(persisted(&store).tun_stack, "profile");
}

#[test]
fn update_refuses_invalid_values() {
    let (_dir, store) = fixture();
    let receiver = store.subscribe();
    macro_rules! reject {
        ($field:ident, $value:expr) => {
            assert!(matches!(
                store.update(SettingsPatch {
                    $field: Some($value),
                    ..Default::default()
                }),
                Err(StoreError::Unusable(_))
            ));
        };
    }
    reject!(language, "fr".into());
    reject!(appearance, "sepia".into());
    reject!(close_action, "minimize".into());
    reject!(mixed_port, 80);
    reject!(mixed_port, 1023);
    reject!(tun_stack, "".into());
    reject!(tun_stack, "gVisor".into());
    reject!(delay_test, "icmp".into());
    reject!(warp_protocol, "unknown".into());
    reject!(per_app_mode, "all".into());
    reject!(mode, "smart".into());
    reject!(per_app_packages, vec![" ".into()]);
    reject!(tunnel_settings, "[]".into());
    reject!(tunnel_settings, "{".into());
    reject!(network_settings, "\"text\"".into());
    reject!(
        network_settings,
        format!("{{\"pad\":\"{}\"}}", "x".repeat(256 * 1024))
    );
    reject!(desktop_settings, "[]".into());
    assert!(!receiver.has_changed().unwrap());
    assert_eq!(store.current(), Settings::default());
    assert!(rows(&store).is_empty());
}

#[test]
fn failed_write_keeps_the_settings() {
    let (_dir, store) = fixture();
    let receiver = store.subscribe();
    execute(
        &store,
        "CREATE TRIGGER refuse BEFORE INSERT ON settings WHEN NEW.key='allow_lan' BEGIN SELECT RAISE(ABORT,'refused'); END",
    );
    let error = store
        .update(SettingsPatch {
            language: Some("en".into()),
            allow_lan: Some(true),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(error.code(), "settings_unwritable");
    assert_eq!(store.current(), Settings::default());
    assert!(!receiver.has_changed().unwrap());
    assert!(rows(&store).is_empty());
    assert_eq!(persisted(&store), Settings::default());
}

#[test]
fn unacceptable_values_take_defaults() {
    let (_dir, store) = fixture();
    execute(
        &store,
        r#"INSERT INTO settings VALUES ('language','"zh"',0), ('appearance','"neon"',0),
        ('mixed_port','"7890"',0), ('allow_lan','1',0), ('tun','{not json',0), ('removed_setting','true',0),
        ('include_all_networks','1',0), ('per_app_packages','["one",1]',0), ('notifications','0',0)"#,
    );
    let expected = Settings {
        language: "zh".into(),
        ..Default::default()
    };
    assert_eq!(persisted(&store), expected);
    for invalid in ["true", "70000", "80", "1024.0"] {
        execute(
            &store,
            &format!("UPDATE settings SET value='{invalid}' WHERE key='mixed_port'"),
        );
        assert_eq!(store.reload().unwrap(), expected);
    }
}

#[test]
fn changes_by_other_writers_are_heard_on_reload() {
    let (_dir, store) = fixture();
    let mut receiver = store.subscribe();
    execute(
        &store,
        r#"INSERT INTO settings VALUES ('appearance','"dark"',2000), ('close_action','"quit"',2000)"#,
    );
    assert_eq!(store.current(), Settings::default());
    let after = Settings {
        appearance: "dark".into(),
        close_action: "quit".into(),
        ..Default::default()
    };
    assert_eq!(store.reload().unwrap(), after);
    assert!(receiver.has_changed().unwrap());
    assert_eq!(*receiver.borrow_and_update(), after);
    store.reload().unwrap();
    assert!(!receiver.has_changed().unwrap());
}

#[test]
fn the_import_keeps_what_is_stored() {
    let (_dir, store) = fixture();
    execute(
        &store,
        r#"INSERT INTO settings VALUES ('language','"en"',2000)"#,
    );
    store
        .0
        .db
        .transaction(|transaction| {
            write(
                transaction,
                vec![("language", encode(&"zh")?), ("tun", encode(&true)?)],
                3000.0,
                true,
            )
        })
        .unwrap();
    assert_eq!(rows(&store)["language"], ("\"en\"".into(), 2000.0));
    assert_eq!(rows(&store)["tun"], ("true".into(), 3000.0));
}

#[test]
fn changes_from_several_threads() {
    let (_dir, store) = fixture();
    let receiver = store.subscribe();
    execute(&store, "CREATE TEMP TABLE heard(port TEXT PRIMARY KEY);
        CREATE TEMP TRIGGER inserted AFTER INSERT ON settings BEGIN INSERT INTO heard VALUES(NEW.value); END;
        CREATE TEMP TRIGGER updated AFTER UPDATE ON settings BEGIN INSERT INTO heard VALUES(NEW.value); END;");
    thread::scope(|scope| {
        for offset in 0..6 {
            let writer = store.clone();
            scope.spawn(move || {
                let start = 20000 + offset * 100;
                for port in start..start + 50 {
                    let after = writer
                        .update(SettingsPatch {
                            mixed_port: Some(port),
                            ..Default::default()
                        })
                        .unwrap();
                    assert_eq!(after.mixed_port, port);
                }
            });
        }
    });
    let count: i64 = store
        .0
        .db
        .read(|connection| {
            Ok(connection.query_row("SELECT COUNT(*) FROM heard", [], |row| row.get(0))?)
        })
        .unwrap();
    assert_eq!(count, 300);
    assert_eq!(persisted(&store), store.current());
    assert_eq!(*receiver.borrow(), store.current());
}

#[test]
fn new_install_seeding_per_platform() {
    use ClientPlatform::*;
    for platform in [MacOs, Windows, Linux, Android, Ios] {
        let (_dir, store) = fixture();
        let mut receiver = store.subscribe();
        store.seed_new_install(platform);
        let expected = Settings {
            system_proxy: platform == MacOs,
            ..Default::default()
        };
        assert_eq!(store.current(), expected);
        assert_eq!(persisted(&store), expected);
        assert_eq!(rows(&store).len(), usize::from(platform != MacOs));
        assert_eq!(receiver.has_changed().unwrap(), platform != MacOs);
        assert_eq!(*receiver.borrow_and_update(), expected);
        execute(&store, "UPDATE settings SET updated_at=2000");
        let before = rows(&store);
        store.seed_new_install(platform);
        assert_eq!(rows(&store), before);
        assert!(!receiver.has_changed().unwrap());
        store
            .update(SettingsPatch {
                system_proxy: Some(platform != MacOs),
                ..Default::default()
            })
            .unwrap();
        store.seed_new_install(platform);
        assert_eq!(persisted(&store).system_proxy, platform != MacOs);
    }
}

#[test]
fn mobile_preferences_round_trip() {
    let (_dir, store) = fixture();
    for (mode, port) in [("include", 1024), ("exclude", u16::MAX)] {
        let after = store
            .update(SettingsPatch {
                per_app_mode: Some(mode.into()),
                per_app_packages: Some(vec!["com.example.app".into()]),
                notifications: Some(false),
                mixed_port: Some(port),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(after.per_app_mode, mode);
        assert_eq!(after.per_app_packages, ["com.example.app"]);
        assert!(!after.notifications);
        assert_eq!(persisted(&store), after);
    }
}

#[test]
fn documents_are_kept_as_written_and_survive_reopening() {
    let (_dir, store) = fixture();
    assert_eq!(store.current().tunnel_settings, "{}");
    let tunnel = r#"{"onDemand":"rules","udp":{"forward":false}}"#;
    let networks = r#"{"networks":[{"id":"home","kind":"tailscale"}],"warp":{"enabled":true}}"#;
    store
        .update(SettingsPatch {
            tunnel_settings: Some(tunnel.into()),
            network_settings: Some(networks.into()),
            desktop_settings: Some(r#"{"tray":false,"frequency":"weekly"}"#.into()),
            ..Default::default()
        })
        .unwrap();
    let reopened = persisted(&store);
    assert_eq!(reopened.tunnel_settings, tunnel);
    assert_eq!(reopened.network_settings, networks);
    assert_eq!(
        reopened.desktop_settings,
        r#"{"tray":false,"frequency":"weekly"}"#
    );
    execute(
        &store,
        "UPDATE settings SET value='\"[1]\"' WHERE key='tunnel_settings'",
    );
    assert_eq!(persisted(&store).tunnel_settings, "{}");
}

#[test]
fn repeated_settings_reads() {
    let (_dir, store) = fixture();
    store
        .update(SettingsPatch {
            network_settings: Some(format!(r#"{{"data":"{}"}}"#, "x".repeat(250000))),
            ..Default::default()
        })
        .unwrap();
    let start = std::time::Instant::now();
    let expected = store.current().tun;
    for _ in 0..10000 {
        assert_eq!(std::hint::black_box(store.with(|s| s.tun)), expected);
    }
    println!("settings {:?}", start.elapsed());
}
