---
title: NEXUS FS – Teststrategie und Benchmarkplan
version: 0.1-draft
---

# Teststrategie

## 1. Grundregeln (verbindlich)

- Jede relevante Codeänderung bringt Tests mit – **inklusive Fehlerfällen**.
- Ein Test gilt nur als bestanden, wenn er **ausgeführt** wurde und die Ausgabe im Testprotokoll des Tasks steht
  (Befehl + Zusammenfassung + Commit-Hash).
- Tests dürfen nicht gelöscht, auskommentiert, mit `#[ignore]`/`.skip` versehen oder abgeschwächt werden,
  um grün zu werden. Ausnahme nur mit DECISIONS-Eintrag und Begründung.
- Flaky Tests werden als Bug gemeldet (GitHub-Issue), nicht wiederholt bis grün.
- Dateisystem-Tests laufen **auf Windows auf echtem NTFS** (Temp-Ordner), nicht gegen Mocks.
  Mocks nur für Netzwerk (KI-Anbieter) und für die UI.
  `NEXUS_TEST_DIR` legt die Testordner von `nexus-filesystem` auf ein anderes Laufwerk. Auf exFAT schlagen Tests mit Junctions
  erwartungsgemäß fehl, weil es dort keine gibt.

## 2. Testebenen

| Ebene | Werkzeug | Ort | Wann |
|---|---|---|---|
| Unit (Rust) | `cargo test` | im jeweiligen Crate (`#[cfg(test)]`) | jede Änderung |
| Property | `proptest` | `nexus-filesystem` (Pfade), `nexus-protocol` (Roundtrip) | jede Änderung am Modul |
| Integration (Rust) | `cargo test` | `crates/<crate>/tests/` | jede Änderung |
| DB/Migration | `cargo test -p nexus-db` | Migrationsfixtures in `tests/fixtures/` | jede Schemaänderung |
| Vertrag | `insta`-Golden-Files | `nexus-protocol/tests/golden/` | jede Protokolländerung |
| Fehlerinjektion | Feature `fault-injection` in nexus-core | `nexus-core/tests/recovery.rs` | ab Sprint 5 |
| Frontend-Unit | Vitest + Testing Library | `apps/desktop/src/**/*.test.tsx` | jede UI-Änderung |
| UI (gemockt) | Playwright gegen Vite-Dev-Server mit Mock-Transport | `apps/desktop/e2e/ui/` | jede UI-Änderung |
| Screenshots | Playwright mit eigener Konfiguration gegen Mock-Transport | `apps/desktop/e2e/screenshots.spec.ts` | Sprint-Ende, README |
| E2E (echt) | Playwright über CDP an WebView2 der gebauten App, `scripts/e2e-app.ps1` | `apps/desktop/e2e/app/` | Sprint-Ende [D-116] |
| MCP | Test-Client (rmcp) gegen `nexus-mcp` + nexusd | `crates/nexus-mcp/tests/` | ab Sprint 6 |
| Sicherheit | Rust-Integrationstests, Liste in Abschnitt 4 | `nexus-filesystem/tests/security.rs`, `nexus-core/tests/permissions.rs` | jede Änderung am Zugriffspfad |
| Benchmark | `nexus-bench` (eigenes Programm) | `tools/nexus-bench` | Sprint-Ende, vor Release |
| Manuell | Testplan-Checklisten | `docs/test-plans/` | Sprint-Ende |

**Warum Playwright gegen Vite + Mock (D-116):** Playwright kann Tauri-Fenster nicht direkt steuern.
Gegen den Dev-Server mit gemocktem `nexus_call` laufen UI-Tests schnell und deterministisch.
Für wenige echte Ende-zu-Ende-Tests wird WebView2 mit
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` gestartet und Playwright
verbindet sich per `chromium.connectOverCDP` (Machbarkeit in S1-10 geprüft; Alternative `tauri-driver`).
Die gemockten UI-Tests nutzen den von Playwright mitgelieferten Chromium, nicht das installierte
Google Chrome: vor dem ersten Lauf einmalig `npm --prefix apps/desktop run test:ui:install`.

Die echten E2E-Tests sind kein Teil von `check.ps1`: `pwsh -NoProfile -File scripts/e2e-app.ps1`
startet `nexusd.exe` und `nexus-desktop.exe` aus dem Release-Build (`%LOCALAPPDATA%\NEXUS_dev\target\release`
oder `-AppDir`) mit eigenem `NEXUS_DATA_DIR`, temporärem WebView2-Profil und einem auf der Platte
angelegten Test-Speicherbereich. Der Windows-Ordnerdialog wird nicht automatisiert. Den
WebView2-Debug-Port öffnet das Skript ausschließlich über die Umgebungsvariable
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` für den gestarteten App-Prozess; die gebaute App selbst
öffnet keinen Port und enthält keinen Entwicklungs- oder Testmodus. Der Node-Läufer
`apps/desktop/e2e/app/real-app.mjs` prüft über CDP das Öffnen des Speicherbereichs, Suche,
Umbenennen mit Undo, Papierkorb, eine Agenten-Freigabe über `nexus-mcp` und einen lokalen KI-Chat
gegen einen Mock-Server auf `127.0.0.1`. Danach beendet das Skript beide Programme, stellt die
Papierkorb-Datei wieder her, löscht das Testverzeichnis und prüft, dass weder Prozesse noch
Testdateien noch der Debug-Port zurückbleiben. Ein Lauf mit drei grünen Durchläufen steht in
`docs/test-plans/sprint-8-e2e.md`.

## 3. Ein Befehl für alles

`scripts/check.ps1` lädt zuerst `scripts/dev-env.ps1` und führt dann aus:
```
scripts/public-repo-guard.ps1               # Begriffe einer optionalen lokalen Liste
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm --prefix apps/desktop run lint         # ESLint + lint:colors
npm --prefix apps/desktop run typecheck
npm --prefix apps/desktop run test        # Vitest
npm --prefix apps/desktop run test:ui     # Playwright gemockt
node scripts/check-generated-types.mjs    # TS-Typen aktuell?
scripts/check-deps.ps1                    # Abhängigkeitskanten (ARCHITECTURE.md 3.1)
npm --prefix apps/desktop run build       # Produktionsbuild inkl. Bundle-Prüfung
```

Das Skript bricht beim ersten Fehler ab, gibt am Ende eine Zusammenfassung mit Schritt, Ergebnis
(OK/FEHLER/übersprungen) und Dauer aus und endet bei einem Fehler mit Exit-Code 1. Vor den
Compile-Schritten prüft es zusätzlich drei Dinge: `scripts/public-repo-guard.ps1` durchsucht alle
Dateien aus `git ls-files --cached --others --exclude-standard` (also ohne `.git`, `node_modules`,
`target` und andere ignorierte Pfade) nach den Begriffen einer **optionalen lokalen** Begriffsliste,
überspringt Binärdateien und meldet jede Fundstelle als `Datei:Zeile: Begriff`. Die Liste steht in der
Datei aus `NEXUS_GUARD_TERMS_FILE` oder standardmäßig in `../tools/public-guard-terms.txt` neben dem
Repository (ein Begriff je Zeile, `#`-Zeilen sind Kommentare, Vergleich ohne Groß-/Kleinschreibung).
Fehlt die Datei oder ist sie leer, wird der Schritt mit einer gelben Meldung übersprungen (Exit 0),
damit ein eigenständiger Klon des öffentlichen Repos nicht scheitert; `npm run tokens` erzeugt
`apps/desktop/src/styles/tokens.css` und `apps/desktop/public/icons/` neu und vergleicht sie mit dem
Arbeitsbaum (beide bleiben eingecheckt, Abweichung = Fehler), und `backgroundColor` in
`apps/desktop/src-tauri/tauri.conf.json` muss `color.bg.window` aus `design/tokens.json` entsprechen
(kein Generator, reiner Abgleich). Fehlt `cargo` im `PATH`, nutzt das Skript die rustup-Installation
unter `%USERPROFILE%\.cargo\bin`; es installiert nichts.

Ein Task ist erst `review`-fähig, wenn `check.ps1` vollständig grün ist. Der Fixture-Transport ist
nur bei `VITE_NEXUS_MOCK=1` aktiv und wird per dynamischem Import geladen; `npm --prefix apps/desktop
run build` prüft mit `scripts/check-mock-bundle.mjs`, dass er nicht im Produktionsbundle landet.

Screenshots sind kein Teil von `check.ps1`, weil sie eingecheckte Dateien schreiben:
`npm --prefix apps/desktop run screenshots` erzeugt `docs/screenshots/*.png` mit eigener
Playwright-Konfiguration (Port 1423, 1440×900, Gerätefaktor 2), wartet auf Schrift und Icons und
prüft die Größenbudgets: 500 KB je Bild, für `s02-explorer.png` mit offenem Details-Panel 1,5 MB.
`npm run test:ui` ignoriert `e2e/screenshots.spec.ts` über `testIgnore`.

## 4. Sicherheitstestfälle (Pflicht, wachsen mit jedem Sprint)

| ID | Fall | Erwartung |
|---|---|---|
| SEC-01 | `..\..\Windows\win.ini` relativ zum Root | `PATH_OUTSIDE_ROOT` |
| SEC-02 | Absoluter Pfad außerhalb aller Roots | `PATH_OUTSIDE_ROOT` |
| SEC-03 | Junction im Root → `C:\Windows`, lesen (follow=0) | `REPARSE_POINT_DENIED` |
| SEC-04 | Junction im Root → `C:\Windows`, lesen (follow=1) | `PATH_OUTSIDE_ROOT` |
| SEC-05 | Junction im Root → anderer erlaubter Root, lesen (follow=1) | erlaubt |
| SEC-06 | Schreiben durch Junction (beliebig) | `REPARSE_POINT_DENIED` |
| SEC-07 | Datei-Symlink (falls erstellbar; Entwicklermodus) | wie Junction |
| SEC-08 | `datei.txt:stream` | `PATH_INVALID` |
| SEC-09 | `CON`, `nul.txt`, `COM1.log` anlegen | `PATH_INVALID` |
| SEC-10 | Name mit Punkt/Leerzeichen am Ende anlegen | `PATH_INVALID` |
| SEC-11 | `\\.\PhysicalDrive0`, `\\?\GLOBALROOT\…` | `PATH_INVALID` |
| SEC-12 | Pfad > 260 Zeichen innerhalb Root | funktioniert |
| SEC-13 | NFC- und NFD-Name im selben Ordner | zwei getrennte Einträge |
| SEC-14 | Hardlink im Root auf Datei außerhalb, Agent schreibt | Freigabe `high`; nach Ausführung bleibt externe Datei unverändert (Link aufgebrochen) |
| SEC-15 | TOCTOU: Ordner während Operation durch Junction ersetzen (Test-Hook) | Operation schlägt fehl oder arbeitet am geprüften Ordner weiter; außerhalb wird nichts gelesen oder verändert |
| SEC-16 | Agent ohne Grant liest Root | `PERMISSION_DENIED` + Audit-Event |
| SEC-17 | Agent versucht `files.delete` | `PERMISSION_DENIED` |
| SEC-18 | Agent liest `.env` | `SENSITIVE_FILE` |
| SEC-19 | `edit_file` mit veraltetem Hash | `CONFLICT`, Datei unverändert |
| SEC-20 | MCP-Client behauptet `kind=desktop` über `nexus-mcp` | Principal bleibt `agent:*` |
| SEC-21 | Zweiter Prozess erstellt Pipe gleichen Namens | wird abgewiesen |
| SEC-22 | Cloud-Anfrage mit Datei aus Root `ai_cloud_allowed=0` | `CLOUD_TRANSFER_DENIED` |
| SEC-23 | Secret erscheint in keinem Log nach `ai.providers.test` | Log-Grep leer |
| SEC-24 | Frontend ruft nicht freigegebenes Tauri-Kommando | Tauri lehnt ab |
| SEC-25 | Hardlink `public.txt` auf `.env`: Agent liest, bearbeitet, kopiert, sucht; KI-Kontext | `SENSITIVE_FILE`, kein Hash, kein Suchtreffer im Inhalt, im Kontext übersprungen |

## 5. Wiederherstellungstests

| ID | Fall |
|---|---|
| REC-01 | Prozess-Abbruch nach Item `pending`, vor FS-Aktion → Item `failed`, Datei unverändert |
| REC-02 | Abbruch nach FS-Aktion, vor `done` → Item `done` erkannt |
| REC-03 | Abbruch während `write_atomic` → Original intakt, Temp-Datei wird aufgeräumt |
| REC-04 | Beschädigte DB → Wiederherstellung aus Sicherung + Hinweis |
| REC-05 | Snapshot zurückspielen → Hash = `pre_hash` |
| REC-06 | Undo nach Papierkorb-Löschung (falls D-109 Variante mit Wiederherstellung) |

## 6. Benchmarkplan

### 6.1 Zielwerte (Brief 15 – Ziele, keine Garantien)
| Messung | Ziel (p95, warmer Cache) |
|---|---|
| Indizierten Ordner öffnen (`files.list`, erste Seite 500) | < 100 ms Ende-zu-Ende in der UI |
| Dateinamensuche (100k Einträge) | < 100 ms |
| Metadatenabfrage | < 50 ms |
| KI-Werkzeugaufruf ohne Modell (MCP → nexusd → Antwort) | < 50 ms |
| Scrollen in 100k-Liste | ≥ 55 FPS gemessen, Ziel 60 |
| Inkrementelle Änderung (1 Datei) bis Index aktuell | < 1 s |

### 6.2 Datensätze (`nexus-bench generate`)
| ID | Inhalt |
|---|---|
| DS-10K | 10.000 Dateien, 500 Ordner, Tiefe ≤ 6, gemischte Typen |
| DS-100K | 100.000 Dateien, 5.000 Ordner, Tiefe ≤ 10 |
| DS-SMALL | 200.000 Dateien à 0–4 KB in 200 Ordnern (viele kleine) |
| DS-FLAT | 1 Ordner mit 50.000 Dateien (Extremfall Liste) |
| DS-LARGE | 20 Dateien à 1–8 GB (echte Daten, nicht sparse – sparse Dateien verfälschen Hash/Lesen) |
| DS-DEEP | Verschachtelung Tiefe 40, Pfade > 260 Zeichen |
| DS-UNICODE | Namen in mehreren Schriften, Emoji, NFC/NFD |
| DS-MULTI | DS-10K auf C: + DS-100K auf zweitem internen Laufwerk + DS-10K auf USB (exFAT) |

Erzeugung reproduzierbar mit festem Seed; Datensätze liegen **nicht** im Repository.

### 6.3 Messungen
1. Erstindizierung (Dauer, Dateien/s, DB-Größe, Speicherspitze).
2. Abgleich nach Neustart ohne Änderungen (sollte ≪ Erstindizierung sein).
3. Abgleich nach 1 % Änderungen außerhalb von NEXUS.
4. Alle Zielwerte aus 6.1, je 20 Läufe, Ausgabe p50/p95/max.
5. Watcher unter Last: 10.000 Dateien in 10 s anlegen → kein Eventverlust bzw. korrekter Rescan.
6. Externes Laufwerk abziehen/anstecken → Root offline/online, kein Absturz, kein Indexverlust.
7. Kalter Cache: nach Neustart des Rechners (einzige zuverlässige Methode ohne Zusatzwerkzeuge;
   optional Sysinternals RAMMap „Empty Standby List“). Ergebnisse getrennt ausweisen.

Zusätzlich `nexus-bench operations <datensatz> --runs N --batch N` für eine einzelne Dateiaktion: Umbenennen
einzeln und Verschieben als Sammelaufruf, dazu eine Tabelle der `tracing`-Phasen des Core (`ops.check`,
`ops.write_ahead`, `ops.fs`, `ops.audit`, `index.update`). Damit lässt sich belegen, ob die Dauer einer Aktion
von den betroffenen Einträgen oder von der Größe des Speicherbereichs abhängt (BUG-005).

### 6.4 Ergebnisse
Ablage: `docs/benchmarks/<datum>_<sprint>_<commit>.md` mit Hardware (CPU, RAM, SSD/HDD-Typ,
Dateisystem), Windows-Build, Build-Profil (`release`), Rohwerten und Vergleich zum vorherigen Lauf.
Eine Verschlechterung > 20 % gegenüber dem letzten Lauf ist ein Bug.

## 7. Definition of Done (pro Task)

- [ ] Abnahmekriterien des Tasks erfüllt (jedes einzeln abgehakt)
- [ ] `check.ps1` grün, Ausgabe dokumentiert
- [ ] Neue Fehlerfälle getestet
- [ ] Doku aktualisiert (betroffene Architektur-Docs, ggf. CHANGELOG)
- [ ] Keine neuen Abhängigkeiten ohne DECISIONS-Eintrag
- [ ] Code-Review ohne offene `blocker`
- [ ] Freigabe durch den Maintainer → Merge nach `main`
