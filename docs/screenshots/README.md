# Screenshots

Screenshots are generated automatically with Playwright against the desktop UI running on **demo data**
(`npm --prefix apps/desktop run screenshots`). This keeps them reproducible and free of personal file
names: the script waits for the bundled Inter font and all icons, disables animations and the text caret,
and fails if a PNG exceeds its size budget. The budget is 500 KB per image, except for
`s02-explorer.png`, `s06-explorer-grid.png` and `s07-explorer-preview.png`, which show the open
details panel and may grow up to 1.5 MB.

Naming: `s<sprint>-<view>.png`, e.g. `s01-shell.png`, `s04-search.png`. Logical window size: 1440×900 at
device scale factor 2 (2880×1800 pixels). Run the command twice to confirm that the files are
byte-identical.

| File | Shows | Added |
|---|---|---|
| `s02-explorer.png` | Explorer with an invented storage area: folder cards, file list, sidebar, details panel and status bar | Sprint 2 |
| `s03-search.png` | Search with filters, name/content hits and a context line from `files.read` | Sprint 4 |
| `s04-home.png` | Home with pinned and recently opened folders from the fixture core; the Activity card shows the last operations | Sprint 4 |
| `s05-context-menu-folder.png` | Folder context menu with Open, Pin to Home and the five folder colours | Sprint 4 |
| `s06-explorer-grid.png` | Explorer in the grid view with two selected files | Sprint 4 |
| `s07-explorer-preview.png` | Details panel with a text preview of the selected JSON file | Sprint 4 |
| `s08-context-menu-file.png` | File context menu with the active Rename, Copy, Move to… and Delete entries | Sprint 5 |
| `s09-conflict-dialog.png` | Conflict dialog with Skip, Keep both and Replace and the hint about the safety copy | Sprint 5 |
| `s01-activity.png` | Activity with pending approval cards (`approvals.list`), the operation history from `ops.history`, the Activity/Audit tabs and the waiting indicator in rail and status bar | Sprint 6 |
| `s10-settings-agents.png` | Settings → AI agents with agent profiles and folder permissions (No access / Read / Read + propose changes) | Sprint 6 |
| `s11-ai-workspace.png` | AI Workspace with provider choice (Local/Cloud), context files, "Before you send" preview with skipped files and a streamed answer after cloud confirmation | Sprint 7 |
| `s12-settings-providers.png` | Settings -> AI providers with configured providers, edit form, key status and test/remove actions | Sprint 7 |
