//! Markdown report for a benchmark run (TESTING.md 6.4).

use std::process::Command;
use std::time::Duration;

use crate::mcp::McpReport;
use crate::measure::{BenchResult, OperationReport, Stats};

#[derive(Debug, Clone)]
pub struct Environment {
    pub date: String,
    pub cpu: String,
    pub ram_gb: String,
    pub os: String,
    pub disk: String,
    pub commit: String,
}

pub fn environment(commit: Option<&str>) -> Environment {
    let mut environment = Environment {
        date: "unknown".to_owned(),
        cpu: "unknown".to_owned(),
        ram_gb: "unknown".to_owned(),
        os: "unknown".to_owned(),
        disk: "unknown".to_owned(),
        commit: commit.map_or_else(git_commit, str::to_owned),
    };

    let script = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
try {
  $os = Get-CimInstance Win32_OperatingSystem
  $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
  $cs = Get-CimInstance Win32_ComputerSystem
  try { $disk = (Get-PhysicalDisk | Select-Object -First 1).MediaType } catch { $disk = "unknown" }
  "date=" + (Get-Date -Format "yyyy-MM-dd HH:mm")
  "cpu=" + $cpu.Name.Trim()
  "ram_gb=" + [math]::Round($cs.TotalPhysicalMemory / 1GB, 1)
  "os=" + $os.Caption + " " + $os.Version
  "disk=" + $disk
} catch {
  "error"
}
"#;
    if let Ok(output) = Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .output()
        && output.status.success()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some((key, value)) = line.split_once('=')
                && !value.trim().is_empty()
            {
                match key.trim() {
                    "date" => environment.date = value.trim().to_owned(),
                    "cpu" => environment.cpu = value.trim().to_owned(),
                    "ram_gb" => environment.ram_gb = value.trim().to_owned(),
                    "os" => environment.os = value.trim().to_owned(),
                    "disk" => environment.disk = value.trim().to_owned(),
                    _ => {}
                }
            }
        }
    }
    environment
}

fn git_commit() -> String {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn seconds(duration: Duration) -> String {
    format!("{:.3} s", duration.as_secs_f64())
}

fn millis(value: f64) -> String {
    format!("{value:.2} ms")
}

fn table_row(name: &str, target: &str, stats: Stats) -> String {
    format!(
        "| {name} | {target} | {} | {} | {} | {} |",
        millis(stats.p50_ms),
        millis(stats.p95_ms),
        millis(stats.max_ms),
        stats.runs
    )
}

fn assessment(stats: Stats, limit_ms: f64) -> &'static str {
    if stats.runs == 0 {
        "nicht gemessen"
    } else if stats.p95_ms < limit_ms {
        "erreicht"
    } else {
        "nicht erreicht"
    }
}

/// Renders the complete report. Raw values stay in the tables so a later run can be compared.
pub fn render(result: &BenchResult, environment: &Environment) -> String {
    let files_per_second = if result.first_index.as_secs_f64() > 0.0 {
        result.files as f64 / result.first_index.as_secs_f64()
    } else {
        0.0
    };
    let peak_memory = result.peak_memory.map_or_else(
        || "nicht gemessen".to_owned(),
        |bytes| format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0)),
    );
    let large_folder_note = if result.large_folder {
        if result.list_last.p95_ms < 100.0 && result.incremental_large.p95_ms < 1000.0 {
            "Ziele für den großen Ordner erreicht (`files.list` p95 < 100 ms, Änderung p95 < 1 s)."
        } else {
            "**Ziel für den großen Ordner nicht erreicht:** p95 über 100 ms beim Öffnen oder über 1 s bei einer Änderung."
        }
    } else {
        "Der Datensatz hat keinen Ordner mit 100.000 Einträgen; die Messung mit DS-FLAT steht im eigenen Bericht."
    };
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };

    format!(
        r#"# Benchmark – {dataset}

- Datum: {date}
- Commit: `{commit}`
- Datensatz: `{dataset}` ({files} Dateien, {folders} Ordner, {bytes} Bytes)
- Build: `{build}` (`cargo run --release -p nexus-bench`)
- Läufe je Zielwert: {runs}
- Werkzeug: `nexus-bench run <datensatz>` (Core im selben Prozess)

## Hardware und System

| Feld | Wert |
|---|---|
| CPU | {cpu} |
| RAM | {ram_gb} GB |
| Windows | {os} |
| Datenträger | {disk} |

## 1. Erstindizierung

| Kennzahl | Wert |
|---|---|
| Dauer | {first_index} |
| Dateien pro Sekunde | {files_per_second:.0} |
| Dateien | {files} |
| Ordner (einschließlich Wurzel) | {folders} |
| Datenbankgröße (DB + WAL + SHM) | {db_size:.2} MB |
| Speicherspitze (Working Set) | {peak_memory} |

## 2. Abgleich nach Neustart ohne Änderungen

| Kennzahl | Wert |
|---|---|
| Dauer | {reconcile_unchanged} |

## 3. Abgleich nach 1 % Änderungen außerhalb von NEXUS

| Kennzahl | Wert |
|---|---|
| Geänderte Dateien | {changed_files} |
| Dauer | {reconcile_changed} |

## 4. Zielwerte aus TESTING.md 6.1

Gemessen über den Core im selben Prozess; die UI-Ebene (Ende-zu-Ende) und die Bildrate
werden im manuellen Testplan geprüft.

| Messung | Ziel | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
{list_first_row}
{list_last_row}
{metadata_row}
{search_row}
{content_search_row}
{incremental_row}
{incremental_large_row}

| Messung | Bewertung |
|---|---|
| Indizierten Ordner öffnen (`files.list`, erste Seite 500) | {open_assessment} |
| Metadatenabfrage | {metadata_assessment} |
| Dateinamensuche (100k Einträge) | {search_assessment} |
| Inhaltssuche (zusätzliche Messung, kein Ziel in 6.1) | {content_search_assessment} |
| Inkrementelle Änderung (1 Datei) bis Index aktuell | {incremental_assessment} |
| Inkrementelle Änderung im großen Ordner (1 Datei) | {incremental_large_assessment} |
| KI-Werkzeugaufruf ohne Modell (MCP → nexusd → Antwort) | separat mit `nexus-bench mcp` gemessen (S6-10) |
| Scrollen in 100k-Liste (≥ 55 FPS) | nicht gemessen – UI-Messung, manueller Testplan |

## 5. Watcher unter Last

| Kennzahl | Wert |
|---|---|
| Neu angelegte Dateien | {load_files} |
| Anlegen | {load_create} |
| Bis der Index vollständig ist | {load_indexed} |
| Ziel „10.000 Dateien in 10 s, danach vollständiger Index“ | {load_assessment} |

## Großer Ordner (Nachtrag aus S3-07)

Der Wurzelordner enthält {root_files} Einträge.

- Erste Seite: p95 {list_first_p95} (max {list_first_max})
- Letzte Seite: p95 {list_last_p95} (max {list_last_max})
- Inkrementelle Änderung im großen Ordner: p95 {incremental_large_p95} (max {incremental_large_max})
- {large_folder_note}

## 6. Dateiaktionen über den Core (Sprint 5)

Alle Werte laufen durch dieselbe Operation-Pipeline wie in der App: Write-Ahead-Protokoll,
Pfadsperren, Index-Aktualisierung. Für sie gibt es noch keine Vorgabe in TESTING.md 6.1; sie sind
der Ausgangspunkt für die nächste Runde.

| Messung | Vorgabe | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
{rename_row}
{move_row}
{edit_row}
{undo_row}

- „Umbenennen“ und „Verschieben“ messen jeweils eine Aktion über 100 Dateien (ein `files.move`
  beziehungsweise 100 einzelne `files.rename`).
- „Bearbeiten“ ersetzt den ganzen Inhalt einer 1-MiB-Textdatei; NEXUS legt dabei vorher einen
  Snapshot an. „Undo“ spielt diesen Snapshot zurück.
- Die Scratch-Dateien liegen unter `ops/` im Datensatz und entstehen erst nach der Inhaltssuche,
  damit sie deren Messung nicht verändern.

## Hinweise

- Die Datensätze liegen nicht im Repository; `nexus-bench generate` erzeugt sie reproduzierbar.
- Der lokale Datensatzpfad steht nicht im Bericht, damit keine Benutzerpfade veröffentlicht werden.
- Der Abgleich nach 1 % Änderungen wurde nach einem Neustart des Core gemessen.
- Der Watcher-Test legt die Dateien so schnell wie möglich an; die tatsächliche Dauer steht oben.
- Die Inhaltssuche wurde in einem eigenen Extraktionslauf nach den übrigen Messwerten
  aufgenommen; danach war die Extraktion für den Watcher-Test wieder ausgeschaltet.
"#,
        dataset = result.dataset,
        date = environment.date,
        commit = environment.commit,
        files = result.files,
        folders = result.folders,
        bytes = result.bytes,
        runs = result.runs,
        build = build,
        cpu = environment.cpu,
        ram_gb = environment.ram_gb,
        os = environment.os,
        disk = environment.disk,
        first_index = seconds(result.first_index),
        files_per_second = files_per_second,
        db_size = result.db_bytes as f64 / (1024.0 * 1024.0),
        peak_memory = peak_memory,
        reconcile_unchanged = seconds(result.reconcile_unchanged),
        changed_files = result.changed_files,
        reconcile_changed = seconds(result.reconcile_changed),
        list_first_row = table_row("`files.list` erste Seite", "< 100 ms", result.list_first),
        list_last_row = table_row("`files.list` letzte Seite", "< 100 ms", result.list_last),
        metadata_row = table_row("Metadatenabfrage", "< 50 ms", result.metadata),
        search_row = table_row("Dateinamensuche", "< 100 ms", result.search),
        content_search_row = table_row("Inhaltssuche", "keine Vorgabe", result.content_search),
        incremental_row = table_row("Inkrementelle Änderung", "< 1 s", result.incremental),
        incremental_large_row = table_row(
            "Inkrementelle Änderung im großen Ordner",
            "< 1 s",
            result.incremental_large
        ),
        open_assessment = assessment(result.list_first, 100.0),
        metadata_assessment = assessment(result.metadata, 50.0),
        search_assessment = assessment(result.search, 100.0),
        content_search_assessment = if result.content_search.runs == 0 {
            "nicht gemessen"
        } else {
            "gemessen (keine Vorgabe in 6.1)"
        },
        incremental_assessment = assessment(result.incremental, 1000.0),
        incremental_large_assessment = assessment(result.incremental_large, 1000.0),
        load_files = result.load.files,
        load_create = seconds(result.load.create),
        load_indexed = seconds(result.load.indexed),
        load_assessment = if result.load.create <= Duration::from_secs(10) {
            "erreicht (Anlegen ≤ 10 s, Index vollständig)"
        } else {
            "Anlegen dauerte länger als 10 s; Index trotzdem vollständig"
        },
        root_files = result.root_files,
        list_first_p95 = millis(result.list_first.p95_ms),
        list_first_max = millis(result.list_first.max_ms),
        list_last_p95 = millis(result.list_last.p95_ms),
        list_last_max = millis(result.list_last.max_ms),
        incremental_large_p95 = millis(result.incremental_large.p95_ms),
        incremental_large_max = millis(result.incremental_large.max_ms),
        large_folder_note = large_folder_note,
        rename_row = table_row(
            "Umbenennen von 100 Dateien",
            "keine Vorgabe",
            result.rename_batch
        ),
        move_row = table_row(
            "Verschieben von 100 Dateien",
            "keine Vorgabe",
            result.move_batch
        ),
        edit_row = table_row(
            "Bearbeiten einer 1-MiB-Datei mit Snapshot",
            "keine Vorgabe",
            result.edit_snapshot
        ),
        undo_row = table_row(
            "Rückgängig (Undo) der Bearbeitung",
            "keine Vorgabe",
            result.undo_edit
        ),
    )
}

/// Renders the focused rename/move report with the phase table (BUG-005).
pub fn render_operations(result: &OperationReport, environment: &Environment) -> String {
    let phase_rows: String = result
        .phases
        .iter()
        .map(|(name, stats)| {
            format!(
                "| `{name}` | {} | {} | {} | {} |",
                millis(stats.p50_ms),
                millis(stats.p95_ms),
                millis(stats.max_ms),
                stats.runs
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };

    format!(
        r#"# Benchmark – Dateiaktionen mit Phasen ({dataset})

- Datum: {date}
- Commit: `{commit}`
- Datensatz: `{dataset}` ({files} Dateien, {folders} Ordner)
- Build: `{build}` (`cargo run --release -p nexus-bench`)
- Läufe je Wert: {runs}; Dateien je Aktion: {batch}
- Werkzeug: `nexus-bench operations <datensatz>` (Core im selben Prozess, Spans des Core)

## Hardware und System

| Feld | Wert |
|---|---|
| CPU | {cpu} |
| RAM | {ram_gb} GB |
| Windows | {os} |
| Datenträger | {disk} |

## Messung

| Messung | p50 | p95 | max | Läufe |
|---|---|---|---|---|
| Umbenennen einer Datei | {rename_p50} | {rename_p95} | {rename_max} | {rename_runs} |
| Verschieben von {batch} Dateien (ein Aufruf) | {move_p50} | {move_p95} | {move_max} | {move_runs} |

## Phasen (je Lauf summiert, p50/p95/max über die Läufe)

| Phase | p50 | p95 | max | Werte |
|---|---|---|---|---|
{phase_rows}

`ops.check` = Recht, Schutzliste, Zustand auf der Platte und Konfliktprüfung; `ops.write_ahead` = Zeile
der Operation vor der ersten Änderung; `ops.fs` = die Dateisystem-Aktion der Pipeline; `ops.audit` =
Abschluss der Operation und Audit-Ereignis; `index.update` = gezielte Index-Aktualisierung (D-137).

## Hinweise

- Der Datensatz wird nicht verändert außer den Scratch-Ordnern `ops/rename` und `ops/move-*`.
- Der lokale Pfad steht nicht im Bericht, damit keine Benutzerpfade veröffentlicht werden.
"#,
        dataset = result.dataset,
        date = environment.date,
        commit = environment.commit,
        files = result.files,
        folders = result.folders,
        runs = result.runs,
        batch = result.batch,
        build = build,
        cpu = environment.cpu,
        ram_gb = environment.ram_gb,
        os = environment.os,
        disk = environment.disk,
        rename_p50 = millis(result.rename.p50_ms),
        rename_p95 = millis(result.rename.p95_ms),
        rename_max = millis(result.rename.max_ms),
        rename_runs = result.rename.runs,
        move_p50 = millis(result.moved.p50_ms),
        move_p95 = millis(result.moved.p95_ms),
        move_max = millis(result.moved.max_ms),
        move_runs = result.moved.runs,
        phase_rows = phase_rows,
    )
}

/// Renders the MCP latency report of `nexus-bench mcp` (S6-10).
pub fn render_mcp(result: &McpReport, environment: &Environment) -> String {
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    format!(
        r#"# Benchmark – MCP-Latenz ({dataset})

- Datum: {date}
- Commit: `{commit}`
- Datensatz: `{dataset}` ({files} Dateien, {folders} Ordner, {bytes} Bytes)
- Build: `{build}` (`cargo run --release -p nexus-bench`)
- Läufe je Messung: {runs} (p50/p95/max), je ein nicht gezählter Aufwärmaufruf
- Werkzeug: `nexus-bench mcp <datensatz>` (`nexus-mcp` → `nexusd`, eigener temporärer `NEXUS_DATA_DIR`)

## Hardware und System

| Feld | Wert |
|---|---|
| CPU | {cpu} |
| RAM | {ram_gb} GB |
| Windows | {os} |
| Datenträger | {disk} |

## Messung

| Messung | Ziel | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
{read_file_row}
{search_files_row}
{list_directory_row}
{pipe_row}

| Messung | Bewertung |
|---|---|
| `read_file` 4 KiB über `nexus-mcp` → `nexusd` | {read_file_assessment} |
| `search_files` über `nexus-mcp` → `nexusd` | {search_files_assessment} |
| `list_directory` über `nexus-mcp` → `nexusd` | {list_directory_assessment} |
| Pipe-Roundtrip (`system.status`, `nexusd` direkt) | {pipe_assessment} |

## Hinweise

- Die drei MCP-Werkzeugaufrufe laufen über einen Kindprozess `nexus-mcp.exe --profile bench-agent`
  (stdio) und die Named Pipe zu `nexusd`; das Ziel p95 < 50 ms gilt für diese Aufrufe.
- Der Pipe-Roundtrip misst `system.status` auf einer bereits geöffneten Desktop-Verbindung an
  `nexusd` ohne `nexus-mcp` und dient als Vergleichsbasis.
- Je Werkzeug gibt es vor der Messung einen Aufruf zur Prüfung der Antwort und zum Aufwärmen; er
  zählt nicht zu den Läufen.
- `read_file` liest `{read_file_name}` mit {read_file_bytes} Bytes im Wurzelordner des Datensatzes;
  der Benchmark legt diese Datei dort an. `search_files` fragt nach `{search_query}`;
  `list_directory` listet die erste Seite mit bis zu {list_limit} Einträgen des Wurzelordners.
- Der Benchmark nutzt einen eigenen temporären Datenordner und eine eigene Pipe; der Datensatzpfad
  und der Datenordner stehen nicht im Bericht.
"#,
        dataset = result.dataset,
        date = environment.date,
        commit = environment.commit,
        files = result.files,
        folders = result.folders,
        bytes = result.bytes,
        runs = result.runs,
        build = build,
        cpu = environment.cpu,
        ram_gb = environment.ram_gb,
        os = environment.os,
        disk = environment.disk,
        read_file_row = table_row(
            "`read_file` 4 KiB über `nexus-mcp` → `nexusd`",
            "< 50 ms",
            result.read_file
        ),
        search_files_row = table_row(
            "`search_files` über `nexus-mcp` → `nexusd`",
            "< 50 ms",
            result.search_files
        ),
        list_directory_row = table_row(
            "`list_directory` über `nexus-mcp` → `nexusd`",
            "< 50 ms",
            result.list_directory
        ),
        pipe_row = table_row(
            "Pipe-Roundtrip (`system.status`, `nexusd` direkt)",
            "Vergleich",
            result.pipe_roundtrip
        ),
        read_file_assessment = assessment(result.read_file, 50.0),
        search_files_assessment = assessment(result.search_files, 50.0),
        list_directory_assessment = assessment(result.list_directory, 50.0),
        pipe_assessment = assessment(result.pipe_roundtrip, 50.0),
        read_file_name = crate::mcp::READ_FILE_NAME,
        read_file_bytes = crate::mcp::READ_FILE_BYTES,
        search_query = crate::mcp::SEARCH_QUERY,
        list_limit = crate::mcp::LIST_LIMIT,
    )
}
