-- Schema version 6: AI providers (S7-01).
-- Specification: docs/architecture/DATABASE.md 6.18, D-146 and D-147.
-- A merged migration is never edited; schema changes need a new file.
-- API keys never appear in this table; secret_ref only names the Credential Manager entry.

CREATE TABLE ai_providers (
    provider_id        TEXT    NOT NULL PRIMARY KEY,
    kind               TEXT    NOT NULL CHECK (kind IN ('openai_compatible')),
    display_name       TEXT    NOT NULL,
    base_url           TEXT    NOT NULL,
    default_model      TEXT    NOT NULL,
    locality           TEXT    NOT NULL CHECK (locality IN ('local', 'cloud')),
    secret_ref         TEXT,
    allow_file_content INTEGER NOT NULL DEFAULT 0 CHECK (allow_file_content IN (0, 1)),
    enabled            INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    created_at         INTEGER NOT NULL,
    updated_at         INTEGER NOT NULL,
    CHECK (
        (base_url LIKE 'https://_%')
        OR base_url = 'http://127.0.0.1'
        OR base_url LIKE 'http://127.0.0.1/%'
        OR base_url LIKE 'http://127.0.0.1:%'
        OR base_url = 'http://localhost'
        OR base_url LIKE 'http://localhost/%'
        OR base_url LIKE 'http://localhost:%'
        OR base_url = 'http://[::1]'
        OR base_url LIKE 'http://[::1]/%'
        OR base_url LIKE 'http://[::1]:%'
    )
) STRICT;
