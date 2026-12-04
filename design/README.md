# Design tokens

- `tokens.json` is the **single source of truth** for colors, typography, spacing, radii and sizes.
- The build script (Sprint 1) generates `apps/desktop/src/styles/tokens.css` (CSS variables `--nx-…`)
  and maps them into Tailwind. Components never use hex values directly.
- Theme: dark. Accent: red. Rules that follow from a red accent:
  - red only for the active navigation indicator, focus ring, primary action and small highlights;
  - **selection is neutral** (`surface.selected`), never red;
  - errors and destructive actions are never signalled by color alone – always icon + text, and a
    confirmation dialog for delete/overwrite;
  - primary buttons use `accent.button` (`#D93235`, white text ≈ 4.7:1 contrast).
- A light theme would be a second file with the same keys (not part of v0.1).
