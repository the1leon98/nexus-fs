<div align="center">

# NEXUS FS

**A file manager for Windows 11 that is built for humans and for AI agents – on the same core.**

![Status](https://img.shields.io/badge/status-sprint%208%20done%20·%20v0.1.1-d93235?style=flat-square)
![Platform](https://img.shields.io/badge/platform-Windows%2011-1c1d21?style=flat-square)
![Core](https://img.shields.io/badge/core-Rust-1c1d21?style=flat-square)
![UI](https://img.shields.io/badge/UI-Tauri%202%20%2B%20React-1c1d21?style=flat-square)
![AI](https://img.shields.io/badge/AI-MCP%20native-1c1d21?style=flat-square)

</div>

---

## Why NEXUS FS?

AI agents are increasingly asked to work with files – but today they either get raw shell access
(powerful, risky, unauditable) or they have to click through user interfaces built for people.

NEXUS FS takes a different approach: **one Rust core, two equal front doors.**

- **For people:** a fast, modern, dark-first file manager with instant search, previews, tags, and
  undo for every change.
- **For AI agents:** a structured, permission-aware tool interface via the
  [Model Context Protocol (MCP)](https://modelcontextprotocol.io) – no screen scraping, no free-form shell
  commands, every action logged and reversible.

Your files stay ordinary Windows files in their original locations. NEXUS adds an index, an operation log,
permissions, and safety nets on top – it is not a new file system.

## Key ideas

| | |
|---|---|
| 🧭 **One core, many clients** | Desktop app, CLI and MCP server all call the same Rust core through one versioned protocol. No duplicated file logic. |
| 🤖 **AI-native, not AI-dependent** | Agents get typed tools (`search_files`, `read_file`, `edit_file`, `preview_operation`, `undo_operation`, …). Everything works without any AI. |
| 🛡️ **Human in the loop** | Agents can read and search what you allow. Changes by agents wait for your approval in the desktop app – with a diff. Agents cannot delete files. |
| ↩️ **Every change is reversible** | Write-ahead operation log, snapshots before content changes, Windows Recycle Bin for deletes, one-click undo. |
| 🔒 **Local first, private by default** | Local and cloud AI models are supported, but file contents never leave your machine without an explicit three-way consent (provider, folder, request). API keys live in Windows Credential Manager. Cloud providers are experimental in 0.1.0 (see [AI providers](#ai-providers-and-experimental-cloud-support)). |
| ⚡ **Fast** | SQLite + FTS5 index, incremental updates via file-system notifications, virtualized lists. Targets: folder open < 100 ms, search < 100 ms on 100k files. |

## Screenshots

These images come from the running app with an invented storage area and demo data (`npm --prefix apps/desktop run screenshots`).
The script is reproducible – two runs are byte-identical – and no personal folder or file names appear.
More views: [`docs/screenshots/`](docs/screenshots/).

![NEXUS FS – Explorer with a storage area](docs/screenshots/s02-explorer.png)

*Explorer – a storage area read through the core: folder cards, sortable file list, details panel and status bar.*

![NEXUS FS – Search with name and content hits](docs/screenshots/s03-search.png)

*Search – name and content hits from the real index, with type, date, size and storage filters.*

![NEXUS FS – Activity with agent proposals](docs/screenshots/s01-activity.png)

*Activity – every agent change waits for your approval, with a diff, and stays undoable.*

## Design preview

The approved UI design that the app is being built to match. The screenshots above show the current
implementation; these references cover the remaining views and states.

![Explorer – list view with details panel](docs/ui/screens/explorer.png)

<table>
  <tr>
    <td><img src="docs/ui/screens/activity.png" alt="Activity – agent changes waiting for approval"></td>
    <td><img src="docs/ui/screens/home.png" alt="Home – pinned and recently opened folders"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>Activity</b> – every agent change waits for your approval, with a diff, and stays undoable</sub></td>
    <td align="center"><sub><b>Home</b> – pinned folders, recent work, pending approvals</sub></td>
  </tr>
  <tr>
    <td><img src="docs/ui/screens/ai-workspace.png" alt="AI Workspace – controlled context sharing"></td>
    <td><img src="docs/ui/screens/settings.png" alt="Settings – per-folder agent permissions"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>AI Workspace</b> – you see exactly what leaves your PC before anything is sent</sub></td>
    <td align="center"><sub><b>Settings</b> – per-folder access for each agent: none, read, or read + propose</sub></td>
  </tr>
</table>

More views and the full UI specification: [`docs/ui/`](docs/ui/UI_SPEC.md).

## Architecture

```mermaid
flowchart TB
    subgraph Clients
        D[NEXUS Desktop<br/>Tauri 2 · React · TypeScript]
        C[nexus CLI<br/>Rust · clap]
        M[nexus-mcp<br/>MCP server for AI agents]
    end
    A[AI agents<br/>any MCP client] -- MCP / stdio --> M
    D & C & M -- "NEXUS protocol v1<br/>JSON-RPC over a per-user named pipe" --> S
    subgraph S[nexusd – background service]
        CORE[nexus-core<br/>operations · permissions · approvals · audit · undo]
        IDX[nexus-index<br/>scan · reconcile · search]
        FS[nexus-filesystem<br/>Windows file engine · path safety · watcher]
        DB[(SQLite + FTS5)]
        AI[nexus-ai<br/>local & cloud model adapters]
        CORE --> IDX --> FS
        CORE --> DB
        IDX --> DB
        CORE --> AI
    end
    FS --> W[(NTFS / ReFS / exFAT)]
    AI --> P[Local models / cloud APIs]
```

Full documentation:

- [Architecture](docs/architecture/ARCHITECTURE.md) – components, process model, data flows
- [Database](docs/architecture/DATABASE.md) – schema, stable file IDs, crash recovery
- [Protocol & API](docs/architecture/API.md) – JSON-RPC methods, error codes, CLI, MCP tools
- [Security](docs/architecture/SECURITY.md) – threat model, path safety, permissions, recovery strategy
- [Testing](docs/architecture/TESTING.md) – test strategy, security test cases, benchmark plan
- [Decisions](docs/decisions/DECISIONS.md) – architecture decision log
- [UI specification](docs/ui/UI_SPEC.md) – layout, components, views, keyboard shortcuts
- [AI integration](docs/ai/README.md) – how AI agents connect and what they can do
- [Connect an agent](docs/ai/connect-an-agent.md) – step-by-step setup for Claude Desktop, the `claude mcp add` command line and other stdio MCP clients

> The architecture documents are currently written in German; an English version will follow once the
> design has stabilized.

## AI providers and experimental cloud support

Local OpenAI-compatible providers on a loopback address (for example Ollama) run on this PC and need
no API key. **Cloud providers are experimental in 0.1.0** (D-152): sending file contents to a real
cloud provider has not been fully verified yet. The app therefore labels a cloud provider as
**Experimental** in the provider form and in the AI Workspace. The technical safeguards are active in
any case: file contents must be allowed on the provider, cloud AI must be allowed for the storage
area, and every transfer of file contents needs an explicit confirmation that lists the files.

## Tech stack

| Area | Technology |
|---|---|
| Core, CLI, service | Rust (tokio) |
| Desktop | Tauri 2, React, TypeScript, Tailwind CSS |
| Storage | SQLite (WAL) via SQLx, FTS5 full-text search |
| IPC | JSON-RPC 2.0 over Windows named pipes |
| AI interface | Model Context Protocol (MCP), OpenAI-compatible model adapters |
| Secrets | Windows Credential Manager |
| Testing | Rust tests, property tests, Vitest, Playwright |

## Roadmap to v0.1

- [x] **Sprint 1 – Foundation:** workspace, protocol skeleton, desktop shell, design system
- [x] **Sprint 2 – Storage & file engine (read):** storage roots, safe path handling, folder browsing
- [x] **Sprint 3 – Index:** initial scan, change detection, reconciliation, live desktop updates
- [x] **Sprint 4 – Search & navigation:** name and content search, grid/list, tags, previews
- [x] **Sprint 5 – Operations & safety:** create, edit, rename, move, copy and recycle-bin delete in
  the app; write-ahead operation log, snapshots, one-click undo, crash recovery, managed folder,
  read-only `nexus` CLI and projects
- [x] **Sprint 6 – Service & MCP:** background service, CLI and MCP server over a named pipe; agent
  profiles, per-folder permissions, approvals with diff, audit and rate limits
- [x] **Sprint 7 – AI gateway:** local & cloud models with controlled context sharing
- [x] **Sprint 8 – Quality & release:** benchmarks, security review, installer, v0.1.0

Progress is documented in the [changelog](CHANGELOG.md).

## Repository layout

```
nexus-fs/
├── crates/          Rust libraries (protocol, filesystem, db, index, ai, core, ipc)   – from Sprint 1
├── bins/            nexusd (service), nexus (CLI), nexus-mcp (MCP server)    – from Sprint 1
├── apps/desktop/    Tauri 2 + React desktop application                       – from Sprint 1
├── tools/           schema-export and nexus-bench                            – from Sprint 1/3
├── design/          design tokens and icons (single source of truth for the UI)
├── docs/            architecture, decisions, AI integration, benchmarks, screenshots
└── .githooks/       repository hooks
```

## Getting started

The [quickstart](docs/quickstart.md) installs NEXUS FS 0.1.1 on Windows 11, opens a first storage
area, connects an agent and uninstalls the program again. The manual test plan for the installed
app is in [`docs/test-plans/release-0.1.0-manual.md`](docs/test-plans/release-0.1.0-manual.md).

For development, [`DEVELOPMENT.md`](DEVELOPMENT.md) lists the prerequisites, the setup steps and the
build commands; `./scripts/check.ps1` runs every quality gate in one go. Earlier manual plans stay
in [`docs/test-plans/`](docs/test-plans/).

## Installing, updating and uninstalling

The per-user NSIS installer, the SHA-256 checksum check, WebView2 behaviour, updates and
uninstalling are described in [`docs/install.md`](docs/install.md). API keys for AI providers live
in the Windows Credential Manager under `NEXUS/ai-provider/<provider_id>` and are not removed by an
uninstall; remove them in the app or in the Credential Manager.

## Managed folder and uninstalling

The optional managed folder lives in `%USERPROFILE%\NEXUS` by default (D-105). It contains ordinary
files that stay usable in Explorer, in other programs, and after NEXUS is gone. The application data
(database, backups, snapshots) is kept separately below `%LOCALAPPDATA%\NEXUS`.

Uninstalling NEXUS **never deletes the managed folder or any file inside it**. Remove it yourself
in Explorer only when you are sure that you no longer need the files. The uninstaller removes only
the program files, shortcuts and its **Installed apps** entry; it keeps `%USERPROFILE%\NEXUS`,
`%LOCALAPPDATA%\NEXUS` and the WebView2 profile untouched.

## License

NEXUS FS is free to use, privately and commercially. Distributing it or modified versions of it is not permitted
without permission; all other rights are reserved. The full terms are in [`LICENSE`](LICENSE). This is not an
open-source license. The bundled third-party packages keep their own licenses, see
[`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt).

## Author

Designed and developed by **[@the1leon98](https://github.com/the1leon98)**.
