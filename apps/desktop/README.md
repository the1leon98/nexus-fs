# NEXUS FS desktop

The Tauri 2 desktop host for NEXUS FS. React and TypeScript render the window; every data
request goes through the single Tauri command `nexus_call`, which forwards the protocol request
to the in-process core with the `user:desktop` principal.

## Development

```powershell
npm install
npm run tauri dev
```

`npm run tauri dev` starts Vite on port 1420 and opens the desktop window. The window reports
`system.status` from the core in the status bar (protocol version); the rest of the shell runs on
static demo data until the file engine is connected.

## Application shell

`src/app/AppShell.tsx` builds the layout from `docs/ui/UI_SPEC.md` sections 2-3: custom title bar,
56 px icon rail, 248 px sidebar, toolbar, content area, optional details panel and the status bar.
The six areas (Home, Explorer, Search, AI Workspace, Activity, Settings) are routed locally in
`src/app/routes.tsx`; each area currently renders a placeholder page. Demo values for the sidebar
and status bar live in `src/demo/demoData.ts`.

Keyboard and pointer behaviour of the shell:

| Input | Action |
|---|---|
| Ctrl+K | Focus the search field |
| Ctrl+B | Show or hide the sidebar |
| Alt+Left / Alt+Right | Back / forward through the route history |
| Double click on the title bar | Maximize or restore the window |
| Sidebar toggle, details toggle in the toolbar | Show or hide the respective panel |

The sidebar state is stored in `localStorage` (`nexus.sidebar.open`) and survives a restart. Below
1040 px the sidebar is hidden automatically; below 1200 px the details panel closes. All UI icons
except the two activity icons come from `lucide-react` (stroke width 1.75, 18-20 px).

## Checks

```powershell
npm run typecheck
npm run test
npm run lint:colors
npm run build
npm run tauri build -- --debug
```

The Rust host is part of the Cargo workspace, so `cargo test -p nexus-desktop` runs the
`nexus_call` tests alongside the workspace suite.

## Design tokens

`design/tokens.json` is the single source of truth. `npm run tokens` generates
`src/styles/tokens.css` (CSS variables `--nx-*` plus a Tailwind v4 `@theme inline` mapping) and
copies the file-type and app icons from `design/icons/` into `public/icons/`. The `predev` and
`prebuild` scripts run the generator automatically; changing a token value and regenerating is
enough to restyle the app.

Components use the generated Tailwind classes (for example `bg-surface-card`, `text-text-muted`,
`rounded-xl`, `h-titlebar`) and never literal colours. `npm run lint:colors` fails on hex, `rgb()`
or `hsl()` values in `src/`. Inter is bundled locally from `public/fonts/` with its OFL licence;
no external font or CDN request is made.

## Security boundaries

- `src-tauri/capabilities/default.json` grants only the window permissions needed by the custom
  title bar. No filesystem, shell, HTTP, or process plugin is present.
- The React app imports no `@tauri-apps/plugin-*` package.
- The CSP in `src-tauri/tauri.conf.json` follows `docs/architecture/SECURITY.md` 11.
