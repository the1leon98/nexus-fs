# Changelog

All notable changes to NEXUS FS are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions follow
[Semantic Versioning](https://semver.org/) (`0.1.0-dev.N` during development).

## [Unreleased]

### Added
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
