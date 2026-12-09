-- Schema version 2: index tables, full-text search and scan history.
-- Specification: docs/architecture/DATABASE.md 6.3, 6.4, 6.5, 6.6 and 6.7.
-- A merged migration is never edited; schema changes need a new file.

CREATE TABLE file_entries (
    entry_id           INTEGER PRIMARY KEY,
    uid                TEXT    NOT NULL UNIQUE,
    root_id            TEXT    NOT NULL REFERENCES storage_roots (root_id) ON DELETE CASCADE,
    parent_id          INTEGER REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    name               TEXT    NOT NULL,
    name_key           TEXT    NOT NULL,
    rel_path           TEXT    NOT NULL CHECK (rel_path = '' OR substr(rel_path, -1) <> '\'),
    rel_path_key       TEXT    NOT NULL,
    kind               TEXT    NOT NULL CHECK (kind IN ('file', 'dir', 'symlink', 'junction', 'reparse_other')),
    ext                TEXT,
    size               INTEGER CHECK (size IS NULL OR size >= 0),
    created_at         INTEGER NOT NULL,
    modified_at        INTEGER NOT NULL,
    attributes         INTEGER NOT NULL,
    link_count         INTEGER NOT NULL DEFAULT 1,
    fs_file_id         BLOB    CHECK (fs_file_id IS NULL OR length(fs_file_id) IN (8, 16)),
    reparse_tag        INTEGER,
    reparse_target     TEXT,
    dir_case_sensitive INTEGER NOT NULL DEFAULT 0 CHECK (dir_case_sensitive IN (0, 1)),
    content_hash       BLOB    CHECK (content_hash IS NULL OR length(content_hash) = 32),
    hash_mtime         INTEGER,
    index_state        TEXT    NOT NULL CHECK (index_state IN ('ok', 'stale', 'error')),
    index_error        TEXT,
    scan_generation    INTEGER NOT NULL,
    indexed_at         INTEGER NOT NULL,
    CHECK (kind <> 'file' OR size IS NOT NULL),
    CHECK (content_hash IS NULL OR hash_mtime IS modified_at)
) STRICT;

CREATE UNIQUE INDEX idx_file_entries_root_rel_path ON file_entries (root_id, rel_path_key);
CREATE UNIQUE INDEX idx_file_entries_parent_name ON file_entries (parent_id, name_key);
CREATE INDEX idx_file_entries_root_file_id ON file_entries (root_id, fs_file_id)
    WHERE fs_file_id IS NOT NULL;
CREATE INDEX idx_file_entries_root_ext ON file_entries (root_id, ext);
CREATE INDEX idx_file_entries_root_modified ON file_entries (root_id, modified_at);
CREATE INDEX idx_file_entries_root_size ON file_entries (root_id, size);

-- External-content FTS index over file names (DATABASE.md 6.4).
CREATE VIRTUAL TABLE file_name_fts USING fts5(
    name,
    content='file_entries',
    content_rowid='entry_id',
    tokenize='trigram remove_diacritics 1'
);

CREATE TRIGGER file_name_fts_insert AFTER INSERT ON file_entries
BEGIN
    INSERT INTO file_name_fts (rowid, name) VALUES (new.entry_id, new.name);
END;

CREATE TRIGGER file_name_fts_update AFTER UPDATE OF name ON file_entries
WHEN new.name IS NOT old.name
BEGIN
    INSERT INTO file_name_fts (file_name_fts, rowid, name) VALUES ('delete', old.entry_id, old.name);
    INSERT INTO file_name_fts (rowid, name) VALUES (new.entry_id, new.name);
END;

CREATE TRIGGER file_name_fts_delete AFTER DELETE ON file_entries
BEGIN
    INSERT INTO file_name_fts (file_name_fts, rowid, name) VALUES ('delete', old.entry_id, old.name);
END;

-- Contentless FTS index over file bodies (DATABASE.md 6.5). `rowid` is `file_entries.entry_id`.
CREATE VIRTUAL TABLE file_content_fts USING fts5(
    body,
    content='',
    contentless_delete=1,
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER file_content_fts_delete AFTER DELETE ON file_entries
BEGIN
    DELETE FROM file_content_fts WHERE rowid = old.entry_id;
END;

-- Management of content extraction (DATABASE.md 6.6).
CREATE TABLE content_index (
    entry_id     INTEGER NOT NULL PRIMARY KEY REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    indexed_hash BLOB    NOT NULL CHECK (length(indexed_hash) = 32),
    extractor    TEXT    NOT NULL,
    char_count   INTEGER NOT NULL CHECK (char_count >= 0),
    truncated    INTEGER NOT NULL CHECK (truncated IN (0, 1)),
    indexed_at   INTEGER NOT NULL
) STRICT;

-- History of scans and reconciliations (DATABASE.md 6.7).
CREATE TABLE scan_runs (
    scan_id     TEXT    NOT NULL PRIMARY KEY,
    root_id     TEXT    NOT NULL REFERENCES storage_roots (root_id) ON DELETE CASCADE,
    generation  INTEGER NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('full', 'reconcile', 'subtree')),
    status      TEXT    NOT NULL CHECK (status IN ('running', 'succeeded', 'failed', 'cancelled')),
    started_at  INTEGER,
    finished_at INTEGER,
    stats_json  TEXT    CHECK (stats_json IS NULL OR json_valid(stats_json))
) STRICT;
