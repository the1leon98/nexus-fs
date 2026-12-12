-- Schema version 4: operations, their items, snapshots, projects and the audit rebuild.
-- Specification: docs/architecture/DATABASE.md 6.8, 6.9, 6.10, 6.14 and 6.16.
-- A merged migration is never edited; schema changes need a new file.

-- Operations and their write-ahead steps (DATABASE.md 6.8 and 6.9).
CREATE TABLE operations (
    op_id       TEXT    NOT NULL PRIMARY KEY,
    kind        TEXT    NOT NULL CHECK (kind IN (
        'create_file', 'create_dir', 'edit', 'write', 'rename', 'move', 'copy', 'delete', 'undo'
    )),
    status      TEXT    NOT NULL CHECK (status IN (
        'previewed', 'pending_approval', 'approved', 'running', 'succeeded', 'failed',
        'partially_failed', 'rejected', 'expired', 'undone'
    )),
    principal   TEXT    NOT NULL,
    session_id  TEXT    NOT NULL,
    root_id     TEXT    REFERENCES storage_roots (root_id) ON DELETE SET NULL,
    summary     TEXT    NOT NULL,
    request_json TEXT   NOT NULL CHECK (json_valid(request_json)),
    result_json TEXT    CHECK (json_valid(result_json)),
    error_code  TEXT,
    undo_of     TEXT    REFERENCES operations (op_id) ON DELETE SET NULL,
    undone_by   TEXT    REFERENCES operations (op_id) ON DELETE SET NULL,
    created_at  INTEGER NOT NULL,
    started_at  INTEGER,
    finished_at INTEGER
) STRICT;

CREATE INDEX idx_operations_created_at ON operations (created_at);
CREATE INDEX idx_operations_status ON operations (status);
CREATE INDEX idx_operations_principal_created ON operations (principal, created_at);

-- Snapshots of file contents before a change (DATABASE.md 6.10). They are created before
-- `operation_items`, because an item references its snapshot.
CREATE TABLE snapshots (
    snapshot_id    TEXT    NOT NULL PRIMARY KEY,
    op_id          TEXT    NOT NULL REFERENCES operations (op_id) ON DELETE CASCADE,
    entry_uid      TEXT,
    original_path  TEXT    NOT NULL,
    store_rel_path TEXT    NOT NULL,
    size           INTEGER NOT NULL,
    hash           BLOB    NOT NULL,
    state          TEXT    NOT NULL CHECK (state IN ('available', 'purged', 'missing')),
    created_at     INTEGER NOT NULL,
    expires_at     INTEGER NOT NULL
) STRICT;

CREATE INDEX idx_snapshots_op ON snapshots (op_id);
CREATE INDEX idx_snapshots_expires_at ON snapshots (expires_at);

CREATE TABLE operation_items (
    item_id     INTEGER NOT NULL PRIMARY KEY,
    op_id       TEXT    NOT NULL REFERENCES operations (op_id) ON DELETE CASCADE,
    seq         INTEGER NOT NULL,
    action      TEXT    NOT NULL CHECK (action IN (
        'mkdir', 'create', 'write', 'rename', 'move', 'copy', 'recycle'
    )),
    entry_uid   TEXT,
    src_path    TEXT,
    dst_path    TEXT,
    pre_hash    BLOB,
    post_hash   BLOB,
    pre_size    INTEGER,
    post_size   INTEGER,
    pre_mtime   INTEGER,
    post_mtime  INTEGER,
    snapshot_id TEXT    REFERENCES snapshots (snapshot_id) ON DELETE SET NULL,
    status      TEXT    NOT NULL CHECK (status IN (
        'pending', 'done', 'failed', 'rolled_back', 'skipped'
    )),
    error_code  TEXT,
    UNIQUE (op_id, seq)
) STRICT;

CREATE INDEX idx_operation_items_status ON operation_items (status);

-- Projects are virtual collections; files stay where they are (DATABASE.md 6.16).
CREATE TABLE projects (
    project_id      TEXT    NOT NULL PRIMARY KEY,
    name            TEXT    NOT NULL,
    name_key        TEXT    NOT NULL UNIQUE,
    description     TEXT,
    ai_context      TEXT    CHECK (ai_context IS NULL OR length(ai_context) <= 20000),
    primary_root_id TEXT    REFERENCES storage_roots (root_id) ON DELETE SET NULL,
    created_at      INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE project_files (
    project_id TEXT    NOT NULL REFERENCES projects (project_id) ON DELETE CASCADE,
    entry_id   INTEGER NOT NULL REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    role       TEXT    NOT NULL CHECK (role IN ('member', 'key_file')),
    added_at   INTEGER NOT NULL,
    PRIMARY KEY (project_id, entry_id)
) STRICT;

CREATE INDEX idx_project_files_entry ON project_files (entry_id);

-- audit_events must know the tag and UI event types. SQLite cannot change a CHECK constraint, so
-- the table is rebuilt in this one migration (DATABASE.md 6.14). `op_id` deliberately has no
-- foreign key: the log is append-only, so `ON DELETE SET NULL` would make every purged operation
-- fail, and an audit entry keeps the id of an operation that no longer exists.
CREATE TABLE audit_events_new (
    event_id     INTEGER PRIMARY KEY,
    ts           INTEGER NOT NULL,
    principal    TEXT    NOT NULL,
    event_type   TEXT    NOT NULL CHECK (event_type IN (
        'tool_call', 'op_executed', 'op_failed', 'permission_denied', 'approval_decided',
        'settings_changed', 'tags_changed', 'ui_changed', 'grant_changed', 'provider_used',
        'cloud_transfer', 'root_changed', 'recovery'
    )),
    op_id        TEXT,
    target       TEXT,
    details_json TEXT    CHECK (json_valid(details_json))
) STRICT;

INSERT INTO audit_events_new (event_id, ts, principal, event_type, op_id, target, details_json)
SELECT event_id, ts, principal, event_type, op_id, target, details_json FROM audit_events;

DROP TABLE audit_events;
ALTER TABLE audit_events_new RENAME TO audit_events;

CREATE INDEX idx_audit_events_ts ON audit_events (ts);
CREATE INDEX idx_audit_events_principal_ts ON audit_events (principal, ts);

CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;

CREATE TRIGGER audit_delete_only_expired BEFORE DELETE ON audit_events
WHEN old.ts > (CAST(strftime('%s', 'now') AS INTEGER) - 90 * 86400) * 1000
BEGIN SELECT RAISE(ABORT, 'audit_events younger than retention'); END;
