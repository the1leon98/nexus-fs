# Installer-Prüfprotokoll – Sprint 8 (S8-05)

Dieses Protokoll hält den Durchlauf des per-Benutzer-Installers `NEXUS FS_0.1.0_x64-setup.exe`
fest: Installation, Start, CLI, MCP-Verbindung, Update über eine bestehende Installation und
Deinstallation – jeweils mit laufender Desktop-App und laufendem `nexusd`.

- Datum: 2026-12-21
- System: Windows 11 x64, Standardbenutzer, WebView2 Evergreen Runtime vorhanden
- Testordner: `D:\NEXUS-Test\S8-05\Projekt` (Test-Speicherbereich) und
  `D:\NEXUS-Test\S8-05\daten` (`NEXUS_DATA_DIR`)
- Kein Push, kein Merge, kein Tag.

## 0. Vorprüfung der Nutzerdaten

Vor dem ersten Installationstest geprüft:

- `%LOCALAPPDATA%\NEXUS` existierte nicht.
- `%USERPROFILE%\NEXUS` enthielt nur den leeren Ordner `Willkommen` (0 Dateien). Das sind keine
  Nutzerdaten; der Ordner wurde nicht verändert.
- Kein Prozess `nexus-desktop.exe`, `nexusd.exe`, `nexus-mcp.exe` oder `nexus.exe` lief.

Hash-Verfahren für Ordner: SHA-256 über alle Einträge unter dem Ordner, sortiert nach vollem Pfad,
je Eintrag `D  <relativer Pfad>` für Ordner bzw. `F  <relativer Pfad> <Größe> <SHA-256>` für
Dateien.

| Pfad | Vor Installation | Vor Update | Nach Update | Nach Deinstallation |
|---|---|---|---|---|
| `D:\NEXUS-Test\S8-05\Projekt` | `b79fa8f2ecf294b1894e8ff671dc840701003c84fcc4478d8ea1d6304d695005` | `b79fa8f2ecf294b1894e8ff671dc840701003c84fcc4478d8ea1d6304d695005` | `b79fa8f2ecf294b1894e8ff671dc840701003c84fcc4478d8ea1d6304d695005` | `b79fa8f2ecf294b1894e8ff671dc840701003c84fcc4478d8ea1d6304d695005` |
| `%USERPROFILE%\NEXUS` | `cbf0863f5641458da51f220fa1d5d7141580731b51390706c66ef8c736bff472` | `cbf0863f5641458da51f220fa1d5d7141580731b51390706c66ef8c736bff472` | `cbf0863f5641458da51f220fa1d5d7141580731b51390706c66ef8c736bff472` | `cbf0863f5641458da51f220fa1d5d7141580731b51390706c66ef8c736bff472` |
| `%LOCALAPPDATA%\NEXUS` | nicht vorhanden | nicht vorhanden | nicht vorhanden | nicht vorhanden |

Der Testdatenordner `D:\NEXUS-Test\S8-05\daten` blieb nach Update und Deinstallation mit denselben
Dateien bestehen (`database\nexus.db`, `database\nexus.db-shm`, `database\nexus.db-wal`,
`backups\daily-20808.db`, `logs\nexusd.log.2026-12-21`). Sein Inhalt ändert sich während der
App-Nutzung durch Fensterzustand, Audit und Logs; der Installer und der Deinstaller haben darauf
nicht zugegriffen.

## 1. Bauen

```powershell
pwsh -NoProfile -File scripts/build-installer.ps1
```

Ergebnis:

- Ausgabe: `%LOCALAPPDATA%\NEXUS_dev\installer`
- `NEXUS FS_0.1.0_x64-setup.exe` (10.250.708 Bytes)
- `NEXUS FS_0.1.0_x64-setup.exe.sha256`:
  `7e790dc839ca8760924286dc26bbf3fd81bdfdd939e8dc64be6e14c0f31a511f *NEXUS FS_0.1.0_x64-setup.exe`
- `Get-FileHash -Algorithm SHA256` stimmte mit der `.sha256`-Datei überein.
- `apps/desktop/src-tauri/binaries/` wurde nach dem Build wieder geleert; das Arbeitsverzeichnis
  blieb ohne Build-Ausgaben.

## 2. Installation

```powershell
& "$env:LOCALAPPDATA\NEXUS_dev\installer\NEXUS FS_0.1.0_x64-setup.exe" /S
```

- Exit-Code 0, keine Administratorabfrage.
- Installationsordner `%LOCALAPPDATA%\NEXUS FS` enthielt:

| Datei | Größe (Bytes) | SHA-256 |
|---|---|---|
| `nexus-desktop.exe` | 13.465.600 | `6922760ecc5a3ea6d79226a2b812a882a998726744d9e81132b6ce84f5cb9efd` |
| `nexusd.exe` | 22.735.872 | `ff9313479ba0a9885b9e074b0daec098dbe6130a02f44d300b7379669c409e14` |
| `nexus.exe` | 3.718.144 | `3adf95fbb1d96d4626ed8854219a2b2b4ef8c0a464f3e9f1e588bcd77beeac80` |
| `nexus-mcp.exe` | 6.446.080 | `c433e7b4e32b22019515846311a434ac9ba08dfee11f07e37d516377dce06eb6` |
| `uninstall.exe` | 83.888 | `bcac8566cad44823868b9bf64d5f264504759b96b961538a3247670503b36047` |

- Eintrag unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXUS FS`:
  `DisplayName = NEXUS FS`, `DisplayVersion = 0.1.0`, `Publisher = nexusfs`,
  `UninstallString = "<Installationsordner>\uninstall.exe"`.
- Startmenü- und Desktop-Verknüpfung `NEXUS FS.lnk` wurden angelegt.

## 3. Starten, CLI und MCP

Mit `NEXUS_DATA_DIR=D:\NEXUS-Test\S8-05\daten` gestartet:

- `nexus-desktop.exe`: Fenstertitel `NEXUS FS`; Kindprozess `nexusd.exe` aus
  `%LOCALAPPDATA%\NEXUS FS`; Datenordner mit `database`, `backups`, `logs`, `safety` angelegt.
- Testprofil und Speicherbereich über die Desktop-Verbindung angelegt: `roots.add` für
  `D:\NEXUS-Test\S8-05\Projekt`, `profiles.create` für `coding-agent`, `grants.set`
  (`assign_root = true`).
- CLI:
  - `nexus.exe status --json` → Exit-Code 0, `server_version: "0.1.0"`, `protocol_version: "1.0"`,
    `roots_total: 1`, `index.files: 3`, `index.scanning: false`.
  - `nexus.exe roots list --json` → Exit-Code 0, Speicherbereich `S8-05 Test Area` mit dem
    Testordner.
- MCP: `nexus-mcp.exe --profile coding-agent` (gleiches `NEXUS_DATA_DIR`) → `initialize` meldet
  `nexus-mcp 0.1.0`, `tools/list` liefert 13 Werkzeuge, `tools/call list_roots` liefert den
  Test-Speicherbereich, `tools/call read_file` auf `hello.txt` liefert den Inhalt
  `Hello from NEXUS FS` und `hash: blake3:aca26e213f90dfdd41f2d9637bd78e3cd2f083a2859527868efb3858bb164cb9`.

## 4. Kein Entwicklungs- oder Testmodus, kein Debug-Port

- Kommandozeile des laufenden `nexus-desktop.exe`: nur der Programmname, keine Argumente.
- Kein TCP-Listener des Desktop-Prozesses und von `nexusd.exe`
  (`Get-NetTCPConnection -OwningProcess` jeweils leer); keine Prozesse auf den Ports 9222, 1420
  oder 1422.
- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` war nicht gesetzt.
- `nexus-desktop.exe` enthält keinen der Marker `0.1.0-mock`, `No mock fixture for` oder
  `remote-debugging-port`.
- Der Produktionsbuild lief mit `check:mock-bundle: OK (no fixture transport in dist/)`.

## 5. Update über eine bestehende Installation

Bei laufender App (Fenstertitel `NEXUS FS`, PID 23124) und laufendem `nexusd` (PID 31328) wurde
`nexus.exe` zur Nachweisprobe aus dem Installationsordner in den Backup-Ordner unter
`D:\NEXUS-Test\S8-05\backup` verschoben und danach der Installer erneut mit `/S` ausgeführt.

- Exit-Code 0.
- Danach liefen weder `nexus-desktop.exe` noch `nexusd.exe`.
- `%LOCALAPPDATA%\NEXUS FS` enthielt wieder alle fünf Dateien; `nexus.exe` wurde mit demselben
  SHA-256 wie oben neu geschrieben, die übrigen vier Programmdateien hatten dieselben Hashes wie
  nach der Erstinstallation.
- Der Uninstall-Eintrag blieb bestehen (`0.1.0`).
- `nexus.exe status --json` nach dem Update: Exit-Code 0, `index.files: 3`.
- Nutzerdaten-Hashes siehe Tabelle in Abschnitt 0: unverändert.

## 6. Deinstallation bei laufender App und laufendem Dienst

Die App wurde erneut mit `NEXUS_DATA_DIR=D:\NEXUS-Test\S8-05\daten` gestartet (`nexus-desktop`
PID 13140, Fenstertitel `NEXUS FS`, `nexusd` PID 6592). Startmenü- und Desktop-Verknüpfung waren
vorhanden. Danach lief:

```powershell
& "$env:LOCALAPPDATA\NEXUS FS\uninstall.exe" /S
```

- Innerhalb des Wartezeitraums wurde `%LOCALAPPDATA%\NEXUS FS` vollständig entfernt.
- Danach liefen weder `nexus-desktop.exe` noch `nexusd.exe`.
- Der Eintrag unter `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXUS FS` war weg;
  Startmenü- und Desktop-Verknüpfung `NEXUS FS.lnk` waren entfernt.
- `%LOCALAPPDATA%\com.nexusfs.desktop` (WebView2-Profil) existierte weiter (453 Dateien).
- Nutzerdaten-Hashes siehe Abschnitt 0: unverändert; `D:\NEXUS-Test\S8-05\daten` blieb mit allen
  Dateien bestehen.
- `%USERPROFILE%\NEXUS` und `%LOCALAPPDATA%\NEXUS` wurden weder angelegt noch gelöscht.

## 7. Credential Manager und WebView2

- **Credential Manager:** Im automatisierten Lauf wurde kein KI-Anbieterschlüssel angelegt. Das
  Verhalten ist festgelegt und in `docs/install.md` dokumentiert: Schlüssel liegen unter
  `NEXUS/ai-provider/<provider_id>`, gehören nicht zur Installation und bleiben bei der
  Deinstallation erhalten; sie werden vorher in der App oder manuell in der
  Anmeldeinformationsverwaltung entfernt.
- **WebView2 ohne Runtime:** nicht ausgeführt, weil die Runtime auf dem Testsystem vorhanden ist.
  Der Installer ist auf `downloadBootstrapper` (silent) festgelegt: Bei fehlender Runtime lädt er
  den Bootstrapper nach und bricht bei fehlendem Internet oder Fehler ab, bevor Programmdateien
  kopiert werden. Das Verhalten ist in `docs/install.md` dokumentiert.

## 8. Prüfskript

- `pwsh -NoProfile -File scripts/check.ps1`: alle 18 Schritte grün (667,6 s);
  `cargo test --workspace` 667 bestanden / 1 ignoriert; Vitest 40 Dateien / 179 Tests;
  Playwright 45 Tests; 203 Schemas und `protocol.ts` aktuell; Produktionsbuild grün.

## 9. Prozesse und Reste

- Keine Prozesse `nexus-desktop.exe`, `nexusd.exe`, `nexus-mcp.exe` oder `nexus.exe` mehr aktiv.
- Der Testordner `D:\NEXUS-Test\S8-05` bleibt außerhalb des Repositories liegen.
- Keine Ausgabe des Installer-Builds im Repository.
