# Icons

| Folder | Content | Use |
|---|---|---|
| `filetypes/` | 33 file-type icons (`file-icon-<ext>.svg`), colored by category | file lists, details panel, search results; unknown extensions fall back to `file-icon-txt.svg` |
| `app/` | app-specific icons: `activity.svg` (no pending approvals, uses `currentColor`), `activity-pending.svg` (pending approvals, red with glow) | icon rail |

All other UI icons (home, folder, search, settings, chevrons, …) come from `lucide-react`, stroke width 1.75, 18–20 px.
The file-type colors match `color.filetype.*` in `../tokens.json`.
