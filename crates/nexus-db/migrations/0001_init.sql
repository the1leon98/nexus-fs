-- Schema version 1: volumes, storage roots, settings and the audit log.
-- Specification: docs/architecture/DATABASE.md 6.1, 6.2, 6.14 and 6.15.
-- A merged migration is never edited; schema changes need a new file.

CREATE TABLE volumes (
    volume_id         TEXT    NOT NULL PRIMARY KEY,
    serial            INTEGER NOT NULL,
    fs_type           TEXT    NOT NULL CHECK (fs_type IN ('NTFS', 'ReFS', 'exFAT', 'FAT32', 'other')),
    label             TEXT,
    last_mount_point  TEXT,
    supports_file_ids INTEGER NOT NULL CHECK (supports_file_ids IN (0, 1)),
    is_removable      INTEGER NOT NULL CHECK (is_removable IN (0, 1)),
    last_seen_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE storage_roots (
    root_id               TEXT    NOT NULL PRIMARY KEY,
    kind                  TEXT    NOT NULL CHECK (kind IN ('native', 'managed')),
    display_name          TEXT    NOT NULL CHECK (length(display_name) BETWEEN 1 AND 100),
    volume_id             TEXT    NOT NULL REFERENCES volumes (volume_id) ON DELETE RESTRICT,
    rel_path              TEXT    NOT NULL,
    rel_path_key          TEXT    NOT NULL,
    status                TEXT    NOT NULL CHECK (status IN ('online', 'offline', 'error', 'scanning')),
    follow_reparse_points INTEGER NOT NULL DEFAULT 0 CHECK (follow_reparse_points IN (0, 1)),
    index_content         INTEGER NOT NULL DEFAULT 1 CHECK (index_content IN (0, 1)),
    ai_cloud_allowed      INTEGER NOT NULL DEFAULT 0 CHECK (ai_cloud_allowed IN (0, 1)),
    last_full_scan_at     INTEGER,
    created_at            INTEGER NOT NULL,
    updated_at            INTEGER NOT NULL,
    UNIQUE (volume_id, rel_path_key)
) STRICT;

CREATE TABLE settings (
    key        TEXT    NOT NULL PRIMARY KEY,
    value_json TEXT    NOT NULL CHECK (json_valid(value_json)),
    updated_at INTEGER NOT NULL
) STRICT;

-- op_id has no foreign key yet: SQLite rejects every write to a child table whose parent table
-- does not exist. The migration that creates `operations` adds the reference.
CREATE TABLE audit_events (
    event_id     INTEGER PRIMARY KEY,
    ts           INTEGER NOT NULL,
    principal    TEXT    NOT NULL,
    event_type   TEXT    NOT NULL CHECK (event_type IN (
        'tool_call', 'op_executed', 'op_failed', 'permission_denied', 'approval_decided',
        'settings_changed', 'grant_changed', 'provider_used', 'cloud_transfer', 'root_changed',
        'recovery'
    )),
    op_id        TEXT,
    target       TEXT,
    details_json TEXT CHECK (json_valid(details_json))
) STRICT;

CREATE INDEX idx_audit_events_ts ON audit_events (ts);
CREATE INDEX idx_audit_events_principal_ts ON audit_events (principal, ts);

CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;

CREATE TRIGGER audit_delete_only_expired BEFORE DELETE ON audit_events
WHEN old.ts > (CAST(strftime('%s', 'now') AS INTEGER) - 90 * 86400) * 1000
BEGIN SELECT RAISE(ABORT, 'audit_events younger than retention'); END;
