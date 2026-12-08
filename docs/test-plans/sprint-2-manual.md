# Manueller Testplan – Sprint 2

Dieser Testplan prüft den Stand `0.1.0-dev.2` von Hand: Speicherbereiche anlegen, Ordner
durchblättern, Dateien öffnen, Pfadsicherheit bei Junctions und langen Pfaden, das Verhalten
eines abgezogenen Wechseldatenträgers, einen Ordner mit 50.000 Dateien und die sichtbare
Startfehlermeldung im Release-Build.

Die automatisierten Prüfungen (`./scripts/check.ps1`, Rust-Tests, Vitest, Playwright) decken den
Code ab. Dieser Plan prüft, was sich nur am laufenden Programm beurteilen lässt.

## 0. Vorbereitung

**Voraussetzungen**

- Windows 11, ein Laufwerk mit NTFS und mindestens 2 GB freiem Platz (Beispiele unten: `D:`).
- Repository ausgecheckt, Rust-Toolchain und Node.js aus `DEVELOPMENT.md` eingerichtet,
  `npm install` in `apps/desktop` ausgeführt.
- Ein Texteditor als Standardprogramm für `.txt` (z. B. Notepad).
- Optional für die Wechseldatenträger-Fälle: ein USB-Stick, der entfernt werden darf.
- Optional für die Bildratenmessung: Entwicklerwerkzeuge (in Debug-Builds über F12 oder
  Rechtsklick → *Inspect* erreichbar).

**Testdaten anlegen**

Öffnen Sie PowerShell 7 und führen Sie den Block aus. Er legt einen eigenen Testbaum an; es werden
keine vorhandenen Dateien verändert.

```powershell
$base = "D:\NEXUS-Test"
New-Item -ItemType Directory -Path $base -Force | Out-Null
New-Item -ItemType Directory -Path "$base\root" -Force | Out-Null
New-Item -ItemType Directory -Path "$base\root\Ebene 1\Ebene 2\Ebene 3" -Force | Out-Null
Set-Content -Path "$base\root\notiz.txt" -Value "NEXUS Testdatei"
Set-Content -Path "$base\root\Ebene 1\Ebene 2\Ebene 3\tief.txt" -Value "Drei Ebenen tief"
Set-Content -Path "$base\root\gross.txt" -Value ("x" * 200000)
New-Item -ItemType Directory -Path "$base\root\leer" -Force | Out-Null
```

**App bauen und starten**

```powershell
cd <Repository>\apps\desktop
npm run tauri build -- --debug
$env:NEXUS_DATA_DIR = "D:\NEXUS-Test\daten"
& "$env:LOCALAPPDATA\NEXUS_dev\target\debug\nexus-desktop.exe"
```

`NEXUS_DATA_DIR` legt einen eigenen Datenordner an, damit vorhandene Einstellungen den Test nicht
beeinflussen. Ohne diese Variable nutzt die App `%LOCALAPPDATA%\NEXUS`. Für einen frischen Zustand
vor jedem Durchlauf den Ordner `D:\NEXUS-Test\daten` löschen.

Die genannten Pfade zu den Programmen gelten, wenn `scripts/dev-env.ps1` geladen ist (setzt
`CARGO_TARGET_DIR` auf `%LOCALAPPDATA%\NEXUS_dev\target`). Andernfalls liegen die Programme unter
`apps\desktop\src-tauri\target\debug` bzw. `…\release`.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder
**nicht ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit.
Das Protokoll gehört nicht in dieses Repository.

---

## 1. Grundfunktionen

### T-01 – Erster Start ohne Speicherbereich

**Ziel:** Leerzustand ist verständlich und nicht mit erfundenen Daten gefüllt.

1. Löschen Sie `D:\NEXUS-Test\daten`, starten Sie die App wie oben.
2. Betrachten Sie die Seitenleiste (Bereich *Storage*) und den Explorer.

**Erwartet:**

- Seitenleiste: „Add a folder to get started.“ mit Knopf **Add folder**.
- Explorer: derselbe Hinweis, darunter der Knopf **Add folder**.
- Statusleiste: „No storage area selected“ und „Not indexed yet“; keine Agenten- oder
  Freigabezahlen.
- Unten rechts: `Protocol 1.0`.

### T-02 – Speicherbereich über den Windows-Ordnerdialog hinzufügen

**Ziel:** Der Dialog liefert einen Pfad, der Ordner wird dauerhaft gespeichert.

1. Klicken Sie auf **Add folder** (oder auf **+** neben dem Arbeitsbereichsnamen).
2. Wählen Sie im Windows-Dialog `D:\NEXUS-Test\root` und bestätigen Sie.
3. Schließen Sie die App und starten Sie sie erneut.

**Erwartet:**

- Der Ordner erscheint sofort unter *Storage* mit dem Namen `root` und einer Angabe wie
  „… free“.
- Der Explorer öffnet den Ordner: Überschrift `root`, darunter z. B. „2 files · 2 folders here“.
- Nach dem Neustart ist der Speicherbereich weiterhin vorhanden und wird automatisch geöffnet.

### T-03 – Ablehnung: Ordner ist bereits ein Speicherbereich

**Ziel:** Doppelte Einträge werden verhindert.

1. Klicken Sie erneut auf **+** und wählen Sie wieder `D:\NEXUS-Test\root`.

**Erwartet:**

- Unter *Storage* erscheint die Meldung „This folder is already a storage area.“ mit **Dismiss**.
- Der Speicherbereich wird nicht ein zweites Mal angelegt.

### T-04 – Ablehnung: überlappender Ordner

**Ziel:** Überlappende Speicherbereiche werden verhindert.

1. Legen Sie `D:\NEXUS-Test\root\Ebene 1` als Speicherbereich an.

**Erwartet:**

- Meldung „This folder overlaps an existing storage area.“
- Kein zusätzlicher Eintrag in der Seitenleiste.

### T-05 – Ablehnung: Windows-Systemordner

**Ziel:** Systemordner bleiben unangetastet.

1. Klicken Sie auf **+** und wählen Sie `C:\Windows`.

**Erwartet:**

- Meldung „Windows system folders cannot be storage areas.“
- Kein zusätzlicher Eintrag.

### T-06 – Drei Ebenen, Breadcrumb, Zurück und Vorwärts

**Ziel:** Navigation durch echte Ordner.

1. Öffnen Sie in der Seitenleiste den Speicherbereich `root`.
2. Doppelklicken Sie nacheinander auf die Ordnerkarten `Ebene 1`, `Ebene 2`, `Ebene 3`.
3. Prüfen Sie die Breadcrumb in der Werkzeugleiste.
4. Klicken Sie auf **Back** und danach auf **Forward**.

**Erwartet:**

- Jede Ebene zeigt ihren Namen als Überschrift und die Anzahl der Einträge darunter.
- Die Breadcrumb lautet `root › Ebene 1 › Ebene 2 › Ebene 3`; der letzte Teil ist hervorgehoben.
- **Back** führt eine Ebene zurück, **Forward** wieder vor; die Breadcrumb folgt mit.
- Ein Klick auf einen früheren Breadcrumb-Teil springt direkt dorthin.

### T-07 – Datei im Standardprogramm öffnen

**Ziel:** `files.open_external` startet das eingerichtete Programm.

1. Öffnen Sie `D:\NEXUS-Test\root` im Explorer.
2. Doppelklicken Sie auf `notiz.txt`.

**Erwartet:**

- Der Standardeditor öffnet sich mit dem Inhalt „NEXUS Testdatei“.
- Die App bleibt geöffnet und zeigt keinen Fehler.

### T-08 – Details-Panel mit echten Metadaten

**Ziel:** Die Dateivorschau zeigt Werte aus dem Dateisystem.

1. Klicken Sie in `root` einmal auf `notiz.txt` (nicht doppelklicken).
2. Ist das Details-Panel geschlossen, öffnen Sie es über **Details panel** rechts in der
   Werkzeugleiste.
3. Prüfen Sie die Zeilen **Modified**, **Location**, **Tags** und **Agent access**.

**Erwartet:**

- Name, Typ und eine lesbare Größe (z. B. „1.5 KB“) erscheinen.
- **Location** zeigt den vollständigen Pfad `D:\NEXUS-Test\root\notiz.txt`.
- **Tags** zeigt „—“; **Agent access** zeigt „Available in a later version“.
- Kein erfundener Wert, keine Platzhalterzahl.

### T-09 – Sortierung und Seiten

**Ziel:** Sortieren läuft über den Core und bleibt beim Nachladen stabil.

1. Öffnen Sie einen Ordner mit mehr als 500 Einträgen (siehe T-15) oder nutzen Sie `root`.
2. Klicken Sie auf die Spaltenköpfe **Name**, **Modified** und **Size**, jeweils zweimal.
3. Scrollen Sie in einem großen Ordner bis ans Ende.

**Erwartet:**

- Jeder Klick kehrt die Reihenfolge der Dateiliste um.
- Die Unterordner erscheinen als Karten oberhalb der Liste und bleiben von der Sortierung der
  Dateien unberührt.
- Die Auswahl wird beim Sortieren zurückgesetzt.
- Beim Scrollen erscheinen weitere Einträge ohne Sprünge oder doppelte Zeilen.

### T-10 – Aktionen ohne Backend melden sich ehrlich

**Ziel:** Keine vorgetäuschten Erfolge.

1. Klicken Sie im Explorer auf **New folder**.
2. Öffnen Sie mit Rechtsklick auf eine Ordnerkarte das Kontextmenü und wählen Sie eine
   Ordnerfarbe.
3. Klicken Sie im Details-Panel auf **Add to AI context**.

**Erwartet:**

- **New folder** und **Add to AI context** melden „Available in a later version“.
- Eine Ordnerfarbe ändert nur die Anzeige und bietet **Undo** an; nach einem Neustart ist die
  Farbe wieder grau.

---

## 2. Wechseldatenträger

Für diese Fälle wird ein USB-Stick benötigt. Ist keiner verfügbar, den Fall als
**nicht ausführbar** protokollieren.

### T-11 – USB-Speicherbereich wird nach dem Abziehen als offline erkannt

**Ziel:** Ein fehlendes Laufwerk führt zu einer klaren Meldung statt zu einem Absturz.

1. Stecken Sie den USB-Stick an, legen Sie darauf einen Ordner `Testordner` an und fügen Sie den
   übergeordneten Ordner als Speicherbereich hinzu (T-02).
2. Öffnen Sie den Speicherbereich und darin `Testordner`; der Inhalt muss erscheinen.
3. Entfernen Sie den Stick über das Windows-Symbol in der Taskleiste („Sicher entfernen“).
4. Klicken Sie in der Seitenleiste auf den Speicherbereich (nicht auf den bereits geöffneten
   Unterordner).
5. Starten Sie die App neu.

**Erwartet:**

- Nach Schritt 4 zeigt der Explorer „The drive of the storage root is not available“ mit
  **Try again**; die App bleibt bedienbar.
- Nach dem Neustart steht in der Seitenleiste hinter dem Speicherbereich **Offline**.

### T-12 – USB-Speicherbereich wird nach dem Anstecken wieder nutzbar

**Ziel:** Der gespeicherte Speicherbereich findet sein Laufwerk wieder.

1. Stecken Sie den Stick wieder an (möglichst an denselben Anschluss).
2. Starten Sie die App neu und öffnen Sie den Speicherbereich.

**Erwartet:**

- Die Seitenleiste zeigt wieder den freien Platz statt **Offline**.
- Der Inhalt des Ordners erscheint; **Try again** ist nicht mehr nötig.

---

## 3. Pfadsicherheit

### T-13 – Junction im Speicherbereich wird nicht verfolgt

**Ziel:** Ein Link im Ordner führt nicht aus dem Speicherbereich heraus.

1. Legen Sie eine Junction auf `C:\Windows` an:

   ```powershell
   cmd /c mklink /J "D:\NEXUS-Test\root\windows-link" "C:\Windows"
   ```

2. Öffnen Sie `D:\NEXUS-Test\root` in der App und suchen Sie den Eintrag `windows-link`.
3. Doppelklicken Sie auf `windows-link`.

**Erwartet:**

- Der Eintrag wird als Zeile angezeigt, aber nicht als Ordnerkarte geöffnet.
- Es erscheint ein Hinweis mit dem Text „the path contains a link“ (Toast oder Meldung).
- Überschrift und Breadcrumb bleiben bei `root`; es erscheint **kein** Windows-Inhalt.
- Die App bleibt bedienbar.

4. Entfernen Sie die Junction danach wieder:

   ```powershell
   cmd /c rmdir "D:\NEXUS-Test\root\windows-link"
   ```

### T-14 – Langer Pfad über 260 Zeichen

**Ziel:** Lange Pfade innerhalb eines Speicherbereichs funktionieren.

1. Legen Sie einen tiefen Pfad mit langen Namen an. Der Präfix `\\?\` umgeht das 260-Zeichen-Limit
   von PowerShell:

   ```powershell
   $p = "\\?\D:\NEXUS-Test\lang"
   1..6 | ForEach-Object { $p = "$p\ebene-" + ("x" * 40) + "-$_" }
   [System.IO.Directory]::CreateDirectory($p) | Out-Null
   [System.IO.File]::WriteAllText("$p\lang.txt", "Langer Pfad")
   ($p -replace '^\\\\\?\\', '').Length
   ```

   Die Ausgabe muss größer als 260 sein.

2. Legen Sie `D:\NEXUS-Test\lang` als Speicherbereich an (T-02) und klicken Sie sich durch die
   sechs Ebenen bis zu `lang.txt`.
3. Öffnen Sie `lang.txt` per Doppelklick.

**Erwartet:**

- Alle Ebenen lassen sich öffnen; es erscheint kein Fehler und kein leerer Ordner.
- Das Details-Panel zeigt den vollständigen langen Pfad.
- Der Standardeditor öffnet die Datei mit dem Inhalt „Langer Pfad“.

---

## 4. Große Ordner

### T-15 – 50.000 Dateien: Scrollen und Bildrate

**Ziel:** Ein sehr großer Ordner bleibt bedienbar.

1. Erzeugen Sie den Ordner (dauert einige Minuten):

   ```powershell
   $many = "D:\NEXUS-Test\viele"
   New-Item -ItemType Directory -Path $many -Force | Out-Null
   1..50000 | ForEach-Object {
     New-Item -ItemType File -Path (Join-Path $many ("datei-{0:D5}.txt" -f $_)) -Force | Out-Null
   }
   ```

2. Legen Sie `D:\NEXUS-Test\viele` als Speicherbereich an.
3. Scrollen Sie zügig von oben nach unten und wieder zurück, bis mindestens 2.000 Einträge
   nachgeladen sind.
4. Öffnen Sie die Entwicklerwerkzeuge (F12 oder Rechtsklick → *Inspect*), aktivieren Sie im
   Reiter **Rendering** die **Frame Rendering Stats** und scrollen Sie erneut für etwa
   10 Sekunden.
5. Notieren Sie die niedrigste angezeigte Bildrate und ob ein sichtbares Stocken auftritt.
6. Sortieren Sie nach **Size** und scrollen Sie erneut.

**Erwartet:**

- Die Liste lädt seitenweise nach; es entstehen keine Lücken und keine doppelten Zeilen.
- Das Scrollen wirkt flüssig und ohne sichtbares Ruckeln beim Nachladen.
- Die Sortierung bleibt auch nach dem Scrollen erhalten.
- Die Statusleiste zählt 50.000 Dateien (plus ggf. Ordner) und zeigt „Not indexed yet“.

Sind die Entwicklerwerkzeuge im Build nicht erreichbar, beurteilen Sie das Scrollen nur visuell
und vermerken Sie das im Protokoll.

---

## 5. Startfehler im Release-Build

### T-16 – Unbrauchbarer Datenordner zeigt eine Meldung

**Ziel:** Die App beendet sich nicht still, wenn die Datenbank nicht geöffnet werden kann.

1. Bauen Sie den Release-Build:

   ```powershell
   cd <Repository>\apps\desktop
   npm run tauri build
   ```

2. Legen Sie eine Datei an, die als Datenordner unbrauchbar ist:

   ```powershell
   Set-Content -Path "D:\NEXUS-Test\kein-ordner.txt" -Value "blockiert"
   ```

3. Starten Sie die gebaute App mit diesem Wert:

   ```powershell
   $env:NEXUS_DATA_DIR = "D:\NEXUS-Test\kein-ordner.txt"
   & "$env:LOCALAPPDATA\NEXUS_dev\target\release\nexus-desktop.exe"
   ```

**Erwartet:**

- Das Fenster bleibt offen und zeigt „NEXUS FS could not start“ sowie den Hinweis
  „NEXUS FS could not open its data folder. Choose a writable folder or set NEXUS_DATA_DIR.“
  mit dem konkreten Fehler in Klammern.
- Der Knopf **Try again** ist vorhanden.
- Kein stilles Beenden, kein leeres Fenster.

4. Beenden Sie die App und entfernen Sie die Umgebungsvariable in derselben Sitzung:

   ```powershell
   Remove-Item Env:NEXUS_DATA_DIR
   ```

---

## 6. Optik und Abschluss

### T-17 – Übereinstimmung mit dem freigegebenen Design

**Ziel:** Die Oberfläche entspricht weiterhin der Vorlage.

1. Öffnen Sie `docs/ui/screens/explorer.png` als Referenz.
2. Vergleichen Sie Fensteraufteilung, Titelleiste, Seitenleiste, Werkzeugleiste, Dateiliste und
   Statusleiste bei 1440×900.
3. Verkleinern Sie das Fenster unter 1200 px Breite und unter 1040 px Breite.

**Erwartet:**

- Aufbau, Abstände, Farben und Schrift entsprechen der Vorlage.
- Unter 1200 px wird das Details-Panel ausgeblendet, unter 1040 px die Seitenleiste.
- Es erscheinen keine leeren Flächen oder überlappenden Elemente.

### T-18 – Abschlusslauf

**Ziel:** Nach allen Fällen ist die App weiterhin stabil.

1. Schließen Sie die App und starten Sie sie erneut mit dem vorbereiteten Datenordner.
2. Öffnen Sie nacheinander *Home*, *Explorer*, *Search*, *AI Workspace*, *Activity* und
   *Settings*.

**Erwartet:**

- Alle sechs Bereiche öffnen ohne Fehlermeldung.
- Die zuvor angelegten Speicherbereiche sind vorhanden.
- Es gibt keine Abstürze und keine dauerhaft sichtbaren Fehlermeldungen.

---

## 7. Bekannte Grenzen dieses Stands

Diese Punkte sind kein Fehler, sondern der Umfang von Sprint 2:

- **Speicherbereich entfernen:** In der Oberfläche gibt es noch keinen Befehl zum Entfernen.
  `roots.remove` ist im Core vorhanden, wird aber erst mit einer späteren Oberfläche erreichbar.
  Der Fall lässt sich deshalb nicht über die App prüfen; die Funktion ist durch automatisierte
  Core-Tests abgedeckt.
- **Aktualisierung im Betrieb:** Änderungen an Laufwerken und Ordnern werden nicht automatisch
  gemeldet. Ein abgezogener Datenträger erscheint nach dem Neustart als **Offline**.
- **Index:** Suche und Index folgen in Sprint 3; die Statusleiste zeigt deshalb „Not indexed yet“.
- **Tags, Favoriten, Ordnerbaum:** Diese Bereiche zeigen weiterhin Beispieldaten; ihre Funktionen
  folgen in späteren Sprints.
