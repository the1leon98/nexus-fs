# Screenshots

Screenshots are generated automatically with Playwright against the desktop UI running on **demo data**
(`npm --prefix apps/desktop run screenshots`). This keeps them reproducible and free of personal file
names: the script waits for the bundled Inter font and all icons, disables animations and the text caret,
and fails if a PNG exceeds its size budget. The budget is 500 KB per image, except for
`s02-explorer.png`, which shows the open details panel and may grow up to 1.5 MB.

Naming: `s<sprint>-<view>.png`, e.g. `s01-shell.png`, `s04-search.png`. Logical window size: 1440×900 at
device scale factor 2 (2880×1800 pixels). Run the command twice to confirm that the files are
byte-identical.

| File | Shows | Added |
|---|---|---|
| `s02-explorer.png` | Explorer with an invented storage area: folder cards, file list, sidebar, details panel and status bar | Sprint 2 |
| `s03-search.png` | Search with filters, name/content hits and a context line from `files.read` | Sprint 4 |
| `s04-home.png` | Home with pinned and recently opened folders from the fixture core; Activity stays empty until Sprint 6 | Sprint 4 |
| `s05-context-menu-folder.png` | Folder context menu with Open, Pin to Home and the five folder colours | Sprint 4 |
| `s01-activity.png` | Activity with honest empty states (approvals arrive in Sprint 6) | Sprint 1 |
