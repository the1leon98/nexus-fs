# `nexus` command line

`nexus` is the command-line client of NEXUS FS. Every command reaches the core through the named
pipe of `nexusd` as `user:cli` (S6-03, API.md 3 and 5.1). The CLI never opens the database or the
file system itself. If no daemon is running for the current user and `NEXUS_DATA_DIR`, the CLI
starts `nexusd.exe` next to its own executable through `nexus_ipc::connect_or_spawn` and connects
to it; the executable check of the pipe client stays active.

The caller principal is always `user:cli`; `nexusd` derives it from `session.hello` with
`client.kind = cli`. Output is a table by default; `--json` prints the raw protocol `result`
payload for scripts.

## Connection behaviour

`nexusd` shuts down when it is idle. If the server answers `SHUTTING_DOWN` or closes the pipe, a
read request is repeated **once** after reconnecting. Write requests (`files.move`, `ops.undo`,
`settings.set`, …) are **never** repeated automatically; the CLI reports the connection error
instead. Unknown methods count as writes.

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
| `nexus file move <source>… <target-folder> [--dry-run] [--yes]` | `files.move` |
| `nexus operations undo <op_id> [--yes]` | `ops.undo` |

A path argument must lie inside a configured storage area. The root id form (`nexus files list
0190…`) lists the top of that storage area.

## Write commands

`nexus file move` and `nexus operations undo` ask before they change anything:

- Without `--yes` the CLI sends a `dry_run` request, prints the plan (operation, summary and steps)
  and asks `[y/N]`. Only `y` or `yes` executes the operation.
- `--yes` skips **only** the question. The core still performs every check (permissions, paths,
  conflict policy, undo conditions) in the real request.
- `--dry-run` (for `file move`) shows the plan and exits without executing anything.
- Without a terminal on standard input and without `--yes`, the CLI aborts before any write request
  with exit code 6. Piping a confirmation into the process is not treated as a terminal.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Any other NEXUS error, or the service could not start |
| 2 | Usage error (clap or an invalid argument, for example a broken operation id) |
| 3 | Not found (unknown storage area, path, entry or operation) |
| 4 | No permission |
| 5 | Connection failed (the NEXUS service could not be reached) |
| 6 | Aborted without executing the write (cancelled or no terminal for confirmation) |

API.md 5.1 mentions 3 for a failed connection in its short table. The CLI keeps the more detailed
codes from S5-09 (3 not found, 4 no permission) and uses 5 for a failed connection and 6 for an
aborted write.

## Examples

```
nexus status
nexus roots list --json
nexus files list "D:\Projects"
nexus search "NEXUS" --json
nexus search "snapshot" --content
nexus operations history
nexus file move "D:\Projects\a.txt" "D:\Projects\archive" --dry-run
nexus file move "D:\Projects\a.txt" "D:\Projects\archive" --yes
nexus operations undo 0190… --yes
```

The data folder is taken from `NEXUS_DATA_DIR`, or `%LOCALAPPDATA%\NEXUS` when it is not set. The
daemon uses the same folder and pipe derivation, so a test `NEXUS_DATA_DIR` never talks to the
real service.
