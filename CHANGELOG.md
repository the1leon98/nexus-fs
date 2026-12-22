# Changelog

All notable changes to NEXUS FS are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions follow
[Semantic Versioning](https://semver.org/) (`0.1.0-dev.N` during development).

## [0.1.1] - 2026-12-23

### Added
- Remove a storage area from NEXUS (S9-01): right-click it in the sidebar or use the **×** in its row. The files stay where
  they are; a dialog names what NEXUS forgets.
- **Add Windows folders** (S9-02): NEXUS offers Desktop, Documents, Downloads, Pictures, Music, Videos and other drives to
  tick, at the first start and later with **+**. Folders that were moved, for example to OneDrive, are found where they are.

### Changed
- The content search also skips cloud files that Windows would download when they are opened.

## [0.1.0] - 2026-12-23

### Added
- Closer to the approved design (S8-13): folder cards, icon rail, section counters, status bar and Home use the measures and
  colours of the design; file names in the details panel show the extension in the colour of the type.
- The Explorer table, the grid, the details panel and Activity follow the design as well (S8-13). The details panel lists the
  enabled agents with their real rights in the storage area, **Manage** opens Settings → AI agents, and a file that an
  agent wants to change is marked with "needs approval" until you decide.
- Search, AI Workspace, Settings, toolbar and window frame follow the design (S8-13). In Search every type is ticked while
  no type filter is set; the first click narrows the results to that type. The status bar starts next to the sidebar.
- The card "Waiting for approval" on Home shows the real number of pending approvals and the agents. Before, it always
  showed 0. **Review changes** opens Activity.
- NEXUS FS has its own app icon in the taskbar, the Start menu, the installer and the title bar. The source is `design/icons/app-icon.png`.
- The window fits above the taskbar at the first start, also on small screens and with display scaling. Before, the lower edge
  could be hidden.
- Hidden characters cannot disguise a file any more (BUG-016): a name with U+202E showed `report…txt.bat` as
  `reporttab.txt`, also in an approval. Agents cannot create or rename to such names, and NEXUS shows these characters as
  `[U+202E]` in lists, approvals, search, history and messages.
- The window never leaves the app (BUG-017): every navigation to another address is blocked.
- The programs no longer need the Visual C++ runtime (BUG-015): `nexusd.exe`, `nexus.exe` and `nexus-mcp.exe` did not start on
  a fresh Windows 11 without `VCRUNTIME140.dll`. The runtime is linked statically and `scripts/build-installer.ps1` checks it.
- Quickstart and release documents (S8-07): `docs/quickstart.md` walks through checksum, SmartScreen,
  installation, first storage area, connecting an agent and uninstalling;
  `docs/test-plans/release-0.1.0-manual.md` is the manual test plan for the installed app and records
  the run on 0.1.0. README, status badge, roadmap and screenshots are updated for 0.1.0.
- Cloud providers are marked as experimental in 0.1.0 (D-152): the provider form under
  Settings → AI providers and the AI Workspace show an **Experimental** hint whenever the selected
  provider's `effective_locality` is cloud; README, quickstart and `docs/decisions/DECISIONS.md`
  document the label. Local providers and all three cloud safeguards are unchanged.
- `LICENSE` (O-07): NEXUS FS is free to use, privately and commercially; redistribution needs permission. The installer shows
  the license and installs it as `LICENSE.txt`.
- `THIRD-PARTY-NOTICES.txt` with the license texts of all bundled packages is part of the repository and the installer.
  `scripts/third-party-notices.mjs` generates it; `scripts/build-installer.ps1` stops when it is out of date.
- The protection list covers every name of a file (SEC-25): a hard link such as `public.txt` to `.env` is refused when an
  agent reads, edits or copies it, returns no hash, is skipped in the AI context (also in the check right before sending) and
  is not part of the content index. The quickstart and `docs/ai/connect-an-agent.md` state clearly that the permissions
  apply to the NEXUS tools and are not a sandbox for programs that run under the same Windows account.
- End-to-end tests of the built app (S8-02): `scripts/e2e-app.ps1` starts `nexusd.exe` and
  `nexus-desktop.exe` from the release build with an isolated `NEXUS_DATA_DIR`, a temporary
  WebView2 profile and a pre-created test storage area, opens the WebView2 debugging port only
  through `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` for the started app and cleans up processes,
  temporary files and the Recycle Bin entry afterwards. `apps/desktop/e2e/app/real-app.mjs` drives
  the real UI, host and service over CDP: open the storage area, search, rename with undo, move a
  file to the Recycle Bin, approve an `nexus-mcp` agent edit and chat with a local AI provider
  against a mock server on `127.0.0.1`. The script is not part of `check.ps1`; `TESTING.md` section
  2 and `docs/test-plans/sprint-8-e2e.md` describe the run.
- Per-user NSIS installer (S8-05): `scripts/build-installer.ps1` builds all release programs,
  stages `nexusd.exe`, `nexus.exe` and `nexus-mcp.exe` as Tauri external binaries next to
  `nexus-desktop.exe`, builds only the unsigned NSIS installer for the current user
  (`apps/desktop/src-tauri/tauri.conf.json` plus `tauri.installer.conf.json` for the bundled
  programs) and writes a SHA-256 file outside the repository. The
  NSIS hooks close a running desktop window, stop a running `nexusd` and abort before file changes
  when processes cannot be stopped; uninstall removes only program files, shortcuts and the
  uninstall entry and never deletes `%USERPROFILE%\NEXUS`, `%LOCALAPPDATA%\NEXUS` or the WebView2
  profile. WebView2 is downloaded silently through the Evergreen bootstrapper only when missing.
  `docs/install.md` documents installation, update, uninstall, Credential Manager entries and the
  WebView2 behaviour; the installation/update/uninstall run with hashes is recorded in
  `docs/test-plans/sprint-8-installer.md`. `DEVELOPMENT.md` and `docs/ai/connect-an-agent.md`
  describe the build script and the installed program paths.
- Audit export and local problem reports (S8-04): the desktop-only protocol methods `audit.export`
  (same filters as `audit.list`, one `nexus-audit.jsonl` JSON line per event with the same fields,
  never overwriting existing files) and `diagnostics.report` (a `nexus-report` folder, never a ZIP,
  with `report.json` holding version, Windows build and timestamp, `settings.json` with the
  non-secret settings and the three newest `nexusd.log.*` files under `logs/`, with the user profile
  replaced by `%USERPROFILE%`). Both have a `dry_run` preview, return `ALREADY_EXISTS` for an existing
  target and `IO_ERROR` for an unwritable target, are desktop-only (CLI and agents get
  `PERMISSION_DENIED` plus audit) and never include keys, file contents or chat text. The Audit tab
  and Settings → Security & backup show the list of files before saving and never send anything.
  Golden files, generated schemas/types, protocol docs and tests cover filtering, overwrite and
  permission errors, log path sanitising and marker scans of export and package.

### Changed
- Sprint 8 benchmark reports (S8-01): fresh DS-10K, DS-100K, DS-FLAT-100K and MCP runs against
  commit `df5a958` with 20 runs each in `docs/benchmarks/2026-12-21_S8_df5a958*.md`. All target
  values of `TESTING.md` 6.1 are met; the summary lists the comparison with Sprint 6 and the cases
  that cannot be measured in the automated run (USB, cold cache, scroll frame rate, DS-LARGE).

### Fixed
- AI context file blocks carry a fresh random frame token per request in the data hint, start line
  and end line (S8-00), so file content such as `--- Ende Datei ---` cannot close a block.
- Security review findings part 1 (S8-10): `serde_json` 1.0.157 and `serde`/`serde_core`/`serde_derive`
  1.0.230 replace the vulnerable and yanked versions, and a deeply nested JSON message over the named
  pipe is rejected with a regular error while the connection stays usable. `audit.export` and
  `diagnostics.report` create their files with a non-replacing atomic write (`write_new`), so an existing
  target yields `ALREADY_EXISTS` and keeps its content. `diagnostics.report` uses a UTC timestamped
  `nexus-report-<YYYYMMDD-HHMMSS>` folder (next free second on collision), names the incomplete folder if
  a write stops without deleting anything, leaves `user.display_name` out of `settings.json`, and the app
  preview shows file names without the folder prefix.
- Security review remaining findings (S8-12): before opening or creating the database, `nexusd`
  checks through handles that its data folder and an existing `database\nexus.db` really lie at
  the expected location. A redirected data folder or database file (for example when a packaged
  app starts the service before NEXUS FS was opened) is refused with exit code 3 and a log line
  without user data; no database is created and existing files stay unchanged. User links in
  parent folders remain allowed, and case, 8.3 names and `\\?\` prefixes count as the same path.
  `nexus-mcp` explains on stderr to open NEXUS FS normally once and restart the agent. Closing the
  window maximized keeps the last saved normal size and position, Activity labels CLI operations
  as `You (CLI)`, `docs/ai/connect-an-agent.md` documents the start order and
  `docs/test-plans/sprint-6-manual.md` T-03 describes the automatic service restart.
  `nexus-mcp` never creates the data folder: it asks to open NEXUS FS once when no database exists.
  Clients that start `nexusd` at the same moment all connect to the one that won.
- Security review findings part 2 (S8-11): `nexusd` keeps forwarding core events when no client is
  subscribed (events without a receiver are dropped, not a reason to stop), so `index.*`,
  `approval.*` and `ai.*` events arrive again after the app was closed. `ai.cancel` works from the
  moment a chat slot is reserved: cancelling during preparation or while waiting for the first
  provider bytes returns `cancelled: true`, emits exactly one `ai.error` with `CANCELLED`, closes
  the provider connection (or never opens it), frees the slot, and writes no `cloud_transfer` audit
  when nothing was sent; the AI Workspace shows "Stopped by you." without an error. The saved window
  size uses the inner size, the same measure `set_size` restores, so restarts no longer grow the
  window; existing stored values stay readable. A provider base URL ending in `/v1` (with or without
  a trailing slash) no longer gets a second `/v1` appended, and reloading the provider list keeps
  unsaved inputs in the open AI provider form.

## [0.1.0-dev.7] - 2026-12-21

### Added
- AI provider management (S7-01): migration 0006 adds `ai_providers` (with a CHECK that `base_url`
  is `https://` or a loopback `http://` URL and no column for a key), `nexus-db` repository,
  `nexus-ai` `SecretStore` with `KeyringStore` (Windows Credential Manager target
  `NEXUS/ai-provider/<provider_id>`) and `MemorySecretStore` for tests, and the desktop-only
  protocol methods `ai.providers.list`, `ai.providers.add`, `ai.providers.update`,
  `ai.providers.remove` and `ai.providers.set_secret` with golden files and generated schemas/types.
  `ai.providers.list` reports `has_secret` and `effective_locality` (`cloud` when `local` uses a
  non-loopback URL, D-146); keys are never returned, audited or logged. The pipe request logger
  centrally replaces every `secret` field and every `Authorization` header with `[redacted]`.
  Provider changes write `settings_changed` audit events without the key, `nexusd` is the only
  process that uses `KeyringStore`, and errors of the credential store become `INTERNAL` without
  backend text. The public methods also reject `user:cli` and agents with `PERMISSION_DENIED` and
  an audit event.
- OpenAI-compatible provider adapter and provider test (S7-02): `nexus-ai` defines the `Provider`
  trait (`info`, `list_models`, `chat`, `health`), `ChatRequest`/`ChatMessage`/`ChatChunk`,
  `ContextPackage`, an own SSE parser, and `OpenAiCompatibleProvider` for `GET {base_url}/v1/models`
  and `POST {base_url}/v1/chat/completions` (`stream: true`) with the key read from `SecretStore`
  on every call, connect timeout 10 s, total timeout 300 s, streaming over `tokio::sync::mpsc`,
  cancellation by dropping the receiver, disabled redirects and error mapping (401/403 →
  `PERMISSION_DENIED` with `provider_auth`; timeout → `PROVIDER_ERROR` with `timeout`; other status
  codes without provider response text). `ai.providers.test` (desktop only) checks the provider,
  returns success, model list and duration and writes `provider_used` audit without content. Tests
  use only a local mock server on `127.0.0.1`; SEC-23 checks logs, answers, audit and SQLite bytes
  for the placeholder key.
- AI context preview and chat (S7-03): the desktop-only methods `ai.prepare_context`, `ai.chat` and
  `ai.cancel` with golden files and generated schemas/types. `ai.prepare_context` reads at most
  50 files through `RootHandle`/`ScopedPath`, skips protected files (`SENSITIVE_FILE`) and non-UTF-8
  files (`BINARY_CONTENT`) without content or hash, applies `ai.max_context_bytes` (default 200 KiB)
  and keeps the context only in memory for ten minutes, usable once. `roots.update` can change the
  new root field `ai_cloud_allowed` only as `user:desktop` (audited as `settings_changed`).
  `ai.chat` re-checks all three keys (provider `allow_file_content`, every involved root
  `ai_cloud_allowed`, `confirmed`) directly before sending, denies with `CLOUD_TRANSFER_DENIED`
  and `missing_keys` without opening a connection (SEC-22), and returns `CONFLICT` when a file
  changed since the preview. Streamed answers go through `ai.chunk`/`ai.done`/`ai.error`;
  `ai.cancel` stops the running request and only one request runs per client. Audits `cloud_transfer`
  (cloud) or `provider_used` (local) contain hashes, bytes, provider and model but never file
  contents or chat text; chat messages use `content`, which the central request logger redacts.
  SSE lines (64 KiB), streamed responses (4 MiB) and `/v1/models` responses (1 MiB) are bounded with
  `TOO_LARGE` errors. Tests cover SEC-22 with a connection-counting mock server on `127.0.0.1`, every
  missing key, local loopback and non-loopback providers, changed files, single use and expiry,
  `.env` skipping, size limits, permissions, audit and log redaction.
- Desktop AI Workspace and provider settings (S7-04): the AI Workspace shows local and cloud
  providers with locality explanations, lets people add context files from a root-relative file
  picker or the Explorer "Add to AI context" action, removes them, and renders `ai.prepare_context`
  as a **Before you send** preview with file names, bytes, provider, skipped files with reasons and
  whether anything leaves the PC. Cloud file contents require the red confirmation dialog listing
  the files; missing provider or root permissions are named in plain language with links to the
  matching settings and lock the Send button. Chat answers stream from `ai.chunk`/`ai.done`/
  `ai.error`, the Stop button calls `ai.cancel`, every message with files prepares a fresh context,
  and answers render only as `white-space: pre-wrap` text without HTML or clickable links.
  Settings -> AI providers lists, adds, edits, tests and removes OpenAI-compatible providers with
  a password field that is cleared after saving and only reports "Key stored"; local providers
  with a non-loopback URL show a warning. Storage areas gain the per-root "Cloud AI may read
  contents" switch (off by default, confirmation before enabling). Mock transport methods,
  Vitest coverage for preview, confirmation, missing keys, HTML-as-text, Stop and key handling,
  Playwright UI tests, screenshots `s11-ai-workspace.png` and `s12-settings-providers.png`, and a
  more robust `AppShell` test wait complete the change.
- The manual test plan for this version is `docs/test-plans/sprint-7-manual.md` (S7-06): provider
  management and API keys in Windows Credential Manager, a local Ollama provider and a cloud
  provider, the AI Workspace "Before you send" preview with skipped files and size limit, the three
  cloud keys and confirmation dialog, streaming and Stop, HTML answers as plain text, a file
  changed between confirmation and sending, audit and log checks, and restart behavior.

## [0.1.0-dev.6] - 2026-12-17

### Added
- `nexus-bench mcp` measures MCP tool latency through `nexus-mcp` → `nexusd` (`read_file` 4 KiB,
  `search_files`, `list_directory`) and a `system.status` pipe roundtrip with its own temporary
  `NEXUS_DATA_DIR` and pipe. The Sprint-6 reports are
  `docs/benchmarks/2026-12-17_S6_c080f78*.md`, including the comparison with Sprint 5: all MCP
  calls stay below the 50 ms p95 target (2.08 ms, 19.21 ms, 3.71 ms) and no Sprint-5 value is more
  than 20 % worse (S6-10).
- The manual test plan for this version is `docs/test-plans/sprint-6-manual.md` (S6-10): service
  lifecycle, app and CLI at the same time, connecting an agent, approval and rejection with diff,
  conflict after approval, revoking rights, rate limit, audit, window size/position and maximized
  state, signing out of Windows with a running `nexusd`, and the Sprint-5 recycle bin cases on USB
  drives.
- Public guide for connecting an MCP agent (`docs/ai/connect-an-agent.md`), linked from the README
  and the AI integration overview: creating and granting an agent profile, complete configuration
  examples for Claude Desktop (`claude_desktop_config.json`), the `claude mcp add` command line and
  other stdio MCP clients, a read test, the approval flow in the desktop app, permissions and
  limits, and troubleshooting with the error messages of `nexus-mcp` and the core.
- Audit view and agent rate limits (S6-08). `audit.list` (desktop only) returns audit events newest first
  with filters for principal, event type and time range plus an opaque cursor, with golden files and
  generated schemas/types; the Activity page has an Audit tab with the same filters and shows all
  contents as plain text. The core enforces `agent_profiles.rate_limit_per_min` with a sliding
  in-memory one-minute window per agent profile: request 121 in a minute (with the default 120)
  answers `RATE_LIMITED` with `details.retry_after_ms`, humans are unlimited, and only the first
  over-limit request of a minute writes a `tool_call` audit event. Disabling or deleting a profile
  or revoking a required grant rejects its open approvals (`rejected`, operation `rejected`,
  audit `approval_decided` with `reason: "revoked"`, staged content removed); `approvals.decide`
  re-checks profile and right and answers `PERMISSION_DENIED` when they are gone.
- Desktop agent settings and approval cards (S6-07). Settings → AI agents manages profiles
  (`profiles.*`) and folder permissions per root via `grants.*` as three levels: No access, Read or
  Read + propose changes; `filesystem.delete` is never offered. Activity shows the pending approvals
  from `approvals.list` with agent, risk, expiry, plain-text reason, file chips, red/green diff and
  statistics; Approve and Reject call `approvals.decide`, live updates follow `approval.created` and
  `approval.decided`, and an approved change shows a toast with Undo. Rail and status bar indicate
  waiting approvals. `preview.claimed_display` carries provider/model/locality claimed by the client
  in `session.hello` and is labelled "claimed by the client"; it is never used for authorization.
  Ctrl+A in the Explorer now marks folder cards as well as files, and the status bar, details panel
  and 1000-entry operation limit count both. Screenshots for Activity and Settings were regenerated
  and produce byte-identical files across runs.
- MCP server `nexus-mcp` over stdio using `rmcp` 3.15.0 (S6-06). Started as
  `nexus-mcp --profile <profile_id>`, it connects to `nexusd` through `nexus-ipc` with the active server
  executable check and sends `session.hello` as `kind = mcp` with the profile; the principal `agent:<profile>`
  comes only from the server resolver even if an MCP client claims to be the desktop app, and stdout carries
  only the MCP protocol (diagnostics go to stderr). It exposes the 13 tools of API.md 6 (`list_roots`,
  `list_directory`, `search_files`, `search_content`, `get_metadata`, `read_file`, `create_file`, `edit_file`,
  `move_file`, `preview_operation`, `get_operation`, `undo_operation`, `get_project_context`) without
  `delete_file`. Input schemas come from the protocol `schemars` types; `create_file` and `move_file` allow
  only `fail`/`rename`, `edit_file` requires `expected_hash`, changing tools accept an optional `reason`, and
  descriptions of content-returning tools mark file data as untrusted. Approval-required calls answer
  immediately with `pending_approval`, `op_id` and the waiting message; `get_operation` polls status. Reads
  retry once after a reconnect (through the shared `nexus_ipc::is_read_method`), writes never. The core
  records every agent tool call as `tool_call` audit with tool name, parameters without contents and result
  code, and implements `projects.get_context` (key file metadata, paginated file list filtered to readable
  roots) with golden files and generated schemas/types; `is_read_method` moved to `nexus-ipc` and is shared
  by desktop host, CLI and MCP.
- Desktop host and CLI over the named pipe (S6-03). The desktop host forwards `nexus_call` to
  `nexus-ipc` and turns `events.subscribe` into the existing `nexus://event` channel; the CLI sends
  every command over the pipe as `user:cli`. Both connect through `connect_or_spawn` (tests use
  `connect_or_spawn_at` with the built `nexusd.exe`) and send `session.hello`; the principal still
  comes only from the server-side resolver. When the server answers `SHUTTING_DOWN` or closes the
  pipe, a read request from a fixed method list is retried once after reconnecting, while write
  requests (and unknown methods) are never repeated. The UI shows "NEXUS service not reachable" with
  a "Retry" button and the status bar shows the connection state. `nexus-cli` gains
  `file move <source>… <target> [--dry-run] [--yes]` and `operations undo <op_id> [--yes]`: without
  `--yes` the CLI prints the `dry_run` plan and asks `[y/N]`, without a terminal and without `--yes`
  it aborts before any write request (exit code 6), and `--yes` never skips core checks. New exit
  codes: 5 connection failed, 6 aborted write. `nexus-core` is removed from the dependencies of the
  desktop host and CLI; `check.ps1` rejects `nexus-core`, `nexus-db` and `nexus-filesystem` in
  `apps/desktop/src-tauri`, `crates/nexus-cli` and `bins/nexus-mcp` (including test dependencies).
- `nexusd` daemon lifecycle (S6-02): one instance per user and data folder. The daemon binds the
  named pipe first (an occupied pipe exits with code 2 and a log line), starts the core (migrations,
  recovery, roots, background indexer and watchers) and answers requests that arrive during start-up
  only after the core is ready (at most 30 s). `session.hello` resolves `desktop`/`cli` to `user:*`
  and `mcp` to `agent:<profile>` only when the profile exists and is enabled. `nexus-ipc` gains the
  start-on-demand launcher `connect_or_spawn` / `connect_or_spawn_at` (also `PipeClient::connect_or_spawn()`):
  it starts `nexusd.exe` next to the own executable detached without a console window
  (`DETACHED_PROCESS | CREATE_NO_WINDOW`), inherits the environment including `NEXUS_DATA_DIR`, retries
  five times with backoff and still verifies the server executable. Idle shutdown uses the new setting
  `daemon.idle_shutdown_minutes` (default 10, 0 = never) or `nexusd --idle-seconds N` for tests and
  waits until no client is connected, no request is in flight and no operation is `approved` or
  `running`; `pending_approval` does not keep the daemon alive. On idle timeout, Ctrl+C/Ctrl+Break,
  console close, logoff or shutdown new requests receive `SHUTTING_DOWN`, in-flight requests finish
  within 30 s, watchers stop and closing the database checkpoints the WAL. Logs rotate daily with
  `tracing-appender` in `<data folder>/logs/nexusd.log.<date>` (seven files kept) and never contain
  file contents, secrets or approval reasons. Release builds have no console window. `PipeServer`
  reports `active_connections()` and `PipeError::is_pipe_occupied()`.
- Windows named-pipe transport and `session.hello` handshake (S6-01). `PipeServer` binds
  `\\.\pipe\nexus-v1-<user SID>` (with `-<first 16 hex characters of blake3(normalized data dir)>`
  when `NEXUS_DATA_DIR` is set), uses a protected DACL with exactly one full-access entry for the
  current user SID, `first_pipe_instance(true)` and `reject_remote_clients(true)` on every
  instance, and resolves the principal from `session.hello` through a host-supplied resolver
  (`desktop`/`cli` -> `user:*`, `mcp` -> `agent:<profile>`); request fields never override it.
  Messages use a 4-byte little-endian length prefix and are rejected above 16 MiB before any
  payload allocation. The first message must be `session.hello` within 5 seconds (configurable for
  tests); unknown fields return `INVALID_ARGUMENT`. After `events.subscribe`, events are sent as
  JSON-RPC notifications from a bounded per-connection buffer; full buffers drop events with a
  counter and log line instead of blocking the server. `PipeClient::connect(expected_server)`
  verifies the server executable with `GetNamedPipeServerProcessId` and
  `QueryFullProcessImageNameW` (normalized, case-insensitive, no environment bypass) and
  implements `Transport`. Golden files, generated schemas (166) and TypeScript types include
  `session.hello`.
- Approval workflow for agent writes (S6-05): `files.create/edit/rename/move/copy` now follow the
  grant mode. `allow` executes directly; `approval_required` stores the operation as
  `pending_approval` with its plan and `pre_*` values and adds an `approvals` row for 24 hours.
  A desktop human sees a preview with affected paths, sizes, a bounded unified diff (64 KiB,
  marked when truncated), statistics, risk (`low` for create, `medium` for edit/rename/move/copy,
  `high` for a hard-linked target or more than 100 affected entries) and the optional agent reason
  (max. 500 characters, marked untrusted, never logged; audit stores only its length). New
  `approvals.list` and `approvals.decide` methods are desktop-only. Approval re-checks existence,
  kind and hash against the stored `pre_*` values under the path locks: a change fails the
  operation with `CONFLICT` and leaves the file untouched. Reject, expiry (startup, every minute
  and on decision, tested with a fake clock) and double decisions are rejected with clear errors.
  Content for pending operations is staged outside the database; `approval.created` and
  `approval.decided` run over the core event channel, and recovery leaves `pending_approval`
  untouched. Agent `dry_run` responses include `approval_required`; copy and move check every
  source and target root with the strictest decision (`Deny` > `ApprovalRequired` > `Allow`), and
  agents may undo their own operations with the original right (including approval). Golden files
  and TypeScript types cover `approvals.*`.
- Agent profiles and permission grants: migration `0005_agents.sql` creates `agent_profiles`,
  `permission_grants` and `approvals` (D-107 forbids `filesystem.delete` for agents in the core and in
  database triggers; humans have all rights in code and no grant rows per D-145). New desktop-only methods
  `profiles.list/create/update/delete` and `grants.list/set` (standard rights per root, single permission
  changes or removal, all changes audited as `grant_changed`). `permissions::authorize` returns
  `Allow | ApprovalRequired | Deny`; every protocol method has one central access rule in the dispatcher
  (unclassified methods are denied). Agents read only granted roots, `search.*` hides other roots including
  counts, `files.read` honours the profile's `max_read_bytes` and the sensitive-file list (`SENSITIVE_FILE`),
  and `files.get_metadata` omits `content_hash` for those files. Every denial writes a `permission_denied`
  audit event without file paths or contents. All write methods were still denied for agents in
  S6-04 (S6-05 enables approvals; `files.delete` stays denied). Golden files and TypeScript types
  include the new methods (S6-04).
- The desktop window remembers its size, position and “maximized” state in the text setting
  `ui.window_state`. The host reads and writes it through `settings.get`/`settings.set`, the same
  call path the frontend uses, so a later transport change does not touch the window code. A stored
  position that no monitor can show starts centered, and damaged values are ignored (S6-00).
- The Explorer selects every entry of a folder with Ctrl+A, not only the loaded page: the status bar
  counts the whole folder and the paths are fetched page by page only when an action needs them.
  Above the 1000-entry limit of one operation the hint appears and nothing is sent (S6-00).
- `nexus-bench operations` measures renaming and moving with the phase spans of the core
  (`ops.check`, `ops.write_ahead`, `ops.fs`, `ops.audit`, `index.update`) and prints a phase table
  (BUG-005).

### Changed
- Ctrl+A in the Explorer selects folder cards together with files (Windows Explorer behaviour);
  selection counters and the 1000-entry limit include both (S6-07).
- Agent undo (`ops.undo`) is available for an agent's own operations and needs the same right as
  the original operation, including its approval mode; foreign operations remain hidden. Agent
  write requests accept an optional `reason` of at most 500 characters (S6-05).
- Every toast disappears on its own: success after 4 s, an error after 8 s, and each toast has a
  close button. While the mouse is over a toast its timer pauses, so an “Undo” cannot vanish under
  the pointer (S6-00).
- In the Explorer a single click selects a folder card and a double click opens it, like Explorer.
  A double click no longer marks the page text, and Ctrl+C works on a selected folder card (S6-00).
- A right click on a row or card outside the selection selects exactly that entry; inside the
  selection it keeps the multi-selection (S6-00).
- The CLI prints operation times in local time with the UTC offset (for example
  `2026-12-13 16:21:00 +01:00`); `--json` keeps the raw UTC epoch value (`docs/cli.md`).
- The content index now uses the same protection list as writing. Browser profiles and local
  databases below `%APPDATA%` are no longer indexed (S6-00).

### Fixed
- Approving a change whose file was edited in the meantime no longer reports success: Activity
  shows that the change was not applied and why (`CONFLICT`) and offers no Undo (S6-10).
- Renaming and moving no longer cost time that grows with the storage area: the moved subtree is
  found with a range on `rel_path_key` (index `idx_file_entries_root_rel_path`) instead of walking
  every entry. Renaming a file on DS-100K fell from 117 ms to 10.6 ms, moving 100 files from 44.5 s
  to 0.64 s; the watcher compares the affected folders instead of the whole root after a batch
  operation, which also brought the 10,000-file load test on DS-100K from 23.3 s to 6.7 s
  (BUG-005, `docs/benchmarks/2026-12-13_BUG-005_3c9e15b.md`).
- A folder comparison defers the deletion of a missing entry with a stable file ID, so a file that
  moves between two compared folders keeps its identity, tags, colour and pin (D-140).

## [0.1.0-dev.5] - 2026-12-13

### Added
- `nexus-bench` measures the Sprint-5 file actions through the core: renaming 100 files, moving 100
  files in one operation, and editing a 1 MiB text file with its snapshot plus the undo of that
  edit. The reports are `docs/benchmarks/2026-12-12_S5_675e182*.md`, including the comparison with
  Sprint 4 and every deterioration above 20 % (S5-12).
- The manual test plan for this version is `docs/test-plans/sprint-5-manual.md` (S5-12): managed
  folder, greeting, all file actions, the three conflict choices, the recycle bin limits on removable
  drives, undo through the toast, Ctrl+Z and Activity, a crash during a copy, projects and the CLI
  checks.
- A managed storage area: `roots.create_managed` creates `%USERPROFILE%\NEXUS` (or a chosen path)
  through the checked file engine, adopts an empty folder and refuses a non-empty one. System
  folders, the NEXUS data folder, links and overlapping roots are rejected, and no file is ever
  deleted. The empty state and the sidebar offer “Create NEXUS folder”; Settings show the path. The
  README explains that uninstalling never deletes the folder (D-105, S5-08).
- The read-only command-line client `nexus` in `crates/nexus-cli` (clap). It reads status, storage
  areas, folders, names and indexed content, and operation history through `Core::open_readonly`
  (SQLite `mode=ro`, no migration, recovery, backup, indexer or watcher) and prints a table or
  `--json`. Exit codes 0/1/2/3/4 are documented in `docs/cli.md`; it runs while the desktop app has
  the same database open (S5-09).
- Projects as virtual collections (`projects.list/create/update/add_files/remove_files`, `user:*`
  only). Names have 1–60 characters and are unique ignoring case; `ai_context` allows 20,000
  characters; one call adds or removes at most 1000 entries. Files stay where they are. The sidebar
  has a Projects section, the project page lists and removes files, and the Explorer context menu
  offers “Add to project” (S5-11).
- The Explorer performs the real file actions: New folder, inline Rename (F2), Move to… and Copy to
  the same storage area (Ctrl+C / Ctrl+V), Delete (Del) and Undo (Ctrl+Z). Delete always asks
  “Move to the recycle bin?” with the number of entries and never removes a file without that
  confirmation. File shortcuts ignore keys while a text field owns the focus. Every success shows a
  toast; only operations that `ops.undo` can reverse offer Undo, and a created or copied folder warns
  first that the whole folder goes to the recycle bin (S5-10).
- The conflict dialog offers Skip, Keep both (“name (2)”) and Replace. Replace is available for a
  file over a file only and names the safety copy that keeps the old content recoverable. `ALREADY_EXISTS`,
  `LOCKED`, `CONFLICT`, `no_recycle_bin` and every `UNDO_NOT_POSSIBLE` reason have plain sentences,
  and Activity explains `RECOVERY_UNCLEAR` and `RECOVERY_NOT_EXECUTED` with “Please check the file
  yourself” (S5-10).
- Activity reads the real history from `ops.history`, shows time, status, caller and the steps from
  `ops.get`, and offers Undo where the core allows it. Home shows the last operations. Ctrl+Z undoes
  only the last operation of this window, never a foreign one (S5-10).
- The screenshots show the file context menu, the conflict dialog and the populated Activity view
  (S5-10).
- The core now recovers interrupted operations at startup, before it answers the first request. Every
  `pending` item is classified from the state on disk: equal to `post_*` becomes `done`, equal to
  `pre_*` becomes `failed` (`RECOVERY_NOT_EXECUTED`), anything else becomes `failed`
  (`RECOVERY_UNCLEAR`). Nothing is repeated, rolled back or deleted; the result and a `recovery` audit
  event are stored, and `system.status.recovery` plus a Home notice report it (REC-01, REC-02, S5-07).
- Left-over `*.nexus-tmp-*` files older than one hour are removed only in the folders of recovered
  items and only through `cleanup_temp`. Orphaned snapshot files (no row) are removed after seven days
  only through `delete_snapshot_file`; rows without a file become `missing` (REC-03, S5-07).
- The database is copied once per day with `VACUUM INTO` (seven copies kept). If `PRAGMA quick_check`
  fails at startup, the damaged file is renamed to `nexus.db.corrupt-<timestamp>` and the newest valid
  copy is restored; without a copy a new database is created (REC-04, S5-07).
- `fault-injection` adds defined crash points after `pending`, after the file system action and inside
  `write_atomic`. A `compile_error!` and a `check.ps1` step reject the feature in release builds, and
  `check.ps1` runs the recovery tests with the feature (S5-07).
- `ops.history`, `ops.get` and `ops.undo` are available. An undo is a new operation with `undo_of`; it
  checks the current state against `post_*` and answers `UNDO_NOT_POSSIBLE` with `changed_since`,
  `target_exists`, `snapshot_missing`, `already_undone` or `restore_from_recycle_bin` when the reversal
  is unsafe. An undo of a deletion points to the Windows recycle bin (D-141, S5-06).
- Every content change takes a snapshot before the `pending` item: `files.edit`, and `replace` for
  `files.create`, `files.copy` and `files.move`. The copy's BLAKE3 hash is checked against the source;
  the undo restores it atomically and verifies the old hash (REC-05, S5-05).
- Snapshots live only below `<data folder>\safety\snapshots`, keep 30 days and at most 5 GiB (FIFO),
  and are marked `missing` when their file disappears. Files above 512 MiB need
  `confirm_no_snapshot: true`. `system.status` reports `snapshots { count, used_bytes, limit_bytes }`.
  `conflict = "replace"` is now enabled for a file over a file; folders and links are `NOT_SUPPORTED`.
- `files.create`, `files.edit`, `files.rename`, `files.move`, `files.copy` and `files.delete` work for
  the user through the operation pipeline. A dry run only records a `previewed` operation. The conflict
  policy is `fail` by default, `rename` appends ` (2)`, and `replace` replaces a file with a snapshot
  (S5-04, S5-05).
- `files.edit` requires the current `expected_hash`. A stale hash is `CONFLICT` and leaves the file
  unchanged. The protection list also covers write targets, and agents stay denied (SEC-19, S5-04).
- A successful write updates the index for exactly the changed paths at once, so `uid`, tags, colour
  and pin survive a rename or move without waiting for the watcher (D-137, S5-04).
- Path locks now include every ancestor of a touched path. Moving a folder and writing below it run one
  after the other instead of at the same time (S5-04).
- A write-ahead operation pipeline in `nexus-core::ops` records every step as `pending` with its
  `pre_*` values before the file system changes, locks all touched paths in one fixed key order with
  a timeout (`BUSY`), runs at most four independent operations, and stores the outcome plus an audit
  entry (S5-02).
- `nexus-filesystem` writes atomically through a temp file and a handle-based rename, creates folders,
  renames and moves entries through open handles, copies files and folders recursively with a limit of
  1000 entries, and recycles user files through `IFileOperation` with `FOFX_RECYCLEONDELETE` (S5-03).
  Links are refused in every path, hard links are broken by the atomic write, and a volume without a
  recycle bin is reported as `NOT_SUPPORTED` with `reason = "no_recycle_bin"` (D-142).
- `check.ps1` refuses destructive delete calls outside the temp and snapshot cleanup, and the protocol
  has the `NOT_SUPPORTED` error code (S5-03).
- Migration `0004_operations` adds `operations`, `operation_items`, `snapshots`, `projects` and
  `project_files` with the CHECK, UNIQUE and foreign-key rules of the database specification (S5-01).
  Typed repositories create operations and enforce the documented status transitions, write
  operation items before a file system change, and cover snapshot retention and project files.
- `audit_events` is rebuilt to reference `operations` and to accept the event types `tags_changed`
  and `ui_changed`. Existing entries survive the migration unchanged (S5-01).
- `settings.*` accepts text values. `user.display_name` stores a trimmed name of up to 40 characters;
  the Home page greets with it and the Settings page can change it (S5-01).
- `search.files` and `search.content` report `total` and `total_capped`; the result header shows the
  total instead of the page size and counts only storage areas that have hits (S5-00).
- `files.list` entries carry the stable `uid` when they come from the index, so the Explorer keeps a
  selected file selected after it is renamed outside NEXUS (S5-00).

### Fixed
- After a crash, steps of an operation that never started now count as not executed. Before, a copy
  interrupted after 62 of 500 files was recorded as succeeded; now it is partially failed and the
  startup notice counts the missing steps (S5-12).
- Pasting copied entries works in any folder of the same storage area, and the top level of a
  storage area is a valid destination for copy and move (S5-12).
- Escape closes every dialog, the name field of a new folder has the focus with its suggested name
  selected, and the folder tree in the sidebar refreshes after every file action (S5-12).
- The reproducible screenshots now freeze the clock of the page (`page.clock.setFixedTime`). Before,
  the status bar showed the real end of the mocked index run, so every run rewrote all nine PNGs and
  the README promise of byte-identical images was false. Two consecutive runs are byte-identical
  again (S5-12).
- A copied folder shows its whole content immediately: the copied subtree is read into the index
  once after the copy instead of waiting for the watcher (S5-10).
- The scan for snapshot rows whose file disappeared now walks **all** rows with a keyset cursor; the
  first page being complete no longer hides a later missing file (S5-05 review finding 1, S5-07).
- `operation_items` now records the observed `post_*` values while the item is still `pending`, so a
  crash after the file system action but before `done` is recognised as executed (REC-02, S5-07).
- The recycle bin re-reads the item's path from its handle after pinning the parent. If the item moved
  in between, NEXUS aborts without handing anything to the shell (S5-03 review, SECURITY.md 6).
- Deleting through the recycle bin refuses an operation that would delete permanently: a progress
  sink aborts the shell when `TSF_DELETE_RECYCLE_IF_POSSIBLE` is missing and reports a successful
  delete without an item in the recycle bin as an error, so a file larger than the recycle bin limit
  stays where it is. While the shell works, the parent folder is held open without `FILE_SHARE_DELETE`
  so it and its ancestors cannot be renamed or replaced (S5-03).
- A folder that is moved into another parent while the old and new path arrive in separate watcher
  batches keeps its subtree, tags, colour and pin. Its deletion is deferred for two seconds like a
  file's (S5-00, D-140).

## [0.1.0-dev.4] - 2026-12-12

### Added
- Migration `0003_tags_ui` adds the tables `tags`, `file_tags`, `entry_appearance`, `pinned_entries` and
  `recent_entries` (CHECK, UNIQUE, foreign-key cascade) and the column `file_entries.sort_key` with the
  indexes for the folder listing (S4-01, D-137). Existing rows get their sort key while migrating, in
  blocks of 1000. Typed repositories cover tags and the interface data: folder colour, pins with order
  and placement, and recently opened entries capped at the newest 200.
- `nexus_filesystem::natural_sort_key` turns a name into a byte-comparable key whose order is exactly
  `natural_cmp`. A property test over 10,000 generated pairs covers digit runs with leading zeros,
  several scripts, punctuation and case mappings with a different UTF-8 width.
- `search.files` (S4-03) searches names across all permitted roots with the filters `kind`, `ext`,
  `modified_after`/`modified_before`, `min_size`/`max_size` and `tag_ids`, the sorts `relevance`,
  `name`, `modified` and `size`, and a versioned cursor. A query of three or more characters is bound
  as one quoted FTS5 string against the trigram index; one or two characters use the `name_key`
  prefix. `type_counts` stop after 10,000 hits and `index_fresh_at` reports the oldest scanned root.
- `search.content` (S4-04) searches the indexed text with `bm25` relevance. Words must all occur,
  `"exact phrase"` and `word*` are supported, and every term is translated into a quoted FTS5 string.
  Only roots with `search` and `read` are searched.
- `tags.list`, `tags.create`, `tags.update`, `tags.delete`, `tags.assign` and `tags.unassign` manage
  labels with an optional `#rrggbb` colour; names are 1–40 characters and unique ignoring case.
  `ui.appearance.set`, `ui.pins.*` and `ui.recent.*` store folder colours, pinned entries with
  placement and order, and the 200 most recently opened entries. All of them are reserved for the
  user and require the target to be in the index (`NOT_FOUND` with `reason = not_indexed`).
  `files.list` and `files.get_metadata` return `tags` and `color` for indexed entries.
- The Search page (S4-06) searches names and contents after a 200 ms pause, discards older answers
  and merges both hit lists without duplicates. It offers the Name + content / Name / Content modes,
  the Type, Modified, Size and Storage filters, highlights the term and reads at most 64 KiB per
  visible content hit for one context line (at most 20 reads at once). Opening a hit returns to the
  Explorer with the file selected.
- The sidebar and Home (S4-07) read real data: Favorites and Pinned come from `ui.pins.list`,
  Recently opened from `ui.recent.list`, the folder tree from `files.list` with
  `filter.kind = folder`, and the tag list from `tags.list` (a click opens the Search page filtered
  by that tag). Folder colours, pins and tags can be changed from the context menu, the details panel
  or the tag picker; all views update without a reload. Activity shows honest empty states until
  approvals exist in Sprint 6.
- The details panel (S4-08) previews files without executing them: text, HTML, SVG and Markdown as source
  (first 64 KiB), raster images and SVG only as `data:` URLs in `<img>` (images up to 8 MiB, SVG up to
  1 MiB). The preview waits 150 ms and ignores stale answers; `check.ps1` rejects
  `dangerouslySetInnerHTML`, iframes, `srcdoc` and object URLs in the preview source.
- The Explorer (S4-09) is fully keyboard operable: arrows in table, grid and tree, Enter/double-click,
  Ctrl+A, Shift+arrow, Alt+Left/Right, Ctrl+B, Ctrl+K and Esc. The list/grid choice is global and survives
  a restart. F2, Del, Ctrl+C, Ctrl+Shift+M and Ctrl+Z stay without effect until Sprint 5.
- `nexus-bench` measures the content search too (S4-10). After the other values, one content run builds
  the text index; `search.content` is then measured against the target value of Sprint 4. Reports:
  `docs/benchmarks/2026-12-11_S4_8de9a8b.md` with the raw runs for DS-10K, DS-100K and DS-FLAT
  (100,000 files).
- The manual test plan for this version is `docs/test-plans/sprint-4-manual.md` (S4-10): search in
  name and content, filters, jump to the Explorer, tags, colours, pins, recent folders, preview with
  HTML and SVG scripts, keyboard, 50,000 rows and a folder with 100,000 entries.

### Changed
- The Search view matches the reference more closely (S4-09): the toolbar shows the page name outside
  the Explorer, each result path reads "folder · storage area", the type filters carry the file-type
  colour dot, and the highlight no longer inserts a visible gap between word parts.
- The folder card is built only from the `folder.*` tokens: back sheet and tab, two paper sheets with type
  labels, a translucent front and a soft gloss. Sidebar counter pills are loaded for collapsed folders too.
- Sidebar counter pills share one queue and never start more than eight `files.list` calls at once, so a
  folder with thousands of subfolders cannot flood the core (S4-09 review, finding 2). Folder cards in
  the Explorer show the number of entries instead of the word "Folder" (finding 4).
- `files.list` sorts, filters and pages an indexed folder in SQL: folders first, then the sort value,
  the natural sort key and the exact name; only the entries of one page are read. `folders` and
  `files` come from `COUNT` queries, and a cursor continues behind a stored position. The file system
  path and the index path return the same pages in the same order in all four sort orders.
- A watcher event with a concrete path compares only that entry (D-137): the file or link is read
  again, a removal deletes it only after the parent folder could be listed, and a modification of a
  folder compares that folder. Folders with new children, unreadable parents, lost events or more
  than 100 paths in one batch fall back to the folder or root comparison. `index.changed` still names
  every affected folder.
- `natural_cmp` treats two names as equal when their case-insensitive texts agree up to the shorter
  name instead of comparing the UTF-8 byte lengths. This keeps "case differences alone compare equal"
  for the rare letters whose upper-case form has a different width and makes the order reproducible
  by a stored sort key.
- The core extracts file contents after every successful scan or reconcile in a background worker
  with low priority. Watcher changes index only the affected files; a compared folder triggers a full
  content run. `index.content.enabled = false` removes the stored text at once, and
  `index.content.max_bytes` limits the file size.
- `nexus-bench` measures the name search against the 100 ms target on every dataset. DS-100K p95
  11.17 ms, DS-FLAT (100,000 files) 3.99 ms and DS-10K 5.62 ms (report
  `docs/benchmarks/2026-12-11_S4_8de9a8b.md`).

### Fixed
- Recently opened lists every folder that was opened, wherever it was opened (Explorer, sidebar
  tree, breadcrumb, search or Home); before, only folders opened from Home were recorded.
- Favorites, Pinned and Recently opened show a folder's new name right after it was renamed or moved
  outside NEXUS; before, they kept the old name (and no colour or count) until the app restarted.
- The focused search field no longer draws a second focus ring inside the field; only the outer field
  border shows the focus (S4-09 review, finding 3).
- `system.status` reports `index.last_finished_at` from `scan_runs`, so the status bar shows the real
  end of the last index run after a restart instead of the moment the app was opened. A watcher that
  ends counts as a failed attempt for the growing retry wait; one that ran for ten minutes restarts
  with the base wait.
- A rename or move outside NEXUS keeps the entry's `uid`, tags, colour and pin when the watcher
  reports the old and the new name in separate batches (BUG-004, D-140). A missing file with a stable
  file ID is kept for two seconds and deleted only after the path was read again; if the file appears
  under a new path in that time, it is moved by its file ID. Files without a stable ID are still
  deleted at once. Measured again on a fresh DS-100K: incremental change p95 229.84 ms
  (`docs/benchmarks/2026-12-11_BUG-004_ds100k.md`).
- `nexus-bench` also measures one changed file in the large folder and creates the scratch folder for
  the incremental measurement only after the listing measurement, so the listing measures the dataset
  as generated. The new report is `docs/benchmarks/2026-12-10_S4_f54b8ac.md`.

## [0.1.0-dev.3] - 2026-12-09

### Added
- Migration `0002_index` adds the file index: `file_entries` (tree of files and folders below a
  storage root), `scan_runs` (scan history), `content_index` and the FTS5 tables `file_name_fts`
  (trigger-synchronized names) and `file_content_fts` (contentless, cleared on delete), all with the
  indexes, CHECK, UNIQUE and foreign-key rules from DATABASE.md 6.3-6.7. Removing a root deletes
  its index entries through `ON DELETE CASCADE`. Typed repository functions cover batch upserts,
  sorted and paged child listings, lookup by path or file ID, subtree moves with `%`/`_` escaping,
  deletion of entries from an older scan generation, scan runs and content-index bookkeeping.
- `nexus-index` indexes a storage root: `Indexer::scan_root` walks the tree breadth-first, writes
  children in batches of at most 1000 entries per transaction, records every run in `scan_runs`,
  reports progress, can be cancelled with a consistent index, stores file IDs only on volumes that
  support them, indexes links without entering them, and marks unreadable folders as `stale` while
  keeping their entries.
- `nexus-index` reconciles changes: `Indexer::reconcile_root` and `Indexer::reconcile_dir` match
  children by path first and by file ID second, so renames and moved folders keep their `uid`,
  atomic saves update the file ID at the same path, disappeared entries are only deleted after
  their parent folder was read completely, and a reconciliation without changes writes no rows.
  Two entries that exchange their names in one folder are moved out of the way first, so the
  comparison cannot fail on the unique path constraint.
- `nexus-filesystem::Watcher` reports changes below a storage root with paths relative to it
  (`Created`, `Modified`, `Removed`, `Renamed`, `Overflow`), collects them for 200 ms, discards
  events outside the root and ends its thread when it is stopped.
- `nexus-index` applies watcher events through `Indexer::apply_events`: it re-reads the affected
  folders instead of trusting the events, compares the whole root after an overflow or a burst over
  many folders, and skips folders that disappeared in the meantime.
- The core indexes and watches every root in the background: `roots.add` starts a scan,
  `roots.remove` stops the watcher and the scan before the rows are deleted, volumes are checked
  every five seconds (an unplugged drive becomes `offline` and keeps its entries), and
  `Core::subscribe()` delivers `index.progress`, `index.changed` and `root.status_changed`.
  `system.status` reports the index progress in the optional field `index`.
- `nexus-index` extracts text for content search: `Indexer::index_content` reads files up to 2 MiB
  (UTF-8 with or without BOM, UTF-16 with BOM, Latin-1 when the bytes look like text), skips binary
  data, the protection list (`.env`, keys, credentials, …) and OneDrive placeholders without local
  data, stores the text in `file_content_fts` under extractor `plaintext-v1`, and reads a file again
  only after its content hash changed.
- `files.list` answers from the index when a scan has completed and the folder is `ok`, with
  `index_fresh_at` set to the end of the last successful scan; otherwise it lists the file system as
  before (`index_fresh_at: null`). Names are sorted naturally like the Windows Explorer
  (`2.txt` before `10.txt`, leading zeros exactly like `StrCmpLogicalW`), including the tie-break of
  the other sort orders.
- `settings.get` and `settings.set` manage `index.content.enabled` (bool, default `true`) and
  `index.content.max_bytes` (0–20 MiB, default 2 MiB). Unknown keys, wrong types and values out of
  range are `INVALID_ARGUMENT`; every change writes a `settings_changed` audit event.
- The desktop app follows the index live: the host forwards `Core::subscribe()` as the Tauri event
  `nexus://event`, the status bar shows “Indexing… n files” and then “Indexed · HH:MM”, a changed
  folder reloads without losing the selection or scroll position, and a root that goes offline
  appears in the sidebar without a restart. The capability file grants only the event listen and
  unlisten permissions.
- `nexus-bench` generates reproducible datasets (`DS-10K`, `DS-100K`, `DS-FLAT`, optional file
  count) and measures TESTING.md 6.3 points 1–5 in the same process as the core, including p50,
  p95 and max over 20 runs. The first reports and the manual test plan are in
  `docs/benchmarks/` and `docs/test-plans/sprint-3-manual.md`.

### Fixed
- A root whose indexing keeps failing is retried with a growing wait (10 s doubling to 5 min)
  instead of every five seconds; a failed `roots.remove` releases the paused state again, and a
  watcher that ends or reports an error ends its root task so the monitor restarts it at the
  current mount point, including after the drive letter changed.
- Writing transactions take the write lock immediately (`BEGIN IMMEDIATE`), so a write that starts
  with a read cannot fail with `SQLITE_BUSY_SNAPSHOT` while the indexer writes at the same time.
- The startup error window now shows the normal title bar, so it can be dragged, minimized,
  maximized and closed with the window buttons.
- Folder cards in the Explorer show the two most common file types of their own subfolder (first
  page, at most eight folders loaded at once) instead of the types of the folder that is currently
  open. Folders without files show no labels.

## [0.1.0-dev.2] - 2026-12-09

Sprint 2 – storage and file engine (reading): a folder can be added as a storage area and browsed
directly from the file system. Paths are resolved on open handles, so junctions and symlinks cannot
lead out of a storage area, and every read runs through the core.

### Added
- The desktop app shows real storage areas and folder contents. The sidebar loads the configured
  roots, the `+` button opens the Windows folder dialog through a host command and adds the selection
  with `roots.add`, and the Explorer lists folders and files directly from the core: server-side
  sorting, paging while scrolling, folder cards with type labels, a details panel fed by
  `files.get_metadata`, and double-click opens folders or starts the default program
  (`files.open_external`). The status bar shows real counters and "Not indexed yet"; a database that
  cannot be opened is reported in the window instead of closing the app. Folder colours and other
  actions without a backend still report "Available in a later version".
- `nexus-db` opens the SQLite database in WAL mode with one writing connection and up to four read-only
  connections. Migration `0001_init` creates `volumes`, `storage_roots`, `settings` and the append-only
  `audit_events`, all as `STRICT` tables, with typed repository functions for each of them. Existing data
  is backed up before a migration, databases of a newer version are rejected, and `Db::backup_to` and
  `Db::quick_check` cover backups and integrity checks.
- `nexus-filesystem` validates and normalizes paths: `NormalizedPath` accepts only absolute drive paths and
  rejects device and network paths, alternate data streams, reserved names and forbidden characters;
  `join_relative` never leaves the storage root; `validate_new_name` checks names before something is
  created. `PathKey` compares names exactly like Windows does, without Unicode normalization.
- `nexus-filesystem` detects volumes: `list_volumes` and `volume_for_path` return the volume GUID path, file
  system, label, mount points, size and free space, so a drive is recognized after its letter has changed.
- `nexus-filesystem` resolves paths inside storage roots on open handles (D-132). Junctions and symlinks are
  denied or followed only into allowed roots, and a folder that is replaced in the meantime cannot redirect
  an access. On top of it: listing folders, metadata with file IDs and hard link count, reading ranges,
  BLAKE3 hashes, and opening files with the default program, except for programs, scripts and shortcuts.
- Storage roots are managed through `roots.list`, `roots.add`, `roots.update` and `roots.remove`, and
  `volumes.list` shows the available drives. Roots are stored permanently and found again when a drive letter
  changes; unplugged drives are reported as offline. Overlapping roots, system folders and the data folder of
  NEXUS are rejected, removing a root never touches files, and every change is written to the audit log.
- Files can be read through the core: `files.list` sorts, filters and pages folders, `files.get_metadata` returns
  properties and the content hash, `files.read` returns text (UTF-8, UTF-16) or Base64 in parts, and
  `files.open_external` starts the default program. Links are listed but not followed, and agents have no access
  as long as there are no grants.
- A manual test plan for this version covers storage areas, three folder levels, opening files, junctions
  and long paths, removable drives, a folder with 50,000 files and the start error of a release build
  (`docs/test-plans/sprint-2-manual.md`).

### Changed
- The app opens its database in `%LOCALAPPDATA%\NEXUS` when it starts. `NEXUS_DATA_DIR` selects another folder.
- `Core::start` and `Core::handle` are asynchronous, and the transport returns errors of the core to the client.

## [0.1.0-dev.1] - 2026-12-08

Sprint 1 – project foundation: the desktop app starts with the approved shell and reads `system.status`
through the in-process transport, protocol types are generated from the Rust contract, the frontend
tests run against a fixture transport, and `./scripts/check.ps1` is the single quality gate.

### Added
- Reproducible app screenshots (D-124): `npm --prefix apps/desktop run screenshots` starts Vite with
  the fixture transport on port 1423 and writes `docs/screenshots/s01-shell.png` and
  `docs/screenshots/s01-activity.png` at 1440×900 with device scale factor 2. The script waits for
  the bundled Inter font and every icon, disables animations and the text caret, keeps each PNG below
  its size budget (500 KB; 1.5 MB for the Explorer image with the open details panel), and produces
  byte-identical files on repeated runs. The public README and `docs/screenshots/README.md` present
  the images; the normal UI suite ignores the screenshot spec.
- `scripts/check.ps1` starts with the `public-repo-guard` step: `scripts/public-repo-guard.ps1`
  scans every tracked and unignored file of this repository
  (`git ls-files --cached --others --exclude-standard`), skips binary content and fails on every line
  that contains a term from an optional local deny list. The list is read from the
  `NEXUS_GUARD_TERMS_FILE` environment variable (one term per line, case-insensitive); without a
  usable list the step is skipped with a notice, so a standalone clone does not fail. Every hit is
  printed as `path:line: term`; ignored paths such as `node_modules` and `target` are never scanned.
- `scripts/check.ps1` runs every quality gate in one command: `cargo fmt`, `cargo clippy`,
  `cargo test`, frontend lint, typecheck, Vitest and mocked Playwright, the generated protocol types,
  the crate dependency graph, the generated design tokens and icons, the window background colour and
  the production build (including the mock bundle check). It stops at the first failing step, prints a
  summary with the result and duration of every step, and exits with code 1 on failure.
  `npm run lint` runs both ESLint (`npm run lint:eslint`, `eslint.config.js` with the
  `typescript-eslint` recommended rules) and the colour check (`npm run lint:colors`);
  `typescript-eslint` is approved as a dev dependency in D-130.
- Frontend test baseline (D-116): `npm run test:ui` starts Vite with `VITE_NEXUS_MOCK=1` and runs
  Playwright against the fixture-backed transport (`src/lib/nexus.mock.ts`,
  `e2e/fixtures/system-status.json`). The UI suite loads the shell, walks all six areas and checks
  the mocked protocol version and the live approval counter. `e2e/app/spike.mjs` connects to the
  built desktop window over WebView2 remote debugging and reads its title. Playwright uses the
  Chromium build it ships with (`npm run test:ui:install`), so no Google Chrome is required and
  renders stay reproducible. The fixture transport is loaded through a dynamic import behind the
  `VITE_NEXUS_MOCK=1` flag and is therefore absent from production builds;
  `scripts/check-mock-bundle.mjs` (run by `npm run build`) fails when a fixture marker leaks into
  `dist/`.
- Generated TypeScript protocol types (D-110): `tools/schema-export` writes one JSON schema per
  public `nexus-protocol` type to `generated/schema/`, and `npm run gen:types` turns them into
  `apps/desktop/src/generated/protocol.ts` with `json-schema-to-typescript`. `src/lib/nexus.ts` now
  derives its request and response types from the generated contract, so frontend types cannot drift
  from the Rust types.
- `scripts/check-generated-types.mjs` re-exports the schemas and regenerates the TypeScript types in
  a temporary directory and fails when the checked-in `generated/schema/` files or
  `protocol.ts` are missing or outdated. `scripts/check-deps.ps1` enforces the allowed edge
  `schema-export -> nexus-protocol`.
- Rust tests for the schema exporter (file set, deterministic output, removal of stale schemas,
  invalid output path) and Vitest tests for the TypeScript generator.
- Static Home, Explorer and Activity views backed by demo data. Home shows the date, a
  time-of-day greeting, pinned and recently opened folder cards, and the activity overview.
  Explorer offers a list/grid switch, four folder cards, a sortable file table with checkbox,
  Ctrl and Shift multi-selection, a details panel with folder-level agent access, file and folder
  context menus, and local folder-colour changes. Activity shows pending agent proposals with diff
  previews and a filterable history. Approve/Reject only change the demo state: the card disappears,
  a history entry appears and a toast offers Undo. Actions without a backend report
  "Available in a later version" instead of faking success.
- Reusable view components: `FolderCard` (pure CSS glass folder built from `color.folder.*` tokens),
  `FileTable` (virtualized with `@tanstack/react-virtual` from 200 rows), `FileGrid`,
  `DetailsPanel`, `ApprovalCard`, `HistoryList`, `ContextMenu`, `Toast`, `TagChip`, `Avatar` and
  `FileIcon` (approved file-type icons). Keyboard support covers arrow-key navigation, Enter,
  Ctrl+A and Escape for menus.
- Status bar counters follow the demo state instead of fixed strings: the folder and file counts
  derive from the demo data, the selection line shows the live count and total size
  (e.g. "2 selected · 3.0 MB"), and the pending-approval counter drops after Approve/Reject and
  returns on Undo. The shared state lives in `src/app/demoWorkspace.tsx`; Home and the icon rail
  use the same approval count. Demo data only, no backend.
- Vitest tests for sorting, selection ranges, byte formatting, the Home greeting/date, Explorer
  views and keyboard handling, context menus and folder colours, the Activity approve/reject/
  Undo and history filters, and the live status bar counters.
- Application shell for the desktop app following the approved design: custom title bar with drag
  region, double-click maximize and window buttons; 56 px icon rail with the red active indicator;
  248 px sidebar with storage areas, favorites, folder tree and tags from static demo data; toolbar
  with route history, breadcrumbs, search field and details toggle; status bar with demo counters
  and the protocol version from `system.status`. The sidebar collapse state is kept in
  `localStorage`, and all six areas (Home, Explorer, Search, AI Workspace, Activity, Settings) are
  reachable by mouse and keyboard.
- Keyboard shortcuts in the shell: Ctrl+K focuses the search field, Ctrl+B toggles the sidebar,
  Alt+Left/Alt+Right walk the route history.
- Vitest component tests for the shell (rendering, navigation and history, sidebar persistence,
  Ctrl+K focus, responsive layout, Activity from the approval counter) using Testing Library and
  jsdom; `lucide-react` provides the UI icons.
- Design-token pipeline for the desktop app: `scripts/build-tokens.mjs` reads `design/tokens.json`
  and generates `src/styles/tokens.css` with `--nx-*` custom properties and a Tailwind v4
  `@theme inline` mapping for colours, typography, spacing, radii, shadows and easing.
  `npm run tokens` also copies the approved file-type and app icons into `public/icons/`;
  `predev`/`prebuild` run it automatically.
- Locally bundled Inter variable font (weights 400-700, `cv11`/`ss01`) in `public/fonts/` with its
  SIL OFL licence. No external font or CDN request is made at runtime.
- `npm run lint:colors` fails when a component, TypeScript file or non-generated stylesheet uses a
  literal hex, `rgb()` or `hsl()` colour instead of a design token.
- Vitest test for the token generator covering flattening, generated CSS, Tailwind namespace
  mapping and the effect of a changed token value.
- Tauri 2 desktop scaffold in `apps/desktop` (React 19, TypeScript strict, Vite 8, Tailwind 4).
  The host owns one `Core` as Tauri state and exposes the single command `nexus_call`, which
  accepts the JSON-RPC envelope from API.md 2, deserializes the request, and forwards it through
  `InProcessTransport` with the fixed `user:desktop` principal. Invalid requests return
  `INVALID_ARGUMENT`; the React view shows `system.status` (protocol version, server version,
  uptime, root counts) and provides a minimal custom title bar for the undecorated window.
  The window is 1440x900 (minimum 960x600) with the `#0E0E0E` background applied at setup, and
  the capability file grants only the window permissions needed by the title bar.
- Rust tests for `nexus_call` covering a valid `system.status` request, an unknown method, unknown
  parameters, and a broken JSON-RPC envelope (all error cases map to `INVALID_ARGUMENT`).
- The desktop host is a Cargo workspace member; `scripts/check-deps.ps1` now enforces its allowed
  edges (`nexus-desktop -> nexus-core, nexus-ipc, nexus-protocol`).
- `nexus-core` dispatcher: `Core::start(CoreConfig)` and `Core::handle(&RequestContext, Request)`
  route `system.status` and report the configured server version, protocol version, uptime, and
  root counts. Caller-context types (`Principal`, `ClientInfo`, `RequestContext`) are defined in
  `nexus-protocol` so transports and the core share them without a dependency between the crates.
  They are not part of `Request`/`RpcRequest`, implement no serde traits, and cannot be supplied
  through client JSON; the transport sets them.
- The JSON-RPC request envelope now rejects unknown fields, so injected caller-context members
  (`principal`, `session_id`, `client`) are rejected rather than ignored.
- `nexus-ipc` transport layer with object-safe `Handler`/`Transport` traits and
  `InProcessTransport`, which forwards the bound caller context to the handler. No new runtime
  dependency was added to either crate; `tokio` is used only in tests.
- Integration test in `nexusd` covering the full in-process path
  `InProcessTransport` -> `CoreHandler` adapter -> `Core::handle` -> `system.status`.
- `nexus-protocol` protocol foundation: `PROTOCOL_VERSION` (1.0), UUIDv7 identifier newtypes
  (`RootId`, `FileId`, `OperationId`, `SessionId`), all error codes from API.md 4, typed
  `system.status` parameters and result, typed `Request`/`Response` enums, the JSON-RPC 2.0
  envelope (numeric or string request IDs, `null` IDs on unreadable requests, result-only success
  payloads), and JSON-schema export through `all_schemas()`.
- Contract tests for `nexus-protocol`: round-trips for every public type, a property test for
  identifier round-trips, negative tests for unknown parameters/methods, and golden files for the
  `system.status` request, response, and error example.
- Rust workspace with seven library crates (`nexus-protocol`, `nexus-filesystem`, `nexus-db`,
  `nexus-index`, `nexus-ai`, `nexus-core`, `nexus-ipc`) and three programs (`nexusd`, `nexus-cli`,
  `nexus-mcp`), wired exactly to the approved dependency graph in `docs/architecture/ARCHITECTURE.md` 3.1.
  Workspace lints deny `unsafe_code` (explicitly allowed only in the two platform crates) and warn on
  `unwrap`.
- `scripts/check-deps.ps1` verifies the crate dependency graph against the allowed edges and supports an
  offline self-test and saved `cargo metadata` input.
- Pinned toolchain for reproducible builds: `rust-toolchain.toml` (Rust 1.100.1, rustfmt, clippy),
  `.nvmrc` (Node.js 26.14.0 LTS) and `scripts/dev-env.ps1`, which keeps build output outside the
  repository.
- `DEVELOPMENT.md` with prerequisites, installation steps, removable-media workflow and troubleshooting.

### Changed
- The desktop window now opens the application shell instead of the standalone `system.status`
  panel; the protocol version from the core is shown unobtrusively in the status bar.

### Documentation
- `nexus-ipc/README.md` documents the transport traits and the host-side `CoreHandler` adapter
  pattern that keeps the core and transport crates independent.
- Architecture foundation: system architecture, database schema, protocol & API contract,
  security model, test strategy and benchmark plan, architecture decision log.
- AI integration overview (MCP tools, permission model, outbound model adapters).
- Approved UI design: specification (`docs/ui/UI_SPEC.md`) and screens for Home, Explorer, Search,
  AI Workspace, Activity and Settings.
- Design tokens 1.0 derived from the approved design; 33 file-type icons and activity icons.
- Single-author repository hooks (`.githooks/`).
