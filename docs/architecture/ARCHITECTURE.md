---
title: NEXUS FS – Technische Architektur
version: 0.1-draft
status: Vorschlag – Freigabe der markierten Entscheidungen durch Projektinhaber ausstehend
---

# NEXUS FS – Architektur

> **Status-Hinweis:** Abschnitte mit `[D-1xx]` beruhen auf Vorschlägen, die in
> `docs/decisions/DECISIONS.md` noch `proposed` sein können. Prüfe dort den Status, bevor du Code schreibst,
> der davon abhängt. Bei `proposed` gilt: **nicht implementieren, sondern nachfragen**.

## 1. Systemübersicht

NEXUS FS ist eine Verwaltungsschicht **über** den bestehenden Windows-Dateisystemen.
Dateien bleiben normale Dateien. NEXUS führt einen Index, ein Operationsprotokoll,
Berechtigungen und Schutzmechanismen. Menschen (Desktop, CLI) und KI-Agenten (MCP) nutzen
**denselben** Core über **denselben** Schnittstellenvertrag.

```
   Mensch                    Mensch                 KI-Agent (beliebiger MCP-Client) 
     │                         │                              │  MCP (stdio)
┌────▼──────────┐      ┌───────▼───────┐            ┌─────────▼─────────┐
│ NEXUS Desktop │      │  nexus (CLI)  │            │    nexus-mcp      │
│ Tauri+React   │      │  Clap         │            │  MCP-Server       │
└────┬──────────┘      └───────┬───────┘            └─────────┬─────────┘
     │  NEXUS-Protokoll v1 (JSON-RPC 2.0) über Named Pipe      │
     └────────────────────────┬────────────────────────────────┘
                     ┌────────▼─────────────────────────────────────┐
                     │ nexusd  (Hintergrundprozess, 1 pro Benutzer) │
                     │  ┌──────────────── nexus-core ─────────────┐ │
                     │  │ Dispatcher · Roots · Operations · Safety│ │
                     │  │ Permissions · Approvals · Audit         │ │
                     │  └──┬───────────┬────────────┬────────────┘ │
                     │  nexus-index  nexus-db     nexus-ai ─────────┼──► KI-Anbieter
                     │     │           │ SQLite      (ausgehend)    │   (lokal / Cloud)
                     │  nexus-filesystem ──────┼─────────────────────────────┤
                     └─────┬───────────┼─────────────────────────────┘
                           ▼           ▼
                  Windows-Dateisystem  %LOCALAPPDATA%\NEXUS\ (DB, Cache, Logs, Snapshots)
```

## 2. Komponenten (Brief A–F) und ihre Umsetzung

| Brief-Komponente | Umsetzung | Prozess |
|---|---|---|
| A. NEXUS Desktop | `apps/desktop` (Tauri 2 + React + TS + Tailwind) | eigener Prozess |
| B. NEXUS Core | Crate `nexus-core` | in `nexusd` |
| C. Index Engine | Crate `nexus-index` (+ Schema in `nexus-db`) | in `nexusd` |
| D. AI Gateway | **eingehend:** Programm `nexus-mcp` · **ausgehend:** Crate `nexus-ai` | getrennt |
| E. File Engine | Crate `nexus-filesystem` | in `nexusd` |
| F. Safety Engine | Modul `nexus-core::safety` + `nexus-core::permissions` | in `nexusd` |

Die Safety Engine ist bewusst **kein** eigenes Crate: Sicherheitsprüfungen müssen in derselben
Transaktion wie die Operation laufen. Ein eigenes Crate würde zu Umgehungswegen einladen.

## 3. Crates und Programme [D-104]

Die vorgeschlagenen 10 Module werden auf **7 Bibliotheken + 4 Programme** reduziert.

| Brief-Modul | Neu | Begründung |
|---|---|---|
| nexus-common | aufgelöst in `nexus-protocol` | Gemeinsame Typen sind genau die Protokolltypen; ein „Common“-Crate wird erfahrungsgemäß zur Müllhalde |
| nexus-filesystem | `nexus-filesystem` | bleibt (Kurzform `nexus-fs` verworfen – so heißt das Repository) |
| nexus-storage | `nexus-db` (Persistenz) + `nexus-core::roots` (Speicherbereiche) | „Storage“ war doppeldeutig |
| nexus-index + nexus-search | `nexus-index` | Suche ist eine Abfrage auf dem Index; Trennung bringt nichts |
| nexus-operations + nexus-permissions | Module in `nexus-core` | müssen transaktional zusammenarbeiten |
| nexus-ai | `nexus-ai` | bleibt |
| nexus-protocol | `nexus-protocol` | bleibt |
| — | **neu:** `nexus-ipc` | Transport (In-Process, Named Pipe) getrennt vom Vertrag |

### 3.1 Abhängigkeitsgraph (erlaubt)

```
nexus-protocol   (Blatt: nur serde, schemars, uuid, thiserror)
nexus-filesystem         (Blatt: windows, notify, blake3, std)
nexus-db      → nexus-protocol
nexus-index   → nexus-filesystem, nexus-db, nexus-protocol
nexus-ai      → nexus-protocol
nexus-core    → nexus-filesystem, nexus-db, nexus-index, nexus-ai, nexus-protocol
nexus-ipc     → nexus-protocol, tokio, windows, serde_json, blake3, tracing, thiserror
              (kennt den Core NICHT; Server bekommt Handler, Principal-Resolver und Event-Quelle übergeben)

Programme:
nexusd         → nexus-core, nexus-ipc
nexus-cli      → nexus-ipc, nexus-protocol    (Binärname: nexus)
nexus-mcp      → nexus-ipc, nexus-protocol
apps/desktop   → nexus-ipc, nexus-protocol
```

**Grundregel:** Abhängigkeiten zeigen nur nach unten. Kein Crate darf von einem Programm abhängen.
`nexus-cli`, `nexus-mcp` und die Desktop-App dürfen **niemals** direkt `nexus-filesystem` oder `nexus-db`
verwenden – sonst entsteht doppelte, ungeprüfte Dateilogik.

### 3.2 Modulsteckbriefe

#### nexus-protocol
- **Verantwortung:** Der versionierte Schnittstellenvertrag: Request/Response-Typen, Methodennamen,
  Fehlercodes, IDs, JSON-Schema-Erzeugung. Enthält **keine Logik**.
- **Öffentliche Schnittstelle:** `PROTOCOL_VERSION`, `Request` (enum aller Methoden mit Params),
  `Response`, `NexusError { code: ErrorCode, message, details }`, DTOs (`FileEntryDto`, `RootDto`,
  `OperationDto`, …), ID-Typen (`FileId`, `RootId`, `OperationId` als Newtypes um UUIDv7),
  `fn json_schemas() -> Vec<(name, Schema)>`.
  Zusätzlich der Aufruferkontext `Principal`, `ClientInfo` und `RequestContext` (gesetzt vom
  Transport/Host, **nie** aus Client-JSON deserialisiert; nicht Teil von `Request`/`RpcRequest`).
  Die JSON-RPC-Hülle `RpcRequest` lehnt unbekannte Felder ab.
- **Abhängigkeiten:** serde, serde_json, schemars, uuid, thiserror.
- **Verboten:** alle anderen nexus-Crates, tokio, windows, sqlx.
- **Tests:** Serialisierungs-Roundtrip jedes Typs; Golden-Files (gespeichertes JSON darf sich nur
  bei Versionswechsel ändern); Schema-Erzeugung läuft fehlerfrei.

#### nexus-filesystem (File Engine)
- **Verantwortung:** Alles, was das Windows-Dateisystem direkt berührt: Pfadnormalisierung und
  -validierung, Laufwerke/Volumes erkennen, Verzeichnisse auflisten, Metadaten lesen
  (Attribute, File-ID, Linkanzahl, Reparse-Tag), Dateien lesen, sicher schreiben (temp + replace),
  umbenennen/verschieben handle-basiert, in den Papierkorb legen, Hashes (BLAKE3),
  Änderungsüberwachung (`ReadDirectoryChangesW` über `notify`).
- **Öffentliche Schnittstelle (Auszug):**
  `NormalizedPath::parse(&str) -> Result<NormalizedPath, PathError>`,
  `NormalizedPath::join_relative(root, rel)`, `validate_new_name(name)`,
  `PathKey` (vergleichbarer Schlüssel), `list_volumes()`, `volume_for_path(&NormalizedPath)`,
  `canonical_dir(..)` (Links auflösen, bevor ein Root angelegt wird), `RootHandle::open(..)`,
  `RootHandle::scope(rel, Links) -> ScopedPath`, `read_dir(&ScopedPath) -> Iterator<Result<RawEntry>>`,
  `stat(&ScopedPath) -> RawMetadata`, `read_range(..)`, `write_atomic(..)`, `rename(..)`,
  `move_to_recycle_bin(..)`, `hash_file(..)`, `open_with_default_app(..)`, `Watcher::start(root) -> Receiver<FsEvent>`.
  Ein `ScopedPath` entsteht nur, nachdem geprüft wurde, dass das Objekt innerhalb eines Roots liegt
  (siehe SECURITY.md 4). Er hält das geprüfte Objekt offen; alle Operationen arbeiten an diesem Handle.
- **Abhängigkeiten:** std, windows, windows-core (gleiche Version, für `implement`) [D-143], thiserror, notify, blake3; kein cap-std [D-132].
- **Verboten:** nexus-db, nexus-core, nexus-protocol, tokio-Laufzeit in der öffentlichen API
  (blockierende API; der Core ruft sie über `spawn_blocking`).
- **Besonderheit:** Einziges Crate mit `unsafe` (Windows-API). Jede `unsafe`-Stelle braucht
  einen `// SAFETY:`-Kommentar.
- **Tests:** Property-Tests für Pfadnormalisierung; Integrationstests auf echtem NTFS im Temp-Ordner
  (Junctions, Symlinks, Hardlinks, lange Pfade, reservierte Namen, Unicode NFC/NFD, ADS);
  exFAT-Tests manuell/optional (Testplan).

#### nexus-db
- **Verantwortung:** SQLite-Verbindungen (1 Schreiber, N Leser), PRAGMAs, Migrationen,
  Repositories (typisierte Lese-/Schreibfunktionen pro Tabelle), Datenbank-Backup.
- **Öffentliche Schnittstelle:** `Db::open(path) -> Result<Db>`, `Db::migrate(backup_dir)`,
  `Db::read() -> ReadConn`, `Db::write(|tx| ...)` (Closure innerhalb einer Transaktion),
  Repository-Funktionen wie `files::upsert_batch(tx, &[..])`, `ops::insert(tx, ..)`,
  `Db::backup_to(path)`, `Db::quick_check()`.
- **Abhängigkeiten:** sqlx (sqlite, runtime-tokio, migrate, macros), serde_json, thiserror, tracing, uuid,
  nexus-protocol (nur ID-Typen). `macros` wird nur für `migrate!` und die Zeilen-Derives gebraucht,
  nicht für `query!` [D-115].
- **Dateizugriff:** legt nur die eigenen Ordner für Datenbank und Sicherungen an, nie Benutzerdateien [D-134].
- **Verboten:** nexus-filesystem, nexus-core, nexus-index.
- **Tests:** Migration auf leerer DB; Migration von jedem früheren Schema-Stand (Fixtures);
  Constraints (FK, UNIQUE, CHECK) greifen; FTS-Trigger synchron.

#### nexus-index
- **Verantwortung:** Erstindizierung (Scan), inkrementeller Abgleich, Verarbeitung von Watcher-Events,
  Erkennen veralteter Einträge, Wiedererkennen verschobener Dateien, Inhaltsextraktion für
  Textdateien, Dateinamen- und Inhaltssuche.
- **Öffentliche Schnittstelle:** `Indexer::scan_root(root, generation)`, `Indexer::apply_events(..)`,
  `Indexer::reconcile_dir(..)`, `Search::by_name(query, filter, page)`, `Search::by_content(..)`.
- **Abhängigkeiten:** nexus-filesystem, nexus-db, nexus-protocol.
- **Verboten:** nexus-core, nexus-ai.
- **Tests:** Scan von generierten Bäumen (10k Dateien im Test, 100k im Benchmark);
  Umbenennen/Verschieben außerhalb von NEXUS wird korrekt erkannt; Watcher-Überlauf führt zu Rescan;
  Suchergebnisse und Sortierung.

#### nexus-ai (ausgehend)
- **Verantwortung:** Anbieter-Adapter (Trait `Provider`), Anbieter-Registry, Kontext-Paket bauen,
  Größenlimits, Übertragungsprotokoll an den Aufrufer zurückgeben (was wurde gesendet).
  **Entscheidet nicht** selbst über Freigaben – das tut der Core.
- **Öffentliche Schnittstelle:** `trait Provider { fn info(); async fn chat(req) -> stream }`,
  `OpenAiCompatibleProvider`, `ContextPackage { items, total_bytes }`.
- **Abhängigkeiten:** nexus-protocol, reqwest (rustls), keyring (Secrets-Lesen über übergebenen Handle).
- **Verboten:** nexus-filesystem, nexus-db (bekommt Inhalte vom Core übergeben, liest nie selbst Dateien).
- **Tests:** Adapter gegen lokalen Mock-Server; keine echten Cloud-Aufrufe in automatischen Tests.

#### nexus-core
- **Verantwortung:** Die Geschäftslogik. Einziger Einstiegspunkt: `Core::handle(ctx, Request) -> Result<Response, NexusError>` (async).
  Module: `dispatcher`, `roots` (Native/Managed), `files` (Lesen/Listen), `ops` (Operations-Pipeline,
  Undo), `safety` (Snapshots, Wiederherstellung nach Absturz), `permissions` (Grants, Prüfung),
  `approvals`, `audit`, `projects`, `tags`, `settings`, `ai` (Freigaben + Orchestrierung von nexus-ai),
  `events` (Benachrichtigungen an Clients), `locks` (Pfadsperren).
- **Öffentliche Schnittstelle:** `Core::start(config)` (async; öffnet und migriert die Datenbank),
  `Core::handle(&RequestContext, Request)`, `Core::subscribe() -> Receiver<Event>`, `Core::shutdown()`.
  `CoreConfig::from_env` nutzt `%LOCALAPPDATA%\NEXUS` oder die Umgebungsvariable `NEXUS_DATA_DIR`.
  `RequestContext { principal, session_id, client_info }` wird **vom Transport** gesetzt, nie vom Client-JSON.
- **Abhängigkeiten:** alle Bibliotheks-Crates außer nexus-ipc.
- **Verboten:** nexus-ipc, tauri, clap, rmcp.
- **Tests:** Jede Methode mit In-Process-Aufruf gegen Temp-Root; Berechtigungsmatrix;
  Absturzwiederherstellung mit Fehlerinjektion (Feature `fault-injection`).

#### nexus-ipc
- **Verantwortung:** Transport des Protokolls. `InProcessTransport` (direkter Funktionsaufruf) und
  `PipeServer`/`PipeClient` (Windows Named Pipe, JSON-RPC 2.0, zeilenweise oder längenpräfixiert).
  Handshake `session.hello`, Weiterleiten von Server-Events.
- **Öffentliche Schnittstelle:** `trait Transport { async fn call(Request) -> Result<Response, NexusError>; fn events() }`,
  `PipeServer::bind(handler)`, `PipeClient::connect_or_spawn()`.
- **Abhängigkeiten:** nexus-protocol, tokio (net/named_pipe), serde_json, windows (ACL, Prozess-ID),
  blake3 (Pipe-Name je Datenordner), tracing (Logzeile bei verworfenen Events), thiserror.
- **Verboten:** nexus-core (bekommt Handler als `Arc<dyn Handler>` übergeben), nexus-filesystem, nexus-db.
- **Tests:** Roundtrip über echte Pipe; zweite Server-Instanz wird abgewiesen; Client einer
  anderen Sitzung/eines anderen Benutzers wird abgewiesen (manueller Testfall).

#### Programme
| Programm | Aufgabe | Wichtigste Abhängigkeiten |
|---|---|---|
| `nexusd` | Startet Core, bindet Pipe, Einzelinstanz, Leerlauf-Beenden, Logging | nexus-core, nexus-ipc, tracing |
| `nexus` (Crate `nexus-cli`) | Menschliche Kommandozeile, Ausgabe als Tabelle oder `--json`, nur lesend über `Core::open_readonly` | nexus-core, clap |
| `nexus-mcp` | MCP-Server über stdio, übersetzt Tool-Aufrufe in Protokoll-Requests | nexus-ipc, rmcp |
| `apps/desktop/src-tauri` | Tauri-Host, generisches Kommando `nexus_call`, ab S2-08 zusätzlich `pick_folder` [D-131] | tauri, tauri-plugin-dialog (ab S2-08), nexus-ipc |

## 4. Prozessarchitektur [D-101]

### 4.1 Bewertung der Optionen

| Kriterium | A: Core nur in Tauri | B: Jeder Prozess lädt Core | **C: Core-Lib + nexusd** |
|---|---|---|---|
| CLI/MCP ohne offene App | ✗ | ✓ | ✓ |
| Ein Schreiber auf SQLite | ✓ | ✗ (Busy-Fehler, Konflikte) | ✓ |
| Ein Dateiüberwacher | ✓ | ✗ (doppelt) | ✓ |
| Zentrale Rechte/Sperren | ✓ | ✗ | ✓ |
| Komplexität | gering | mittel | mittel–hoch |
| Absturz der UI stoppt Operation | ja | ja | nein |

**Empfehlung: Option C.** Nur sie erfüllt alle Anforderungen. Die zusätzliche Komplexität
(Prozessstart, Pipe) ist überschaubar und wird gestaffelt eingeführt (4.3).

### 4.2 Warum Named Pipe statt lokalem HTTP (Axum) [D-102, D-103]
- Eine Named Pipe kann per Windows-ACL auf **den aktuellen Benutzer** beschränkt werden.
  Ein `127.0.0.1`-Port ist für jeden lokalen Prozess und jeden Browser-Tab (DNS-Rebinding,
  CSRF) erreichbar und bräuchte Token-Authentifizierung.
- Keine Firewall-Dialoge, keine Portkonflikte.
- JSON-RPC 2.0 ist einfach, gut dokumentiert und das gleiche Grundformat wie MCP.
- Axum bleibt als spätere Option für eine HTTP-API (dann mit Token), ist aber **nicht Teil von v0.1**.

### 4.3 Gestaffelte Einführung
- **Sprint 1–5:** Die Desktop-App bindet `nexus-core` direkt ein und nutzt `InProcessTransport`.
  Frontend → Tauri-Kommando `nexus_call(envelope)` → `Core::handle`. Die CLI nutzt in diesen Sprints
  ebenfalls In-Process (nur lesend, solange die App nicht gleichzeitig schreibt – dokumentierte Einschränkung).
- **Sprint 6:** `nexusd` + `PipeServer`. Desktop und CLI wechseln auf `PipeClient` (`nexus-mcp`
  folgt in S6-06); die Programme binden `nexus-core` nicht mehr ein. Der Host bzw. die CLI sendet
  zuerst `session.hello` (`kind = desktop` bzw. `cli`) und verbindet sich bei Bedarf über
  `connect_or_spawn` neu; Lese-Requests werden nach einem Verbindungsabbruch genau einmal
  wiederholt, Schreib-Requests nie. Der In-Process-Transport bleibt für Tests erhalten.

### 4.4 Lebenszyklus von nexusd
- Pro Windows-Benutzer genau eine Instanz (Pipe `\\.\pipe\nexus-v1-<Benutzer-SID>`, mit gesetztem
  `NEXUS_DATA_DIR` zusätzlich `-<16 Hex-Zeichen von blake3 des normalisierten Datenordners>`, und
  `FILE_FLAG_FIRST_PIPE_INSTANCE`). Kein Windows-Dienst (der liefe als SYSTEM bzw. in Sitzung 0 –
  falsche Rechte für Benutzerdateien).
- Start bei Bedarf: Jeder Client versucht zu verbinden; schlägt das fehl, startet er `nexusd`
  (Pfad neben der eigenen EXE) und wiederholt 5× mit Backoff.
- Beenden: nach 10 Minuten ohne verbundene Clients und ohne laufende Operationen
  (Einstellung `daemon.idle_shutdown_minutes`, 0 = nie). Autostart bei Anmeldung ist offene Frage O-05.
- Beim Start: DB öffnen → Migrationen → Absturzwiederherstellung (offene Operationen) →
  Roots online prüfen → Abgleich (Reconciliation) im Hintergrund → Watcher starten → Pipe annehmen.
- Geordnetes Beenden: neue Requests ablehnen (`SHUTTING_DOWN`), laufende Operationen abschließen,
  Watcher stoppen, WAL-Checkpoint.

## 5. Nebenläufigkeitsmodell

- Asynchrone Laufzeit: **tokio** (multi-thread) in `nexusd`.
- **Ein Schreib-Akteur** für SQLite: Alle Schreibzugriffe laufen seriell über eine Schreibverbindung.
  Lesen über einen Pool mit 4 Verbindungen (WAL erlaubt parallele Leser).
- **Operationswarteschlange:** Ändernde Operationen laufen nacheinander pro betroffenem Pfad.
  `locks`-Modul hält Sperren auf Pfad-Schlüssel (inkl. Elternordner bei Verschieben).
  Unabhängige Operationen dürfen parallel laufen (Limit: 4).
- Blockierende Dateisystemaufrufe laufen in `tokio::task::spawn_blocking`.
- **Optimistische Sperre:** `files.edit` und `files.write` verlangen `expected_hash`.
  Weicht der aktuelle Hash ab → `CONFLICT`, nichts wird geschrieben.
- Indexer-Events werden gebündelt (Debounce 200 ms) und in Batches à max. 1000 Einträgen geschrieben.

## 6. Datenflüsse

### 6.1 Ordner öffnen (Desktop)
1. UI ruft `files.list { root_id, rel_path, sort, page_size: 500 }`.
2. Core prüft Berechtigung `filesystem.read` für Principal `user:desktop`.
3. Antwort **aus dem Index** (Ziel < 100 ms). Feld `index_fresh_at` sagt, wie aktuell.
4. Parallel: `reconcile_dir` vergleicht Verzeichnis mit Index; Abweichungen → Event
   `index.changed { dir }` → UI lädt neu.
5. Große Ordner: Paginierung über `cursor`; UI virtualisiert die Liste.

### 6.2 Agent ändert Datei (MCP)
```
Agent ─read_file─► nexus-mcp ─files.read─► nexusd: Recht prüfen → Inhalt + hash zurück
Agent ─edit_file(expected_hash)─► files.edit
   nexusd: 1 Rechte prüfen (filesystem.modify, Modus approval_required?)
           2 Operation anlegen (status=pending_approval) → Event an Desktop
   Desktop: Mensch sieht Diff → approvals.decide(approve)
   nexusd: 3 Pfadsperre · 4 Hash erneut prüfen · 5 Snapshot · 6 write_atomic
           7 operation_items + status=succeeded (eine Transaktion) · 8 Index aktualisieren · 9 Audit
Agent ◄─ ops.get(op_id) liefert succeeded + neuen hash
```

### 6.3 Indizierung
`Watcher` → `FsEvent` (Created/Modified/Removed/Renamed/Overflow) → Debounce → `Indexer::apply_events`.
Bei `Overflow` oder Watcher-Neustart → `reconcile_dir` rekursiv für den betroffenen Teilbaum.
Dateiinhalt wird nur für Text-Dateitypen ≤ 2 MB (Einstellung) extrahiert, in einer Niedrig-Prioritäts-Queue.

### 6.4 KI-Anfrage aus dem AI Workspace (ausgehend)
UI wählt Dateien als Kontext → `ai.prepare_context` liefert **Vorschau** (welche Dateien, Bytes,
Zielanbieter, lokal/Cloud) → bei Cloud: Mensch bestätigt explizit → `ai.chat` → Core prüft
Anbieter-, Root- und Einzelfreigabe → `nexus-ai` sendet → Audit-Event `cloud_transfer`.

## 7. Speicherarchitektur [D-003, D-105]

| Zweck | Ort | Gehört wem |
|---|---|---|
| Native Storage | beliebige Ordner, z. B. `D:\Projects` | Benutzer; NEXUS speichert nur Index |
| Managed Storage (Benutzerdateien) | Standard `%USERPROFILE%\NEXUS\` (änderbar) | Benutzer; wird **nie** von Deinstallation gelöscht |
| Datenbank | `%LOCALAPPDATA%\NEXUS\database\nexus.db` | NEXUS, jederzeit neu aufbaubar (bis auf Historie) |
| Cache (Vorschaubilder) | `%LOCALAPPDATA%\NEXUS\cache\` | NEXUS, löschbar |
| Logs | `%LOCALAPPDATA%\NEXUS\logs\` (rotierend, 7 Tage) | NEXUS |
| Snapshots | `%LOCALAPPDATA%\NEXUS\safety\snapshots\` | NEXUS, Aufbewahrung 30 Tage / 5 GB |
| DB-Sicherungen | `%LOCALAPPDATA%\NEXUS\backups\` (7 Stück) | NEXUS |

Roots werden über `volumes.volume_id` (Volume-GUID) + relativen Pfad gespeichert, damit ein
externes Laufwerk mit neuem Buchstaben wiedererkannt wird. Ist ein Volume nicht vorhanden,
ist der Root `offline`; sein Index bleibt erhalten und wird als „offline“ angezeigt.

Managed Storage ist technisch **ein Root wie jeder andere** mit `kind = 'managed'`. Unterschied:
NEXUS legt den Ordner an und darf darin standardmäßig Ordnerstrukturen (z. B. pro Projekt) erzeugen.

## 8. KI-Architektur [D-002, D-107]

### 8.1 Eingehend (Agenten → NEXUS)
- `nexus-mcp` wird vom KI-Client gestartet (stdio). Startparameter `--profile <name>`.
- Beim Handshake meldet sich `nexus-mcp` mit Principal `agent:<name>` an.
- Rechte liegen **in nexusd** (Tabelle `permission_grants`), nicht im MCP-Programm.
- Unbekanntes oder deaktiviertes Profil → schon `session.hello` antwortet `PERMISSION_DENIED`; `nexus-mcp` beendet sich mit Exit-Code 1 (API.md 3).
- Agenten haben **keine** freien Terminal-Befehle, nur die definierten Werkzeuge (API.md 6).

### 8.2 Ausgehend (NEXUS → Modell)
- Ein generischer Adapter **„OpenAI-kompatibel“** (Chat-Completions-Format) deckt lokale Server
  (Ollama, LM Studio, llama.cpp) und viele Cloud-Anbieter ab. Weitere Adapter später (O-02).
- Anbieter haben `locality` = `local` | `cloud`. Wird `local` mit einer Nicht-Loopback-URL
  konfiguriert, zeigt die UI eine Warnung und behandelt ihn wie `cloud`.
- Datei-Inhalte an Cloud nur, wenn **alle drei** zutreffen: Anbieter `allow_file_content = 1`,
  Root `ai_cloud_allowed = 1`, Benutzer bestätigt die konkrete Anfrage.
- Das interne KI-Modell führt **nie selbst** Datei-Operationen aus. Es darf strukturierte **Vorschläge**
  liefern; der Core legt daraus Operationen mit Principal `ai:workspace` im Status `pending_approval` an, die
  im Activity-Bereich wie Agentenvorschläge freigegeben oder abgelehnt werden (D-125). Löschen ist ausgeschlossen.

## 9. Fehlerbehandlung und Logging

- Bibliotheken: `thiserror`-Fehlertypen pro Crate. Kein `unwrap()`/`expect()` außer in Tests und
  bei nachweislich unmöglichen Fällen (mit Kommentar).
- Programme: `anyhow` nur im `main`-Rand.
- Core wandelt jeden internen Fehler in `NexusError { code, message, details }` um
  (Codes: API.md 4). Interne Details (Stacktraces, volle Pfade fremder Bereiche) gehen ins Log,
  nicht an Agenten.
- Logging: `tracing` + `tracing-appender` (täglich rotierend). Keine Dateiinhalte, keine Secrets im Log.
  Pfade dürfen geloggt werden (lokale Datei).
- Panics in nexusd: `panic = "unwind"`, Handler loggt und beendet Request mit `INTERNAL`.
  Ein Panic darf nie eine halbe Operation hinterlassen, ohne dass die Absturzwiederherstellung sie findet.

## 10. Frontend-Architektur (Überblick)

- **Kein direkter Dateisystemzugriff** im Frontend. Keine Tauri-Plugins `fs`, `shell`, `http`.
  Einziger Weg zum Core: `nexus_call(request) -> response`, plus Event-Kanal `nexus://event`.
  Ab S2-08 kommt das Host-Kommando `pick_folder() -> Option<String>` hinzu. Es öffnet nur den
  Windows-Ordnerdialog und gibt den gewählten Pfad zurück [D-131].
- Sprint 1: Der Tauri-Host (`apps/desktop/src-tauri`) hält den `Core` als State, verbindet ihn über
  den `CoreHandler`-Adapter mit `InProcessTransport` und setzt den Principal fest auf
  `user:desktop`. `nexus_call` nimmt die JSON-RPC-Hülle aus API.md 2 entgegen, deserialisiert den
  inneren `Request` und liefert bei ungültigen Anfragen `INVALID_ARGUMENT`.
- Typen kommen generiert aus `nexus-protocol` (JSON-Schema → TypeScript) [D-110]. Die Kette ist
  `tools/schema-export` (schemars-Schemas → `generated/schema/*.json`),
  `apps/desktop/scripts/gen-types.mjs` (`npm run gen:types` → `src/generated/protocol.ts`) und
  `scripts/check-generated-types.mjs` (Export in einen Temp-Ordner, Vergleich mit dem Arbeitsbaum).
  Beide generierten Ablagen sind eingecheckt; handgeschriebene Protokolltypen sind unzulässig.
- Zustand: Server-Daten über TanStack Query (Cache, Neuladen bei Events), UI-Zustand lokal/zustand.
- Listen > 200 Einträge immer virtualisiert (TanStack Virtual) – Voraussetzung für 60 FPS.
- Designsystem: CSS-Variablen aus `design/tokens.json`, in Tailwind gemappt.
  Komponenten verwenden **nur** Token, keine Hex-Werte.
- Ordnerkarten laden die erste Seite jedes sichtbaren Unterordners über `files.list` (höchstens
  acht gleichzeitig) und beschriften sich mit dessen zwei häufigsten Endungen. Die
  Startfehler-Ansicht nutzt dieselbe Titelleiste wie die App-Shell und lässt sich damit schließen.
- UI-Tests laufen mit Playwright gegen den Vite-Dev-Server; `VITE_NEXUS_MOCK=1` schaltet
  `src/lib/nexus.mock.ts` ein, das `nexus_call` aus `e2e/fixtures/*.json` beantwortet. Der
  Fixture-Transport wird per dynamischem Import nur bei gesetztem Schalter geladen, sodass er im
  Produktionsbundle fehlt; `apps/desktop/scripts/check-mock-bundle.mjs` (Teil von `npm run build`)
  bricht ab, wenn ein Fixture-Marker in `dist/` auftaucht. Playwright nutzt den mitgelieferten
  Chromium (`npm run test:ui:install`), nicht das installierte Chrome. Die gebaute
  App lässt sich per WebView2-CDP prüfen (`e2e/app/spike.mjs`, `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`).
- Sprint 1: Die App-Shell liegt in `apps/desktop/src/app/` (`AppShell`, `TitleBar`, `IconRail`,
  `Sidebar`, `Toolbar`, `StatusBar`, `routes.tsx`); statische Demodaten für Seitenleiste und
  Statusleiste stehen in `src/demo/demoData.ts`. Die sechs Bereiche sind lokal geroutet und
  zeigen Platzhalterseiten, bis die File Engine echte Daten liefert.
- Bereiche (Routen): Home, Explorer, Search, AI Workspace, Activity (Operationen/Freigaben), Settings.
- **Verbindliches Aussehen:** `docs/ui/UI_SPEC.md` + `docs/ui/screens/` (D-119). Eigene Titelleiste (D-126).

## 11. Basis-Abhängigkeiten (gilt als freigegeben, sobald D-008 und D-104 `accepted` sind)

Neue Abhängigkeiten außerhalb dieser Liste brauchen einen Eintrag in `docs/decisions/DECISIONS.md`.

| Bereich | Crate/Paket | Zweck |
|---|---|---|
| Rust allgemein | serde, serde_json, thiserror, anyhow (nur bins), tracing, tracing-subscriber, tracing-appender, uuid (v7), time | Grundlagen |
| Async | tokio | Laufzeit, Named Pipes |
| DB | sqlx (sqlite, runtime-tokio, migrate, macros) | gemäß Stack |
| Windows | windows, windows-core (gleiche Version) [D-143] | Win32-APIs, COM-Schnittstellen |
| FS | notify, blake3 | Watcher, Hashing |
| Schema | schemars | JSON-Schema für TS-Typen und MCP [D-110] |
| CLI | clap | gemäß Stack |
| Desktop-Host | tauri-plugin-dialog (nur `apps/desktop/src-tauri`) | Ordnerauswahl, ab S2-08 [D-131] |
| MCP | rmcp 3.x (offizielles Rust-SDK), nur `bins/nexus-mcp`, Features `server`, `macros`, `transport-io`, `schemars` [D-144] | ab Sprint 6 |
| KI | reqwest (rustls), keyring | ab Sprint 7 |
| Tests (dev) | tempfile, proptest, insta (Golden-Files) | |
| Frontend | react, react-dom, typescript, vite, tailwindcss, @tauri-apps/api, @tanstack/react-query, @tanstack/react-virtual, lucide-react | |
| Frontend-Tests (dev) | vitest, @testing-library/react, @testing-library/dom, jsdom, @playwright/test, eslint, typescript-eslint, prettier, json-schema-to-typescript | |

Zu evaluieren (Entscheidung bei Bedarf): `trash` [D-109].

## 12. Nicht-Ziele v0.1

Kernel-Treiber · eigenes Dateisystem · Shell-Integration/Explorer-Ersatz auf Systemebene ·
Netzlaufwerke als Root · Mehrbenutzerbetrieb · HTTP-API · Vektorsuche · PDF/DOCX-Inhaltssuche ·
Löschen durch Agenten · Werkzeugausführung durch das interne KI-Modell · Light-Theme · Linux/macOS.
