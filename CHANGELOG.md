# Changelog

All notable changes to NEXUS FS are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions follow
[Semantic Versioning](https://semver.org/) (`0.1.0-dev.N` during development).

## [Unreleased]

### Added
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
- Architecture foundation: system architecture, database schema, protocol & API contract,
  security model, test strategy and benchmark plan, architecture decision log.
- AI integration overview (MCP tools, permission model, outbound model adapters).
- Approved UI design: specification (`docs/ui/UI_SPEC.md`) and screens for Home, Explorer, Search,
  AI Workspace, Activity and Settings.
- Design tokens 1.0 derived from the approved design; 33 file-type icons and activity icons.
- Single-author repository hooks (`.githooks/`).
