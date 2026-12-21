# Manueller Testplan – Sprint 7

Dieser Testplan prüft den Stand `0.1.0-dev.7` von Hand: das Anlegen und Bearbeiten von
KI-Anbietern, den Umgang mit API-Schlüsseln im Windows Credential Manager, den AI Workspace mit
einem lokalen Modell (Ollama) und einem Cloud-Anbieter, die Vorschau **Before you send**, das
Überspringen geschützter Dateien, die drei Schlüssel für Cloud-Übertragungen, Streaming und Abbruch
sowie Audit und Protokolle.

Die automatisierten Prüfungen (`scripts/check.ps1`, Rust-Tests, Vitest, Playwright) decken Code
und Core ab. Dieser Plan prüft, was sich nur am laufenden Programm beurteilen lässt.

**Alle Schritte mit `T-xx` sind ohne Terminal auszuführen.** Wo ein Entwicklungswerkzeug gebraucht
wird, führt die Entwicklung die Aktion aus (Abschnitt 5). Der Tester bedient weiterhin nur NEXUS,
den Windows-Explorer, Notepad und die Windows-Anmeldeinformationsverwaltung.

## 0. Vorbereitung

**Von der Entwicklung vorbereitet**

- Windows 11 mit NTFS.
- Release-Build aller Programme (`nexus-desktop.exe`, `nexusd.exe`, `nexus-mcp.exe`,
  `nexus.exe`), damit `nexusd` ohne Konsole läuft.
- Die Verknüpfung **„NEXUS FS - Sprint 7 Test“** auf dem Desktop startet die App mit eigenem
  Datenordner `NEXUS_DATA_DIR = D:\NEXUS-Test\Sprint7\daten`.
- Testordner:
  - `D:\NEXUS-Test\Sprint7\Projekt`:
    - `notizen.txt` – enthält die Zeilen `Zeile eins` und `Zeile zwei`.
    - `beispiel.txt` – enthält `Hello from NEXUS FS`.
    - `befund.md` – enthält einen kurzen Absatz auf Deutsch.
    - `.env` – enthält `TEST_SECRET=sk-test-NEXUS-DO-NOT-LOG` (Platzhalter, kein echtes Secret).
    - `bild.bin` – eine kleine Binärdatei mit ungültigem UTF-8.
    - `gross.txt` – eine Textdatei mit etwa 250 KiB (über der Standardgrenze von 200 KiB).
  - `D:\NEXUS-Test\Sprint7\Archiv` – enthält `archiv.txt`.
- Lokaler Anbieter: Ollama ist installiert und läuft auf `http://127.0.0.1:11434/v1`; ein Modell
  ist geladen (Modellname notieren, im Plan als `<lokales Modell>` bezeichnet). Für Ollama ist kein
  API-Schlüssel nötig.
- Cloud-Anbieter: Ein OpenAI-kompatibler HTTPS-Endpunkt ist auf Wunsch des Projektinhabers
  vorbereitet. Der Projektinhaber trägt seinen eigenen Schlüssel ausschließlich in der App ein und
  notiert ihn nirgends (auch nicht in diesem Plan oder im Protokoll). Ohne eigenen Schlüssel wird
  der Cloud-Teil als **nicht ausführbar** notiert; die Fälle bis T-12 bleiben ausführbar.
- Die Windows-Anmeldeinformationsverwaltung ist erreichbar (Start → **Anmeldeinformationsverwaltung**
  → **Windows-Anmeldeinformationen**).

**Frischer Zustand vor jedem Durchlauf**

1. Schließen Sie die App.
2. Beenden Sie einen noch laufenden `nexusd.exe` über den Task-Manager (**Details** →
   `nexusd.exe` → **Task beenden**), falls vorhanden.
3. Entfernen Sie in der App angelegte Anbieter vorher über **Remove provider**, damit auch die
   Schlüssel aus dem Windows Credential Manager verschwinden; falls der Datenordner direkt
   gelöscht wird, entfernt die Entwicklung übrig gebliebene Einträge mit dem Zielnamen
   `NEXUS/ai-provider/...` aus der Anmeldeinformationsverwaltung.
4. Löschen Sie im Windows-Explorer den Ordner `D:\NEXUS-Test\Sprint7\daten`.
5. Starten Sie die App über die Desktop-Verknüpfung.

**Speicherbereiche für die Fälle**

Fügen Sie in der App über die Seitenleiste **+** (**Add storage area**) die Ordner
`D:\NEXUS-Test\Sprint7\Projekt` und `D:\NEXUS-Test\Sprint7\Archiv` hinzu und warten Sie, bis die
Statusleiste **Indexed** zeigt.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder
**nicht ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit.
Das Protokoll gehört nicht in dieses Repository. Echte Schlüssel erscheinen nie im Protokoll.

---

## 1. KI-Anbieter und API-Schlüssel

### T-01 – Leerer Zustand und lokalen Anbieter anlegen

**Ziel:** Ein frischer Datenordner zeigt den leeren Zustand und legt einen lokalen Anbieter an.

1. Öffnen Sie **Settings** → **AI providers**.
2. Prüfen Sie den leeren Zustand und das Formular **Add provider**.
3. Tragen Sie ein:
   - **Provider ID:** `ollama-local`
   - **Name:** `Ollama local`
   - **Base URL:** `http://127.0.0.1:11434/v1`
   - **Model:** `<lokales Modell>`
   - **Locality:** `Local`
   - **API key:** leer lassen
4. Prüfen Sie die Hinweise im Formular und klicken Sie auf **Save provider**.

**Erwartet:**

- Der leere Zustand zeigt **No AI provider yet. Add one below to use the AI Workspace.**; das
  Formular heißt **Add provider** und hat leere Felder, **Locality** steht auf **Local**,
  **Allow file contents** ist aus, **Enabled** ist an, beim Schlüssel steht **No key stored**.
- Im Formular erscheint der Hinweis **Runs on this PC**; nach dem Speichern erscheint
  **Saved provider "Ollama local".**
- Die Karte **Ollama local** zeigt **Local**, das Modell, die Base URL und
  **No key stored · File contents off**.
- Das Formular wechselt zu **Edit Ollama local**, das Schlüsselfeld ist leer und zeigt weiterhin
  **No key stored**; es wird kein Schlüssel verlangt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-02 – Verbindung testen und Fehlerfall

**Ziel:** **Test** meldet erreichbare Modelle und zeigt bei einem nicht erreichbaren Anbieter eine
verständliche Fehlermeldung ohne Antworttext des Anbieters.

1. Wählen Sie im Formular **Edit Ollama local** und klicken Sie auf **Test**.
2. Ändern Sie die **Base URL** auf `http://127.0.0.1:9/v1`, klicken Sie auf **Save provider** und
   danach auf **Test**.
3. Stellen Sie die **Base URL** wieder auf `http://127.0.0.1:11434/v1`, speichern Sie und testen
   Sie erneut.

**Erwartet:**

- Schritt 1 meldet **Connection OK – <Modelle> – <Dauer> ms** (höchstens die ersten vier Modelle
  werden genannt); die Meldung ist grün und nennt keine Schlüssel.
- Schritt 2 zeigt eine rote Fehlermeldung **The AI provider could not be reached**; die App stürzt
  nicht ab, und es erscheint kein Antworttext oder Stacktrace des Anbieters.
- Schritt 3 meldet wieder **Connection OK**.
- Nach beiden Tests erscheint später im Audit ein **Provider used**-Eintrag für `ollama-local`.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-03 – Schlüssel hinterlegen, ersetzen und entfernen

**Ziel:** Ein API-Schlüssel landet im Windows Credential Manager, wird nie wieder angezeigt und
verschwindet mit dem Anbieter.

1. Klicken Sie auf **New provider** und legen Sie einen Testanbieter an:
   - **Provider ID:** `key-test`
   - **Name:** `Key test`
   - **Base URL:** `http://127.0.0.1:9/v1`
   - **Model:** `test-model`
   - **Locality:** `Local`
   - **API key:** `sk-test-NEXUS-DO-NOT-LOG`
2. Klicken Sie auf **Save provider** und prüfen Sie Formular, Karte und
   **Anmeldeinformationsverwaltung → Windows-Anmeldeinformationen**.
3. Tragen Sie als neuen Schlüssel `sk-test-NEXUS-REPLACED` ein und klicken Sie erneut auf
   **Save provider**.
4. Klicken Sie auf **Remove provider**, im Bestätigungsdialog zuerst auf **Cancel** und danach
   erneut auf **Remove provider** mit Bestätigung **Remove provider**.
5. Prüfen Sie die Anbieterliste und die Anmeldeinformationsverwaltung.

**Erwartet:**

- Nach Schritt 2 ist das Schlüsselfeld leer; rechts daneben und auf der Karte steht **Key stored**,
  auf der Karte außerdem **File contents off**. Der Schlüssel `sk-test-NEXUS-DO-NOT-LOG` erscheint
  nirgends in der Oberfläche.
- In der Anmeldeinformationsverwaltung gibt es einen Eintrag mit dem Zielnamen
  `NEXUS/ai-provider/key-test`.
- Nach Schritt 3 bleibt das Feld leer, **Key stored** bleibt sichtbar; der alte Schlüssel ist
  nirgends mehr zu sehen.
- Der Bestätigungsdialog heißt **Remove this AI provider?**, nennt **Remove "Key test" and its
  stored key?** und erklärt, dass der Schlüssel aus dem Windows Credential Manager gelöscht wird.
  **Cancel** ändert nichts.
- Nach der Bestätigung erscheint **Removed provider "Key test".**, die Karte verschwindet und der
  Eintrag `NEXUS/ai-provider/key-test` ist aus der Anmeldeinformationsverwaltung entfernt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-04 – Warnung bei lokalem Nicht-Loopback-URL

**Ziel:** Ein als lokal konfigurierter Anbieter mit einer Nicht-Loopback-URL wird wie Cloud
behandelt (D-146).

1. Klicken Sie auf **New provider** und tragen Sie ein:
   - **Provider ID:** `remote-local`
   - **Name:** `Remote local`
   - **Base URL:** `https://api.example.com/v1`
   - **Model:** `example-model`
   - **Locality:** `Local`
2. Betrachten Sie das Formular, bevor Sie speichern.
3. Klicken Sie auf **Save provider**, prüfen Sie die Karte und entfernen Sie den Anbieter wieder
   über **Remove provider** (ohne **Test** zu klicken).

**Erwartet:**

- Schon im Formular wechselt der Hinweis von **Runs on this PC** zu **Leaves this PC**; es
  erscheint die Warnung **This URL is not a loopback address. NEXUS treats this provider as cloud:
  file contents would leave this PC.**
- Die gespeicherte Karte zeigt das Badge **Cloud** und die Warnung
  **Non-loopback URL: treated as Cloud**.
- Es wird keine Verbindung zu `api.example.com` aufgebaut; der Anbieter lässt sich normal
  entfernen.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-05 – Cloud-Anbieter anlegen und testen

**Ziel:** Ein Cloud-Anbieter mit eigenem Schlüssel des Projektinhabers ist eingerichtet.

1. Klicken Sie auf **New provider** und tragen Sie ein:
   - **Provider ID:** `cloud-model`
   - **Name:** `Cloud model`
   - **Base URL:** `<HTTPS-Endpunkt des Anbieters>`
   - **Model:** `<Modell des Anbieters>`
   - **Locality:** `Cloud`
   - **API key:** der eigene Schlüssel des Projektinhabers
2. Klicken Sie auf **Save provider** und dann auf **Test**.

**Erwartet:**

- Das Formular zeigt **Leaves this PC**; nach dem Speichern erscheint
  **Saved provider "Cloud model".**, das Schlüsselfeld ist leer und zeigt **Key stored**.
- Die Karte **Cloud model** zeigt **Cloud**, das Modell, die Base URL und
  **Key stored · File contents off**; es gibt keine Loopback-Warnung.
- **Test** meldet **Connection OK – <Modelle> – <Dauer> ms** oder, falls der Anbieter den
  Schlüssel ablehnt, **The provider rejected the stored key. Check the key in Settings → AI
  providers.** In keiner Meldung erscheint der Schlüssel oder Antworttext des Anbieters.
- Der Schlüssel erscheint nirgends in der Oberfläche und wird nicht ins Protokoll notiert.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 2. AI Workspace mit lokalem Anbieter

### T-06 – Leerer Zustand und Providerwahl

**Ziel:** Der AI Workspace erklärt Anbieter, Lokalität und den leeren Kontext verständlich.

1. Öffnen Sie **AI Workspace** in der Icon-Leiste.
2. Betrachten Sie den leeren Chat, die rechte Spalte **Model** und die Hinweiszeile über dem
   Eingabefeld.
3. Klicken Sie auf der rechten Seite abwechselnd **Ollama local** und **Cloud model** an.
4. Lassen Sie das Eingabefeld leer und prüfen Sie den **Send**-Knopf.

**Erwartet:**

- Der leere Chat zeigt **Talk to a local or cloud model** und den Erklärungstext; **Model** listet
  **Ollama local** mit **Local** und **Runs on this PC – nothing leaves the device** sowie
  **Cloud model** mit **Cloud** und **Sent to Cloud model over an encrypted connection**.
- **Context** zeigt `0` und **No files in the context yet.**; **Before you send** zeigt **Only your
  message is sent. Add files to inspect what would leave this PC.**
- Die Hinweiszeile über dem Eingabefeld beginnt mit **Only your message will be sent to** und nennt
  den gewählten Anbieter mit `(Local)` bzw. `(Cloud)` sowie **No files are selected.**
- **Send** ist deaktiviert, solange das Eingabefeld leer ist; **Enter to send · Shift+Enter for
  new line** steht unter dem Feld.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-07 – Dateien hinzufügen, Vorschau und übersprungene Dateien

**Ziel:** **Before you send** zeigt genau, welche Dateien gelesen wurden und welche nicht, und ein
fehlender Anbieterschlüssel sperrt das Senden (lokaler Anbieter mit ausgeschaltetem
**Allow file contents**).

1. Wählen Sie **Ollama local** und klicken Sie unter **Context** auf **Add files**.
2. Im Dialog **Add files to context** wählen Sie den Speicherbereich **Projekt** und markieren
   `notizen.txt`, `beispiel.txt`, `befund.md`, `.env` und `bild.bin`; der Knopf zeigt
   **Add 5 files**. Bestätigen Sie.
3. Prüfen Sie die Kontextliste, **Before you send** und die Hinweiszeile über dem Eingabefeld.
4. Geben Sie eine Nachricht ein und prüfen Sie **Send**.

**Erwartet:**

- Der Dialog **Add files to context** zeigt Speicherbereiche und Ordner/Dateien zum Ankreuzen; nach
  dem Bestätigen stehen fünf Einträge unter **Context**.
- **Before you send** zeigt **Files 3**, **Size** als Summe der drei lesbaren Dateien,
  **Provider: Ollama local · Local** und **Leaves this PC: No**; unter **Files in context** stehen
  `notizen.txt`, `beispiel.txt` und `befund.md` mit ihren Größen.
- Unter **Skipped** stehen `.env` mit **Protected file** und `bild.bin` mit **Not UTF-8 text**;
  die Kontextliste zeigt bei beiden den Grund statt einer Größe.
- Die Hinweiszeile lautet **3 files · <Größe> will be sent to Ollama local (Local). Nothing else
  leaves this PC.**
- Es erscheint die Warnung **File contents are not allowed for Ollama local. Turn on "Allow file
  contents" in Settings → AI providers.** mit dem Knopf **Open AI providers**; **Send** bleibt
  trotz eingegebener Nachricht deaktiviert.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-08 – Größengrenze

**Ziel:** Ein Kontext über der Standardgrenze von 200 KiB wird verständlich abgelehnt.

1. Entfernen Sie alle fünf Dateien über das **×** in der Kontextliste.
2. Klicken Sie auf **Add files**, wählen Sie nur `gross.txt` und bestätigen Sie.
3. Prüfen Sie **Before you send** und **Send** (mit eingegebener Nachricht).
4. Entfernen Sie `gross.txt` wieder über **×**.

**Erwartet:**

- **Before you send** zeigt die rote Meldung **The selected files are too large for one AI
  request.**; **Send** ist deaktiviert.
- Die App stürzt nicht ab; es erscheint keine Dateigröße als **Files in context**.
- Nach dem Entfernen verschwindet die Meldung und die Vorschau zeigt wieder **Only your message is
  sent. Add files to inspect what would leave this PC.**

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-09 – Allow file contents einschalten und Kontext aus dem Explorer

**Ziel:** Nach Freigabe am Anbieter funktioniert die lokale Vorschau; der Explorer speist denselben
Kontext.

1. Klicken Sie in der Warnung auf **Open AI providers**, wählen Sie **Ollama local**, setzen Sie
   ein Häkchen bei **Allow file contents** und klicken Sie auf **Save provider**.
2. Kehren Sie zu **AI Workspace** zurück. Fügen Sie über **Add files** die Dateien
   `notizen.txt`, `beispiel.txt`, `.env` und `bild.bin` hinzu.
3. Entfernen Sie `bild.bin` über **×**.
4. Öffnen Sie **Explorer**, navigieren Sie in den Speicherbereich **Projekt**, klicken Sie mit der
   rechten Maustaste auf `befund.md` und wählen Sie **Add to AI context**.

**Erwartet:**

- Die Karte **Ollama local** zeigt danach **No key stored · File contents allowed**.
- Nach Schritt 2 ist in **Before you send** die Warnung verschwunden; **Files 2**,
  **Leaves this PC: No**, **Skipped** enthält `.env` mit **Protected file** und `bild.bin` mit
  **Not UTF-8 text**. **Send** ist mit eingegebener Nachricht aktiv.
- Nach Schritt 3 aktualisiert sich die Vorschau sofort: weiterhin **Files 2**, **Skipped** enthält
  nur noch `.env`.
- Nach Schritt 4 öffnet sich **AI Workspace**, **Context** enthält `notizen.txt`, `beispiel.txt`
  und `befund.md`; **Before you send** zeigt **Files 3** und dieselben drei Dateien. Ein erneutes
  Hinzufügen von `notizen.txt` erzeugt keinen doppelten Eintrag.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-10 – Lokales Gespräch mit Dateien

**Ziel:** Ein lokales Modell antwortet auf eine Frage zu den ausgewählten Dateien, ohne dass etwas
den PC verlässt.

1. Wählen Sie **Ollama local**, lassen Sie die drei Dateien im Kontext und tippen Sie:
   `Fasse den Inhalt der Dateien in einem Satz zusammen.`
2. Senden Sie mit **Send** oder **Enter**.

**Erwartet:**

- Es öffnet sich **kein** Bestätigungsdialog.
- Die Frage erscheint rechts als Sprechblase; links erscheint die Antwort mit der Anbieterzeile
  **Ollama local · Local**, zuerst **Thinking…**, dann der fortlaufend gestreamte Text.
- Während der Antwort ist **Stop** sichtbar; danach verschwindet **Stop**, und die Antwort bleibt
  als reiner Text mit erhaltenen Zeilenumbrüchen stehen.
- Der Inhalt von `.env` (`TEST_SECRET=sk-test-NEXUS-DO-NOT-LOG`) taucht nicht in der Antwort auf;
  `notizen.txt`, `beispiel.txt` und `befund.md` werden inhaltlich berücksichtigt.
- Das Eingabefeld ist danach leer und wieder nutzbar.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-11 – Laufende Antwort abbrechen

**Ziel:** **Stop** bricht eine laufende Antwort sofort ab und lässt weitere Fragen zu.

1. Fragen Sie nach einer langen Antwort, z. B.
   `Schreibe eine ausführliche Schritt-für-Schritt-Anleitung für das Aufräumen eines Ordners.`
2. Senden Sie und klicken Sie auf **Stop**, sobald **Thinking…** oder die ersten Wörter erscheinen.

**Erwartet:**

- **Stop** verschwindet nach dem Klick; die Antwort endet und zeigt den Hinweis
  **Stopped by you.**
- Nach dem Abbruch erscheint kein weiterer Text der abgebrochenen Antwort.
- **Send** ist wieder verfügbar; eine neue Frage in derselben Sitzung funktioniert.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-12 – Fehlerfall: lokaler Anbieter nicht erreichbar

**Ziel:** Ein nicht erreichbarer Anbieter erzeugt eine verständliche Fehlermeldung und verliert
die eingegebene Nachricht nicht.

1. Öffnen Sie **Settings** → **AI providers**, ändern Sie bei **Ollama local** die **Base URL** auf
   `http://127.0.0.1:9/v1` und klicken Sie auf **Save provider**.
2. Kehren Sie zu **AI Workspace** zurück, geben Sie `Testfehler` ein und klicken Sie auf **Send**.
3. Prüfen Sie Chat, Eingabefeld und Fehlermeldung.
4. Stellen Sie die **Base URL** wieder auf `http://127.0.0.1:11434/v1`, speichern Sie und prüfen
   Sie mit **Test**, dass der Anbieter wieder erreichbar ist.

**Erwartet:**

- Nach **Send** erscheint über dem Eingabefeld die rote Meldung **The AI provider could not be
  reached**; im Chat entsteht keine neue Frage-/Antwortblase.
- Der eingegebene Text `Testfehler` steht wieder im Eingabefeld und kann erneut gesendet werden.
- Es erscheint kein Stacktrace und kein Antworttext des Anbieters; die App bleibt bedienbar.
- Nach Schritt 4 meldet **Test** wieder **Connection OK**.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 3. AI Workspace mit Cloud-Anbieter und drei Schlüsseln

### T-13 – Fehlende Schlüssel sperren das Senden

**Ziel:** Cloud-Dateiinhalte gehen nur raus, wenn Anbieter, Root und die konkrete Anfrage alle
freigegeben sind (drei Schlüssel).

1. Kehren Sie zu **AI Workspace** zurück; entfernen Sie alle Kontextdateien über **×** und fügen
   Sie nur `notizen.txt` hinzu. Wählen Sie **Cloud model**.
2. Prüfen Sie **Before you send** und **Send** mit eingegebener Nachricht.
3. Klicken Sie im Warnblock auf **Open Storage areas**. Prüfen Sie unter **Cloud AI access** die
   Schalter für **Projekt** und **Archiv** und schalten Sie **Projekt** ein; im Dialog
   **Allow cloud AI to read contents?** zuerst auf **Cancel**, dann erneut einschalten und mit
   **Allow cloud access** bestätigen.
4. Kehren Sie zu **AI Workspace** zurück und prüfen Sie die Meldung.
5. Klicken Sie auf **Open AI providers**, wählen Sie **Cloud model**, setzen Sie **Allow file
   contents** und speichern Sie.
6. Fügen Sie im **AI Workspace** zusätzlich `archiv.txt` über **Add files** hinzu; prüfen Sie die
   Meldung, entfernen Sie `archiv.txt` wieder.

**Erwartet:**

- In Schritt 2 zeigt **Before you send** **Files 1**, **Leaves this PC** mit der Dateigröße und
  **Provider: Cloud model · Cloud**. Im Warnblock stehen beide Sätze:
  **File contents are not allowed for Cloud model. Turn on "Allow file contents" in Settings → AI
  providers.** und **Cloud AI may not read contents of a storage area yet. Turn on "Cloud AI may
  read contents" in Settings → Storage areas.** mit den Knöpfen **Open AI providers** und **Open
  Storage areas**. **Send** ist deaktiviert. Außerdem steht dort **You will confirm before anything
  leaves this PC.**
- In **Settings → Storage areas** sind beide Schalter **Cloud AI may read contents** zunächst aus.
  **Cancel** im Bestätigungsdialog ändert nichts; nach **Allow cloud access** erscheint
  **Cloud AI may now read contents of "Projekt".**, **Projekt** ist an, **Archiv** bleibt aus.
- Nach Schritt 4 ist der Root-Hinweis verschwunden; der Anbieter-Hinweis bleibt, **Send** bleibt
  deaktiviert.
- Nach Schritt 5 zeigt die Karte **Cloud model** **Key stored · File contents allowed**; im
  **AI Workspace** sind beide Warnungen verschwunden, **Send** ist aktiv, und der Hinweis **You
  will confirm before anything leaves this PC.** bleibt sichtbar.
- Nach Schritt 6 erscheint erneut der Root-Hinweis, weil `archiv.txt` aus dem nicht freigegebenen
  **Archiv** stammt; nach dem Entfernen ist er wieder weg.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-14 – Cloud-Bestätigung: Abbrechen und Senden

**Ziel:** Cloud-Dateiinhalte verlassen den PC nur nach ausdrücklicher Bestätigung der konkreten
Dateiliste.

**Voraussetzung:** `notizen.txt` ist im Kontext, **Cloud model** ist gewählt, die drei Schlüssel
aus T-13 sind offen.

1. Tippen Sie `Fasse die Datei in einem Satz zusammen.` und klicken Sie auf **Send**.
2. Prüfen Sie den Dialog **Send file contents to the cloud?** und klicken Sie auf **Cancel**.
3. Prüfen Sie Chat, Eingabefeld und **Before you send**.
4. Klicken Sie erneut auf **Send** und im Dialog auf **Send files**.

**Erwartet:**

- Der Dialog heißt **Send file contents to the cloud?** und nennt in der Beschreibung
  `1 file · <Größe> will be sent to Cloud model (Cloud).`, den Satz **These files leave this PC.
  Nothing else is sent.** und unter **Files leaving this PC** den Eintrag `notizen.txt · <Größe>`.
  `.env` steht nicht in der Liste.
- **Cancel** schließt den Dialog; es erscheint keine Frage-/Antwortblase, der Text bleibt im
  Eingabefeld, und es wird keine Cloud-Anfrage ausgeführt.
- Nach **Send files** erscheint die Frage rechts, die Antwort links mit der Anbieterzeile
  **Cloud model · Cloud**, **Stop** während des Streams und danach der vollständige Text.
- Die Antwort erscheint als reiner Text (keine Formatierung, keine Links, kein HTML).

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-15 – Modellantwort mit HTML erscheint als Text

**Ziel:** HTML aus einer Modellantwort wird nie ausgeführt und nie als Element dargestellt.

1. Entfernen Sie die Kontextdateien (ohne Dateien ist keine Cloud-Bestätigung nötig) und fragen
   Sie das Modell:
   `Antworte nur mit folgendem Text, ohne Änderungen: <img src=x onerror=alert(1)> und <a href="https://example.test">link</a>`
2. Senden Sie und prüfen Sie die Antwortblase.

**Erwartet:**

- Die Zeichenfolgen `<img src=x onerror=alert(1)>` und
  `<a href="https://example.test">link</a>` erscheinen wörtlich als Text.
- Es wird kein Bild geladen, kein Link ist anklickbar und es öffnet sich kein `alert`-Dialog.
- Gibt das Modell die Zeichenfolge nicht exakt aus, den Versuch mit einer einfacheren Aufforderung
  wiederholen; entscheidend ist, dass jedes ausgegebene `<` und `>` wörtlich als Text erscheint.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-16 – Geänderte Datei zwischen Bestätigung und Senden

**Ziel:** Wird eine Datei nach der Vorschau geändert, sendet NEXUS den alten Stand nicht und
schreibt nichts.

**Voraussetzung:** `notizen.txt` ist im Kontext, **Cloud model** ist gewählt.

1. Tippen Sie `Was steht in der Datei?` und klicken Sie auf **Send**; der Bestätigungsdialog
   **Send file contents to the cloud?** bleibt geöffnet.
2. Öffnen Sie `D:\NEXUS-Test\Sprint7\Projekt\notizen.txt` im Windows-Explorer mit Notepad, hängen
   Sie die Zeile `Extern geändert` an, speichern Sie und schließen Sie Notepad.
3. Kehren Sie zu NEXUS zurück und klicken Sie im offenen Dialog auf **Send files**.
4. Prüfen Sie Fehlermeldung, Chat und Datei.
5. Klicken Sie erneut auf **Send**, im neuen Dialog auf **Send files** und prüfen Sie die Antwort.

**Erwartet:**

- Nach Schritt 3 erscheint über dem Eingabefeld **A selected file changed since the preview.
  Review the new preview and send again.**; es entsteht keine neue Frage-/Antwortblase, und der
  Text steht wieder im Eingabefeld.
- Die Datei enthält weiterhin `Extern geändert`; NEXUS hat sie nicht verändert.
- Im **Audit** erscheint für den abgebrochenen Versuch **kein** **Cloud transfer**-Eintrag.
- Nach Schritt 5 zeigt die neue Bestätigung wieder `notizen.txt · <Größe>`; die Antwort
  berücksichtigt die geänderte Datei (und nennt gegebenenfalls die neue Zeile), soweit das Modell
  den Inhalt wiedergibt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 4. Audit, Protokolle und Abschluss

### T-17 – Audit-Einträge prüfen

**Ziel:** Anbieteränderungen, lokale und Cloud-Anfragen sind im Audit sichtbar, ohne Inhalte oder
Schlüssel zu speichern.

1. Öffnen Sie **Activity** und wechseln Sie oben auf den Reiter **Audit**.
2. Filtern Sie nach **Caller** `You (desktop)`, **Event type** `Settings changed` und Zeitraum
   `Last hour`.
3. Filtern Sie nacheinander nach **Provider used** und **Cloud transfer** (jeweils `Last hour`).
4. Filtern Sie nach **Caller** `You (CLI)` und **Event type** `Cloud transfer` (leere Auswahl
   erwarten), danach zurück auf `All callers`.
5. Suchen Sie in allen Zeilen und Details nach Dateiinhalten (`Zeile eins`, `TEST_SECRET`),
   Chattext aus T-10/T-14 und dem Platzhalterschlüssel `sk-test-NEXUS-DO-NOT-LOG`.

**Erwartet:**

- **Settings changed** listet die Anbieter- und Root-Änderungen dieses Durchlaufs auf (u. a.
  `ollama-local`, `cloud-model`, `remote-local`, `key-test` und die
  `ai_cloud_allowed`-Änderung von **Projekt**).
- **Provider used** zeigt die Tests aus T-02/T-05 und das lokale Gespräch aus T-10 mit dem Ziel
  `ollama-local`; **Cloud transfer** zeigt die Cloud-Anfrage aus T-14/T-16 mit dem Ziel
  `cloud-model`.
- Der abgebrochene Dialog aus T-14 und der Konflikt aus T-16 haben keinen **Cloud transfer**-Eintrag
  erzeugt.
- Für die leere Filterkombination erscheint **No audit events match these filters.**, kein Fehler.
- Dateiinhalte, Chattext und Schlüssel erscheinen weder in der Liste noch in den Detailszeilen;
  Markup wird nur als Text angezeigt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-18 – Protokolle und Credential Manager prüfen

**Ziel:** Schlüssel, Dateiinhalte und Chattext stehen in keinem Log; der Cloud-Schlüssel liegt nur
im Credential Manager.

1. Öffnen Sie im Windows-Explorer `D:\NEXUS-Test\Sprint7\daten\logs` und die heutige Datei
   `nexusd.log.<Datum>` in Notepad.
2. Suchen Sie mit **Strg+F** nacheinander nach `sk-test-NEXUS-DO-NOT-LOG`, `TEST_SECRET`,
   `Zeile eins` und dem in T-14 gesendeten Chattext.
3. Suchen Sie zusätzlich nach dem echten Cloud-Schlüssel, indem Sie ihn in das Suchfeld eingeben
   (nicht ins Protokoll schreiben).
4. Prüfen Sie in der **Anmeldeinformationsverwaltung**, dass ein Eintrag
   `NEXUS/ai-provider/cloud-model` existiert und kein Eintrag `NEXUS/ai-provider/key-test` oder
   `NEXUS/ai-provider/ollama-local` vorhanden ist.

**Erwartet:**

- Keine der Suchen nach Schlüsseln, Dateiinhalten oder Chattext liefert einen Treffer. Falls
  Anfragezeilen im Log stehen, enthalten sie dort `[redacted]` statt der Werte.
- Im Credential Manager gibt es genau den Eintrag für `cloud-model`; `key-test` wurde mit dem
  Anbieter entfernt, und für den schlüssellosen lokalen Anbieter gibt es keinen Eintrag.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-19 – Neustart und ruhiger Abschlusslauf

**Ziel:** Nach einem geordneten Neustart sind Einstellungen, Schlüsselstatus und Root-Schalter
erhalten.

1. Schließen Sie die App und starten Sie sie über dieselbe Verknüpfung erneut.
2. Öffnen Sie nacheinander **Home**, **Explorer**, **Search**, **AI Workspace**, **Activity** und
   **Settings**.
3. Prüfen Sie **Settings → AI providers**, **Settings → Storage areas → Cloud AI access** und
   **Activity → Audit** sowie die Statusleiste.

**Erwartet:**

- Alle sechs Bereiche öffnen ohne Fehlermeldung; die Statusleiste zeigt **Connected · Protocol
  1.0**.
- Unter **AI providers** stehen weiterhin **Ollama local** (**Local**, **File contents allowed**,
  **No key stored**) und **Cloud model** (**Cloud**, **Key stored**, **File contents allowed**);
  der Schlüssel ist weiterhin nur als **Key stored** sichtbar.
- Unter **Cloud AI access** ist **Projekt** weiter eingeschaltet, **Archiv** weiter aus.
- Der Chatverlauf und die Kontextliste des AI Workspace starten leer (nur im Fenster gehalten);
  das ist erwartet.
- Es gibt keine Abstürze, keine dauerhaft sichtbaren Fehlermeldungen und keine Recovery-Warnung
  nach einem geordneten Neustart.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 5. Entwicklung (führt die Entwicklung aus)

| ID | Befehl / Prüfung | Erwartet |
|---|---|---|
| C-01 | `pwsh -NoProfile -File scripts/check.ps1` | Alle Schritte grün, inklusive Rust-Tests (SEC-22, SEC-23), Vitest und Playwright |
| C-02 | Im Datenordner `D:\NEXUS-Test\Sprint7\daten\logs` alle `nexusd.log.*` nach `sk-test-NEXUS-DO-NOT-LOG`, `TEST_SECRET`, `Zeile eins` und dem Chattext aus T-14 durchsuchen | Keine Treffer für Schlüssel, Dateiinhalte oder Chattext |
| C-03 | Die Dateien `D:\NEXUS-Test\Sprint7\daten\database\nexus.db` und `nexus.db-wal` (falls vorhanden) nach `sk-test-NEXUS-DO-NOT-LOG` und dem echten Cloud-Schlüssel durchsuchen | Keine Treffer; der Schlüssel steht nur im Windows Credential Manager |

**Ergebnis C-01 bis C-03:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 6. Bekannte Grenzen dieses Stands

- **Chatverlauf und Kontext:** Beide liegen nur im Fenster; nach einem Neustart sind sie leer. Die
  Anbieter und Root-Schalter bleiben gespeichert.
- **Modell führt nichts aus:** Das Modell antwortet nur mit Text. Vorschläge mit `ai:workspace` für
  Dateiaktionen folgen später (D-125); es gibt in diesem Sprint keine Freigabe über **Activity**
  für Modellantworten.
- **Lokaler Anbieter:** Nur Loopback-URLs (`127.0.0.1`, `localhost`, `::1`) gelten als lokal; ein
  als **Local** gespeicherter Anbieter mit anderer URL wird wie **Cloud** behandelt (T-04).
- **Dateien im Kontext:** Höchstens 50 Dateien und standardmäßig 200 KiB gesamt; geschützte
  Dateien (`.env`, Schlüssel, Zertifikate usw.) und Nicht-UTF-8-Dateien werden ohne Inhalt
  übersprungen. Dateiinhalte und Modellantworten sind fremde Daten und werden nur als Text
  angezeigt.
- **API-Schlüssel:** Sie liegen ausschließlich im Windows Credential Manager und sind in der App
  nach dem Speichern nie mehr lesbar. Ein vergessener Schlüssel wird durch Eingabe eines neuen
  ersetzt; **Remove provider** löscht den Eintrag.
- **Speicherbereiche entfernen:** In der Oberfläche weiterhin nicht möglich; der Test-Datenordner
  wird für den frischen Zustand gelöscht.
- **Cloud-Teil:** Nur mit eigenem Schlüssel des Projektinhabers ausführbar; ohne Schlüssel T-05
  und T-13 bis T-17 als **nicht ausführbar** notieren und die lokale Vorschau aus T-07 bis T-12
  sowie T-18/T-19 trotzdem prüfen.
