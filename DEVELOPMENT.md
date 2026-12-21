# Entwicklungsumgebung

Dieses Dokument beschreibt die Werkzeuge, Versionen und Arbeitsabläufe für die Entwicklung von NEXUS FS
unter Windows 11. Ziel ist, dass Mensch und Automatisierung mit **identischen Werkzeugversionen** bauen.

Stand: 2026-12-04

## 1. Gepinnte Versionen

Die Versionen stehen an genau einer Stelle im Repository und werden von den Werkzeugen automatisch gelesen:

| Werkzeug | Version | Gepinnt in | Zweck |
|---|---|---|---|
| Rust (stable) | **1.100.1** (veröffentlicht 2026-11-27) | `rust-toolchain.toml` | Compiler für Core, CLI und Dienst |
| rustfmt | mit Rust 1.100.1 | `rust-toolchain.toml` (`components`) | Formatprüfung |
| Clippy | mit Rust 1.100.1 | `rust-toolchain.toml` (`components`) | Lint-Prüfung |
| Zielplattform | `x86_64-pc-windows-msvc` | `rust-toolchain.toml` (`targets`) | Windows-11-Build mit MSVC |
| Node.js | **26.14.0** (LTS) | `.nvmrc` | Frontend-Build und Testwerkzeuge |
| npm | mit Node.js 26.14.0 | – | Paketverwaltung |

Rust wird über `rustup` verwaltet. Sobald im Repository ein `cargo`-Befehl läuft, verwendet `rustup`
automatisch die Version aus `rust-toolchain.toml` und installiert sie bei Bedarf nach.

## 2. Voraussetzungen

Erforderlich:

- **Windows 11** (x64)
- **rustup** mit der gepinnten Rust-Toolchain (siehe Abschnitt 3)
- **Visual Studio Build Tools 2022** mit der Workload **„Desktop-Entwicklung mit C++“**
  (MSVC-v143-Compiler, Windows SDK, Linker). Ohne diese Workload schlägt jeder Rust-Build mit
  `link.exe not found` fehl.
- **Node.js 26.14.0 LTS** (npm ist enthalten)
- **Git** für Windows
- **WebView2-Runtime** – auf Windows 11 vorinstalliert; nur auf älteren Systemen nachinstallieren
- **PowerShell 7** (`pwsh`) empfohlen; Windows PowerShell 5.1 funktioniert ebenfalls

Optional:

- **nvm-windows**, wenn mehrere Node-Versionen parallel gepflegt werden. `.nvmrc` enthält die
  Projektversion; `nvm use` schaltet sie um.
- **Playwright Chromium**, sobald die UI-Tests laufen sollen. Der Browser wird einmalig mit
  `npm --prefix apps/desktop run test:ui:install` installiert. Die Tests verwenden ausschließlich
  diesen mitgelieferten Chromium, damit Screenshots und Testläufe auf jedem Rechner identisch sind;
  eine Google-Chrome-Installation ist nicht erforderlich.

## 3. Installation

Alle Befehle in einer PowerShell ausführen. `winget` ist auf Windows 11 vorhanden.

```powershell
# Rust-Toolchain-Verwaltung
winget install --id Rustlang.Rustup -e

# MSVC-Compiler, Windows SDK und Linker
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --quiet --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

# Node.js LTS
winget install --id OpenJS.NodeJS.LTS -e

# Git
winget install --id Git.Git -e
```

Nach der Installation das Terminal neu öffnen, damit `PATH` aktualisiert ist.

Anschließend die gepinnte Rust-Toolchain einmalig installieren:

```powershell
rustup toolchain install 1.100.1
```

Für die exakte Node-Version gibt es zwei Wege:

- **nvm-windows:** `winget install --id CoreyButler.NVMforWindows -e`, dann
  `nvm install 26.14.0` und `nvm use 26.14.0`. Eine bereits per Installer vorhandene
  Node-Installation muss vorher deinstalliert werden, damit nvm-windows die Verwaltung übernimmt.
- **Offizieller Installer:** die Version 26.14.0 von <https://nodejs.org/dist/> installieren.

Der `winget`-Befehl aus dem Block oben installiert jeweils die neueste LTS-Version und kann deshalb
eine neuere Patch-Version als 26.14.0 liefern. Für reproduzierbare Builds die Version aus `.nvmrc`
verwenden.

WebView2 ist auf Windows 11 bereits vorhanden. Falls eine lokale App-Entwicklung mit einem
WebView2-Fehler startet, die **Evergreen Runtime** von
<https://developer.microsoft.com/microsoft-edge/webview2/> installieren. Der Installer lädt bei
fehlender Runtime den Bootstrapper silently nach (siehe `docs/install.md`).

## 4. Einrichtung nach dem Klonen

```powershell
cd nexus-fs
. .\scripts\dev-env.ps1
```

`dev-env.ps1` gilt für die **aktuelle** Sitzung und muss deshalb mit einem vorangestellten Punkt
(dot-sourced) geladen werden. Es

- setzt `CARGO_TARGET_DIR` auf `%LOCALAPPDATA%\NEXUS_dev\target` (außerhalb des Repositories),
- legt das Zielverzeichnis bei Bedarf an,
- gibt die Versionen von `rustc`, `cargo`, `node` und `npm` aus,
- warnt, wenn das Repository auf einem Wechseldatenträger liegt.

Fehlende Werkzeuge werden gemeldet, aber nicht automatisch installiert.

## 5. Arbeitsablauf und Build-Ausgaben

**Grundsatz:** Der Quellcode darf überall liegen; gebaut wird in einer lokalen Arbeitskopie.
Build-Ausgaben gehören nie in das Repository und nie auf einen Wechseldatenträger.

- **Rust:** `CARGO_TARGET_DIR` zeigt auf `%LOCALAPPDATA%\NEXUS_dev\target`. Das Verzeichnis kann
  jederzeit gelöscht werden; es wird beim nächsten Build neu erzeugt. Ohne `dev-env.ps1` würde Cargo
  `target/` im Repository anlegen.
- **Node.js:** `node_modules` wird pro Anwendung unter `apps/desktop/node_modules` angelegt und ist über
  `.gitignore` ausgeschlossen. `npm install` nur in der lokalen Arbeitskopie ausführen.
- **Wechseldatenträger:** Liegt der Quellordner auf einem USB-Stick o. Ä., den Ordner zum Bauen auf die
  lokale Platte klonen oder kopieren. `target/` und `node_modules` niemals auf den Datenträger schreiben:
  Builds sind dort sehr langsam, und exFAT bietet weder Journaling noch Symlink-Unterstützung.
  Änderungen werden über Git (Commit/Pull) transportiert, nicht durch Kopieren von Build-Ordnern.
- **Daten der App:** Die App legt ihre Datenbank in `%LOCALAPPDATA%\NEXUS` an. Für Versuche vor dem Start
  `$env:NEXUS_DATA_DIR` auf einen anderen absoluten Ordner setzen. Tests nutzen immer temporäre Ordner.
- **Ein Terminal pro Sitzung:** `dev-env.ps1` nach jedem neuen Terminal erneut laden.
- **Generierte Protokolltypen:** `npm --prefix apps/desktop run gen:types` exportiert die JSON-Schemas
  aus `nexus-protocol` über das Rust-Programm `tools/schema-export` nach `generated/schema/` und
  erzeugt daraus `apps/desktop/src/generated/protocol.ts`. Beide Ablagen sind eingecheckt und dürfen
  nicht von Hand geändert werden. `node scripts/check-generated-types.mjs` prüft die Aktualität; liegt
  `cargo` nicht im `PATH`, die Umgebungsvariable `CARGO` auf den vollständigen Pfad zu `cargo.exe` setzen.
- **Frontend-Tests:** `npm --prefix apps/desktop run test` führt Vitest aus. Vor dem ersten
  `npm --prefix apps/desktop run test:ui` einmalig `npm --prefix apps/desktop run test:ui:install`
  ausführen; das lädt den Chromium-Build, den Playwright selbst mitbringt (kein Google Chrome nötig).
  `test:ui` startet Vite mit `VITE_NEXUS_MOCK=1` auf Port 1422 und führt die Playwright-Tests gegen
  den Fixture-Transport (`e2e/fixtures/*.json`) aus. `VITE_NEXUS_MOCK=1` gilt nur für Entwicklung und
  Tests: `nexus.ts` lädt den Fixture-Transport per dynamischem Import nur bei gesetztem Schalter, und
  `npm --prefix apps/desktop run build` prüft danach mit `scripts/check-mock-bundle.mjs`, dass weder
  Transport noch Fixtures im Produktionsbundle landen. Die Skript-Ausgaben `test-results/` und
  `playwright-report/` sind nicht eingecheckt.
- **Installer:** `pwsh -NoProfile -File scripts/build-installer.ps1` baut `nexusd`, `nexus`,
  `nexus-mcp` und die Desktop-App im Release-Profil, legt die drei Hilfsprogramme als
  Tauri-External-Binaries neben `nexus-desktop.exe` und erzeugt den per-Benutzer-NSIS-Installer samt
  SHA-256-Datei (`apps/desktop/src-tauri/tauri.installer.conf.json` ergänzt die External-Binaries
  für den Bundler; der normale Build bleibt ohne sie lauffähig). Die Ausgabe landet standardmäßig in
  `%LOCALAPPDATA%\NEXUS_dev\installer`; ein
  `-OutputDirectory` innerhalb des Repositories wird abgelehnt. Die Zwischenablage
  `apps/desktop/src-tauri/binaries/` ist in `.gitignore` und wird nach dem Build wieder geleert.
  Bauen und Prüfen trennen: Der Installer ist nicht Teil von `check.ps1`.
- **Screenshots:** `npm --prefix apps/desktop run screenshots` erzeugt die eingecheckten Bilder in
  `docs/screenshots/` (Explorer mit Details-Panel und Activity) gegen den Fixture-Transport auf Port 1423,
  logisch 1440×900 bei Gerätefaktor 2 (2880×1800 Pixel). Das Skript wartet auf die lokale Inter-Schrift
  und alle Icons, schaltet Animationen und den Text-Cursor ab und prüft die Größenbudgets: jedes PNG
  unter 500 KB, `s02-explorer.png` mit offenem Details-Panel unter 1,5 MB; zwei Läufe sind byte-identisch.
  Die normale UI-Suite (`test:ui`) ignoriert diese Spec.
- **Frontend-Lint:** `npm --prefix apps/desktop run lint` führt ESLint (`apps/desktop/eslint.config.js`,
  Regelsatz `typescript-eslint` recommended, ohne Typprüfung) und danach die Farbprüfung
  (`npm run lint:colors`) aus; beide Schritte laufen nacheinander, der erste Fehler bricht ab.
  Die Typprüfung bleibt separat (`npm run typecheck`).
- **Ein Befehl für alle Prüfungen:** `./scripts/check.ps1` lädt `dev-env.ps1` und führt die Schritte aus
  `docs/architecture/TESTING.md` 3, die Abhängigkeitskanten, die Aktualität der generierten
  Design-Artefakte (Tokens und Icons) sowie den Produktionsbuild aus. Der erste Schritt,
  `scripts/public-repo-guard.ps1`, sucht nach Begriffen einer optionalen lokalen Begriffsliste
  (Datei aus `NEXUS_GUARD_TERMS_FILE`, sonst `../tools/public-guard-terms.txt` neben dem Repository);
  fehlt die Liste, meldet der Schritt „skipped“ und das Skript läuft weiter. Das Skript bricht beim ersten
  Fehler ab, druckt eine Zusammenfassung mit Dauer je Schritt und endet bei einem Fehler mit
  Exit-Code 1. Es installiert nichts; fehlt `cargo` im `PATH`, nutzt es die rustup-Installation unter
  `%USERPROFILE%\.cargo\bin`.

## 6. Installation prüfen

```powershell
. .\scripts\dev-env.ps1
rustup show
rustc --version
cargo --version
node --version
npm --version
$env:CARGO_TARGET_DIR
```

Erwartete Ausgabe (Auszug):

```
  CARGO_TARGET_DIR: C:\Users\<name>\AppData\Local\NEXUS_dev\target
  rustc  1.100.1 (...)
  cargo  1.100.1 (...)
  node   v26.14.0
  npm    11.x
```

`rustup show` muss im Abschnitt „active toolchain“ die Version **1.100.1** und das Target
`x86_64-pc-windows-msvc` nennen. Der Pfad in `CARGO_TARGET_DIR` muss **außerhalb** des
Repository-Ordners liegen.

## 7. Häufige Fehler

| Symptom | Ursache | Lösung |
|---|---|---|
| `error: linker 'link.exe' not found` | Visual-Studio-C++-Workload fehlt | Build Tools mit „Desktop-Entwicklung mit C++“ installieren, Terminal neu öffnen |
| `toolchain '1.100.1-x86_64-pc-windows-msvc' is not installed` | Toolchain noch nicht geladen | `rustup toolchain install 1.100.1` im Repository ausführen |
| `rustup` oder `cargo` nicht gefunden | `PATH` nach der Installation nicht aktualisiert | Terminal neu öffnen bzw. ab- und anmelden |
| `... kann nicht geladen werden, da die Ausführung von Skripts ... deaktiviert ist` | PowerShell-Execution-Policy | `Set-ExecutionPolicy -Scope Process -ExecutionPolicy Bypass` (nur für diese Sitzung) |
| `npm ERR! EPERM` oder sehr langsame Installation | Projekt liegt auf Wechseldatenträger, Netzlaufwerk oder in einem synchronisierten Ordner | Lokale Arbeitskopie verwenden |
| Build füllt das Laufwerk | `CARGO_TARGET_DIR` nicht gesetzt | `. .\scripts\dev-env.ps1` laden und Pfad prüfen |
| WebView2-Fehler beim App-Start | Runtime fehlt (ältere Windows-Version) | Evergreen Runtime installieren |
| `npm run test:ui` meldet, dass der Browser fehlt | Playwright Chromium wurde noch nicht installiert | `npm --prefix apps/desktop run test:ui:install` ausführen (Google Chrome ist nicht nötig) |
| Pfad-zu-lang-Fehler | Windows-Langpfade deaktiviert oder sehr tiefer Projektpfad | Projekt näher am Laufwerkswurzel ablegen bzw. Langpfade aktivieren |

## 8. Versionen aktualisieren

Rust erscheint etwa alle sechs Wochen als neue stabile Version, Node.js einmal jährlich als neue LTS-Reihe.
Beim Aktualisieren immer gemeinsam ändern:

1. `rust-toolchain.toml` (`channel`, bei Bedarf `components`/`targets`),
2. `.nvmrc`,
3. die Tabelle in Abschnitt 1 dieses Dokuments.

Danach `rustup show` und `node --version` prüfen und die Änderung als eigenen Commit einchecken.
