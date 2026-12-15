---
title: NEXUS FS – Datenbankarchitektur
version: 0.1-draft
schema_version: 2 (Migration 0001_init + 0002_index)
---

# Datenbank

## 1. Grundsätze

1. Die DB enthält **Index und Verwaltungsdaten**, niemals Kopien von Benutzerdateien
   (Ausnahme: Snapshots liegen als Dateien auf der Platte, die DB enthält nur Verweise).
2. Der Dateiindex ist **jederzeit aus dem Dateisystem neu aufbaubar**. Nicht neu aufbaubar sind:
   Operationshistorie, Audit, Tags, Projekte, Einstellungen, Rechte → diese sind durch tägliche
   DB-Sicherung geschützt.
3. Genau **ein Prozess** (`nexusd`, bzw. bis Sprint 5 die Desktop-App) öffnet die DB schreibend.
4. Alle Tabellen sind `STRICT` (SQLite ≥ 3.37), damit Datentypen erzwungen werden.
5. Schemaänderungen nur über Migrationen (Abschnitt 8).

## 2. Verbindung und PRAGMAs

Für **jede** Verbindung:
```sql
PRAGMA foreign_keys = ON;        -- gilt pro Verbindung, nicht pro Datei!
PRAGMA busy_timeout = 5000;
PRAGMA temp_store = MEMORY;
```
Einmalig bzw. für die Schreibverbindung:
```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;       -- Schreibverbindung: Operationsprotokoll muss Stromausfall überstehen
PRAGMA wal_autocheckpoint = 1000;
```
Leseverbindungen: `synchronous` irrelevant, `PRAGMA query_only = ON`.

**Begründung `synchronous = FULL`:** Mit `NORMAL` kann bei Stromausfall die letzte Transaktion
verloren gehen. Für den Index wäre das egal, für das Operationsprotokoll nicht (eine Datei wurde
verschoben, aber der Eintrag fehlt → Undo unmöglich). Index-Batches sind groß genug, dass der
Mehraufwand kaum messbar ist. Im Benchmark (Sprint 8) überprüfen.

## 3. Konventionen

| Thema | Regel |
|---|---|
| Öffentliche IDs | UUIDv7 als `TEXT` (36 Zeichen, kleingeschrieben). Zeitlich sortierbar. |
| Interne Datei-ID | `file_entries.entry_id INTEGER PRIMARY KEY` (nötig für FTS5 `content_rowid` und schnelle Joins). Nach außen wird **nur** `uid` verwendet. |
| Zeitstempel | `INTEGER`, Unix-Millisekunden UTC. Spaltenname endet auf `_at`. |
| Wahrheitswerte | `INTEGER` mit `CHECK (x IN (0,1))` |
| Aufzählungen | `TEXT` mit `CHECK (x IN (...))` |
| JSON | `TEXT` mit `CHECK (json_valid(x))` |
| Pfade | Trenner immer `\`. Relativ zum Root ohne führenden `\`. Wurzel = leerer String. |
| `*_key`-Spalten | Vergleichsschlüssel, siehe Abschnitt 4 |
| Hashes | `BLOB` 32 Byte BLAKE3; nach außen als `"blake3:<hex>"` |

## 4. Windows-Pfade, Groß-/Kleinschreibung, Unicode

- NTFS speichert Namen **case-preserving**, vergleicht aber **case-insensitive** (Standard).
  NEXUS speichert daher zwei Spalten:
  - `name` / `rel_path`: exakt wie auf der Platte (Anzeige).
  - `name_key` / `rel_path_key`: Vergleichsschlüssel = Großschreibung nach **Windows-Regeln**
    (`CompareStringOrdinal(..., ignoreCase=TRUE)`-kompatibel, umgesetzt in `nexus-filesystem::PathKey`
    mit `RtlUpcaseUnicodeChar`; ein Test vergleicht alle BMP-Zeichen mit Windows).
    **Nicht** Rusts `to_lowercase()` – das weicht bei einigen Zeichen ab (z. B. türkisches i, ß).
- **Keine Unicode-Normalisierung** (NFC/NFD) im Schlüssel: NTFS behandelt `é` (NFC) und `é` (NFD) als
  verschiedene Namen; beide Dateien können im selben Ordner existieren. Normalisierung würde sie
  zusammenwerfen.
- Ordner mit **aktivierter Groß-/Kleinschreibung** (WSL-Feature): `file_entries.dir_case_sensitive = 1`.
  Kinder solcher Ordner bekommen `name_key = name` (exakt). Erkennung über
  `FILE_CASE_SENSITIVE_INFO` beim Scan.
- Doppelte Namen: Gleicher `name_key` im selben Ordner ist auf normalem NTFS unmöglich →
  `UNIQUE (parent_id, name_key)`. Tritt er doch auf (Sonderfall oben falsch erkannt), wird der Eintrag
  mit `index_state = 'error'` und Fehlercode protokolliert statt abzubrechen.
- Lange Pfade: Speicherung ohne `\\?\`-Präfix. `nexus-filesystem` fügt es bei API-Aufrufen intern hinzu.

## 5. Stabile Datei-IDs und Verschieben

Ziel: Eine Datei behält ihre `uid`, wenn sie umbenannt oder verschoben wird – egal ob durch NEXUS
oder außerhalb.

| Fall | Erkennung | Ergebnis |
|---|---|---|
| Umbenennen/Verschieben durch NEXUS | Operation kennt Quelle und Ziel | `uid` bleibt, Zeile wird aktualisiert |
| Umbenennen/Verschieben außerhalb, gleiches NTFS-Volume | Watcher-Rename-Event **oder** beim Abgleich gleiche `fs_file_id` an neuem Ort | `uid` bleibt |
| „Atomares Speichern“ eines Editors (temp → rename) | Neue `fs_file_id` am **selben** Pfad | `uid` bleibt (Pfad hat Vorrang), `fs_file_id` wird aktualisiert |
| Verschieben auf anderes Volume außerhalb | Löschen + Neuanlage | neue `uid` (bekannte Einschränkung) |
| exFAT/FAT32 (keine stabile File-ID) | nur Pfad | Umbenennen außerhalb = neue `uid` (bekannte Einschränkung) |

Abgleich-Regel (Reihenfolge): 1. gleicher `rel_path_key` → gleicher Eintrag.
2. sonst gleiche `(root_id, fs_file_id)` bei Volume mit `supports_file_ids = 1` → verschobener Eintrag.
3. sonst neuer Eintrag. Einträge, die beim Abgleich nicht mehr gefunden werden, werden **gelöscht**
(nicht als Grabstein behalten) – Projekt- und Tag-Zuordnungen gehen dabei verloren (CASCADE).
Damit das nicht versehentlich passiert, wird ein Eintrag erst gelöscht, wenn der **gesamte
Elternordner** erfolgreich gelesen wurde (nie bei Lesefehler, nie bei offline-Root).

## 6. Tabellen

Notation: **PK** Primärschlüssel · **FK** Fremdschlüssel · **NN** NOT NULL · **U** UNIQUE.

### 6.1 `volumes`
Physische/logische Laufwerke.
| Spalte | Typ | Regeln |
|---|---|---|
| volume_id | TEXT | **PK**. Volume-GUID-Pfad, z. B. `\\?\Volume{…}\` |
| serial | INTEGER | NN, Volume-Seriennummer |
| fs_type | TEXT | NN, CHECK IN ('NTFS','ReFS','exFAT','FAT32','other') |
| label | TEXT | |
| last_mount_point | TEXT | z. B. `D:\` (nur Anzeige/Hinweis) |
| supports_file_ids | INTEGER | NN, 0/1 (NTFS/ReFS = 1) |
| is_removable | INTEGER | NN, 0/1 |
| last_seen_at | INTEGER | NN |

Löschen: nur wenn kein Root mehr darauf verweist (`RESTRICT`).

Ermittlung über `nexus-filesystem::list_volumes` und `volume_for_path`. Windows folgt dabei Links: Für einen Pfad,
der über eine Junction auf ein anderes Laufwerk führt, kommt das Volume des **Ziels** zurück. Vor dem Anlegen eines
Roots muss der Pfad deshalb aufgelöst werden, sonst passen `volume_id` und `rel_path` nicht zusammen.

### 6.2 `storage_roots`
| Spalte | Typ | Regeln |
|---|---|---|
| root_id | TEXT | **PK** UUIDv7 |
| kind | TEXT | NN, CHECK IN ('native','managed') |
| display_name | TEXT | NN, 1–100 Zeichen |
| volume_id | TEXT | NN, **FK** volumes ON DELETE RESTRICT |
| rel_path | TEXT | NN, Pfad relativ zum Volume (`Projects` für `D:\Projects`) |
| rel_path_key | TEXT | NN |
| status | TEXT | NN, CHECK IN ('online','offline','error','scanning') |
| follow_reparse_points | INTEGER | NN, Standard 0 |
| index_content | INTEGER | NN, Standard 1 |
| ai_cloud_allowed | INTEGER | NN, **Standard 0** |
| last_full_scan_at | INTEGER | |
| created_at, updated_at | INTEGER | NN |

- **U** (volume_id, rel_path_key).
- Validierung (Core): Roots dürfen sich **nicht überlappen** (keiner darf innerhalb eines anderen liegen).
  Systemordner (`C:\Windows`, `C:\Program Files*`, `C:\ProgramData`, bei anderer Installation die Ordner aus den
  Windows-Umgebungsvariablen) und der Datenordner von NEXUS sind als Root verboten. Das gilt auch für jeden Ordner,
  der einen davon **enthält**, zum Beispiel `C:\` oder das Benutzerprofil: Sonst wäre die eigene Datenbank über die
  Dateifunktionen erreichbar. Links werden vor allen Prüfungen aufgelöst.
- `roots.list` ermittelt die Verfügbarkeit bei jeder Abfrage neu: `offline` ohne Laufwerk, `error` bei vorhandenem
  Laufwerk ohne nutzbaren Ordner. Die Spalte `status` enthält bisher nur den Wert vom Anlegen.
- Löschen eines Roots: Index-Einträge `CASCADE`; Operationen/Audit behalten (FK `SET NULL`).
  **Dateien auf der Platte werden niemals berührt.**

### 6.3 `file_entries`
| Spalte | Typ | Regeln |
|---|---|---|
| entry_id | INTEGER | **PK** (rowid) |
| uid | TEXT | NN, **U**, UUIDv7 |
| root_id | TEXT | NN, **FK** storage_roots ON DELETE CASCADE |
| parent_id | INTEGER | **FK** file_entries(entry_id) ON DELETE CASCADE; NULL nur für Root-Ordner-Eintrag |
| name | TEXT | NN (Root-Ordner-Eintrag: leerer String) |
| name_key | TEXT | NN |
| rel_path | TEXT | NN |
| rel_path_key | TEXT | NN |
| kind | TEXT | NN, CHECK IN ('file','dir','symlink','junction','reparse_other') |
| ext | TEXT | kleingeschrieben ohne Punkt, NULL bei Ordnern |
| size | INTEGER | NULL bei Ordnern, ≥ 0 |
| created_at, modified_at | INTEGER | NN (vom Dateisystem) |
| attributes | INTEGER | NN, Bitmaske `FILE_ATTRIBUTE_*` |
| link_count | INTEGER | NN, Standard 1 (Hardlinks) |
| fs_file_id | BLOB | 8 oder 16 Byte; NULL wenn nicht unterstützt |
| reparse_tag | INTEGER | NULL wenn kein Reparse Point |
| reparse_target | TEXT | Ziel (nur Anzeige), NULL sonst |
| dir_case_sensitive | INTEGER | NN, Standard 0 |
| content_hash | BLOB | NULL bis berechnet |
| hash_mtime | INTEGER | `modified_at`, zu dem der Hash gilt |
| index_state | TEXT | NN, CHECK IN ('ok','stale','error') |
| index_error | TEXT | Fehlercode, NULL wenn ok |
| scan_generation | INTEGER | NN, Generation des letzten Sehens |
| indexed_at | INTEGER | NN |
| sort_key | TEXT | NN, Standard `''`; natürlicher Sortierschlüssel des Namens, Bytevergleich = `natural_cmp` (ab Migration 0003, D-137) |

Indizes:
- **U** (root_id, rel_path_key)
- **U** (parent_id, name_key)
- (root_id, fs_file_id) WHERE fs_file_id IS NOT NULL
- (root_id, ext)
- (root_id, modified_at)
- (root_id, size)
- (parent_id, sort_key), (parent_id, size, sort_key), (parent_id, modified_at, sort_key), (parent_id, kind, ext) – ab Migration 0003 für `files.list` aus dem Index (D-137; der letzte für die Zähler)

Validierung (Core/Index): `kind='file'` ⇒ `size IS NOT NULL`. `rel_path` endet nie auf `\`.
`content_hash` gilt nur, wenn `hash_mtime = modified_at`.

Migration 0002 setzt `size >= 0`, `kind='file'` ⇒ `size IS NOT NULL`, das fehlende `\` am
Pfadende, 8 oder 16 Byte für `fs_file_id`, 32 Byte für `content_hash` und `content_hash` nur mit
`hash_mtime = modified_at` als CHECK-Regeln um. Die typisierten Zugriffe liegen in
`crates/nexus-db/src/repo/{entries,scans,content}.rs`; `upsert_batch` behält `entry_id` und `uid`
eines vorhandenen Pfads.

Verschieben eines Ordners: `rel_path`/`rel_path_key` aller Nachfahren werden in **einer** Transaktion
per `UPDATE … WHERE root_id=? AND substr(rel_path_key, 1, length(?)) = ?` (Präfix `<alter Schlüssel>\`) angepasst.
Kein `LIKE`: Es ignoriert in SQLite die Groß-/Kleinschreibung bei ASCII und würde in Ordnern mit
`dir_case_sensitive = 1` auch gleichnamige Ordner in anderer Schreibweise erfassen.
Verschieben zwischen Roots = Root-Wechsel des Teilbaums (gleiche `uid`), wenn gleiches Volume.

### 6.4 `file_name_fts` (FTS5, Dateinamen) [D-114]
```sql
CREATE VIRTUAL TABLE file_name_fts USING fts5(
  name, content='file_entries', content_rowid='entry_id',
  tokenize='trigram remove_diacritics 1'
);
```
Synchronisierung über Trigger `AFTER INSERT/UPDATE OF name/DELETE ON file_entries`.
Trigram findet Teilstrings ab 3 Zeichen. Bei 1–2 Zeichen: Fallback auf
`name_key LIKE ?||'%'` (Präfix, nutzt Index nicht ideal – akzeptiert, da selten).
Hinweis: `remove_diacritics` für trigram erfordert eine aktuelle SQLite-Version. Geprüft in S2-01:
das gebündelte SQLite 3.54.1 unterstützt es (Test in `nexus-db/tests/pragmas.rs`).

### 6.5 `file_content_fts` (FTS5, Dateiinhalte) [D-114]
```sql
CREATE VIRTUAL TABLE file_content_fts USING fts5(
  body, content='', contentless_delete=1,
  tokenize='unicode61 remove_diacritics 2'
);
```
`rowid = file_entries.entry_id`. **Contentless:** Text wird nicht gespeichert, nur der Suchindex
(Anforderung „nichts duplizieren“). Folge: `snippet()` geht nicht; Ergebnis-Vorschau liest die Datei
beim Anzeigen kurz an. `contentless_delete` braucht SQLite ≥ 3.43. Geprüft in S2-01:
`libsqlite3-sys` liefert gebündelt 3.54.1.
Löschen: Trigger `AFTER DELETE ON file_entries` → `DELETE FROM file_content_fts WHERE rowid = old.entry_id`.

### 6.6 `content_index`
Verwaltung der Inhaltsindizierung.
| Spalte | Typ | Regeln |
|---|---|---|
| entry_id | INTEGER | **PK**, **FK** file_entries ON DELETE CASCADE |
| indexed_hash | BLOB | NN – Hash des indizierten Stands |
| extractor | TEXT | NN, z. B. `plaintext-v1` |
| char_count | INTEGER | NN |
| truncated | INTEGER | NN 0/1 |
| indexed_at | INTEGER | NN |

### 6.7 `scan_runs`
| Spalte | Typ | Regeln |
|---|---|---|
| scan_id | TEXT | **PK** |
| root_id | TEXT | NN, FK storage_roots CASCADE |
| generation | INTEGER | NN |
| kind | TEXT | CHECK IN ('full','reconcile','subtree') |
| status | TEXT | CHECK IN ('running','succeeded','failed','cancelled') |
| started_at, finished_at | INTEGER | |
| stats_json | TEXT | json_valid |

### 6.8 `operations`
| Spalte | Typ | Regeln |
|---|---|---|
| op_id | TEXT | **PK** |
| kind | TEXT | NN, CHECK IN ('create_file','create_dir','edit','write','rename','move','copy','delete','undo') |
| status | TEXT | NN, CHECK IN ('previewed','pending_approval','approved','running','succeeded','failed','partially_failed','rejected','expired','undone') |
| principal | TEXT | NN, z. B. `user:desktop`, `agent:my-coding-agent` |
| session_id | TEXT | NN |
| root_id | TEXT | FK storage_roots ON DELETE SET NULL |
| summary | TEXT | NN, menschenlesbar („3 Dateien nach D:\Archive verschieben“) |
| request_json | TEXT | NN, json_valid - Parameter **ohne** Dateiinhalte; bei `pending_approval` zusätzlich `planned_steps[]` (Schrittmetadaten, erwarteter Zustand, `pre_kind`) und `approval_payloads[]` (nur Verweise auf gestagte Dateien/Snapshots) [S6-05] |
| result_json | TEXT | json_valid |
| error_code | TEXT | |
| undo_of | TEXT | FK operations ON DELETE SET NULL |
| undone_by | TEXT | FK operations ON DELETE SET NULL |
| created_at | INTEGER | NN |
| started_at, finished_at | INTEGER | |

Indizes: (created_at), (status), (principal, created_at).
Status-Übergänge (vom Core erzwungen):
`previewed` (Endzustand) · `pending_approval → approved → running` · `pending_approval → rejected|expired` ·
`running → succeeded|failed|partially_failed` · `succeeded → undone`.
Löschen: nur durch Aufbewahrungs-Job (Standard 180 Tage), Items `CASCADE`.

### 6.9 `operation_items`
Ein Schritt einer Operation (eine Operation kann viele Dateien betreffen).
| Spalte | Typ | Regeln |
|---|---|---|
| item_id | INTEGER | **PK** |
| op_id | TEXT | NN, FK operations ON DELETE CASCADE |
| seq | INTEGER | NN, **U** (op_id, seq) |
| action | TEXT | NN, CHECK IN ('mkdir','create','write','rename','move','copy','recycle') |
| entry_uid | TEXT | (kein FK – Datei kann verschwinden) |
| src_path | TEXT | absoluter Pfad zum Zeitpunkt |
| dst_path | TEXT | |
| pre_hash, post_hash | BLOB | |
| pre_size, post_size | INTEGER | |
| pre_mtime, post_mtime | INTEGER | |
| snapshot_id | TEXT | FK snapshots ON DELETE SET NULL |
| status | TEXT | NN, CHECK IN ('pending','done','failed','rolled_back','skipped') |
| error_code | TEXT | |

**Write-Ahead-Regel:** Item wird mit `status='pending'` und allen `pre_*`-Werten **committet, bevor**
die Dateisystemaktion beginnt. Danach `done` + `post_*`. So findet die Wiederherstellung nach Absturz
jeden halb ausgeführten Schritt.
Bei `pending_approval` entstehen Operation, `pending`-Items mit `pre_*`-Werten und `approvals`-Zeile in
einer Transaktion; die `pre_*`-Werte enthalten auch den Hash vorhandener Dateien für die spätere
Erneut-Prüfung (S6-05).

### 6.10 `snapshots`
| Spalte | Typ | Regeln |
|---|---|---|
| snapshot_id | TEXT | **PK** |
| op_id | TEXT | NN, FK operations ON DELETE CASCADE |
| entry_uid | TEXT | |
| original_path | TEXT | NN |
| store_rel_path | TEXT | NN, relativ zu `%LOCALAPPDATA%\NEXUS\safety\snapshots\` |
| size | INTEGER | NN |
| hash | BLOB | NN |
| state | TEXT | NN, CHECK IN ('available','purged','missing') |
| created_at | INTEGER | NN |
| expires_at | INTEGER | NN |

### 6.11 `approvals`
| Spalte | Typ | Regeln |
|---|---|---|
| approval_id | TEXT | **PK** |
| op_id | TEXT | NN, **U**, FK operations ON DELETE CASCADE |
| requested_by | TEXT | NN (Principal) |
| risk | TEXT | NN, CHECK IN ('low','medium','high') |
| preview_json | TEXT | NN, json_valid (Diff-Zusammenfassung, Pfade, Größen) |
| status | TEXT | NN, CHECK IN ('pending','approved','rejected','expired') |
| decided_by | TEXT | nur `user:*`-Principals |
| decided_at | INTEGER | |
| expires_at | INTEGER | NN, Standard +24 h |
| created_at | INTEGER | NN |

`preview_json` speichert `ApprovalPreviewDto` (Pfade, Größen, Statistik, optional Diff und `reason` als
fremden Text mit `untrusted: true`). Der Begründungstext erscheint nie im Log und im Audit nur als Länge.
Dateiinhalte offener Operationen stehen nicht in der Datenbank, sondern unter
`<Datenordner>\safety\pending\<op_id>-<seq>.bin`; die Zeile in `request_json` nennt nur den Dateinamen.
Entscheidung, Ablauf und eine fehlgeschlagene Erneut-Prüfung entfernen die gestagten Dateien (S6-05).
Keine neue Migration nötig; die Tabelle aus 0005 genügt.

### 6.12 `agent_profiles`
| Spalte | Typ | Regeln |
|---|---|---|
| profile_id | TEXT | **PK**, Slug `[a-z0-9-]{2,40}` |
| display_name | TEXT | NN |
| enabled | INTEGER | NN, Standard 1 |
| rate_limit_per_min | INTEGER | NN, Standard 120 |
| max_read_bytes | INTEGER | NN, Standard 1 048 576 |
| created_at, updated_at | INTEGER | NN |

### 6.13 `permission_grants`
| Spalte | Typ | Regeln |
|---|---|---|
| principal | TEXT | NN, nur `agent:<profile_id>` (CHECK) [D-145] |
| root_id | TEXT | NN, FK storage_roots ON DELETE CASCADE |
| permission | TEXT | NN, CHECK IN ('filesystem.read','filesystem.search','filesystem.create','filesystem.modify','filesystem.move','filesystem.delete') |
| mode | TEXT | NN, CHECK IN ('allow','approval_required') |
| created_at | INTEGER | NN |

**PK** (principal, root_id, permission). Fehlt eine Zeile → verweigert.
Menschen (`user:*`) haben alle Rechte im Code und **keine Zeilen** in dieser Tabelle [D-145]; Methoden nur für
`user:desktop` (`approvals.decide`, `grants.*`, `profiles.*`) bleiben für `user:cli` gesperrt. `permission_grants`
enthält deshalb nur Agenten-Zeilen.
Validierung (Core **und** DB-Trigger auf INSERT/UPDATE): `agent:*` + `filesystem.delete` ist in v0.1
**nicht speicherbar** [D-107]. `profiles.delete` entfernt die Grants des Profils in derselben Transaktion.

### 6.14 `audit_events`
| Spalte | Typ | Regeln |
|---|---|---|
| event_id | INTEGER | **PK** |
| ts | INTEGER | NN |
| principal | TEXT | NN |
| event_type | TEXT | NN, CHECK IN ('tool_call','op_executed','op_failed','permission_denied','approval_decided','settings_changed','tags_changed','ui_changed','grant_changed','provider_used','cloud_transfer','root_changed','recovery') |
| op_id | TEXT | Verweis auf `operations.op_id`, **ohne** Fremdschlüssel (siehe unten) |
| target | TEXT | Pfad oder Objekt-ID |
| details_json | TEXT | json_valid, **keine Dateiinhalte, keine Secrets** |

Index (ts), (principal, ts). Unveränderbar per Trigger:
```sql
CREATE TRIGGER audit_no_update BEFORE UPDATE ON audit_events
BEGIN SELECT RAISE(ABORT, 'audit_events is append-only'); END;
CREATE TRIGGER audit_delete_only_expired BEFORE DELETE ON audit_events
WHEN old.ts > (CAST(strftime('%s','now') AS INTEGER) - 90*86400) * 1000
BEGIN SELECT RAISE(ABORT, 'audit_events younger than retention'); END;
```
(Aufbewahrung 90 Tage; Wert bei Änderung per Migration anpassen.)

**Kein Fremdschlüssel auf `operations`:** Das Protokoll ist unveränderlich (Trigger oben). Ein
`ON DELETE SET NULL` würde beim Löschen einer alten Operation (Aufbewahrung, 6.8) eine Änderung an
`audit_events` auslösen, die der Trigger abbricht – alte Operationen ließen sich dann nie löschen.
Ein Audit-Eintrag behält deshalb die ID auch einer gelöschten Operation. Migration 0004 baut die
Tabelle für die neuen Typen neu auf (Daten, Indizes und beide Trigger übernommen); `tags.*` schreibt
`tags_changed`, `ui.*` schreibt `ui_changed`.

### 6.15 `settings`
| Spalte | Typ | Regeln |
|---|---|---|
| key | TEXT | **PK**, Punkt-Notation (`daemon.idle_shutdown_minutes`) |
| value_json | TEXT | NN, json_valid |
| updated_at | INTEGER | NN |

Gültige Schlüssel und Typen definiert der Core (Registry); unbekannte Schlüssel → `INVALID_ARGUMENT`.
**Niemals Secrets.**

### 6.16 `projects` und `project_files`
`projects`: project_id TEXT **PK**; name TEXT NN; name_key TEXT NN **U**; description TEXT;
ai_context TEXT (Hinweise des Menschen für Agenten, max. 20 000 Zeichen);
primary_root_id TEXT FK storage_roots ON DELETE SET NULL; created_at, updated_at NN.

`project_files`: project_id TEXT FK projects CASCADE; entry_id INTEGER FK file_entries CASCADE;
role TEXT NN CHECK IN ('member','key_file'); added_at NN; **PK** (project_id, entry_id).

Ein Projekt ist eine **virtuelle Sammlung**, kein Ordner. Dateien bleiben, wo sie sind.

### 6.17 `tags` und `file_tags`
`tags`: tag_id TEXT **PK**; name TEXT NN; name_key TEXT NN **U**; color TEXT CHECK (color GLOB '#[0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f][0-9A-Fa-f]'); created_at NN.
`file_tags`: entry_id INTEGER FK file_entries CASCADE; tag_id TEXT FK tags CASCADE; added_by TEXT NN; added_at NN; **PK** (entry_id, tag_id); Index (tag_id).

(Der Brief nannte nur `file_tags`; eine eigene `tags`-Tabelle ist nötig für Umbenennen und Farben.)

### 6.18 `ai_providers`
| Spalte | Typ | Regeln |
|---|---|---|
| provider_id | TEXT | **PK** |
| kind | TEXT | NN, CHECK IN ('openai_compatible') – weitere später |
| display_name | TEXT | NN |
| base_url | TEXT | NN, `https://` oder `http://127.0.0.1`/`localhost` |
| default_model | TEXT | NN |
| locality | TEXT | NN, CHECK IN ('local','cloud') |
| secret_ref | TEXT | Name des Eintrags im Windows Credential Manager, z. B. `NEXUS/ai-provider/<id>`; NULL = kein Schlüssel |
| allow_file_content | INTEGER | NN, **Standard 0** |
| enabled | INTEGER | NN, Standard 1 |
| created_at, updated_at | INTEGER | NN |

**API-Schlüssel stehen nie in dieser Tabelle.**

### 6.19 Vorbereitet, aber nicht in Migration 0001: `file_embeddings`
```
embedding_id INTEGER PK, entry_id FK file_entries CASCADE, model_id TEXT NN,
chunk_no INTEGER NN, chunk_hash BLOB NN, dims INTEGER NN, vector BLOB NN (f32 little-endian),
created_at NN, U(entry_id, model_id, chunk_no)
```
Wird in v0.2 per Migration angelegt (Begründung: keine toten Tabellen; `entry_id` ist stabil genug).

### 6.20 UI-Daten (Migration in Sprint 4, D-128)
`entry_appearance`: entry_id INTEGER **PK** FK file_entries ON DELETE CASCADE; color TEXT NN CHECK IN
('grey','red','blue','green','yellow'); updated_at NN. (Fehlt eine Zeile → Standardfarbe grey.)

`pinned_entries`: entry_id INTEGER **PK** FK file_entries ON DELETE CASCADE; position INTEGER NN; pinned_at NN.
Index (position). Wird für „Pinned“ auf Home und „Favorites“ in der Seitenleiste verwendet
(`placement` TEXT NN CHECK IN ('home','sidebar','both'), Standard 'both').

`recent_entries`: entry_id INTEGER **PK** FK file_entries ON DELETE CASCADE; opened_at NN; open_count INTEGER NN
Standard 1. Index (opened_at DESC). Aufräumen: nur die letzten 200 behalten.

Einstellung `user.display_name` (Text, max. 40 Zeichen) für die Begrüßung auf Home.

## 7. Beziehungen (Übersicht)

```
volumes 1─n storage_roots 1─n file_entries (Baum über parent_id)
                    │                 ├─1 content_index / file_content_fts / file_name_fts
                    │                 ├─n file_tags n─1 tags
                    │                 └─n project_files n─1 projects
                    ├─n permission_grants (principal → agent_profiles bei agent:*)
                    └─n scan_runs
operations 1─n operation_items n─1 snapshots
operations 1─1 approvals
operations 1─n audit_events
```

## 8. Migrationen

- Ort: `crates/nexus-db/migrations/NNNN_beschreibung.sql`, Ausführung über `sqlx::migrate!`.
- **Nur vorwärts.** Eine einmal gemergte Migration wird nie mehr geändert (sqlx prüft Prüfsummen).
- Vor jeder Migration: Sicherung per `VACUUM INTO backups\pre-migration-<version>.db`, sofern die DB schon
  Tabellen enthält. `<version>` ist die Zielversion. Existiert die Datei nach einem Fehlversuch bereits,
  bekommt die neue Sicherung einen Zeitstempel; vorhandene Sicherungen werden nie überschrieben.
- Öffnet `nexusd` eine DB mit **neuerer** Schemaversion als bekannt → Abbruch mit `SCHEMA_TOO_NEW`
  (kein stilles Downgrade).
- Jede Migration braucht einen Test: leere DB → alle Migrationen; und Fixture des vorherigen Stands → neu.
- SQLx-Abfragen: **Laufzeit-API** (`sqlx::query_as::<_, T>(..)`) statt Compile-Zeit-Makros [D-115].
  Absicherung durch Repository-Tests gegen In-Memory-DB.

## 9. Transaktionen

| Vorgang | Transaktionsgrenze |
|---|---|
| Index-Batch | bis 1000 Einträge pro Transaktion |
| Operation anlegen | Operation + Items (pending) + ggf. Approval: eine Transaktion |
| Ausführungsschritt | Item → `done` + Index-Update des Eintrags: eine Transaktion pro Item |
| Operation abschließen | Status + Audit-Event: eine Transaktion |
| Ordner verschieben (Index) | alle Nachfahren in einer Transaktion |

Dateisystem und DB sind **nicht** gemeinsam atomar. Deshalb Write-Ahead-Regel (6.9) und
Wiederherstellung (Abschnitt 10).

## 10. Wiederherstellung nach Absturz

Beim Start von `nexusd`:
1. `PRAGMA quick_check`. Fehlschlag → DB umbenennen (`nexus.db.corrupt-<ts>`), letzte Sicherung
   wiederherstellen, falls vorhanden, sonst neue DB + Vollscan. Ereignis `recovery` in Audit + UI-Hinweis.
2. Alle Operationen mit `status='running'` oder `status='approved'`: Für jedes `pending`-Item
   tatsächlichen Zustand prüfen (existiert Ziel? Hash = `post`/`pre`?) → `done` oder `failed`.
   `approved` wird zuvor nach `running` überführt. Operation → `succeeded`, `partially_failed` oder
   `failed`. Ergebnis als Audit-Event `recovery`, Hinweis in der UI.
3. `pending_approval` bleibt bei der Absturzwiederherstellung unangetastet. Die Freigabe-Prüfung
   setzt abgelaufene Anträge (`expires_at` in der Vergangenheit) beim Start auf `expired` (S6-05).
4. Alle Roots: Abgleich (Reconciliation), weil Änderungen während der Laufzeitpause verpasst wurden.
5. Snapshots: Dateien ohne DB-Eintrag (verwaist) werden nach 7 Tagen gelöscht; Einträge ohne Datei → `missing`.

## 11. Veraltete Indexeinträge

- Jeder Scan erhöht `scan_generation` des Roots. Nach erfolgreichem Lesen eines Ordners werden
  Kinder mit älterer Generation gelöscht (Regel in Abschnitt 5).
- Einträge, deren Ordner nicht gelesen werden konnte (Zugriff verweigert), bekommen `index_state='stale'`.
- **Einzelner Eintrag (D-137):** Ein Watcher-Ereignis mit konkretem Pfad wird durch gezieltes Lesen genau dieses Pfads geprüft.
  Ergibt das `NotFound` **und** ist der Elternordner lesbar, wird nur dieser Eintrag (mit Teilbaum) gelöscht. Ordner- und
  Root-Abgleiche löschen weiterhin nur nach vollständig gelesenem Elternordner.
- **Ausstehende Löschung (D-140):** Ein fehlender Eintrag mit stabiler `fs_file_id` wird bis zu zwei Sekunden als ausstehend
  geführt, bevor er gelöscht wird. Taucht die Datei oder der Ordner in dieser Zeit unter einem anderen Pfad auf, wird sie/er über die
  `fs_file_id` verschoben; `uid`, Tags, Farbe und Anheftung bleiben. Einträge ohne `fs_file_id` und Volumes ohne stabile
  Datei-IDs werden weiterhin sofort gelöscht. Fehlende Einträge mit `fs_file_id` schiebt auch der Abgleich des Elternordners auf
  (Datei und Ordner, BUG-005); ohne stabile ID behandelt sie der Elternabgleich wie bisher.
- **Schwung von Pfaden (BUG-005):** Über 100 Pfade in einem Watcher-Batch vergleicht der Indexer die betroffenen Elternordner,
  solange es höchstens 100 sind; nur ein Schwung über mehr als 100 Ordner vergleicht den ganzen Root. Ein Verschieben von 100
  Dateien nennt 200 Pfade in zwei Ordnern und kostet damit so viel wie diese zwei Ordner, nicht wie der Speicherbereich.
- Offline-Roots: Einträge bleiben unverändert, UI kennzeichnet sie.
- API-Antworten enthalten `index_fresh_at`, damit Agenten wissen, wie alt die Daten sind.
- Vor jeder **schreibenden** Operation prüft der Core den Ist-Zustand auf der Platte – der Index ist
  für Schreibentscheidungen nie die Quelle der Wahrheit.
