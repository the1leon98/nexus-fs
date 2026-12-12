# Manueller Testplan – Sprint 5

Dieser Testplan prüft den Stand `0.1.0-dev.5` von Hand: den eigenen NEXUS-Ordner, Begrüßung mit
Namen, alle Dateiaktionen in der App, den Konflikt-Dialog mit seinen drei Wegen, den Papierkorb
(auch an der Größen- und Laufwerksgrenze), Undo über Meldung, Tastatur und Activity, den Absturz
mitten in einer Operation, Projekte und einen ruhigen Abschlusslauf.

Die automatisierten Prüfungen (`scripts/check.ps1`, Rust-Tests, Vitest, Playwright) und die
Benchmarkwerte (`docs/benchmarks/`) decken Code und Core ab. Dieser Plan prüft, was sich nur am
laufenden Programm beurteilen lässt.

**Alle Schritte sind ohne Terminal auszuführen.** Die App und die Testordner sind vorbereitet; nur
der Abschnitt „CLI“ am Ende wird von der Entwicklung ausgeführt.

## 0. Vorbereitung

**Von der Entwicklung vorbereitet**

- Windows 11 mit NTFS.
- Die App liegt als Verknüpfung **„NEXUS FS - Sprint 5 Test“** auf dem Desktop. Die Verknüpfung
  startet die App bereits mit einem eigenen Datenordner
  (`NEXUS_DATA_DIR = D:\NEXUS-Test\Sprint5\daten`).
- Testordner:
  - `D:\NEXUS-Test\Sprint5\Aktionen` – ein Ordner mit mehreren Dateien und zwei Unterordnern
    (`Ziel`, `Archiv`); hier laufen alle Dateiaktionen.
  - `D:\NEXUS-Test\Sprint5\Papierkorb` – enthält `klein.txt` (wenige Kilobyte) und `gross.bin`
    (5 MB) für den Papierkorb-Test auf `G:`.
  - `D:\NEXUS-Test\Sprint5\Crash\quelle` – 900 Dateien mit je 1 MB (mit dem Ordner selbst unter
    der Grenze von 1000 Einträgen je Operation).
  - `D:\NEXUS-Test\Sprint5\Crash\ziel` – leer.
  - Stick `G:` (NTFS): Vor T-10 im Windows-Explorer den Ordner `G:\Papierkorb-Test` anlegen und
    `D:\NEXUS-Test\Sprint5\Papierkorb\gross.bin` (5 MB) dorthin **kopieren**.
  - Ein zweiter Wechseldatenträger ohne Papierkorb (z. B. `H:`, FAT32) mit einer Datei
    `ohne-papierkorb.txt`.
- Für den Absturztest ist der Task-Manager vorbereitet (siehe T-16).

**Frischer Zustand vor jedem Durchlauf**

1. Schließen Sie die App.
2. Löschen Sie im Windows-Explorer den Ordner `D:\NEXUS-Test\Sprint5\daten`.
3. Starten Sie die App über die Desktop-Verknüpfung.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder
**nicht ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit.
Das Protokoll gehört nicht in dieses Repository.

---

## 1. Eigener NEXUS-Ordner

### T-01 – Leerer Zustand und „Create NEXUS folder“

**Ziel:** Ein neuer Nutzer bekommt mit einem Klick einen Ordner, den NEXUS verwaltet.

**Voraussetzung:** `%USERPROFILE%\NEXUS` existiert noch nicht. Existiert er bereits mit Inhalt,
notieren Sie **nicht ausführbar** und überspringen den Fall.

1. Starten Sie die App mit dem frischen Datenordner (Abschnitt 0).
2. Betrachten Sie den leeren Zustand und die Seitenleiste unter **Storage**.
3. Klicken Sie auf **Create NEXUS folder**.
4. Öffnen Sie **Settings** und lesen Sie den Abschnitt **Storage**.
5. Legen Sie im Explorer von NEXUS über **New folder** einen Ordner `Willkommen` an.
6. Prüfen Sie im Windows-Explorer, ob `%USERPROFILE%\NEXUS\Willkommen` existiert.

**Erwartet:**

- Der leere Zustand bietet **Add folder** und **Create NEXUS folder** an.
- Nach dem Klick erscheint der Speicherbereich **NEXUS** in der Seitenleiste, der Explorer zeigt
  ihn geöffnet und leer.
- **Settings → Storage** nennt den Pfad `C:\Users\<Ihr Name>\NEXUS` und den Hinweis, dass eine
  Deinstallation diesen Ordner nie löscht.
- Der Ordner `Willkommen` ist ein normaler Windows-Ordner und im Explorer sichtbar.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 2. Begrüßung und Einstellungen

### T-02 – Begrüßung mit Namen

**Ziel:** Der in den Einstellungen gespeicherte Name erscheint auf Home und bleibt nach einem
Neustart erhalten.

1. Öffnen Sie **Settings**.
2. Tragen Sie unter **Personal → Display name** den Namen `Leon` ein und klicken Sie **Save**.
3. Öffnen Sie **Home**.
4. Schließen Sie die App und starten Sie sie über dieselbe Verknüpfung erneut.
5. Öffnen Sie erneut **Home**.

**Erwartet:**

- Nach **Save** erscheint „Saved“.
- Home zeigt je nach Uhrzeit **Good morning, Leon**, **Good afternoon, Leon** oder
  **Good evening, Leon**.
- Nach dem Neustart steht derselbe Name in den Einstellungen und in der Begrüßung.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 3. Dateiaktionen

Fügen Sie vor den Fällen dieses Abschnitts `D:\NEXUS-Test\Sprint5\Aktionen` als Speicherbereich
hinzu (Seitenleiste **+**) und warten Sie, bis die Statusleiste **Indexed** zeigt.

### T-03 – Neuer Ordner

**Ziel:** Ein Ordner entsteht über die Toolbar und ist sofort sichtbar.

1. Öffnen Sie `Aktionen` im Explorer.
2. Klicken Sie in der Toolbar auf **New folder**.
3. Tragen Sie den Namen `Neu` ein und klicken Sie **Create folder**.

**Erwartet:**

- Eine Meldung bestätigt **Created folder “Neu”** und bietet **Undo** an.
- Der Ordner `Neu` erscheint sofort als Ordnerkarte und im Baum.
- Im Windows-Explorer existiert `D:\NEXUS-Test\Sprint5\Aktionen\Neu`.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-04 – Umbenennen mit F2

**Ziel:** Eine Datei wird direkt in der Liste umbenannt.

1. Wählen Sie in `Aktionen` eine Datei aus.
2. Drücken Sie **F2**.
3. Ändern Sie den Namen (z. B. `-neu` anhängen) und bestätigen Sie mit **Enter**.
4. Drücken Sie während der Eingabe einmal **Entf** und einmal **Strg+Z**.

**Erwartet:**

- Das Eingabefeld zeigt den bisherigen Namen und ist fokussiert.
- **Entf** und **Strg+Z** im Eingabefeld lösen keine Dateiaktion und keinen Dialog aus.
- Nach **Enter** bestätigt eine Meldung **Renamed “<alt>” to “<neu>”**; die Datei steht sofort unter
  dem neuen Namen, der alte Name ist weg.
- Die Datei liegt weiterhin im selben Ordner; ihr Inhalt ist unverändert.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-05 – Kopieren und Einfügen

**Ziel:** Eine Datei wird im selben Speicherbereich kopiert.

1. Wählen Sie eine Datei in `Aktionen` aus und drücken Sie **Strg+C**.
2. Öffnen Sie den Unterordner `Ziel` und drücken Sie **Strg+V**.

**Erwartet:**

- Nach **Strg+C** meldet die Statusleiste **1 entry ready to paste**.
- Nach **Strg+V** bestätigt eine Meldung **Copied 1 entry**; die Kopie steht in `Ziel`.
- Die Quelldatei bleibt unverändert an ihrem Platz.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-06 – Verschieben über „Move to…“

**Ziel:** Eine Datei wechselt den Ordner, ohne kopiert zu werden.

1. Wählen Sie eine Datei in `Aktionen` aus.
2. Öffnen Sie das Kontextmenü und wählen Sie **Move to…** (oder **Strg+Shift+M**).
3. Wählen Sie im Dialog **Move to folder** den Ordner `Archiv` und klicken Sie **Move here**.

**Erwartet:**

- Der Dialog listet die Ordner des Speicherbereichs; der aktuelle Ordner ist nicht wählbar.
- Nach **Move here** bestätigt eine Meldung **Moved 1 entry to “Archiv”**.
- Die Datei ist aus `Aktionen` verschwunden und in `Archiv` vorhanden; Inhalt und Metadaten sind
  unverändert.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-07 – Löschen fragt immer nach

**Ziel:** Kein Löschen ohne Bestätigung; NEXUS löscht nie endgültig.

1. Wählen Sie eine Datei in `Aktionen` aus und drücken Sie **Entf**.
2. Prüfen Sie den Dialog, klicken Sie zuerst **Cancel**.
3. Drücken Sie erneut **Entf** und klicken Sie **Move to recycle bin**.

**Erwartet:**

- Der Dialog **Move to the recycle bin?** nennt **Move 1 entry to the Windows recycle bin?** und den
  Hinweis, dass gelöschte Dateien im Windows-Explorer wiederhergestellt werden können.
- **Cancel** ändert nichts; die Datei bleibt.
- Nach der Bestätigung verschwindet die Datei aus NEXUS, die Meldung verweist auf den
  Windows-Papierkorb, und es gibt **kein Undo** für eine Löschung.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-08 – Konflikt-Dialog mit drei Wegen

**Ziel:** Ein vorhandener Name führt zu einer klaren Entscheidung statt zu einem Fehler.

1. Wählen Sie in `Aktionen` eine Datei aus und drücken Sie **Strg+C**, dann **Strg+V**.
2. Prüfen Sie den Dialog **Name already in use**.
3. Klicken Sie **Skip**.
4. Wiederholen Sie **Strg+V** und klicken Sie **Keep both**.
5. Wiederholen Sie **Strg+V** und klicken Sie **Replace**.

**Erwartet:**

- Der Dialog nennt die betroffene Datei und erklärt **Keep both**, **Replace** und **Skip**.
- Der Hinweis zu **Replace** nennt die Sicherheitskopie des ersetzten Inhalts.
- **Skip** meldet **Nothing was changed.** und legt keine Kopie an.
- **Keep both** legt eine Datei mit dem Namen `name (2).ext` an.
- **Replace** ersetzt nur Datei durch Datei und meldet **Copied 1 entry**.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 4. Papierkorb

### T-09 – Löschen und im Windows-Papierkorb wiederherstellen

**Ziel:** Eine gelöschte Datei liegt wirklich im Windows-Papierkorb und lässt sich zurückholen.

1. Löschen Sie `D:\NEXUS-Test\Sprint5\Papierkorb\klein.txt` in NEXUS (wie T-07).
2. Öffnen Sie den Windows-Papierkorb und suchen Sie `klein.txt`.
3. Stellen Sie die Datei im Windows-Explorer wieder her.
4. Wechseln Sie in NEXUS in den Ordner `Papierkorb` und laden Sie ihn neu (Ordner erneut öffnen).

**Erwartet:**

- `klein.txt` ist im Windows-Papierkorb vorhanden.
- Nach dem Wiederherstellen liegt die Datei wieder in `D:\NEXUS-Test\Sprint5\Papierkorb` und
  erscheint nach dem Neuladen auch in NEXUS.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-10 – Datei größer als das Papierkorb-Limit auf `G:`

**Ziel:** Passt eine Datei nicht in den Papierkorb, wird das Löschen abgelehnt und die Datei bleibt.

**Vorbereitung:** Rechtsklick auf den **Papierkorb** auf dem Desktop → **Eigenschaften** → Laufwerk
`G:` wählen → **Benutzerdefinierte Größe** mit **1** MB → **OK**. Prüfen Sie, dass `G:\Papierkorb-Test\gross.bin` etwa 5 MB groß
ist.

1. Fügen Sie `G:\Papierkorb-Test` als Speicherbereich hinzu und warten Sie auf **Indexed**.
2. Wählen Sie `gross.bin` und drücken Sie **Entf**.
3. Bestätigen Sie **Move to recycle bin**.
4. Prüfen Sie im Windows-Explorer, ob `G:\Papierkorb-Test\gross.bin` noch existiert.

**Erwartet:**

- NEXUS zeigt statt eines Erfolgs dieselbe Meldung wie in T-11: Die Datei kann nicht in den
  Papierkorb gelegt werden, NEXUS löscht nie endgültig, Hinweis auf den Windows-Explorer.
- `gross.bin` bleibt unverändert auf `G:` liegen und ist weiterhin in NEXUS sichtbar.
- Im Papierkorb von `G:` entsteht kein Eintrag für die Datei.

**Danach unbedingt:** Papierkorb → **Eigenschaften** → `G:` → wieder **Benutzerdefinierte Größe**
auf den vorherigen Wert stellen (oder **Von Windows verwaltet**). Sonst löscht auch der
Windows-Explorer große Dateien auf `G:` später ohne Papierkorb.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-11 – Wechseldatenträger ohne Papierkorb

**Ziel:** Ohne Papierkorb wird nichts gelöscht; NEXUS erklärt den nächsten Schritt.

1. Fügen Sie den zweiten Stick (z. B. `H:`) als Speicherbereich hinzu.
2. Wählen Sie `ohne-papierkorb.txt` und drücken Sie **Entf**, dann **Move to recycle bin**.

**Erwartet:**

- NEXUS meldet, dass dieses Laufwerk keinen Papierkorb hat und NEXUS niemals endgültig löscht; der
  Hinweis verweist auf den Windows-Explorer.
- Die Datei bleibt auf dem Stick und in NEXUS sichtbar.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 5. Undo

### T-12 – Undo über die Meldung

**Ziel:** Die letzte Aktion lässt sich direkt aus der Erfolgsmeldung zurücknehmen.

1. Benennen Sie in `Aktionen` eine Datei um (wie T-04).
2. Klicken Sie in der Meldung auf **Undo**.

**Erwartet:**

- Die Meldung bestätigt **The operation was undone.**; die Datei trägt wieder den alten Namen.
- In Activity erscheint der Undo-Vorgang als eigene Operation.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-13 – Undo über Strg+Z

**Ziel:** Die Tastatur nimmt die letzte eigene Operation zurück.

1. Verschieben Sie eine Datei nach `Archiv` (wie T-06).
2. Klicken Sie in die Dateiliste (nicht in ein Eingabefeld) und drücken Sie **Strg+Z**.

**Erwartet:**

- Die Datei kehrt in den Ausgangsordner zurück; eine Meldung bestätigt das Undo.
- **Strg+Z** in einem Eingabefeld (z. B. beim Umbenennen) löst weiterhin kein Undo aus.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-14 – Undo über Activity

**Ziel:** Eine ältere Operation lässt sich in der Historie zurücknehmen.

1. Öffnen Sie **Activity**.
2. Suchen Sie den Eintrag der letzten Verschiebung und klicken Sie auf **Undo** (oder **Undo last**).
3. Öffnen Sie **Details** des Eintrags.
4. Prüfen Sie bei einem Lösch-Eintrag den Hinweis zum Papierkorb.

**Erwartet:**

- Activity zeigt Zeit, Zusammenfassung, Status und Aufrufer aus der echten Historie.
- **Undo** stellt den vorherigen Zustand her; die Operation erscheint danach als rückgängig.
- **Details** zeigt die Schritte (`move`, `write`, …) und ihre Status.
- Bei einer Löschung steht **Restore deleted files in the Windows recycle bin.** und es gibt keinen
  Undo-Knopf.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-15 – Undo eines Ordners warnt vor dem ganzen Ordner

**Ziel:** Wird ein angelegter Ordner rückgängig gemacht, warnt NEXUS vor dem Papierkorb.

1. Legen Sie einen Ordner `Testordner` an (wie T-03).
2. Klicken Sie in der Meldung auf **Undo**.
3. Prüfen Sie die Warnung und klicken Sie **Cancel**.
4. Klicken Sie erneut **Undo** und bestätigen Sie mit **Undo**.

**Erwartet:**

- Der Dialog **Undo this operation?** warnt, dass der **ganze Ordner** mit allem Inhalt in den
  Windows-Papierkorb wandert.
- **Cancel** lässt den Ordner stehen.
- Nach der Bestätigung verschwindet der Ordner aus NEXUS und liegt im Windows-Papierkorb.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 6. Absturz während einer Operation

### T-16 – App mitten im Kopieren beenden und neu starten

**Ziel:** Ein Absturz hinterlässt keinen halben, ungeprüften Zustand; NEXUS sagt beim Start, was es
gefunden hat.

**Vorbereitung:** Öffnen Sie den Task-Manager (**Strg+Shift+Esc**) und lassen Sie ihn geöffnet.

1. Fügen Sie `D:\NEXUS-Test\Sprint5\Crash` als Speicherbereich hinzu und warten Sie auf **Indexed**.
2. Wählen Sie den Ordner `quelle` (900 Dateien) und drücken Sie **Strg+C**.
3. Öffnen Sie `ziel` und drücken Sie **Strg+V**.
4. Beenden Sie die App sofort über den Task-Manager (**NEXUS FS** bzw. `nexus-desktop` →
   **Task beenden**), während die Operation noch läuft.
5. Starten Sie die App über dieselbe Verknüpfung erneut und öffnen Sie **Home**.
6. Öffnen Sie **Activity** und den Ordner `ziel` im Explorer.

**Erwartet:**

- Beim Start erscheint auf Home der Hinweis **Checked after an unexpected stop** mit einer kurzen
  Zusammenfassung (z. B. „1 interrupted operation, … completed and … not completed“).
- Activity zeigt die unterbrochene Operation als **Partly done** oder **Failed** mit den Schritten
  und einem verständlichen Hinweis (**This step did not run.** bzw. **NEXUS could not tell whether
  this step ran. Please check the file yourself.**).
- `quelle` ist unverändert vollständig; `ziel` enthält keine halben oder beschädigten Dateien.
  NEXUS hat nichts gelöscht und nichts doppelt angelegt.
- Der Hinweis lässt sich mit **Dismiss** ausblenden.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 7. Projekte

### T-17 – Projekt anlegen, Datei hinzufügen, ansehen, entfernen

**Ziel:** Projekte sammeln Dateien, ohne sie zu verschieben.

1. Klicken Sie in der Seitenleiste unter **Projects** auf **New project**.
2. Tragen Sie den Namen `Research` ein und klicken Sie **Create project**.
3. Öffnen Sie **Explorer**, rechtsklicken Sie eine Datei und wählen Sie **Add to project**.
4. Prüfen Sie den Hinweis **The files stay where they are** und wählen Sie `Research`.
5. Öffnen Sie in der Seitenleiste das Projekt `Research`.
6. Klicken Sie in der Projektseite auf **Remove <Dateiname>**.
7. Prüfen Sie die Datei im Explorer erneut.

**Erwartet:**

- Das Projekt erscheint sofort in der Seitenleiste und als eigene Seite.
- Nach dem Hinzufügen bestätigt eine Meldung **Added to “Research”**; die Projektseite listet die
  Datei.
- Die Datei bleibt an ihrem Platz im Explorer (kein Verschieben, kein Kopieren).
- Nach **Remove** verschwindet der Eintrag aus dem Projekt, die Datei bleibt auf der Platte.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 8. Abschluss

### T-18 – Neustart und ruhiger Abschlusslauf

**Ziel:** Nach allen Fällen ist die App stabil und behält den Zustand.

1. Schließen Sie die App und starten Sie sie über dieselbe Verknüpfung erneut.
2. Öffnen Sie nacheinander **Home**, **Explorer**, **Search**, **AI Workspace**, **Activity** und
   **Settings**.

**Erwartet:**

- Alle sechs Bereiche öffnen ohne Fehlermeldung.
- Speicherbereiche, Index, Projekte, Name und der NEXUS-Ordner sind noch vorhanden.
- Es gibt keine Abstürze und keine dauerhaft sichtbaren Fehlermeldungen.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 9. CLI (führt die Entwicklung aus)

Diese Befehle prüft die Entwicklung auf demselben Test-Datenordner. Der Projektinhaber muss dafür
nichts tun. `nexus` liegt im Release-Build unter `target\release\nexus.exe` (oder im Build-Ordner der
Entwicklungsumgebung).

```powershell
$env:NEXUS_DATA_DIR = 'D:\NEXUS-Test\Sprint5\daten'
```

| ID | Befehl | Erwartet |
|---|---|---|
| C-01 | `nexus status` | Tabelle mit Protokollversion, Serverversion, Laufzeit, Speicherbereichen; Exit-Code 0 |
| C-02 | `nexus roots list` | Tabelle aller Speicherbereiche mit Name, Pfad und Status |
| C-03 | `nexus roots list --json` | unverändertes JSON-Ergebnis von `roots.list`; Exit-Code 0 |
| C-04 | `nexus files list "D:\NEXUS-Test\Sprint5\Aktionen"` | Dateien und Ordner von `Aktionen`, sortiert wie im Explorer |
| C-05 | `nexus files list <root-id>` | oberste Ebene des Speicherbereichs; `<root-id>` aus C-03 |
| C-06 | `nexus search "neu" --json` | JSON-Treffer aus `search.files`; Exit-Code 0 |
| C-07 | `nexus search "benchmark" --content` | Inhaltstreffer oder ein ruhiger Leertreffer, kein Fehler |
| C-08 | `nexus operations history` | Tabelle der Operationen aus Sprint 5, neueste zuerst |
| C-09 | `nexus files list "D:\NEXUS-Test\Sprint5\Aktionen"` bei **geöffneter** Desktop-App | funktioniert parallel (WAL); Exit-Code 0 |
| C-10 | `nexus files list "D:\NEXUS-Test\Sprint5\gibt-es-nicht"` | Exit-Code 3, klare Meldung, keine Datei wird angelegt |
| C-11 | Vor und nach C-01 bis C-10 `Get-FileHash` auf `nexus.db`, `nexus.db-wal` und `nexus.db-shm` | Die Datenbankdateien sind unverändert (nur gelesen) |

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 10. Bekannte Grenzen dieses Stands

- **Speicherbereiche entfernen:** In der Oberfläche noch nicht möglich; der Test-Datenordner wird
  deshalb für den frischen Zustand gelöscht.
- **Agenten und Freigaben:** folgen in Sprint 6; Activity zeigt noch keine Agentenvorschläge.
- **KI-Werkzeugaufruf (MCP):** folgt in Sprint 6 und ist in dieser Runde nicht messbar.
- **Papierkorb:** NEXUS löscht nie selbst. Was Windows nicht in den Papierkorb legen kann (kein
  Papierkorb, zu großes Limit), bleibt liegen. Wiederherstellen geht nur im Windows-Explorer.
- **Managed Folder:** `Create NEXUS folder` nutzt den echten Standardpfad
  `%USERPROFILE%\NEXUS`. Für den Test muss er vorher leer oder nicht vorhanden sein; nach dem Test
  entfernen Sie ihn bei Bedarf selbst im Windows-Explorer.
