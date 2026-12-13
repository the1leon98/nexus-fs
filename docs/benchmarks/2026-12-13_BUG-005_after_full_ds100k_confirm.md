# Benchmark – DS-100K-confirm

- Datum: 2026-12-13 18:00
- Commit: `f12a165-fix`
- Datensatz: `DS-100K-confirm` (100000 Dateien, 5000 Ordner, 836858 Bytes)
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
| Dauer | 55.058 s |
| Dateien pro Sekunde | 1816 |
| Dateien | 100000 |
| Ordner (einschließlich Wurzel) | 5000 |
| Datenbankgröße (DB + WAL + SHM) | 105.82 MB |
| Speicherspitze (Working Set) | 21.7 MB |

## 2. Abgleich nach Neustart ohne Änderungen

| Kennzahl | Wert |
|---|---|
| Dauer | 18.828 s |

## 3. Abgleich nach 1 % Änderungen außerhalb von NEXUS

| Kennzahl | Wert |
|---|---|
| Geänderte Dateien | 100 |
| Dauer | 19.346 s |

## 4. Zielwerte aus TESTING.md 6.1

Gemessen über den Core im selben Prozess; die UI-Ebene (Ende-zu-Ende) und die Bildrate
werden im manuellen Testplan geprüft.

| Messung | Ziel | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
| `files.list` erste Seite | < 100 ms | 1.74 ms | 1.97 ms | 2.24 ms | 20 |
| `files.list` letzte Seite | < 100 ms | 1.76 ms | 1.91 ms | 1.92 ms | 20 |
| Metadatenabfrage | < 50 ms | 0.89 ms | 1.33 ms | 1.38 ms | 20 |
| Dateinamensuche | < 100 ms | 14.71 ms | 20.96 ms | 21.25 ms | 20 |
| Inhaltssuche | keine Vorgabe | 333.47 ms | 351.62 ms | 363.79 ms | 20 |
| Inkrementelle Änderung | < 1 s | 215.55 ms | 219.38 ms | 236.27 ms | 20 |
| Inkrementelle Änderung im großen Ordner | < 1 s | 215.79 ms | 227.92 ms | 258.82 ms | 20 |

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
| Anlegen | 2.677 s |
| Bis der Index vollständig ist | 6.670 s |
| Ziel „10.000 Dateien in 10 s, danach vollständiger Index“ | erreicht (Anlegen ≤ 10 s, Index vollständig) |

## Großer Ordner (Nachtrag aus S3-07)

Der Wurzelordner enthält 21 Einträge.

- Erste Seite: p95 1.97 ms (max 2.24 ms)
- Letzte Seite: p95 1.91 ms (max 1.92 ms)
- Inkrementelle Änderung im großen Ordner: p95 227.92 ms (max 258.82 ms)
- Der Datensatz hat keinen Ordner mit 100.000 Einträgen; die Messung mit DS-FLAT steht im eigenen Bericht.

## 6. Dateiaktionen über den Core (Sprint 5)

Alle Werte laufen durch dieselbe Operation-Pipeline wie in der App: Write-Ahead-Protokoll,
Pfadsperren, Index-Aktualisierung. Für sie gibt es noch keine Vorgabe in TESTING.md 6.1; sie sind
der Ausgangspunkt für die nächste Runde.

| Messung | Vorgabe | p50 | p95 | max | Läufe |
|---|---|---|---|---|---|
| Umbenennen von 100 Dateien | keine Vorgabe | 1055.44 ms | 1097.15 ms | 1147.76 ms | 20 |
| Verschieben von 100 Dateien | keine Vorgabe | 599.42 ms | 645.42 ms | 675.18 ms | 20 |
| Bearbeiten einer 1-MiB-Datei mit Snapshot | keine Vorgabe | 40.37 ms | 52.10 ms | 63.08 ms | 20 |
| Rückgängig (Undo) der Bearbeitung | keine Vorgabe | 39.28 ms | 46.87 ms | 50.65 ms | 20 |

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
