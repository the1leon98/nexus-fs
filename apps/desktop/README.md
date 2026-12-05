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
`system.status` from the core (protocol version, server version, uptime, root counts).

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
