# Manueller Testplan – Sprint 3

Dieser Testplan prüft den Stand `0.1.0-dev.3` von Hand: den Index nach dem Start, Änderungen
außerhalb von NEXUS, den Live-Abgleich im Explorer, die Statusleiste, Wechseldatenträger
(Abziehen und Anstecken, auch mit anderem Laufwerksbuchstaben) und große Ordner.

Die automatisierten Prüfungen (`./scripts/check.ps1`, Rust-Tests, Vitest, Playwright) decken den
Code ab. Die Benchmarkwerte stehen in `docs/benchmarks/`. Dieser Plan prüft, was sich nur am
laufenden Programm beurteilen lässt.

## 0. Vorbereitung

**Voraussetzungen**

- Windows 11, ein Laufwerk mit NTFS und mindestens 2 GB freiem Platz (Beispiele unten: `D:`).
- Repository ausgecheckt, Rust-Toolchain und Node.js aus `DEVELOPMENT.md` eingerichtet,
  `npm install` in `apps/desktop` ausgeführt.
- Optional für die Wechseldatenträger-Fälle: ein USB-Stick (exFAT oder NTFS), der entfernt
  werden darf.

**Testdaten und Benchmark-Werkzeug**

```powershell
cd <Repository>
cargo build --release -p nexus-bench
.\target\release\nexus-bench.exe generate --dataset DS-10K --seed 42 D:\NEXUS-Test\DS-10K
```

Der Datensatz liegt nicht im Repository. Für den großen Ordner kann zusätzlich
`--dataset DS-FLAT --files 100000` verwendet werden; die Erzeugung dauert einige Minuten.

**App bauen und starten**

```powershell
cd <Repository>\apps\desktop
npm run tauri build -- --debug
$env:NEXUS_DATA_DIR = "D:\NEXUS-Test\daten"
& "$env:LOCALAPPDATA\NEXUS_dev\target\debug\nexus-desktop.exe"
```

`NEXUS_DATA_DIR` legt einen eigenen Datenordner an. Für einen frischen Zustand vor jedem Durchlauf
den Ordner `D:\NEXUS-Test\daten` löschen.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder
**nicht ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit.
Das Protokoll gehört nicht in dieses Repository.

---

## 1. Index und Statusleiste

### T-01 – Erster Scan mit Fortschritt

**Ziel:** Die Oberfläche zeigt den Indexfortschritt und danach den fertigen Stand.

1. Löschen Sie `D:\NEXUS-Test\daten`, starten Sie die App.
2. Fügen Sie `D:\NEXUS-Test\DS-10K` als Speicherbereich hinzu.
3. Beobachten Sie die Statusleiste rechts.

**Erwartet:**

- Während des Scans steht dort „Indexing… n files“ mit einer gelben Markierung.
- Nach dem Scan steht dort ein grüner Haken mit „Indexed · HH:MM“ (24-Stunden-Zeit).
- Ein Ordner mit 10.000 Dateien wird vollständig angezeigt; die Zähler in der Statusleiste
  stimmen mit dem Explorer überein.

### T-02 – Index nach einem Neustart

**Ziel:** Der gespeicherte Index wird wiederverwendet und ohne erneuten Vollscan aktuell gehalten.

1. Schließen Sie die App und starten Sie sie erneut (gleicher `NEXUS_DATA_DIR`).
2. Öffnen Sie den Speicherbereich und einen Unterordner.

**Erwartet:**

- Der Ordnerinhalt erscheint sofort; die Statusleiste zeigt wieder „Indexed“ mit einer neuen Zeit.
- Es gibt keinen sichtbaren Vollscan-Fortschritt über alle 10.000 Dateien.
- Die Dateien und Ordner sind vollständig, auch nach dem Neustart.

### T-03 – Änderung außerhalb von NEXUS erscheint live

**Ziel:** Der Watcher hält den offenen Ordner aktuell, ohne dass die App neu geladen wird.

1. Öffnen Sie in NEXUS `D:\NEXUS-Test\DS-10K\live` (der Ordner wird vom Benchmark-Werkzeug
   angelegt) oder einen anderen kleinen Unterordner.
2. Legen Sie im Windows-Explorer in genau diesem Ordner eine Datei `live-test.txt` an.
3. Warten Sie höchstens 2 Sekunden.

**Erwartet:**

- `live-test.txt` erscheint in NEXUS, ohne dass der Ordner neu geöffnet wird.
- Auswahl und Scrollposition des Ordners bleiben erhalten.
- Benennen Sie die Datei im Windows-Explorer um: Der neue Name erscheint ebenfalls innerhalb
  von 2 Sekunden.

### T-04 – Löschen außerhalb von NEXUS erscheint live

**Ziel:** Auch Entfernungen werden ohne Neuladen übernommen.

1. Löschen Sie `live-test.txt` im Windows-Explorer.
2. Beobachten Sie den offenen Ordner in NEXUS.

**Erwartet:**

- Der Eintrag verschwindet innerhalb von 2 Sekunden.
- Es erscheint keine Fehlermeldung und kein leerer Ordner.

### T-05 – Statusleiste entspricht der Vorlage

**Ziel:** Die Statusleiste sieht wie `docs/ui/screens/explorer.png` aus.

1. Öffnen Sie die Referenz `docs/ui/screens/explorer.png`.
2. Vergleichen Sie die Statusleiste bei 1440×900 mit der App.

**Erwartet:**

- Links: Ordner-/Dateizähler und ggf. „n selected · Größe“.
- Rechts: grüner Haken mit „Indexed · HH:MM“ und die Protokollversion; keine erfundenen
  Agenten- oder Freigabezahlen.
- Farben und Abstände entsprechen den Design-Tokens.

---

## 2. Wechseldatenträger

Für diese Fälle wird ein USB-Stick benötigt. Ist keiner verfügbar, den Fall als
**nicht ausführbar** protokollieren.

### T-06 – Stick abziehen: Offline ohne Neustart

**Ziel:** Ein fehlendes Laufwerk wird sofort sichtbar, ohne dass die App abstürzt.

1. Stecken Sie den USB-Stick an, legen Sie darauf einen Ordner `NexusTest` an und fügen Sie
   ihn als Speicherbereich hinzu.
2. Warten Sie, bis die Statusleiste „Indexed“ zeigt.
3. Entfernen Sie den Stick über das Windows-Symbol in der Taskleiste („Sicher entfernen“).
4. Beobachten Sie die Seitenleiste und den Explorer, ohne die App neu zu starten.

**Erwartet:**

- In der Seitenleiste steht hinter dem Speicherbereich innerhalb weniger Sekunden **Offline**.
- Der Explorer bleibt bedienbar; geöffnete Ordner melden einen Offline-Fehler statt
  abzustürzen.
- Die Indexeinträge bleiben erhalten (nach dem erneuten Anstecken wieder sichtbar).

### T-07 – Stick anstecken: wieder online

**Ziel:** Der Speicherbereich findet sein Laufwerk wieder.

1. Stecken Sie den Stick wieder an (möglichst an denselben Anschluss).
2. Warten Sie einige Sekunden und öffnen Sie den Speicherbereich.

**Erwartet:**

- Die Seitenleiste zeigt wieder den freien Platz statt **Offline**.
- Der Inhalt erscheint; die Statusleiste zeigt „Indexed“.

### T-08 – Anderer Laufwerksbuchstabe ohne Neustart

**Ziel:** Der Watcher wird nach einem Laufwerkswechsel neu gestartet (Nachtrag aus S3-05).

1. Stecken Sie den Stick ab und warten Sie, bis **Offline** erscheint.
2. Stecken Sie den Stick an einem anderen Anschluss wieder an, sodass Windows einen anderen
   Laufwerksbuchstaben vergibt (z. B. `E:` statt `F:`).
3. Legen Sie auf dem Stick im Speicherbereich eine neue Datei an.
4. Öffnen Sie den Speicherbereich in NEXUS.

**Erwartet:**

- Die neue Datei erscheint ohne Neustart der App.
- Änderungen im Windows-Explorer auf dem Stick erscheinen weiterhin live.
- Kein Absturz, kein dauerhaft hängender Watcher.

---

## 3. Große Ordner

### T-09 – 100.000 Einträge in einem Ordner

**Ziel:** Ein extremer Ordner bleibt bedienbar; die gemessene Grenze ist dokumentiert.

1. Erzeugen Sie den Datensatz (dauert einige Minuten):

   ```powershell
   .\target\release\nexus-bench.exe generate --dataset DS-FLAT --seed 42 --files 100000 D:\NEXUS-Test\DS-FLAT-100K
   ```

2. Fügen Sie `D:\NEXUS-Test\DS-FLAT-100K` als Speicherbereich hinzu und warten Sie auf
   „Indexed“.
3. Öffnen Sie den Ordner und scrollen Sie bis ans Ende.
4. Sortieren Sie nach **Size** und scrollen Sie erneut.

**Erwartet:**

- Der Ordner öffnet sich und die Liste lädt seitenweise nach; es gibt keine doppelten Zeilen.
- Das Scrollen bleibt bedienbar, kann bei 100.000 Einträgen aber spürbar nachladen.
- Die Statusleiste zählt 100.000 Dateien.
- **Bekannter Befund:** `files.list` braucht in einem Ordner mit 100.000 Einträgen p95 etwa
  1,5 s statt < 100 ms (siehe Benchmarkbericht). Das ist als Aufgabe für Sprint 4 notiert und
  kein Fehler dieses Testplans.

### T-10 – 50.000 Dateien in der App (Bildrate)

**Ziel:** Die virtualisierte Liste bleibt flüssig.

1. Erzeugen Sie den Ordner wie in T-09, aber mit 50.000 Dateien.
2. Öffnen Sie die Entwicklerwerkzeuge (F12 oder Rechtsklick → *Inspect*), aktivieren Sie im
   Reiter **Rendering** die **Frame Rendering Stats** und scrollen Sie etwa 10 Sekunden.
3. Notieren Sie die niedrigste Bildrate und ob ein sichtbares Stocken auftritt.

**Erwartet:**

- Kein Einfrieren der App, keine doppelten oder fehlenden Zeilen.
- Die Bildrate wird notiert; der Zielwert aus TESTING.md 6.1 ist ≥ 55 FPS.

---

## 4. Abschluss

### T-11 – Ruhiger Abschlusslauf

**Ziel:** Nach allen Fällen ist die App weiterhin stabil.

1. Schließen Sie die App und starten Sie sie erneut mit dem vorbereiteten Datenordner.
2. Öffnen Sie nacheinander *Home*, *Explorer*, *Search*, *AI Workspace*, *Activity* und
   *Settings*.

**Erwartet:**

- Alle sechs Bereiche öffnen ohne Fehlermeldung.
- Die Speicherbereiche und der Index sind vorhanden.
- Es gibt keine Abstürze und keine dauerhaft sichtbaren Fehlermeldungen.

---

## 5. Bekannte Grenzen dieses Stands

- **Suche:** Die Suche in Name und Inhalt folgt in Sprint 4. Der Inhaltsindex wird bereits
  geschrieben, aber noch nicht automatisch nach jedem Scan gestartet.
- **Aktionen:** Umbenennen, Verschieben, Löschen und Hochladen in der App folgen in Sprint 5.
- **Agenten und Freigaben:** folgen in Sprint 6; die Statusleiste zeigt deshalb keine Agenten-
  oder Freigabezahlen.
- **DS-100K (5.000 Ordner):** Der offizielle Benchmark in dieser Runde nutzt DS-10K und
  DS-FLAT mit 100.000 Einträgen. DS-100K kann mit demselben Werkzeug erzeugt und gemessen
  werden.
