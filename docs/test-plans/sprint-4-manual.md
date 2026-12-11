# Manueller Testplan – Sprint 4

Dieser Testplan prüft den Stand `0.1.0-dev.4` von Hand: Suche (Name, Inhalt, Filter, Sprung in den
Explorer), Tags, Ordnerfarben, Anheften, Zuletzt, Vorschau (auch HTML und SVG mit Skript),
Tastatur, die Bildrate bei 50.000 Zeilen und einen Ordner mit 100.000 Einträgen.

Die automatisierten Prüfungen (`scripts/check.ps1`, Rust-Tests, Vitest, Playwright) und die
Benchmarkwerte (`docs/benchmarks/`) decken den Code und den Core ab. Dieser Plan prüft, was sich
nur am laufenden Programm beurteilen lässt.

**Alle Schritte sind ohne Terminal auszuführen.** Die App und die Testordner sind vorbereitet.

## 0. Vorbereitung

**Von der Entwicklung vorbereitet**

- Windows 11 mit NTFS.
- Die App liegt als Verknüpfung **„NEXUS FS - Sprint 4 Test“** auf dem Desktop. Die Verknüpfung
  startet die App bereits mit einem eigenen Datenordner
  (`NEXUS_DATA_DIR = D:\NEXUS-Test\Sprint4\daten`).
- Testordner:
  - `D:\NEXUS-Test\Sprint4\DS-10K` – 10.000 Dateien in 500 Ordnern (echte Suche).
  - `D:\NEXUS-Test\Sprint4\DS-FLAT-50K` – 50.000 Dateien in einem Ordner (Bildrate).
  - `D:\NEXUS-Test\Sprint4\DS-FLAT-100K` – 100.000 Dateien in einem Ordner (großer Ordner).

**Frischer Zustand vor jedem Durchlauf**

1. Schließen Sie die App.
2. Löschen Sie im Windows-Explorer den Ordner `D:\NEXUS-Test\Sprint4\daten`.
3. Starten Sie die App über die Desktop-Verknüpfung.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder
**nicht ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit.
Das Protokoll gehört nicht in dieses Repository.

---

## 1. Suche

### T-01 – Echte Namenssuche in DS-10K

**Ziel:** Die Suche findet Dateien im echten Index des Speicherbereichs.

1. Klicken Sie in der Seitenleiste auf **+** und fügen Sie `D:\NEXUS-Test\Sprint4\DS-10K` als
   Speicherbereich hinzu. Warten Sie, bis die Statusleiste **Indexed** zeigt.
2. Drücken Sie **Strg+K**.
3. Tippen Sie `file-0050` und bestätigen Sie mit **Enter**.

**Erwartet:**

- Die Suchseite öffnet sich, das große Suchfeld ist gefüllt und fokussiert.
- Die Kopfzeile nennt ungefähr **100 Ergebnisse in 1 Speicherbereich** und eine kurze Dauer
  (deutlich unter einer Sekunde).
- Die Treffer heißen `file-005000…` bis `file-005099…`, der Suchbegriff ist hervorgehoben.
- Bei allen Treffern steht das Badge **Name**; es gibt keine erfundenen Treffer.

### T-02 – Inhaltssuche

**Ziel:** Die Suche findet Text im Dateiinhalt und zeigt die Fundstelle.

1. Setzen Sie den Modus auf **Content** (oder **Name + content**).
2. Suchen Sie nach `benchmark`.

**Erwartet:**

- Es erscheinen Treffer aus `.txt`-, `.md`-, `.json`- und `.csv`-Dateien; die übrigen Typen
  erscheinen nicht.
- Bei Inhaltstreffern steht das Badge **Content** und darunter eine Kontextzeile mit
  „benchmark file …“; der Suchbegriff ist auch dort hervorgehoben.
- Im Modus **Content** erscheinen keine reinen Namensreffer.

### T-03 – Filter

**Ziel:** Die Filter grenzen die Treffer sichtbar ein.

1. Suchen Sie erneut nach `benchmark` im Modus **Name + content**.
2. Setzen Sie links unter **Type** nur **Documents**.
3. Setzen Sie unter **Modified** **Past 7 days**, danach **Any time**.
4. Wählen Sie unter **Storage** nur den DS-10K-Speicherbereich.

**Erwartet:**

- Die Ergebniszahl und die Zähler an den Typen ändern sich sofort und passen zu den Treffern.
- Nach **Past 7 days** bleiben nur Dateien dieses Zeitraums übrig; **Any time** hebt die
  Einschränkung wieder auf.
- Ein Filter ohne Treffer zeigt einen ruhigen Leerzustand, keine Fehlermeldung.

### T-04 – Sprung in den Explorer

**Ziel:** Ein Suchtreffer führt an die richtige Stelle im Explorer.

1. Suchen Sie `file-005012`.
2. Klicken Sie auf den Treffer.

**Erwartet:**

- Der Explorer öffnet den Ordner, in dem die Datei liegt; die Datei ist ausgewählt.
- Das Details-Panel zeigt Namen, Pfad und Metadaten der Datei.
- Die Breadcrumb zeigt den vollständigen Pfad; **Zurück** führt zur vorherigen Ansicht.

---

## 2. Tags

### T-05 – Tag anlegen und zuweisen

**Ziel:** Ein Tag wird gespeichert und an der Datei angezeigt.

1. Öffnen Sie im Explorer `D:\NEXUS-Test\Sprint4\DS-10K` und wählen Sie eine Datei.
2. Klicken Sie im Details-Panel auf **+ Tag**.
3. Legen Sie den Tag `Wichtig` an (Name eingeben, **Add**).
4. Weisen Sie zusätzlich einen vorhandenen Tag zu, falls einer angeboten wird.

**Erwartet:**

- Der neue Tag erscheint sofort als Chip am Eintrag im Details-Panel und in der Tabellenzeile.
- In der Seitenleiste unter **Tags** steht `Wichtig` mit Farbpunkt.
- Nach einem Neustart der App (gleicher Datenordner) sind Tag und Zuordnung noch da.

### T-06 – Tag entfernen und nach Tag suchen

1. Entfernen Sie den Tag über das **×** am Chip.
2. Klicken Sie in der Seitenleiste unter **Tags** auf den Tag.

**Erwartet:**

- Der Chip verschwindet aus dem Details-Panel und aus der Tabellenzeile.
- Die Suche öffnet sich mit dem Hinweis **Tag: …** und listet die verbliebenen Treffer.
- Ohne Treffer erscheint ein Leerzustand, keine Fehlermeldung.

### T-17 – Umbenennen und Verschieben außerhalb von NEXUS behält Tag, Farbe und Anheftung

**Ziel:** Wer eine Datei im Windows-Explorer umbenennt oder verschiebt, verliert in NEXUS weder
Tags noch Farbe noch Anheftung (D-140).

1. Wählen Sie in NEXUS im Ordner `D:\NEXUS-Test\Sprint4\DS-10K` eine Datei, geben Sie ihr den Tag
   `Wichtig` und merken Sie sich den Namen.
2. Wählen Sie einen Unterordner, setzen Sie über das Kontextmenü eine Ordnerfarbe und heften Sie
   ihn mit **Pin to Home** an.
3. Benennen Sie die Datei aus Schritt 1 **im Windows-Explorer** um (z. B. `-neu` anhängen).
4. Verschieben Sie die umbenannte Datei im Windows-Explorer in einen anderen Unterordner.
5. Benennen Sie den angehefteten Unterordner aus Schritt 2 im Windows-Explorer um.
6. Warten Sie jeweils etwa 3 Sekunden und schauen Sie in NEXUS nach.

**Erwartet:**

- Nach Schritt 3 und 4 erscheint die Datei unter dem neuen Namen bzw. im neuen Ordner und trägt
  weiterhin den Tag `Wichtig`; die Tag-Suche (Seitenleiste → **Wichtig**) findet sie.
- Nach Schritt 5 trägt der Ordner weiterhin seine Farbe und steht weiterhin auf **Home** und unter
  **Favorites** (mit neuem Namen).
- Eine im Windows-Explorer **gelöschte** Datei verschwindet nach höchstens etwa 2 Sekunden aus
  NEXUS (kurze Verzögerung ist gewollt).

---

## 3. Ordnerfarben

### T-07 – Farbe setzen und zurücknehmen

**Ziel:** Die Ordnerfarbe wirkt auf Karte, Baum und Home.

1. Rechtsklicken Sie im Explorer auf die Ordnerkarte `folder-0000`.
2. Wählen Sie **Folder color** und dann **Red**.
3. Wiederholen Sie den Rechtsklick und wählen Sie **Grey**.

**Erwartet:**

- Nach **Red** sind Ordnerkarte und Eintrag im Baum rot; ein Toast meldet
  **Folder color updated** mit **Undo**.
- **Undo** im Toast stellt die vorherige Farbe wieder her.
- **Grey** entfernt die gespeicherte Farbe; Karte und Baum zeigen wieder die neutrale Farbe.
- Nach einem Neustart bleibt die zuletzt gewählte Farbe erhalten.

---

## 4. Anheften und Zuletzt

### T-08 – Ordner an Home anheften

**Ziel:** Ein angehefteter Ordner erscheint auf Home und in den Favoriten.

1. Rechtsklicken Sie im Explorer auf eine Ordnerkarte.
2. Wählen Sie **Pin to Home**.
3. Öffnen Sie über die linke Leiste **Home**.

**Erwartet:**

- Ein Toast meldet **Pinned to Home and Favorites**.
- Auf Home steht der Ordner unter **Pinned** als Ordnerkarte.
- In der Seitenleiste steht er unter **Favorites**.
- Nach einem Neustart sind beide Einträge noch vorhanden.

### T-09 – Zuletzt geöffnet

**Ziel:** Geöffnete Ordner erscheinen auf Home in der richtigen Reihenfolge.

1. Öffnen Sie nacheinander drei verschiedene Ordner im Explorer.
2. Öffnen Sie **Home**.

**Erwartet:**

- Unter **Recently opened** stehen die drei Ordner, der zuletzt geöffnete zuerst.
- Jede Karte zeigt **Opened … ago** und die Anzahl der Einträge.

---

## 5. Vorschau

### T-10 – Text, HTML und SVG mit Skript

**Ziel:** Text wird als Text gezeigt; HTML und SVG führen kein Skript aus.

1. Öffnen Sie im Windows-Explorer den Ordner `D:\NEXUS-Test\Sprint4\DS-10K` und legen Sie dort
   mit **Rechtsklick → Neu → Textdokument** die Datei `preview-test.html` an. Öffnen Sie sie mit
   dem Editor und tragen Sie ein:

   ```
   <h1>Hello</h1>
   <script>alert("html-script")</script>
   ```

   Speichern Sie und benennen Sie die Datei in `preview-test.html` um (Endung bestätigen).
2. Legen Sie ebenso `preview-test.svg` an:

   ```
   <svg xmlns="http://www.w3.org/2000/svg" width="120" height="80">
     <script>alert("svg-script")</script>
     <rect x="10" y="10" width="100" height="60" fill="#ff0000" />
   </svg>
   ```
3. Wählen Sie in NEXUS zuerst `preview-test.html`, dann `preview-test.svg`, dann eine beliebige
   Textdatei aus dem Datensatz (z. B. einen Inhaltstreffer aus T-02) und zuletzt ein PNG.

**Erwartet:**

- HTML erscheint als **Quelltext** (die Zeichen `<h1>` und `<script>` sind sichtbar), nicht als
  gerenderte Seite. Es öffnet sich **kein** Dialog und es wird kein Skript ausgeführt.
- SVG erscheint als **Bild** mit rotem Rechteck. Der Alert `svg-script` erscheint **nicht**.
- Die Textdatei erscheint als Text im Monospace-Bereich; das PNG erscheint als Bild.
- Es werden keine externen Inhalte geladen.

### T-11 – Keine Vorschau für PDF und Binärdateien

1. Wählen Sie eine PDF-Datei aus dem Datensatz.
2. Wählen Sie eine `.bin`-Datei.

**Erwartet:**

- Bei der PDF-Datei steht **No preview for this file type.**
- Bei der `.bin`-Datei ebenso; die App liest keine großen Binärdaten für die Vorschau.

---

## 6. Tastatur

### T-12 – Tabelle und Raster

**Ziel:** Beide Ansichten lassen sich vollständig mit der Tastatur bedienen.

1. Öffnen Sie einen Ordner mit mehreren Dateien.
2. Klicken Sie die erste Zeile an und drücken Sie **Pfeil unten**, **Pfeil oben**.
3. Halten Sie **Shift** und drücken Sie **Pfeil unten**.
4. Drücken Sie **Strg+A**, danach **Esc**.
5. Wechseln Sie mit **Grid** in die Rasteransicht und wiederholen Sie Schritt 2–4.
6. Drücken Sie **Enter** auf einer ausgewählten Datei.
7. Drücken Sie **F2**, **Entf**, **Strg+C**, **Strg+Shift+M** und **Strg+Z**.

**Erwartet:**

- Pfeile bewegen die Auswahl; **Shift+Pfeil** erweitert sie; **Strg+A** wählt alle sichtbaren
  Dateien; **Esc** hebt die Auswahl auf.
- Beim Wechsel Liste ↔ Raster bleibt die Auswahl erhalten, und **Enter** öffnet die **ausgewählte**
  Datei (nicht die erste).
- **Enter** öffnet die Datei im Standardprogramm von Windows.
- F2, Entf, Strg+C, Strg+Shift+M und Strg+Z lösen **keine** Aktion aus (folgen in Sprint 5);
  es erscheint kein Toast und keine Datei wird verändert.

### T-13 – Globale Tasten

1. Drücken Sie **Strg+K**, tippen Sie einen Suchbegriff und klicken Sie auf einen Treffer.
2. Drücken Sie im Explorer **Esc**.
3. Drücken Sie **Strg+B**.
4. Öffnen Sie zwei Ordner und drücken Sie **Alt+Links** und **Alt+Rechts**.
5. Bewegen Sie den Fokus mit **Tab** durch die Toolbar.

**Erwartet:**

- **Strg+K** springt in das Suchfeld.
- **Esc** hebt im Explorer die Auswahl auf, ohne den Ordner zu verlassen.
- **Strg+B** blendet die Seitenleiste ein und aus; der Zustand bleibt nach einem Neustart.
- **Alt+Links/Rechts** gehen in der Ordnerhistorie zurück und vor.
- Der Tastaturfokus ist als 2-px-Rahmen in der Fokusfarbe sichtbar; am Suchfeld erscheint nur
  der äußere Rahmen des Feldes, kein zweiter Rahmen innen.

---

## 7. Bildrate bei 50.000 Zeilen

### T-14 – Scrollen in DS-FLAT-50K

**Ziel:** Die virtualisierte Liste bleibt bei 50.000 Zeilen flüssig.

1. Fügen Sie `D:\NEXUS-Test\Sprint4\DS-FLAT-50K` als Speicherbereich hinzu und warten Sie auf
   **Indexed**.
2. Öffnen Sie den Speicherbereich in der Listenansicht.
3. Öffnen Sie die Entwicklerwerkzeuge mit **F12** (oder Rechtsklick → **Inspect**), wählen Sie
   **Rendering** und aktivieren Sie **Frame Rendering Stats**.
4. Scrollen Sie etwa 10 Sekunden schnell durch die Liste, auch bis ans Ende.
5. Wechseln Sie in die Rasteransicht und scrollen Sie erneut etwa 10 Sekunden.

**Erwartet:**

- Kein Einfrieren, keine doppelten oder fehlenden Zeilen, keine Sprünge an den Anfang.
- Die Statusleiste zählt 50.000 Dateien.
- Die niedrigste beobachtete Bildrate wird notiert; Ziel aus TESTING.md 6.1 ist **≥ 55 FPS**
  (Ziel 60). Die Zahl gehört ins Protokoll.

---

## 8. Großer Ordner

### T-15 – 100.000 Einträge in einem Ordner

**Ziel:** Ein extremer Ordner bleibt bedienbar und vollständig.

1. Fügen Sie `D:\NEXUS-Test\Sprint4\DS-FLAT-100K` als Speicherbereich hinzu und warten Sie auf
   **Indexed**.
2. Öffnen Sie den Speicherbereich.
3. Scrollen Sie bis ans Ende der Liste.
4. Sortieren Sie nach **Size** und danach nach **Modified**; scrollen Sie jeweils erneut.
5. Klicken Sie eine Datei weit unten an und prüfen Sie das Details-Panel.

**Erwartet:**

- Der Ordner öffnet sich; die Liste lädt seitenweise nach, ohne doppelte Zeilen.
- Das Scrollen bleibt bedienbar; kurzes Nachladen ist erlaubt.
- Die Statusleiste zählt 100.000 Dateien.
- Die Sortierung ändert die Reihenfolge sichtbar und bleibt stabil.
- Die ausgewählte Datei erscheint mit richtigem Pfad und Metadaten im Details-Panel.
- Kein Absturz, keine dauerhaft sichtbare Fehlermeldung.

---

## 9. Abschluss

### T-16 – Neustart und ruhiger Abschlusslauf

**Ziel:** Nach allen Fällen ist die App stabil und behält den Zustand.

1. Schließen Sie die App und starten Sie sie über dieselbe Verknüpfung erneut.
2. Öffnen Sie nacheinander **Home**, **Explorer**, **Search**, **AI Workspace**, **Activity** und
   **Settings**.

**Erwartet:**

- Alle sechs Bereiche öffnen ohne Fehlermeldung.
- Speicherbereiche, Index, Tags, Farben und Anheftungen sind noch vorhanden.
- Es gibt keine Abstürze und keine dauerhaft sichtbaren Fehlermeldungen.

---

## 10. Bekannte Grenzen dieses Stands

- **Schreibaktionen:** Umbenennen, Verschieben, Löschen und Hochladen in der App folgen in
  Sprint 5; F2, Entf, Strg+C, Strg+Shift+M und Strg+Z sind deshalb bewusst ohne Wirkung.
- **Inhaltssuche:** Nur Textdateien bis zur Größengrenze werden extrahiert; Binärdateien haben
  keinen Inhaltstreffer.
- **Vorschau:** HTML und SVG werden nie ausgeführt, sondern als Text bzw. als Bild gezeigt.
  PDF, Office und Archive haben keine Vorschau.
- **Agenten und Freigaben:** folgen in Sprint 6; die Statusleiste zeigt keine Agenten- oder
  Freigabezahlen.
- **KI-Werkzeugaufruf (MCP):** folgt in Sprint 6 und ist deshalb in dieser Runde nicht messbar.
- **Ordner verschieben unter Last:** Wird ein Ordner bei sehr hoher Last in einen **anderen**
  Elternordner verschoben, können Tags, Farbe und Anheftung seiner Einträge noch verloren gehen
  (D-140, folgt in Sprint 5). Umbenennen im selben Ordner ist abgedeckt.
