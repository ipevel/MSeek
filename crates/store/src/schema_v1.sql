CREATE TABLE schema_owner (
    owner TEXT PRIMARY KEY CHECK (owner = 'mseek-native')
) STRICT;
INSERT INTO schema_owner VALUES ('mseek-native');

CREATE TABLE profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    url TEXT,
    path TEXT,
    provider_id TEXT,
    remote_id INTEGER,
    in_pool INTEGER NOT NULL DEFAULT 1 CHECK (in_pool IN (0, 1)),
    auto_update_hours INTEGER NOT NULL DEFAULT 0,
    position INTEGER NOT NULL,
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;

CREATE TABLE profile_contents (
    profile_id TEXT PRIMARY KEY,
    yaml TEXT NOT NULL,
    fetched_at REAL NOT NULL DEFAULT 0,
    upload INTEGER,
    download INTEGER,
    total INTEGER,
    expire INTEGER,
    proxy_count INTEGER,
    has_rules INTEGER CHECK (has_rules IN (0, 1)),
    unread INTEGER NOT NULL DEFAULT 0 CHECK (unread IN (0, 1)),
    read_yaml TEXT,
    updated_at REAL NOT NULL,
    etag TEXT NOT NULL DEFAULT '',
    tag_resource TEXT NOT NULL DEFAULT '',
    website TEXT NOT NULL DEFAULT '',
    support TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TRIGGER invalidate_content_tag AFTER UPDATE OF yaml ON profile_contents
BEGIN
    UPDATE profile_contents SET etag = '', tag_resource = '' WHERE profile_id = NEW.profile_id;
END;

CREATE TRIGGER invalidate_subscription_metadata AFTER UPDATE ON profiles
WHEN OLD.url IS NOT NEW.url OR OLD.kind IS NOT NEW.kind OR OLD.path IS NOT NEW.path
  OR OLD.provider_id IS NOT NEW.provider_id OR OLD.remote_id IS NOT NEW.remote_id
  OR OLD.deleted_at IS NOT NEW.deleted_at
BEGIN
    UPDATE profile_contents SET etag = '', tag_resource = '', website = '', support = ''
    WHERE profile_id = NEW.id;
END;

CREATE TABLE overrides (
    scope TEXT PRIMARY KEY,
    yaml TEXT NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;

CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at REAL NOT NULL
) STRICT;

CREATE TABLE state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at REAL NOT NULL
) STRICT;

CREATE TABLE backup_targets (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    account TEXT NOT NULL DEFAULT '',
    last_backup_at REAL,
    last_error TEXT,
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;

CREATE TABLE routing_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    mode TEXT,
    profile_id TEXT,
    plan_id TEXT,
    info_pattern TEXT,
    updated_at REAL NOT NULL,
    resume_profile INTEGER NOT NULL DEFAULT 0 CHECK (resume_profile IN (0, 1))
) STRICT;
INSERT INTO routing_state (id, updated_at) VALUES (1, 0);

CREATE TABLE plans (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    fallback TEXT NOT NULL,
    egress TEXT NOT NULL DEFAULT '{}',
    position INTEGER NOT NULL,
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;

CREATE TABLE plan_groups (
    plan_id TEXT NOT NULL REFERENCES plans (id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    kind TEXT NOT NULL,
    type TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    conditions TEXT NOT NULL DEFAULT '{}',
    options TEXT NOT NULL DEFAULT '{}',
    hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
    position INTEGER NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL,
    PRIMARY KEY (plan_id, id)
) STRICT;

CREATE TABLE plan_rules (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL REFERENCES plans (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    kind TEXT NOT NULL,
    content TEXT NOT NULL,
    target TEXT NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;
CREATE INDEX plan_rules_by_plan ON plan_rules (plan_id, position);

CREATE TABLE mesh_networks (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    via TEXT NOT NULL DEFAULT '',
    settings TEXT NOT NULL DEFAULT '{}',
    position INTEGER NOT NULL,
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;

CREATE TABLE providers (
    id TEXT PRIMARY KEY,
    origin TEXT NOT NULL,
    name TEXT NOT NULL,
    account TEXT NOT NULL,
    user_id TEXT NOT NULL,
    position INTEGER NOT NULL,
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL,
    deleted_at REAL
) STRICT;

CREATE TABLE provider_subscriptions (
    profile_id TEXT PRIMARY KEY,
    data TEXT NOT NULL,
    synced_at REAL NOT NULL
) STRICT;
