-- Schema version 5: approvals, agent profiles and permission grants.
-- Specification: docs/architecture/DATABASE.md 6.11, 6.12 and 6.13, D-107 and D-145.
-- A merged migration is never edited; schema changes need a new file.

-- Approvals for operations that an agent may only run after a human decision
-- (DATABASE.md 6.11). The table is filled starting with S6-05.
CREATE TABLE approvals (
    approval_id  TEXT    NOT NULL PRIMARY KEY,
    op_id        TEXT    NOT NULL UNIQUE REFERENCES operations (op_id) ON DELETE CASCADE,
    requested_by TEXT    NOT NULL,
    risk         TEXT    NOT NULL CHECK (risk IN ('low', 'medium', 'high')),
    preview_json TEXT    NOT NULL CHECK (json_valid(preview_json)),
    status       TEXT    NOT NULL CHECK (status IN ('pending', 'approved', 'rejected', 'expired')),
    decided_by   TEXT    CHECK (decided_by IS NULL OR decided_by LIKE 'user:%'),
    decided_at   INTEGER,
    expires_at   INTEGER NOT NULL,
    created_at   INTEGER NOT NULL
) STRICT;

-- Agent profiles (DATABASE.md 6.12). The profile identifier is a slug.
CREATE TABLE agent_profiles (
    profile_id         TEXT    NOT NULL PRIMARY KEY
                       CHECK (length(profile_id) BETWEEN 2 AND 40
                              AND profile_id NOT GLOB '*[^a-z0-9-]*'),
    display_name       TEXT    NOT NULL,
    enabled            INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    rate_limit_per_min INTEGER NOT NULL DEFAULT 120,
    max_read_bytes     INTEGER NOT NULL DEFAULT 1048576,
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL
) STRICT;

-- Permission grants (DATABASE.md 6.13, D-145): only agents have rows; humans have all rights
-- in the core. Agents can never receive `filesystem.delete` (D-107).
CREATE TABLE permission_grants (
    principal  TEXT    NOT NULL
               CHECK (principal GLOB 'agent:*' AND length(principal) > 6),
    root_id    TEXT    NOT NULL REFERENCES storage_roots (root_id) ON DELETE CASCADE,
    permission TEXT    NOT NULL CHECK (permission IN (
        'filesystem.read', 'filesystem.search', 'filesystem.create',
        'filesystem.modify', 'filesystem.move', 'filesystem.delete'
    )),
    mode       TEXT    NOT NULL CHECK (mode IN ('allow', 'approval_required')),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (principal, root_id, permission)
) STRICT;

CREATE TRIGGER permission_grants_no_agent_delete_insert
BEFORE INSERT ON permission_grants
WHEN NEW.principal GLOB 'agent:*' AND NEW.permission = 'filesystem.delete'
BEGIN
    SELECT RAISE(ABORT, 'agents cannot hold filesystem.delete');
END;

CREATE TRIGGER permission_grants_no_agent_delete_update
BEFORE UPDATE ON permission_grants
WHEN NEW.principal GLOB 'agent:*' AND NEW.permission = 'filesystem.delete'
BEGIN
    SELECT RAISE(ABORT, 'agents cannot hold filesystem.delete');
END;
