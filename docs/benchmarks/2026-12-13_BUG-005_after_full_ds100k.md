# Benchmark – DS-100K-full

- Datum: 2026-12-13 17:53
- Commit: `f12a165-fix`
- Datensatz: `DS-100K-full` (100000 Dateien, 5000 Ordner, 836858 Bytes)
- Build: `release` (`cargo run --release -p nexus-bench`)
- Läufe je Zielwert: 20
- Werkzeug: `nexus-bench run <datensatz>` (Core im selben Prozess)

## Hardware und System

| Feld | Wert |
|---|---|
| CPU | AMD Ryzen 5 7535HS with Radeon Graphics |
| RAM | 27.3 GB |
| Windows | Microsoft Windows 11 Pro 10.0.26300 |
| Datenträger | SSD |

## 1. Erstindizierung

| Kennzahl | Wert |
|---|---|
| Dauer | 54.789 s |
| Dateien pro Sekunde | 1825 |
| Dateien | 100000 |
| Ordner (einschließlich Wurzel) | 5000 |
| Datenbankgröße (DB + WAL + SHM) | 105.93 MB |
| Speicherspitze (Working Set) | 22.3 MB |

## 2. Abgleich nach Neustart ohne Änderungen

| Kennzahl | Wert |
|---|---|
| Dauer | 19.150 s |

## 3. Abgleich nach 1 % Änderungen außerhalb von NEXUS

| Kennzahl | Wert |
|---|---|
| Geänderte Dateien | 100 |
| Dauer | 19.348 s |

## 4. Zielwerte aus TESTING.md 6.1

Gemessen über den Core im selben Prozess; die UI-Ebene (Ende-zu-Ende) und die Bildrate
werden im manuellen Testplan geprüft.

| Messung | Ziel | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
| `files.list` erste Seite | < 100 ms | 1.73 ms | 2.65 ms | 11.14 ms | 20 |
| `files.list` letzte Seite | < 100 ms | 1.79 ms | 1.93 ms | 2.10 ms | 20 |
| Metadatenabfrage | < 50 ms | 0.95 ms | 1.28 ms | 1.31 ms | 20 |
| Dateinamensuche | < 100 ms | 15.39 ms | 20.54 ms | 21.64 ms | 20 |
| Inhaltssuche | keine Vorgabe | 334.30 ms | 365.91 ms | 375.46 ms | 20 |
| Inkrementelle Änderung | < 1 s | 216.33 ms | 218.52 ms | 218.56 ms | 20 |
| Inkrementelle Änderung im großen Ordner | < 1 s | 215.82 ms | 220.36 ms | 259.08 ms | 20 |

| Messung | Bewertung |
|---|---|
| Indizierten Ordner öffnen (`files.list`, erste Seite 500) | erreicht |
| Metadatenabfrage | erreicht |
| Dateinamensuche (100k Einträge) | erreicht |
| Inhaltssuche (zusätzliche Messung, kein Ziel in 6.1) | gemessen (keine Vorgabe in 6.1) |
| Inkrementelle Änderung (1 Datei) bis Index aktuell | erreicht |
| Inkrementelle Änderung im großen Ordner (1 Datei) | erreicht |
| KI-Werkzeugaufruf ohne Modell (MCP → nexusd → Antwort) | nicht gemessen – MCP folgt in Sprint 6 |
| Scrollen in 100k-Liste (≥ 55 FPS) | nicht gemessen – UI-Messung, manueller Testplan |

## 5. Watcher unter Last

| Kennzahl | Wert |
|---|---|
| Neu angelegte Dateien | 10000 |
| Anlegen | 2.712 s |
| Bis der Index vollständig ist | 6.771 s |
| Ziel „10.000 Dateien in 10 s, danach vollständiger Index“ | erreicht (Anlegen ≤ 10 s, Index vollständig) |

## Großer Ordner (Nachtrag aus S3-07)

Der Wurzelordner enthält 21 Einträge.

- Erste Seite: p95 2.65 ms (max 11.14 ms)
- Letzte Seite: p95 1.93 ms (max 2.10 ms)
- Inkrementelle Änderung im großen Ordner: p95 220.36 ms (max 259.08 ms)
- Der Datensatz hat keinen Ordner mit 100.000 Einträgen; die Messung mit DS-FLAT steht im eigenen Bericht.

## 6. Dateiaktionen über den Core (Sprint 5)

Alle Werte laufen durch dieselbe Operation-Pipeline wie in der App: Write-Ahead-Protokoll,
Pfadsperren, Index-Aktualisierung. Für sie gibt es noch keine Vorgabe in TESTING.md 6.1; sie sind
der Ausgangspunkt für die nächste Runde.

| Messung | Vorgabe | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
| Umbenennen von 100 Dateien | keine Vorgabe | 1055.54 ms | 1087.08 ms | 1099.03 ms | 20 |
| Verschieben von 100 Dateien | keine Vorgabe | 613.01 ms | 674.40 ms | 700.44 ms | 20 |
| Bearbeiten einer 1-MiB-Datei mit Snapshot | keine Vorgabe | 41.86 ms | 46.89 ms | 54.38 ms | 20 |
| Rückgängig (Undo) der Bearbeitung | keine Vorgabe | 39.01 ms | 51.71 ms | 55.28 ms | 20 |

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
