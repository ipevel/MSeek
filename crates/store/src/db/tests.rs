use super::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

const NOW: f64 = 1_800_000_000.0;
struct FixedClock;
impl Clock for FixedClock {
    fn now(&self) -> f64 {
        NOW
    }
}

struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "store-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> Database {
        Database::open(&self.0, Arc::new(FixedClock)).unwrap()
    }
    fn path(&self) -> PathBuf {
        self.0.join(NAME)
    }
    fn aside(&self) -> PathBuf {
        self.0.join(format!("{NAME}.1800000000.bad"))
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn strings(connection: &Connection, sql: &str) -> Vec<String> {
    connection
        .prepare(sql)
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[test]
fn a_new_database() {
    let dir = Directory::new();
    let legacy = dir.0.join("mseek.db");
    fs::write(&legacy, b"untouched").unwrap();
    let database = dir.open();
    assert_eq!(fs::read(legacy).unwrap(), b"untouched");
    let connection = database.lock();
    assert_eq!(user_version(&connection).unwrap(), MIGRATIONS.len());
    assert_eq!(strings(&connection, "PRAGMA journal_mode"), ["wal"]);
    assert_eq!(
        connection.query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0)),
        Ok(true)
    );
    assert_eq!(
        strings(&connection, "SELECT owner FROM schema_owner"),
        ["mseek-native"]
    );
    assert_eq!(
        strings(
            &connection,
            "SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name"
        ),
        [
            "backup_targets",
            "mesh_networks",
            "overrides",
            "plan_groups",
            "plan_rules",
            "plans",
            "profile_contents",
            "profiles",
            "provider_subscriptions",
            "providers",
            "routing_state",
            "schema_owner",
            "settings",
            "state"
        ]
    );
    assert!(
        connection
            .query_one(
                "SELECT id=1 AND mode IS NULL AND profile_id IS NULL AND plan_id IS NULL
        AND info_pattern IS NULL AND updated_at=0 FROM routing_state",
                [],
                |row| row.get::<_, bool>(0)
            )
            .unwrap()
    );
}

#[test]
fn every_version_migrates_to_the_current_schema() {
    let fresh = Directory::new();
    let schema = |database: Database| {
        strings(
            &database.lock(),
            "SELECT sql FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%' ORDER BY name",
        )
    };
    let expected = schema(fresh.open());
    for start in 0..=MIGRATIONS.len() {
        let dir = Directory::new();
        let mut connection = Connection::open(dir.path()).unwrap();
        migrate(&mut connection, &MIGRATIONS[..start]).unwrap();
        assert_eq!(user_version(&connection).unwrap(), start);
        drop(connection);
        let database = dir.open();
        assert_eq!(user_version(&database.lock()).unwrap(), MIGRATIONS.len());
        assert_eq!(schema(database), expected);
    }
}

const STEPS: &[&str] = &[
    "CREATE TABLE log (step TEXT); INSERT INTO log VALUES ('1')",
    "INSERT INTO log VALUES ('2')",
    "INSERT INTO log VALUES ('3')",
    "INSERT INTO log VALUES ('4')",
];

#[test]
fn migrations_run_in_order_from_the_stored_version() {
    for start in 0..=2 {
        let dir = Directory::new();
        let mut connection = Connection::open(dir.path()).unwrap();
        migrate(&mut connection, &STEPS[..start]).unwrap();
        drop(connection);
        let mut connection = Connection::open(dir.path()).unwrap();
        migrate(&mut connection, STEPS).unwrap();
        migrate(&mut connection, STEPS).unwrap();
        assert_eq!(user_version(&connection).unwrap(), 4);
        assert_eq!(
            strings(&connection, "SELECT step FROM log ORDER BY rowid"),
            ["1", "2", "3", "4"]
        );
    }
}

#[test]
fn a_failing_migration_keeps_the_version_before_it() {
    let dir = Directory::new();
    let mut connection = Connection::open(dir.path()).unwrap();
    let broken = [
        STEPS[0],
        STEPS[1],
        "CREATE TABLE t3 (x INTEGER); INSERT INTO absent VALUES (1)",
    ];
    assert!(migrate(&mut connection, &broken).is_err());
    drop(connection);
    let mut connection = Connection::open(dir.path()).unwrap();
    assert_eq!(user_version(&connection).unwrap(), 2);
    assert!(
        strings(
            &connection,
            "SELECT name FROM sqlite_schema WHERE name='t3'"
        )
        .is_empty()
    );
    migrate(&mut connection, &STEPS[..3]).unwrap();
    assert_eq!(user_version(&connection).unwrap(), 3);
    assert_eq!(
        strings(&connection, "SELECT step FROM log ORDER BY rowid"),
        ["1", "2", "3"]
    );
}

#[test]
fn a_newer_database_is_set_aside() {
    let dir = Directory::new();
    let newer = MIGRATIONS.len() + 1;
    dir.open()
        .lock()
        .pragma_update(None, "user_version", newer as i64)
        .unwrap();
    assert_eq!(user_version(&dir.open().lock()).unwrap(), MIGRATIONS.len());
    assert_eq!(
        user_version(&Connection::open(dir.aside()).unwrap()).unwrap(),
        newer
    );
}

#[test]
fn a_file_that_is_no_database_is_set_aside() {
    let dir = Directory::new();
    let bytes = b"not a database, but somebody's data".repeat(200);
    fs::write(dir.path(), &bytes).unwrap();
    assert_eq!(user_version(&dir.open().lock()).unwrap(), MIGRATIONS.len());
    assert_eq!(fs::read(dir.aside()).unwrap(), bytes);
}

#[test]
fn foreign_schema_is_not_adopted() {
    let dir = Directory::new();
    Connection::open(dir.path())
        .unwrap()
        .execute_batch("CREATE TABLE unrelated (id INTEGER)")
        .unwrap();
    assert!(matches!(
        Database::open(&dir.0, Arc::new(FixedClock)),
        Err(StoreError::Unusable(_))
    ));
    assert_eq!(
        strings(
            &Connection::open(dir.path()).unwrap(),
            "SELECT name FROM sqlite_schema"
        ),
        ["unrelated"]
    );
}

#[test]
fn transactions_commit_or_roll_back() {
    let dir = Directory::new();
    let database = dir.open();
    database
        .transaction(|transaction| {
            transaction
                .execute_batch(r#"INSERT INTO state VALUES ('kept', '{"a":[1,"二"]}', 1)"#)
                .map_err(StoreError::Sqlite)
        })
        .unwrap();
    let failed = database.transaction(|transaction| {
        transaction
            .execute_batch("INSERT INTO state VALUES ('lost','1',2)")
            .map_err(StoreError::Sqlite)?;
        Err::<(), _>(StoreError::UnknownProfile)
    });
    assert!(matches!(failed, Err(StoreError::UnknownProfile)));
    assert_eq!(
        strings(&database.lock(), "SELECT value FROM state"),
        [r#"{"a":[1,"二"]}"#]
    );
}

#[test]
fn a_transaction_is_not_seen_half_done() {
    let dir = Directory::new();
    let database = dir.open();
    let (inside, start) = mpsc::channel();
    let (waiting, ready) = mpsc::channel();
    thread::scope(|scope| {
        let shared = &database;
        let reader = scope.spawn(move || {
            start.recv().unwrap();
            assert!(shared.connection.try_lock().is_err());
            waiting.send(()).unwrap();
            shared
                .read(|connection| Ok(strings(connection, "SELECT value FROM state ORDER BY key")))
                .unwrap()
        });
        database
            .transaction(|transaction| {
                transaction
                    .execute_batch("INSERT INTO state VALUES ('a','1',1)")
                    .unwrap();
                inside.send(()).unwrap();
                ready.recv().unwrap();
                transaction
                    .execute_batch("INSERT INTO state VALUES ('b','2',1)")
                    .map_err(StoreError::Sqlite)
            })
            .unwrap();
        assert_eq!(reader.join().unwrap(), ["1", "2"]);
    });
}

#[test]
fn closing() {
    let dir = Directory::new();
    let database = Arc::new(dir.open());
    let handle = Arc::downgrade(&database);
    database
        .lock()
        .execute_batch("INSERT INTO state VALUES ('a','1',1); BEGIN IMMEDIATE; DELETE FROM state")
        .unwrap();
    let other = Connection::open(dir.path()).unwrap();
    other.busy_timeout(Duration::ZERO).unwrap();
    assert_eq!(
        other
            .execute_batch("BEGIN IMMEDIATE")
            .unwrap_err()
            .sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy)
    );
    drop(database);
    assert!(handle.upgrade().is_none());
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert_eq!(strings(&other, "SELECT key FROM state"), ["a"]);
}

#[test]
fn data_version_tracks_external_commits() {
    let dir = Directory::new();
    let database = dir.open();
    let version = database.data_version();
    assert_ne!(version, 0);
    Connection::open(dir.path())
        .unwrap()
        .execute_batch("INSERT INTO state VALUES ('a','1',1)")
        .unwrap();
    assert_ne!(database.data_version(), version);
}

const PLAN: &str = "INSERT INTO plans (id,name,fallback,position,created_at,updated_at) VALUES ('p','P','DIRECT',0,0,0)";

fn constraint(database: &Database, sql: &str) -> rusqlite::Error {
    let error = database.lock().execute_batch(sql).unwrap_err();
    assert_eq!(
        error.sqlite_error_code(),
        Some(ErrorCode::ConstraintViolation)
    );
    error
}

#[test]
fn flags_are_zero_or_one() {
    let dir = Directory::new();
    let database = dir.open();
    database.lock().execute_batch(PLAN).unwrap();
    for sql in [
        "INSERT INTO profiles (id,name,kind,in_pool,position,created_at,updated_at) VALUES ('a','A','file',2,0,0,0)",
        "INSERT INTO plan_groups (plan_id,id,kind,type,hidden,position,updated_at) VALUES ('p','g','custom','select',-1,0,0)",
        "INSERT INTO plan_rules VALUES ('r','p',0,2,'ip','{}','DIRECT',0,NULL)",
        "INSERT INTO profile_contents (profile_id,yaml,has_rules,updated_at) VALUES ('p','',2,0)",
        "INSERT INTO profile_contents (profile_id,yaml,unread,updated_at) VALUES ('p','',-1,0)",
    ] {
        assert!(constraint(&database, sql).to_string().contains("CHECK"));
    }
}

#[test]
fn the_account_tables_are_strict() {
    let dir = Directory::new();
    let database = dir.open();
    for sql in [
        "INSERT INTO providers VALUES ('a','https://e','n','a','u',0,'now',1,NULL)",
        "INSERT INTO provider_subscriptions VALUES ('p','{}','x')",
        "INSERT INTO profiles (id,name,kind,position,created_at,updated_at,provider_id,remote_id) VALUES ('p','P','provider',0,0,0,'a','seven')",
    ] {
        constraint(&database, sql);
    }
}

#[test]
fn signed_out_providers_go_with_the_other_tombstones() {
    let dir = Directory::new();
    let database = dir.open();
    let cutoff = NOW - RETENTION;
    for (id, deleted) in [
        ("old", Some(cutoff - 1.0)),
        ("recent", Some(cutoff + 1.0)),
        ("live", None),
        ("boundary", Some(cutoff)),
    ] {
        database
            .lock()
            .execute(
                "INSERT INTO providers VALUES (?1,?1,'','','',0,1,1,?2)",
                (id, deleted),
            )
            .unwrap();
    }
    assert_eq!(database.purge().unwrap(), 1);
    assert_eq!(
        strings(&database.lock(), "SELECT id FROM providers ORDER BY id"),
        ["boundary", "live", "recent"]
    );
}

#[test]
fn startup_purges_expired_plans_and_orphan_caches() {
    let dir = Directory::new();
    let database = dir.open();
    database.lock().execute_batch(PLAN).unwrap();
    database.lock().execute_batch("INSERT INTO plan_rules VALUES ('r','p',0,1,'ip','{}','DIRECT',0,NULL);
        UPDATE plans SET deleted_at=1;
        INSERT INTO profile_contents (profile_id,yaml,updated_at) VALUES ('gone','',0),('kept','',0);
        INSERT INTO provider_subscriptions VALUES ('gone','{}',0),('kept','{}',0);
        INSERT INTO profiles (id,name,kind,provider_id,remote_id,position,created_at,updated_at) VALUES ('kept','','provider','a',1,0,0,0)").unwrap();
    drop(database);
    let database = dir.open();
    for table in ["plans", "plan_rules"] {
        assert!(strings(&database.lock(), &format!("SELECT id FROM {table}")).is_empty());
    }
    for table in ["profile_contents", "provider_subscriptions"] {
        assert_eq!(
            strings(&database.lock(), &format!("SELECT profile_id FROM {table}")),
            ["kept"]
        );
    }
}

#[test]
fn sync_rows_touches_only_what_changed() {
    let dir = Directory::new();
    let database = dir.open();
    let sync = |rows: &[(&str, &str)], now| {
        let values = rows
            .iter()
            .enumerate()
            .map(|(position, (id, name))| {
                vec![
                    Value::Text(id.to_string()),
                    Value::Text(name.to_string()),
                    Value::Text("DIRECT".into()),
                    Value::Integer(position as i64),
                ]
            })
            .collect::<Vec<_>>();
        database
            .transaction(|transaction| {
                sync_rows(
                    transaction,
                    "plans",
                    &["id", "name", "fallback", "position"],
                    &values,
                    now,
                    None,
                    true,
                )
                .map_err(StoreError::Sqlite)
            })
            .unwrap();
    };
    let stored = || {
        strings(
            &database.lock(),
            "SELECT printf('%s:%s:%d:%d:%d:%s',id,name,position,created_at,updated_at,deleted_at) FROM plans ORDER BY id",
        )
    };
    sync(&[("a", "A"), ("b", "B")], 1.0);
    sync(&[("a", "A"), ("b", "B 2")], 2.0);
    assert_eq!(stored(), ["a:A:0:1:1:", "b:B 2:1:1:2:"]);
    sync(&[("b", "B 2")], 3.0);
    assert_eq!(stored(), ["a:A:0:1:3:3.0", "b:B 2:0:1:3:"]);
    sync(&[("b", "B 2"), ("a", "A")], 4.0);
    assert_eq!(stored(), ["a:A:1:1:4:", "b:B 2:0:1:3:"]);
}

#[test]
fn sync_rows_scopes_keys_and_deletions_to_one_plan() {
    let dir = Directory::new();
    let database = dir.open();
    database.lock().execute_batch(PLAN).unwrap();
    database.lock().execute_batch("INSERT INTO plans (id,name,fallback,position,created_at,updated_at) VALUES ('q','Q','DIRECT',1,0,0)").unwrap();
    let sync = |plan, rows: &[Vec<Value>], now| {
        database
            .transaction(|transaction| {
                sync_rows(
                    transaction,
                    "plan_groups",
                    &["id", "kind", "type", "position"],
                    rows,
                    now,
                    Some(("plan_id", plan)),
                    false,
                )
                .map_err(StoreError::Sqlite)
            })
            .unwrap();
    };
    let mut groups = [vec![
        Value::Text("g".into()),
        Value::Text("custom".into()),
        Value::Text("select".into()),
        Value::Integer(0),
    ]];
    sync("p", &groups, 1.0);
    sync("q", &groups, 1.0);
    groups[0][3] = Value::Integer(1);
    sync("p", &groups, 2.0);
    sync("q", &[], 3.0);
    sync("q", &[], 4.0);
    assert_eq!(
        strings(
            &database.lock(),
            "SELECT plan_id FROM plan_groups WHERE position=1 AND updated_at=2 AND deleted_at IS NULL"
        ),
        ["p"]
    );
    assert_eq!(
        strings(
            &database.lock(),
            "SELECT plan_id FROM plan_groups WHERE position=0 AND updated_at=3 AND deleted_at=3"
        ),
        ["q"]
    );
}

#[test]
fn content_and_source_changes_invalidate_cached_metadata() {
    let dir = Directory::new();
    let database = dir.open();
    let connection = database.lock();
    connection.execute_batch("INSERT INTO profile_contents (profile_id,yaml,updated_at,etag,tag_resource,website,support)
        VALUES ('a','first',0,'tag','resource','site','help');
        INSERT INTO profiles (id,name,kind,url,position,created_at,updated_at) VALUES ('a','A','subscription','old',0,0,0);
        UPDATE profiles SET name='renamed'").unwrap();
    let metadata = || {
        strings(
            &connection,
            "SELECT etag || tag_resource || website || support FROM profile_contents",
        )
    };
    assert_eq!(metadata(), ["tagresourcesitehelp"]);
    connection
        .execute_batch("UPDATE profile_contents SET yaml='second'")
        .unwrap();
    assert_eq!(metadata(), ["sitehelp"]);
    connection.execute_batch("UPDATE profile_contents SET etag='tag',tag_resource='resource'; UPDATE profiles SET url='new'").unwrap();
    assert_eq!(metadata(), [""]);
}
