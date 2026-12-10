-- Schema version 3: tags, UI data and the natural sort key.
-- Specification: docs/architecture/DATABASE.md 6.3, 6.17 and 6.20, decision D-137.
-- A merged migration is never edited; schema changes need a new file.

-- Natural sort key of `name` (D-137). `Db::migrate` fills it for existing rows in Rust; every
-- write path of `file_entries` sets it from `nexus_filesystem::natural_sort_key`.
ALTER TABLE file_entries ADD COLUMN sort_key TEXT NOT NULL DEFAULT '';
CREATE INDEX idx_file_entries_parent_sort ON file_entries (parent_id, sort_key);
CREATE INDEX idx_file_entries_parent_size_sort ON file_entries (parent_id, size, sort_key);
CREATE INDEX idx_file_entries_parent_modified_sort ON file_entries (parent_id, modified_at, sort_key);
-- Covers the folder/file counts of `files.list` (with and without an extension filter), so a large
-- folder is counted from the index instead of reading every row.
CREATE INDEX idx_file_entries_parent_kind_ext ON file_entries (parent_id, kind, ext);

-- Tags and their assignment to entries (DATABASE.md 6.17).
CREATE TABLE tags (
    tag_id     TEXT    NOT NULL PRIMARY KEY,
    name       TEXT    NOT NULL,
    name_key   TEXT    NOT NULL UNIQUE,
    color      TEXT    CHECK (color GLOB '#[0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]'),
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE file_tags (
    entry_id INTEGER NOT NULL REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    tag_id   TEXT    NOT NULL REFERENCES tags (tag_id) ON DELETE CASCADE,
    added_by TEXT    NOT NULL,
    added_at INTEGER NOT NULL,
    PRIMARY KEY (entry_id, tag_id)
) STRICT;

CREATE INDEX idx_file_tags_tag ON file_tags (tag_id);

-- UI data (DATABASE.md 6.20). The rows disappear together with their entry.
CREATE TABLE entry_appearance (
    entry_id   INTEGER NOT NULL PRIMARY KEY REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    color      TEXT    NOT NULL CHECK (color IN ('grey', 'red', 'blue', 'green', 'yellow')),
    updated_at INTEGER NOT NULL
) STRICT;

CREATE TABLE pinned_entries (
    entry_id  INTEGER NOT NULL PRIMARY KEY REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    position  INTEGER NOT NULL,
    pinned_at INTEGER NOT NULL,
    placement TEXT    NOT NULL DEFAULT 'both' CHECK (placement IN ('home', 'sidebar', 'both'))
) STRICT;

CREATE INDEX idx_pinned_entries_position ON pinned_entries (position);

CREATE TABLE recent_entries (
    entry_id   INTEGER NOT NULL PRIMARY KEY REFERENCES file_entries (entry_id) ON DELETE CASCADE,
    opened_at  INTEGER NOT NULL,
    open_count INTEGER NOT NULL DEFAULT 1 CHECK (open_count >= 1)
) STRICT;

CREATE INDEX idx_recent_entries_opened ON recent_entries (opened_at DESC);
