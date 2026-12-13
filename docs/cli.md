# `nexus` command line

`nexus` is the read-only command-line client of NEXUS FS (S5-09, API.md 5.1). It runs in-process
against `Core::open_readonly`: the SQLite database is opened with `mode=ro` and `query_only`, no
migration, recovery, backup, snapshot retention, indexer or watcher starts, and every changing
method answers `PERMISSION_DENIED`. The CLI can therefore read the database while the desktop app
keeps it open (WAL).

The caller is always `user:cli`. Output is a table by default; `--json` prints the raw protocol
`result` payload for scripts.

## Time stamps

`nexus operations history` prints the creation time in **local time with its UTC offset**, for
example `2026-12-13 16:21:00 +01:00`. Daylight saving is resolved for the moment of the operation,
not for the moment of the call.

`--json` is independent of the time zone: `created_at` stays the raw UTC epoch value in
milliseconds that the protocol carries (API.md 5), so a script never has to parse an offset.

## Commands

| Command | Method |
|---|---|
| `nexus status` | `system.status` |
| `nexus roots list` | `roots.list` |
| `nexus files list <root-id\|absolute path>` | `files.list` |
| `nexus search <text> [--content]` | `search.files` / `search.content` |
| `nexus operations history` | `ops.history` |

A path argument must lie inside a configured storage area. The root id form (`nexus files list
0190…`) lists the top of that storage area.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Any other NEXUS error, or the database cannot be opened |
| 2 | Usage error (clap or an invalid argument) |
| 3 | Not found (unknown storage area, path, entry or operation) |
| 4 | No permission |

A missing database is reported as `NOT_FOUND` with exit code 1; the CLI never creates one.

## Examples

```
nexus status
nexus roots list --json
nexus files list "D:\Projects"
nexus search "NEXUS" --json
nexus search "snapshot" --content
nexus operations history
```

The database folder is taken from `NEXUS_DATA_DIR`, or `%LOCALAPPDATA%\NEXUS` when it is not set.
