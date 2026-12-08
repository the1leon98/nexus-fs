# Screenshots

Screenshots are generated automatically with Playwright against the desktop UI running on **demo data**
(`npm --prefix apps/desktop run screenshots`). This keeps them reproducible and free of personal file
names: the script waits for the bundled Inter font and all icons, disables animations and the text caret,
and fails if a PNG grows beyond 500 KB.

Naming: `s<sprint>-<view>.png`, e.g. `s01-shell.png`, `s04-search.png`. Logical window size: 1440×900 at
device scale factor 2 (2880×1800 pixels). Run the command twice to confirm that the files are
byte-identical.

| File | Shows | Added |
|---|---|---|
| `s01-shell.png` | Explorer with demo data: folder cards, file list, sidebar and status bar (details panel collapsed) | Sprint 1 |
| `s01-activity.png` | Activity: agent proposals waiting for approval, with diff preview and history | Sprint 1 |
