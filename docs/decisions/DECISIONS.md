---
title: NEXUS FS – Technische Architekturentscheidungen (ADR-Log)
---

# Technische Entscheidungen

Dieses Log enthält die **technischen** Architekturentscheidungen von NEXUS FS.

- **Status:** `accepted` (gilt) · `proposed` (Vorschlag, gilt noch nicht) · `open` (offene Frage) ·
  `rejected` · `superseded by D-xxx`.
- Nur der Projektinhaber setzt `accepted`/`rejected`. Einträge werden nie gelöscht, nur ergänzt oder ersetzt.
- Code darf nur auf `accepted`-Entscheidungen aufbauen.
- Format: Kontext · Entscheidung · Begründung · Alternativen · Konsequenzen.
- Lücken in der Nummerierung sind gewollt (organisatorische Entscheidungen werden separat geführt).

## Übersicht

| ID | Titel | Status |
|---|---|---|
| D-001 | Windows 11 nativ zuerst | accepted |
| D-002 | Hybride KI-Architektur | accepted |
| D-003 | Native + Managed Storage | accepted |
| D-004 | Dark first | accepted |
| D-005 | Rust-Core enthält die Geschäftslogik | accepted |
| D-006 | Keine Kernel-Treiber in v0.1 | accepted |
| D-007 | SQLite mit WAL und Foreign Keys | accepted |
| D-008 | Technologie-Stack (Basis) | accepted (Änderungsvorschläge D-102, D-115) |
| D-101 | Core-Bibliothek + Hintergrundprozess nexusd | accepted |
| D-102 | Kein Axum/HTTP in v0.1 | accepted |
| D-103 | JSON-RPC 2.0 über Named Pipe | accepted |
| D-104 | 7 Bibliotheks-Crates statt 10 | accepted |
| D-105 | Managed Storage unter %USERPROFILE%\NEXUS | accepted |
| D-106 | Kein USN-Journal in v0.1 | accepted |
| D-107 | KI-Agenten: kein Löschen, Freigabepflicht für Änderungen | accepted |
| D-108 | Snapshot vor jeder Inhaltsänderung | accepted |
| D-109 | Löschen über Windows-Papierkorb | accepted |
| D-110 | schemars als einzige Quelle für TS-Typen und MCP-Schemas | accepted |
| D-111 | Roadmap mit 8 Sprints | accepted |
| D-114 | Zwei FTS5-Tabellen | accepted |
| D-115 | SQLx ohne Compile-Zeit-Makros | accepted |
| D-116 | UI-Tests gemockt, wenige E2E über WebView2-CDP | accepted |
| D-117 | npm als Paketmanager | accepted |
| D-118 | cap-std evaluieren | accepted |
| D-119 | Freigegebenes UI-Design (Akzent Rot) | accepted |
| D-125 | AI Workspace darf Änderungen vorschlagen, nie ausführen | accepted |
| D-126 | Eigene Titelleiste | accepted |
| D-127 | Agentenrechte in der UI als drei Stufen | accepted |
| D-128 | Zusätzliche UI-Daten: Ordnerfarben, Angeheftet, Zuletzt geöffnet | accepted |
| D-120 | BLAKE3 als Hash | accepted |
| D-130 | typescript-eslint als dev-Abhängigkeit | accepted |
| D-131 | Ordnerauswahl über Tauri-Dialog im Host | accepted |
| D-132 | Eigenes Handle-Verfahren statt cap-std | accepted |
| D-134 | nexus-db legt seine eigenen Ordner an | accepted |
| D-136 | Entwicklungswerkzeuge in `tools/` dürfen `std::fs` nutzen | accepted |
| D-137 | Große Ordner: Sortierschlüssel und Abgleich einzelner Einträge | accepted |
| D-138 | Schnittstelle für UI-Daten (`ui.*`) | accepted |
| D-139 | Dateivorschau ohne Ausführung von Inhalten | accepted |
| D-140 | Löschen aus dem Watcher kurz aufschieben | accepted |
| D-141 | Papierkorb über die Windows-Shell-API, Undo eines Löschens manuell | accepted |
| D-142 | Kein Löschen auf Datenträgern ohne Papierkorb | accepted |
| D-143 | `windows-core` als direkte Abhängigkeit neben `windows` | accepted |
| D-146 | Lokale Anbieter und die drei Schlüssel | accepted |
| D-147 | Umsetzung Secrets und Streaming ohne neue Abhängigkeiten | accepted |
| D-149 | Installer für 0.1.0 | accepted |
| D-150 | Keine Code-Signatur in 0.1.0 | accepted |
| D-152 | Cloud-Anbieter in 0.1.0 als experimentell | accepted |

---

### D-001 Windows 11 nativ zuerst — accepted
Native Windows-Entwicklung. Architektur soll Linux/macOS später nicht verbauen, aber keine
Plattformabstraktion in v0.1. Umsetzung: Alles Windows-Spezifische liegt in `nexus-filesystem` und `nexus-ipc`.

### D-002 Hybride KI-Architektur — accepted
Lokale und Cloud-Anbieter über austauschbare Adapter; keine Anbieterbindung; Dateiverwaltung funktioniert
ohne KI; keine Dateiinhalte an externe Anbieter ohne Freigabe.

### D-003 Native + Managed Storage — accepted
Beide als normale Dateien/Ordner, einheitlich in UI, Suche und KI-Schnittstelle.
Pfad des Managed Storage: siehe Vorschlag D-105.

### D-004 Dark first — accepted
Vorläufige Werte aus dem Brief. Endgültiges Design erst nach Referenzbildern → siehe D-119.

### D-005 Rust-Core enthält die Geschäftslogik — accepted
Desktop, CLI und MCP nutzen dieselben Core-Funktionen; keine doppelte Dateiverwaltung.

### D-006 Keine Kernel-Minifilter-Treiber in v0.1 — accepted

### D-007 SQLite mit WAL und Foreign Keys — accepted
DB speichert nur Index und Verwaltungsinformationen.

### D-008 Technologie-Stack — accepted (Basis)
Tauri 2, React, TypeScript, Tailwind CSS, Rust, SQLite, SQLx, FTS5, Clap, MCP, Rust-Tests, Playwright.
Axum siehe D-102. Nutzung von SQLx siehe D-115.

### D-101 Core-Bibliothek + Hintergrundprozess `nexusd` — accepted
- **Kontext:** CLI und MCP müssen ohne geöffnete Desktop-App funktionieren. SQLite verträgt nur einen
  Schreiber sauber; Watcher, Sperren und Rechte brauchen eine zentrale Instanz.
- **Entscheidung:** Geschäftslogik in Crate `nexus-core`. Ein Prozess `nexusd` pro Benutzer hostet ihn
  und ist einziger Schreiber. Clients (Desktop, CLI, MCP) sprechen über `nexus-ipc`.
  Sprint 1–5: Core läuft In-Process in der Desktop-App (gleicher Vertrag, `InProcessTransport`);
  CLI nur lesend. Sprint 6: Umstieg auf `nexusd` + Named Pipe.
- **Begründung:** einzige Option, die alle Anforderungen erfüllt (ARCHITECTURE.md 4.1).
  Gestaffelte Einführung hält Sprint 1–5 einfach.
- **Alternativen:** Core nur in Tauri (CLI/MCP ohne App unmöglich); jeder Prozess lädt Core
  (mehrere Schreiber, doppelte Watcher); Windows-Dienst (läuft mit falschen Rechten).
- **Konsequenzen:** Prozessstart-Logik und Pipe-Sicherheit nötig (Sprint 6). Clients brauchen Fehlerbehandlung
  für „Dienst nicht erreichbar“.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-102 Kein Axum/HTTP-Server in v0.1 — accepted
- **Kontext:** Brief sieht Axum für die API vor.
- **Entscheidung:** v0.1 ohne HTTP-Server. Kommunikation nur über Named Pipe.
- **Begründung:** Lokaler Port ist für jeden Prozess und Browser erreichbar (CSRF, DNS-Rebinding),
  bräuchte Token-Auth, kann Firewall-Dialoge auslösen. Pipe mit Benutzer-ACL ist sicherer und einfacher.
- **Alternativen:** Axum auf 127.0.0.1 mit Token; Axum über Pipe (hyper kann das, bringt aber keinen Vorteil).
- **Konsequenzen:** Eine Abhängigkeit weniger. Falls später Fremdintegration nötig ist, neue Entscheidung.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-103 JSON-RPC 2.0 über Named Pipe — accepted
- **Entscheidung:** Nachrichtenformat JSON-RPC 2.0, eine Nachricht pro Zeile, Pipe pro Benutzer-SID.
- **Begründung:** einfach, menschenlesbar, debugbar, gleiches Grundformat wie MCP.
- **Alternativen:** gRPC (schwer, Codegen), eigenes Binärformat (unnötig).
- **Konsequenzen:** JSON-Overhead; bei 500 Einträgen pro Seite unkritisch (Benchmark prüft).
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-104 7 Bibliotheks-Crates statt 10 — accepted
- **Entscheidung:** `nexus-protocol`, `nexus-filesystem`, `nexus-db`, `nexus-index`, `nexus-ai`, `nexus-core`,
  `nexus-ipc` + Programme `nexusd`, `nexus-cli`, `nexus-mcp`, Desktop. Zuordnung: ARCHITECTURE.md 3.
- **Begründung:** Brief verlangt „modular, aber nicht künstlich kompliziert“. Operations/Permissions müssen
  transaktional zusammenarbeiten → Module im Core statt eigene Crates.
- **Konsequenzen:** `nexus-core` wird das größte Crate; interne Modulgrenzen werden im Review geprüft.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-105 Managed Storage unter `%USERPROFILE%\NEXUS` — accepted
- **Kontext:** Brief: `%LOCALAPPDATA%\NEXUS\managed`.
- **Entscheidung:** Benutzerdateien standardmäßig in `%USERPROFILE%\NEXUS\` (bei Einrichtung änderbar).
  Laufzeitdaten (DB, Cache, Logs, Snapshots, Backups) bleiben in `%LOCALAPPDATA%\NEXUS\`.
- **Begründung:** `AppData` ist versteckt, wird vom Windows-Dateiversionsverlauf standardmäßig nicht gesichert
  und von Deinstallationsroutinen/Aufräumtools oft gelöscht. Benutzerdateien gehören dort nicht hin.
- **Alternativen:** Brief-Variante; `Documents\NEXUS` (kann durch OneDrive-Ordnersicherung umgeleitet sein –
  das wäre eine ungewollte Cloud-Übertragung).
- **Konsequenzen:** Installer darf `%USERPROFILE%\NEXUS` nie löschen.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-106 Kein USN-Journal in v0.1 — accepted
- **Kontext:** Brief nennt USN-Journal als Untersuchungsthema.
- **Entscheidung:** v0.1 nutzt `ReadDirectoryChangesW` (über Crate `notify`) während der Laufzeit und
  Abgleich (Reconciliation) beim Start/bei Überlauf.
- **Begründung:** Lesen des USN-Journals erfordert ein Volume-Handle und damit in der Regel Adminrechte.
  Ein dauerhaft erhöht laufender Prozess widerspricht dem Sicherheitsziel. exFAT/FAT haben ohnehin kein Journal.
- **Alternativen:** Elevated Helper-Dienst nur für USN (v0.2+ prüfen).
- **Konsequenzen:** Abgleich beim Start kostet bei 100k Dateien einige Sekunden (Benchmark misst das).
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-107 Agenten: kein Löschen, Freigabepflicht für Änderungen — accepted
- **Entscheidung:** In v0.1 kann `filesystem.delete` keinem Agenten erteilt werden. `create`, `modify`, `move`
  sind für Agenten standardmäßig `approval_required`. Mensch kann pro Root auf `allow` stellen.
- **Begründung:** Prompt-Injection über gelesene Dateien; Halluzinationen. Menschliche Freigabe ist die
  wirksamste Gegenmaßnahme.
- **Konsequenzen:** Agenten-Workflows sind langsamer; Freigabe-UI wird Pflichtbestandteil von Sprint 6.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-108 Snapshot vor jeder Inhaltsänderung — accepted
- **Entscheidung:** Vor Überschreiben/Bearbeiten durch NEXUS wird das Original nach
  `%LOCALAPPDATA%\NEXUS\safety\snapshots\` kopiert. Aufbewahrung 30 Tage / 5 GB (FIFO).
  Dateien > 512 MB: kein Snapshot, Änderung nur mit ausdrücklicher Bestätigung, für Agenten verboten.
- **Begründung:** Brief: „Undo ist kein Backup – Wiederherstellung auch für Inhalte“.
- **Alternativen:** Volume Shadow Copy (Adminrechte), ReFS-Block-Clone (nur ReFS, später).
- **Konsequenzen:** Plattenplatz auf C:. Einstellungen zeigen Verbrauch.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-109 Löschen über Windows-Papierkorb — accepted
- **Entscheidung:** `files.delete` legt in den Papierkorb (`IFileOperation` mit Recycle-Flag bzw. Crate `trash`).
  Undo versucht Wiederherstellung aus dem Papierkorb (Crate `trash` bietet unter Windows Auflisten/Wiederherstellen –
  in Sprint 5 verifizieren). Gelingt das nicht, ist Undo für Löschen „manuell über Papierkorb“.
- **Alternativen:** Eigener NEXUS-Papierkorb (Kopieren über Laufwerksgrenzen, Platzbedarf).
- **Konsequenzen:** Wechseldatenträger ohne Papierkorb → Sonderfall SECURITY.md 5.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-110 schemars als einzige Quelle für Schemas — accepted
- **Entscheidung:** Rust-Typen in `nexus-protocol` leiten `JsonSchema` ab. Daraus werden
  (a) TypeScript-Typen für das Frontend (`json-schema-to-typescript`) und (b) MCP-Eingabeschemas erzeugt.
- **Begründung:** Eine Quelle, kein Auseinanderlaufen von Rust- und TS-Typen. Eine Abhängigkeit deckt zwei Bedürfnisse ab.
- **Alternativen:** `ts-rs` oder `specta` (nur TS, nicht MCP), handgeschriebene Typen (fehleranfällig).
- **Konsequenzen:** Generierte Dateien werden eingecheckt; `check.ps1` prüft Aktualität.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-111 Roadmap mit 8 Sprints — accepted
- **Kontext:** Brief-Roadmap implementiert Umbenennen/Verschieben in Sprint 2, Protokoll/Undo erst in Sprint 5.
- **Entscheidung:** Neue Reihenfolge (siehe README → Roadmap): S1 Fundament · S2 DB, Roots, File Engine lesend ·
  S3 Index & Watcher · S4 Suche & Navigation · S5 Operations & Safety (alle Schreiboperationen) ·
  S6 nexusd, IPC, MCP, Rechte, Freigaben · S7 AI Gateway ausgehend · S8 Qualität & Release.
- **Begründung:** Keine Schreiboperation ohne Protokoll/Undo/Snapshot; DB vor Roots, weil Roots gespeichert werden;
  MCP braucht nexusd; ausgehende KI ist am wenigsten kritisch.
- **Konsequenzen:** Ein Sprint mehr; dafür kein Umbau von Schreibcode.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-114 Zwei FTS5-Tabellen — accepted
- **Entscheidung:** `file_name_fts` (trigram, external content) und `file_content_fts` (contentless_delete).
- **Begründung:** Teilstring-Namenssuche < 100 ms braucht trigram; Inhalt soll nicht dupliziert werden.
- **Konsequenzen:** Keine Snippets aus der DB; Voraussetzung SQLite ≥ 3.43 (in Task S2-01 prüfen).
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-115 SQLx ohne Compile-Zeit-Makros — accepted
- **Entscheidung:** `sqlx::query`/`query_as` mit Laufzeitprüfung, abgesichert durch Repository-Tests.
- **Begründung:** `query!`-Makros brauchen beim Kompilieren eine DB (`DATABASE_URL`) oder einen gepflegten
  Offline-Cache (`cargo sqlx prepare`). Das ist eine häufige Fehlerquelle bei wechselnden
  Entwicklungsumgebungen und portablen Pfaden.
- **Alternativen:** Makros + `.sqlx`-Offline-Cache; `rusqlite` statt SQLx (synchron, einfacher – aber Stackwechsel).
- **Konsequenzen:** SQL-Fehler fallen erst im Test auf → jede Abfrage braucht einen Test.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-116 Teststrategie Frontend — accepted
Siehe TESTING.md 2. Playwright gegen Vite mit Mock-Transport; wenige E2E per CDP an WebView2.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-117 npm als Paketmanager — accepted
- **Begründung:** In Node.js enthalten, ein Werkzeug weniger; pnpm-Hardlinks funktionieren nicht über
  Laufwerksgrenzen (USB ↔ C:). `package-lock.json` wird eingecheckt.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-118 cap-std evaluieren — accepted
- **Entscheidung:** In Sprint 2 (Task S2-03) prüfen, ob `cap-std` unter Windows das Verfahren aus
  SECURITY.md 4.2 vollständig abdeckt (Junctions, lange Pfade, Rename am Handle). Ergebnis als neuer
  Eintrag D-1xx. Bis dahin keine eigene Implementierung beginnen.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-119 Freigegebenes UI-Design — accepted
- **Entscheidung:** Das vom Projektinhaber erstellte UI-Design ist verbindlich. Die App soll ihm so
  genau wie möglich entsprechen. Beschreibung: `docs/ui/UI_SPEC.md`, Bilder: `docs/ui/screens/`,
  Werte: `design/tokens.json`, Icons: `design/icons/`.
- **Regeln für Rot:** nur aktiver Navigationsindikator (mit Glow), Fokusrahmen, Primärknopf, Badges für
  ausstehende Freigaben; Auswahl ist neutral; Fehler/Löschen nie nur über Farbe.
- **Konsequenzen:** Die frühere, aus Referenzbildern abgeleitete Token-Version (0.x) ist ersetzt.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-125 AI Workspace darf Änderungen vorschlagen, nie ausführen — accepted
- **Kontext:** ARCHITECTURE.md 8.2 sah vor, dass das interne Modell nur Text liefert. Das Design zeigt Vorschläge
  („Proposed: move 6 assets … sent to Activity for your approval“).
- **Entscheidung:** Antworten des internen Modells dürfen strukturierte **Vorschläge** enthalten. Der Core legt
  daraus eine Operation mit Principal `ai:workspace` und Status `pending_approval` an. Ausgeführt wird erst nach
  Freigabe im Activity-Bereich – genau wie bei externen Agenten. Löschen ist auch hier ausgeschlossen.
- **Begründung:** Gleicher sicherer Weg wie bei MCP-Agenten; keine zweite Ausführungslogik.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04 (über das freigegebene Design).

### D-126 Eigene Titelleiste — accepted
- **Entscheidung:** Tauri-Fenster ohne Systemrahmen (`decorations: false`), eigene Titelleiste mit Ziehbereich
  und Windows-Fensterknöpfen (UI_SPEC.md 2). Fenster-Schatten/runde Ecken per Windows-11-Stil.
- **Konsequenzen:** Doppelklick (Maximieren), Andocken (Snap Layouts beim Hover auf Maximieren, soweit Tauri es
  unterstützt) und Tastatur (Alt+F4) müssen getestet werden.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04 (über das freigegebene Design).

### D-127 Agentenrechte in der UI als drei Stufen — accepted
- **Entscheidung:** Die UI zeigt pro Ordner und Agent **No access | Read | Read + propose changes**. Abbildung auf
  Grants (SECURITY.md 3.1): *No access* = keine Zeile; *Read* = `read`+`search` `allow`;
  *Read + propose changes* = zusätzlich `create`, `modify`, `move` mit `approval_required` sowie Tag-Änderungen
  mit Freigabe. Feinere Rechte bleiben über die API möglich, werden in v0.1 aber nicht angezeigt.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04 (über das freigegebene Design).

### D-128 Zusätzliche UI-Daten — accepted
- **Entscheidung:** Neue Tabellen für Ordnerfarben, angeheftete Ordner und zuletzt geöffnete Ordner
  (DATABASE.md 6.20, Migration in Sprint 4); Einstellung `user.display_name` für die Begrüßung.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04 (über das freigegebene Design).

### D-120 BLAKE3 als Hash — accepted
- **Begründung:** deutlich schneller als SHA-256 bei großen Dateien; nur für Integrität/Konflikterkennung,
  nicht für Kryptografie gegenüber Dritten. Format nach außen `blake3:<hex>`, damit später wechselbar.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-04.

### D-130 typescript-eslint als dev-Abhängigkeit — accepted
- **Kontext:** Das Frontend ist in TypeScript geschrieben; ESLint allein kann `.ts`/`.tsx` nicht parsen.
  Seit S1-11 ist `npm run lint` ein Sammelbefehl aus ESLint und der Farbprüfung.
- **Entscheidung:** `typescript-eslint` wird als dev-Abhängigkeit in `apps/desktop` verwendet, zusammen
  mit `eslint`. Regelsatz zunächst `recommended` ohne typbasiertes Linting.
- **Begründung:** ESLint soll den vorhandenen TypeScript-Code prüfen; `typescript-eslint` ist die
  offizielle Integration dafür. Ohne sie bliebe Linting auf JavaScript beschränkt.
- **Alternativen:** Kein Linting (nur Farbprüfung und `tsc --noEmit`); ESLint ohne TypeScript-Parser
  (für `.ts`/`.tsx` unbrauchbar).
- **Konsequenzen:** Eine zusätzliche dev-Abhängigkeit neben `eslint` (in ARCHITECTURE.md 11 ergänzt).
  Typbasierte Regeln und React-Hooks-Regeln sind nicht enthalten und brauchen einen eigenen Beschluss.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-08.

### D-131 Ordnerauswahl über Tauri-Dialog im Host — accepted
- **Kontext:** Ab Sprint 2 fügt der Benutzer Speicherbereiche hinzu. Dafür braucht die App den Windows-Ordnerdialog.
  Das Frontend darf laut SECURITY.md 11 keine System-Plugins nutzen und spricht den Core nur über `nexus_call` an.
- **Entscheidung:** Das offizielle Tauri-Plugin `tauri-plugin-dialog` wird **nur im Rust-Host** verwendet.
  Der Host stellt ein zweites, eng begrenztes Kommando `pick_folder() -> Option<String>` bereit, das den
  Ordnerdialog öffnet und den gewählten Pfad zurückgibt. Das Frontend erhält **keine** `dialog:*`-Permission und
  importiert das Plugin nicht. Den Speicherbereich legt das Frontend anschließend über `roots.add` an.
- **Begründung:** Der native Dialog ist für Benutzer vertraut und zeigt nur, was der Benutzer selbst auswählt.
  Die Prüfung des Pfades (Überlappung, Systemordner) bleibt vollständig im Core.
- **Alternativen:** Pfad als Textfeld eintippen (fehleranfällig, schlechte Bedienung); eigener Dialog über die
  Windows-API (`IFileOpenDialog`) im Host (mehr unsicherer Code für dasselbe Ergebnis); Plugin im Frontend freigeben
  (widerspricht SECURITY.md 11).
- **Konsequenzen:** Neue Abhängigkeit `tauri-plugin-dialog` (nur `apps/desktop/src-tauri`), Eintrag in ARCHITECTURE.md 11.
  Zweites Tauri-Kommando neben `nexus_call`; die Capability-Datei erlaubt nur dieses eine zusätzliche Kommando.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-08.

### D-132 Eigenes Handle-Verfahren statt cap-std — accepted
- **Kontext:** D-118 verlangt die Prüfung, ob `cap-std` das Verfahren aus SECURITY.md 4.2 unter Windows vollständig
  abdeckt. Getestet wurde `cap-std` 4.0.3 in S2-03 auf NTFS mit echten Junctions und Symlinks.
- **Entscheidung:** `nexus-filesystem` setzt SECURITY.md 4.2 selbst um. Jede Pfadkomponente wird mit `NtCreateFile` relativ
  zum Handle des Elternordners und mit `FILE_OPEN_REPARSE_POINT` geöffnet. Umbenennen, Auflisten und Metadaten laufen am
  Handle. `cap-std` wird keine Abhängigkeit.
- **Begründung:** `cap-std` verhinderte im Test jeden Ausbruch aus dem Root, erfüllt aber die NEXUS-Regeln nicht:
  1. Relativen Symlinks innerhalb des Roots folgt es in der Mitte eines Pfads immer, auch beim Schreiben. Abschalten lässt sich
     das nur für die letzte Komponente. NEXUS verlangt `REPARSE_POINT_DENIED`.
  2. Links mit absolutem Ziel lehnt es immer ab. Junctions haben stets absolute Ziele, das Folgen in einen anderen erlaubten Root
     (`follow_reparse_points = 1`) ist damit nicht möglich.
  3. Umbenennen und Löschen laufen unter Windows über den Pfadtext statt am Handle. Bei Namen mit Punkt am Ende traf das im Test die
     **falsche Datei**: `rename("twin.")` und `remove_file("twin.")` wirkten auf `twin`.
  4. Offene Ordner lassen sich von anderen Programmen nicht umbenennen, solange `cap-std` sie hält.
- **Alternativen:** `cap-std` nur zum Öffnen und eigene Funktionen am Handle (Punkte 1, 2 und 4 bleiben; SECURITY.md 4.2 verbietet das
  Mischen); `cap-std` mit gelockerten Regeln (schwächere Zusagen); Änderungen an `cap-std` beitragen (Zeitpunkt und Annahme ungewiss).
- **Konsequenzen:** Mehr eigener `unsafe`-Code und volle Verantwortung für die Sicherheit. Deshalb: ein kleines, abgeschlossenes
  Modul, `// SAFETY:` an jeder Stelle und SEC-01 bis SEC-07, SEC-12, SEC-13 und SEC-15 als Pflichttests. OneDrive-Platzhalter, ReFS und
  exFAT sind noch nicht geprüft.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-08.

### D-134 nexus-db legt seine eigenen Ordner an — accepted
- **Kontext:** Direkter Dateizugriff ist `nexus-filesystem` vorbehalten. `nexus-db` muss aber die Ordner für Datenbank und Sicherungen
  anlegen und darf `nexus-filesystem` nicht verwenden (ARCHITECTURE.md 3.1).
- **Entscheidung:** `nexus-db` darf in `backup.rs` mit `std::fs::create_dir_all` den Elternordner der Datenbank und einer Sicherung anlegen und prüfen, ob
  eine Sicherungsdatei existiert. Mehr nicht.
- **Begründung:** Es geht nur um Ordner von NEXUS selbst. Benutzerdateien sind nie betroffen.
- **Alternativen:** Ordner vom Aufrufer anlegen lassen (verteilt dieselbe Aufgabe auf mehrere Stellen); Abhängigkeit auf `nexus-filesystem` (widerspricht 3.1).
- **Konsequenzen:** Jeder weitere `std::fs`-Aufruf in `nexus-db` braucht einen eigenen Beschluss.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-08.

### D-136 Entwicklungswerkzeuge in `tools/` dürfen `std::fs` nutzen — accepted
- **Kontext:** Direkter Dateizugriff ist `nexus-filesystem` vorbehalten. `nexus-bench` (S3-09) erzeugt Testdatensätze, ändert sie für
  Messungen und legt einen eigenen temporären Datenordner an. Es ist kein Teil des Produkts und wird nicht ausgeliefert.
- **Entscheidung:** Programme unter `tools/` dürfen `std::fs` direkt verwenden, solange sie nur in Ordnern schreiben, die beim Aufruf
  ausdrücklich angegeben werden oder die sie selbst angelegt haben. `nexus-bench generate` schreibt nur in einen leeren Zielordner.
- **Begründung:** Die Regel schützt Benutzerdateien vor Fehlern im Produkt. Werkzeuge arbeiten nur mit eigenen Testdaten;
  der Umweg über `nexus-filesystem` brächte keinen Schutz, aber eine neue Abhängigkeitskante.
- **Alternativen:** Dateizugriffe über `nexus-filesystem` (neue Kante `tools → nexus-filesystem`, keine zusätzliche Sicherheit).
- **Konsequenzen:** Crates unter `crates/` und Programme unter `bins/` und `apps/` bleiben an die Regel gebunden.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-09.

### D-137 Große Ordner: Sortierschlüssel und Abgleich einzelner Einträge — accepted
- **Kontext:** Benchmark Sprint 3: In einem Ordner mit 100.000 Einträgen braucht `files.list` p95 1,57 s und eine geänderte Datei
  p95 49,6 s bis zum Index. Die natürliche Sortierung läuft nur im Core, deshalb werden alle Kinder geladen; jedes Watcher-Ereignis
  liest den ganzen Ordner neu.
- **Entscheidung:**
  1. `file_entries` erhält die Spalte `sort_key` (natürlicher Sortierschlüssel, Bytevergleich = `natural_cmp`) mit Indizes je
     Sortierung (Migration 0003). `files.list` sortiert und paginiert aus dem Index in SQL.
  2. Watcher-Ereignisse mit konkretem Pfad gleichen nur diesen Eintrag ab. Ein einzelner Eintrag darf gelöscht werden, wenn ein
     gezielter Abruf genau dieses Pfads `NotFound` ergibt **und** der Elternordner lesbar ist. Ergänzung von DATABASE.md 11; die Regel
     „Löschen nur nach vollständig gelesenem Elternordner“ gilt weiter für Ordner- und Root-Abgleiche.
- **Begründung:** Beides behebt die Ursache, nicht das Symptom; der Index liest weiterhin selbst nach und vertraut keinem Ereignis.
- **Alternativen:** Sortierung im Core mit Zwischenspeicher je Ordner (Speicher, Ungültigwerden schwierig); Sortierung nach `name_key`
  statt natürlich (widerspricht der Entscheidung vom 2026-12-09); nur Ordner-Abgleich beschleunigen (bleibt linear).
- **Konsequenzen:** Jeder Schreibweg muss `sort_key` setzen; ein Property-Test sichert die Gleichheit mit `natural_cmp`.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-10.

### D-138 Schnittstelle für UI-Daten (`ui.*`) — accepted
- **Kontext:** D-128 legt Tabellen für Ordnerfarben, Angeheftet und Zuletzt geöffnet fest, aber keine Methoden.
- **Entscheidung:** Neue Methoden, nur für `user:*`: `ui.appearance.set {target, color}`, `ui.pins.list`, `ui.pins.add {target, placement?}`,
  `ui.pins.remove {target}`, `ui.pins.reorder {entry_ids[]}`, `ui.recent.list {limit?}`, `ui.recent.touch {target}`. `target` ist ein
  `PathRef`; das Ziel muss im Index sein. `files.list` und `files.get_metadata` liefern `color` und `tags` mit.
- **Begründung:** Eigener Namensraum trennt reine Oberflächendaten von Dateioperationen und von Agentenrechten.
- **Alternativen:** Speicherung nur im Frontend (geht beim Neuinstallieren verloren, nicht zwischen Clients teilbar); Teil von `settings.*`
  (Einträge sind dateibezogen und brauchen Fremdschlüssel).
- **Konsequenzen:** Protokoll bleibt 1.x (nur neue Methoden und optionale Felder).
- Entschieden von/am: Projektinhaber (Leon), 2026-12-10.

### D-139 Dateivorschau ohne Ausführung von Inhalten — accepted
- **Kontext:** SECURITY.md 11 verlangt, dass HTML/SVG aus Benutzerdateien nie im App-Kontext ausgeführt werden; die genaue Regel war
  für Sprint 4 offen.
- **Entscheidung:** Die Vorschau zeigt nur Text (als reinen Text, auch HTML, SVG und Markdown) und Rasterbilder (`png`, `jpg`, `jpeg`,
  `gif`, `webp`, `bmp`, `ico`, bis 8 MiB) als `data:`-URL in `<img>`. SVG zusätzlich als Bild nur über `<img>` (dort führt der Browser
  keine Skripte aus) und nur bis 1 MiB. Keine `iframe`, kein `dangerouslySetInnerHTML`, keine PDF- oder Office-Vorschau in v0.1.
- **Begründung:** `<img>` und Text sind die einzigen Darstellungen, die keinen Code aus der Datei ausführen; die CSP erlaubt `data:` für
  Bilder bereits.
- **Alternativen:** `iframe sandbox` (mehr Angriffsfläche, kaum Nutzen für v0.1); Vorschau im Host als Bild rendern (aufwendig).
- **Konsequenzen:** Eine Prüfung im Build verhindert `iframe` und `dangerouslySetInnerHTML` in der Vorschau.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-10.

---

### D-140 Löschen aus dem Watcher kurz aufschieben — accepted
- **Kontext:** Windows meldet ein Umbenennen als zwei Ereignisse (alter Name, neuer Name). Unter Last können sie in getrennten
  Watcher-Batches ankommen. Der Einzeleintrags-Abgleich (D-137) löschte den Eintrag beim alten Namen sofort; der neue Name wurde
  dann als neue Datei mit neuer `uid` angelegt, und Tags, Ordnerfarbe und Anheftung gingen verloren.
- **Entscheidung:**
  1. Meldet der Watcher eine **Datei** als verschwunden und hat ihr Eintrag eine `fs_file_id` auf einem Volume mit stabilen
     Datei-IDs, wird sie nicht sofort gelöscht, sondern als ausstehende Löschung vorgemerkt.
  2. Taucht dieselbe Datei innerhalb der Frist unter einem anderen Pfad auf, wird der Eintrag über die `fs_file_id` verschoben;
     `uid`, Tags, Farbe und Anheftung bleiben.
  3. Nach Ablauf der Frist (2 Sekunden) wird der alte Pfad erneut geprüft und erst dann gelöscht, wenn er weiterhin fehlt.
  4. Einträge ohne `fs_file_id` und Volumes ohne stabile Datei-IDs werden wie bisher sofort gelöscht. Ordner werden wie bisher über
     den Abgleich des Elternordners behandelt.
- **Begründung:** Deckt Umbenennen und Verschieben in einen anderen Ordner ab und behält den schnellen Einzeleintrags-Abgleich.
- **Alternativen:** Bei jedem verschwundenen Eintrag den Elternordner abgleichen (langsam in sehr großen Ordnern, hilft nicht beim
  Verschieben zwischen Ordnern); Einträge nur als fehlend markieren statt löschen (größerer Eingriff in Schema und Abgleich).
- **Nachteile:** Eine wirklich gelöschte Datei bleibt bis zu etwa 2 Sekunden in Liste und Suche sichtbar. Endet die App in diesem
  Fenster, räumt der Abgleich beim nächsten Start auf. Ein unter Last in einen anderen Elternordner verschobener **Ordner** ist seit
  Sprint 5 ebenfalls abgedeckt: Fehlt er am alten Pfad, wird seine Löschung wie bei einer Datei aufgeschoben, und der Elternabgleich
  verschiebt den Teilbaum nach der Frist über die `fs_file_id`.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-11.

---

### D-141 Papierkorb über die Windows-Shell-API, Undo eines Löschens manuell — accepted
- **Kontext:** D-109 legt fest, dass NEXUS nur in den Windows-Papierkorb löscht, und lässt offen, ob dafür das Crate `trash` oder die
  Shell-API genutzt wird und ob Undo eine gelöschte Datei automatisch aus dem Papierkorb zurückholt.
- **Entscheidung:**
  1. `files.delete` nutzt `IFileOperation` mit `FOFX_RECYCLEONDELETE` über das bereits freigegebene Crate `windows` (ohne Dialog,
     ohne Nachfrage der Shell). Kein zusätzliches Crate.
  2. Undo einer Löschung ist in v0.1 **nicht automatisch**: `ops.undo` antwortet `UNDO_NOT_POSSIBLE` mit
     `reason = "restore_from_recycle_bin"`; die Oberfläche erklärt, wie man die Datei im Windows-Papierkorb wiederherstellt.
     Alle anderen Operationen (Anlegen, Umbenennen, Verschieben, Kopieren, Bearbeiten) bleiben automatisch rückgängig zu machen.
- **Begründung:** Keine neue Abhängigkeit; das Zurückholen aus dem Papierkorb müsste den Papierkorb über die Shell durchsuchen und
  Dateien eindeutig zuordnen (gleiche Namen, mehrere Löschungen) – fehleranfällig und für v0.1 nicht nötig, weil Windows das
  Wiederherstellen selbst sicher anbietet.
- **Alternativen:** Crate `trash` mit Auflisten und Wiederherstellen (neue Abhängigkeit, Zuordnung bleibt unscharf); eigener
  NEXUS-Papierkorb (Kopieren über Laufwerksgrenzen, Platzbedarf).
- **Konsequenzen:** REC-06 entfällt für v0.1; der Testplan prüft das Wiederherstellen über den Windows-Papierkorb von Hand.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-12.

---

### D-142 Kein Löschen auf Datenträgern ohne Papierkorb — accepted
- **Kontext:** SECURITY.md 5 erlaubt auf Wechseldatenträgern ohne Papierkorb ein endgültiges Löschen nach Bestätigung und mit Snapshot.
- **Entscheidung:** In v0.1 lehnt NEXUS das Löschen auf Datenträgern ohne Papierkorb ab (`NOT_SUPPORTED`,
  `details.reason = "no_recycle_bin"`). Die Oberfläche erklärt, dass die Datei im Windows-Explorer gelöscht werden kann.
  SECURITY.md 5 wird entsprechend angepasst.
- **Begründung:** NEXUS löscht dann nie endgültig – eine einfache, prüfbare Regel ohne Sonderweg über Snapshots und
  Bestätigungsdialoge. Der Nutzen ist gering, das Risiko eines unwiderruflichen Fehlers hoch.
- **Alternativen:** Endgültiges Löschen mit Bestätigung und Snapshot (SECURITY.md 5 bisher).
- **Konsequenzen:** Auf USB-Sticks ohne Papierkorb kann NEXUS nicht löschen; alle anderen Aktionen funktionieren.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-12.

### D-143 `windows-core` als direkte Abhängigkeit neben `windows` — accepted
- **Kontext:** Damit NEXUS beim Löschen nie still endgültig löscht (D-142), meldet `nexus-filesystem` bei `IFileOperation` einen
  eigenen `IFileOperationProgressSink` an. Das Makro `windows::core::implement` dafür verweist auf `::windows_core`, das deshalb
  direkt eingetragen sein muss.
- **Entscheidung:** `nexus-filesystem` darf `windows-core` direkt verwenden, immer in derselben Version wie `windows`.
- **Begründung:** Die Bibliothek gehört zur `windows`-Familie und war schon im Lockfile; es kommt kein neuer fremder Code hinzu.
- **Alternativen:** Die COM-Schnittstelle von Hand ohne Makro umsetzen – deutlich mehr `unsafe`-Code und Fehlerquellen.
- **Konsequenzen:** ARCHITECTURE.md 4 und 11 nennen `windows-core`. Beim Aktualisieren von `windows` wird `windows-core` mitgezogen.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-12.

### D-144 `rmcp` als MCP-SDK — accepted
- **Kontext:** `nexus-mcp` (Sprint 6) braucht eine MCP-Implementierung. ARCHITECTURE.md 11 nennt `rmcp` mit dem Hinweis, die Version
  bei Bedarf zu prüfen.
- **Entscheidung:** `rmcp` 3.x, nur in `bins/nexus-mcp`, mit `default-features = false` und ausschließlich den Features `server`,
  `macros`, `transport-io` und `schemars`. Transport nur stdio: Der MCP-Client startet `nexus-mcp` als Kindprozess.
- **Begründung:** Offizielles Rust-SDK des Model Context Protocol; nutzt `schemars` 1 wie das übrige Projekt, sodass die
  Werkzeug-Schemas direkt aus `nexus-protocol` entstehen (D-110).
- **Alternativen:** MCP von Hand über JSON-RPC – mehr eigener Protokollcode, der mit der Spezifikation Schritt halten müsste.
- **Konsequenzen:** Kein HTTP-Transport, kein OAuth in v0.1. Die genaue Version und die transitiven Abhängigkeiten werden bei der
  Umsetzung geprüft und dokumentiert.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-13.

### D-145 Menschen-Principals ohne Rechte-Einträge — accepted
- **Kontext:** DATABASE.md 6.13 sah vor, dass `user:*`-Principals beim Anlegen eines Roots automatisch alle Rechte als Zeilen in
  `permission_grants` erhalten.
- **Entscheidung:** Menschen (`user:*`) haben im Code alle Rechte; `permission_grants` enthält nur Einträge für Agenten. Methoden,
  die nur `user:desktop` darf (`approvals.decide`, `grants.*`, `profiles.*`), bleiben für `user:cli` gesperrt.
- **Begründung:** Eine fehlende oder beschädigte Zeile kann den Menschen nicht aus seinen eigenen Dateien aussperren; die Migration
  braucht keine Nachträge für bestehende Roots.
- **Alternativen:** Zeilen für Menschen wie ursprünglich geplant – mehr Daten ohne Nutzen und ein zusätzlicher Fehlerfall.
- **Konsequenzen:** DATABASE.md 6.13 wird mit der Migration 0005 angepasst.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-13.

### D-146 Lokale Anbieter und die drei Schlüssel — accepted
- **Kontext:** SECURITY.md 8 war bei lokalen Anbietern mehrdeutig: Ein Root-Schalter namens „Cloud erlaubt“ wäre
  für Ollama irreführend, obwohl nichts den PC verlässt.
- **Entscheidung:** Ein Anbieter gilt nur dann als lokal, wenn `locality = local` **und** die URL auf Loopback zeigt
  (`127.0.0.1`, `::1`, `localhost`); sonst wird er überall wie `cloud` behandelt (`effective_locality = cloud`).
  Für lokale Anbieter gilt nur Schlüssel 1 (`allow_file_content = 1` am Anbieter); Schlüssel 2 (Root
  `ai_cloud_allowed`) und 3 (ausdrückliche Bestätigung) entfallen, weil nichts den PC verlässt. Die Vorschau
  „Before you send“ wird trotzdem immer angezeigt. Schutzliste, Größengrenze und Audit (`provider_used`) gelten
  immer.
- **Begründung:** Klare Trennung zwischen lokalem und Cloud-Datenfluss ohne irreführenden Root-Schalter.
- **Alternativen:** Drei Schlüssel auch für lokale Anbieter verlangen – erschwert lokale Modelle ohne Sicherheitsgewinn.
- **Konsequenzen:** Der letzte Satz in SECURITY.md 8 wird entsprechend klargestellt.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-17 mit der Freigabe von Sprint 7.

### D-147 Umsetzung Secrets und Streaming ohne neue Abhängigkeiten — accepted
- **Kontext:** API-Schlüssel müssen im Windows Credential Manager liegen und während der Arbeit nie geloggt,
  zurückgegeben oder gespeichert werden; der Adapter soll Antworten streamen, ohne weitere Crates einzubauen.
- **Entscheidung:**
  - `nexus-ai` definiert ein Trait `SecretStore` (`get`, `set`, `delete`) mit `KeyringStore` (Crate `keyring`, nur
    Windows-Backend, Zielname `NEXUS/ai-provider/<provider_id>`) und `MemorySecretStore` für Tests. Der Core bekommt
    den Store beim Start übergeben; nur `nexusd` nutzt `KeyringStore`.
  - Der Schlüssel kommt über die neue Methode `ai.providers.set_secret {provider_id, secret}` (nur `user:desktop`)
    zu `nexusd` und wird nie zurückgegeben (`ai.providers.list` → nur `has_secret`). Das Parameter-Logging von
    `nexusd`/`nexus-ipc` schwärzt das Feld `secret` und jeden `Authorization`-Header.
  - Streaming über `tokio::sync::mpsc` (Adapter liest `reqwest::Response::chunk()` in einer Schleife und parst SSE
    selbst) – **kein** `futures`, `eventsource`, `wiremock` o. Ä. Mock-Server in Tests: eigener kleiner
    `tokio::net::TcpListener`.
  - `reqwest` mit `default-features = false`, nur rustls und JSON. Braucht die gewählte rustls-Variante zusätzliche
    Build-Werkzeuge (z. B. CMake/NASM für `aws-lc-rs`) → anhalten, Task `blocked`, Varianten nennen.
  - Neue Methode `ai.cancel {request_id}` und Events `ai.chunk {request_id, delta}`, `ai.done {request_id, usage?}`,
    `ai.error {request_id, code, message}`.
- **Begründung:** Kleine Angriffsfläche, keine zusätzlichen Abhängigkeiten, Streaming mit den vorhandenen Mitteln.
- **Alternativen:** `futures`/`eventsource`/`wiremock` für Streams und Tests; `native-tls` statt rustls.
- **Konsequenzen:** SSE-Parser und Test-Mock-Server werden selbst geschrieben und getestet.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-17 mit der Freigabe von Sprint 7.

### D-149 Installer für 0.1.0 — accepted
- **Kontext:** NEXUS FS 0.1.0 braucht einen Installer, der die Programme und den Dienst auf einem
  normalen Windows-11-PC installiert.
- **Entscheidung:** NSIS über den Tauri-Bundler, Installation pro Benutzer ohne Administratorrechte.
  Kein MSI in 0.1.0. Nutzerdaten (`%USERPROFILE%\NEXUS`, `%LOCALAPPDATA%\NEXUS`) und Speicherbereiche
  werden bei Update und Deinstallation nie gelöscht (D-105).
- **Begründung:** Der Dienst läuft ohnehin im Benutzerkonto, und niemand braucht Adminrechte.
- **Alternativen:** MSI (nicht in 0.1.0); maschinenweite Installation mit Adminrechten (nicht nötig).
- **Konsequenzen:** Der Installer muss `nexusd`, `nexus` und `nexus-mcp` neben der Desktop-App ablegen.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-21 mit der Freigabe von Sprint 8.

### D-150 Keine Code-Signatur in 0.1.0 — accepted
- **Kontext:** Die Frage O-03 war offen, ob der Installer für 0.1.0 code-signiert wird.
- **Entscheidung:** Der Installer erscheint unsigniert, mit SHA-256-Prüfsumme und einem Hinweis in der
  Anleitung. O-03 ist damit entschieden.
- **Begründung:** Ein Zertifikat kostet Geld.
- **Alternativen:** Code-Signatur mit kostenpflichtigem Zertifikat (später nachrüstbar).
- **Konsequenzen:** Windows SmartScreen kann bei der Installation warnen. Die Signatur kann in einer
  späteren Version ergänzt werden.
- Entschieden von/am: Projektinhaber (Leon), 2026-12-21 mit der Freigabe von Sprint 8.

### D-152 Cloud-Anbieter in 0.1.0 als experimentell - accepted
- **Kontext:** Das Senden an einen echten Cloud-Anbieter (S7-05 Teil 2) wurde nicht geprüft. Die Sperren und der Bestätigungsdialog sind geprüft, lokale Modelle über Ollama auch.
- **Entscheidung:** 0.1.0 liefert Cloud-Anbieter aus, kennzeichnet sie aber in App, README und Anleitung als experimentell. Technisch ändert sich nichts, alle drei Schlüssel (D-146) gelten weiter. Die Kennzeichnung entfällt, sobald S7-05 Teil 2 bestanden ist.
- **Begründung:** Ein ungeprüfter Weg soll nicht als fertig gelten. Ein Test durch den Projektinhaber würde das Release sonst aufhalten.
- Entschieden am 2026-12-22 im Auftrag des Projektinhabers (Leon).

---

## Offene technische Fragen

| ID | Frage | Optionen / Empfehlung | Wird gebraucht bis |
|---|---|---|---|
| O-01 | Akzentfarbe | **entschieden: Rot** (D-119) | – |
| O-02 | Welche KI-Anbieter in v0.1? | **entschieden: nur „OpenAI-kompatibel“** (deckt Ollama/LM Studio + viele Clouds; Sprint 7, D-147) | – |
| O-03 | Code-Signing für Installer | **entschieden: keine Code-Signatur in 0.1.0** (D-150) | – |
| O-05 | nexusd bei Windows-Anmeldung starten? | aus (Start bei Bedarf) / an (Index immer aktuell) | Sprint 6 |
| O-06 | Netzlaufwerke als Root | Empfehlung: nicht in v0.1 | – |
| O-07 | **Lizenz** | entschieden: eigene Lizenz (`LICENSE`), kostenlose private und kommerzielle Nutzung, keine Weitergabe, übrige Rechte vorbehalten; eine offene Lizenz bleibt später möglich – Projektinhaber, 2026-12-22 | – |
| O-08 | Telemetrie | Empfehlung: keine | – |
| O-10 | Name/Branding (Logo, Icon) | — | Sprint 8 |
| O-11 | Sprache der öffentlichen Doku | README englisch (umgesetzt); Architektur-Docs vorerst deutsch, Übersetzung empfohlen, sobald sie stabil sind (nach Sprint 2) | nach Sprint 2 |
