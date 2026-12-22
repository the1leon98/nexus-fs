# Manueller Testplan – Sprint 6

Dieser Testplan prüft den Stand `0.1.0-dev.6` von Hand: den Dienst-Lebenszyklus, die App
gleichzeitig mit CLI und Agenten, das Verbinden eines MCP-Agenten, Freigabe und Ablehnung mit Diff,
Konflikt nach Freigabe, Rechteentzug, Rate-Limit, Audit, Fenstergröße/-position sowie das Abmelden
von Windows mit laufendem `nexusd`.

Die automatisierten Prüfungen (`scripts/check.ps1`, Rust-Tests, Vitest, Playwright) und die
Benchmarkwerte (`docs/benchmarks/`) decken Code und Core ab. Dieser Plan prüft, was sich nur am
laufenden Programm beurteilen lässt.

**Alle Schritte mit `T-xx` sind ohne Terminal auszuführen.** Wo ein Agent oder die CLI gebraucht
wird, führt die Entwicklung die Aktion aus (Abschnitt 4 und die Agentenschritte); der Tester
bedient weiterhin nur NEXUS, den Windows-Explorer, Notepad und den Task-Manager.

## 0. Vorbereitung

**Von der Entwicklung vorbereitet**

- Windows 11 mit NTFS.
- Release-Build aller Programme (`nexus-desktop.exe`, `nexusd.exe`, `nexus-mcp.exe`,
  `nexus.exe`), damit `nexusd` ohne Konsole läuft.
- Die Verknüpfung **„NEXUS FS - Sprint 6 Test“** auf dem Desktop startet die App mit eigenem
  Datenordner `NEXUS_DATA_DIR = D:\NEXUS-Test\Sprint6\daten`.
- Testordner:
  - `D:\NEXUS-Test\Sprint6\Agent` – enthält `hello.txt` mit dem Inhalt `Hello from NEXUS FS`,
    `notizen.txt` mit `Zeile eins` / `Zeile zwei` und `.env` mit `TEST_SECRET=test-key-not-real`.
  - `D:\NEXUS-Test\Sprint6\CLI` – enthält `verschieben.txt` und den leeren Unterordner `Ziel`.
  - `D:\NEXUS-Test\Sprint6\Papierkorb` – enthält `klein.txt` und `gross.bin` (5 MB) für die
    Stick-Tests.
  - Optional Stick `G:` (NTFS): vor T-17 im Windows-Explorer `G:\Papierkorb-Test` anlegen und
    `D:\NEXUS-Test\Sprint6\Papierkorb\gross.bin` dorthin **kopieren**.
  - Optional zweiter Wechseldatenträger ohne Papierkorb (z. B. `H:`, FAT32) mit
    `ohne-papierkorb.txt`.
- Für die Agentenfälle richtet die Entwicklung den MCP-Client nach
  [`docs/ai/connect-an-agent.md`](../ai/connect-an-agent.md) ein (eigener Datenordner per
  `NEXUS_DATA_DIR`, sonst Standardordner). Der Client startet
  `nexus-mcp.exe --profile <profil>` als lokalen stdio-Server; es gibt keinen Token- oder
  API-Key-Schritt.
- Der Task-Manager ist für die Dienstfälle vorbereitet (Details-Ansicht mit `nexusd.exe`).

**Frischer Zustand vor jedem Durchlauf**

1. Schließen Sie die App.
2. Beenden Sie einen noch laufenden `nexusd.exe` über den Task-Manager (**Details** →
   `nexusd.exe` → **Task beenden**), falls vorhanden.
3. Löschen Sie im Windows-Explorer den Ordner `D:\NEXUS-Test\Sprint6\daten`.
4. Starten Sie die App über die Desktop-Verknüpfung.

**Speicherbereiche für die Fälle**

Fügen Sie in der App über die Seitenleiste **+** (**Add storage area**) die Ordner
`D:\NEXUS-Test\Sprint6\Agent` und `D:\NEXUS-Test\Sprint6\CLI` hinzu und warten Sie, bis die
Statusleiste **Indexed** zeigt. Die Stick-Ordner kommen erst bei T-17/T-18 dazu.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder
**nicht ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit.
Das Protokoll gehört nicht in dieses Repository.

---

## 1. Dienst-Lebenszyklus und Fenster

### T-01 – App-Start startet den Dienst automatisch

**Ziel:** Ein frischer Datenordner funktioniert ohne manuellen Dienststart; die App zeigt die
Verbindung an.

1. Starten Sie die App mit dem frischen Datenordner (Abschnitt 0).
2. Betrachten Sie die Statusleiste unten rechts.
3. Öffnen Sie den Task-Manager → **Details** und suchen Sie `nexusd.exe`.
4. Fügen Sie die Testordner `Agent` und `CLI` als Speicherbereiche hinzu.

**Erwartet:**

- Kein Banner **NEXUS service not reachable**; die Statusleiste zeigt einen grünen Punkt und
  **Connected · Protocol 1.0**.
- Im Task-Manager läuft genau **ein** `nexusd.exe`; es erscheint kein Konsolenfenster in der
  Taskleiste.
- Nach dem Hinzufügen erscheinen `Agent` und `CLI` als Speicherbereiche und werden indiziert.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-02 – App schließen, Dienst bleibt erreichbar

**Ziel:** Der Dienst überlebt das Schließen der App und bleibt eine einzige Instanz.

1. Schließen Sie das NEXUS-Fenster über das **X**.
2. Suchen Sie im Task-Manager erneut nach `nexusd.exe`.
3. Starten Sie die App über dieselbe Verknüpfung erneut.
4. Prüfen Sie die Statusleiste, die Speicherbereiche und den Task-Manager.

**Erwartet:**

- `nexusd.exe` läuft nach dem Schließen der App weiter.
- Nach dem erneuten Start verbindet sich die App sofort; die Statusleiste zeigt **Connected ·
  Protocol 1.0**.
- Speicherbereiche und Indizierung sind noch vorhanden; im Task-Manager steht weiterhin genau
  ein `nexusd.exe`.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-03 – Dienst beenden, automatischer Neustart und Banner

**Ziel:** Fällt der Dienst aus, startet die App ihn beim nächsten Lesen selbst neu; das Banner
erscheint nur, wenn das nicht gelingt.

1. Lassen Sie die App geöffnet.
2. Beenden Sie `nexusd.exe` im Task-Manager über **Task beenden**.
3. Wechseln Sie in der App zu **Home** oder öffnen Sie einen Ordner, damit beim nächsten Lesen
   ein Aufruf läuft.
4. Prüfen Sie Statusleiste und Task-Manager und öffnen Sie anschließend **Explorer** und **Home**.
5. Falls der Neustart nicht gelingt (z. B. weil sich `nexusd.exe` nicht starten lässt): Banner mit
   **Retry** prüfen, Ursache beheben und auf **Retry** klicken.

**Erwartet:**

- Die App startet `nexusd.exe` beim nächsten Lesen automatisch neu; im Task-Manager läuft genau
  ein `nexusd.exe`, die Statusleiste zeigt wieder **Connected · Protocol 1.0**.
- Ein Banner **NEXUS service not reachable** mit **Retry** erscheint **nur**, wenn der Neustart
  nicht gelingt; die Statusleiste zeigt dann denselben Hinweis mit rotem Punkt. Nach **Retry**
  (sofern der Dienst startbar ist) verschwindet das Banner.
- Ordner und Speicherbereiche laden normal; die App stürzt nicht ab.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-04 – Leerlauf beendet den Dienst

**Ziel:** Nach der Leerlaufzeit von 10 Minuten ohne Clients beendet sich `nexusd` geordnet und
startet beim nächsten Aufruf wieder.

**Vorbereitung:** Schließen Sie die App und beenden Sie alle CLI-/Agentenverbindungen.

1. Warten Sie ohne NEXUS-App mindestens 10 Minuten (Standard `daemon.idle_shutdown_minutes = 10`).
2. Prüfen Sie den Task-Manager auf `nexusd.exe`.
3. Öffnen Sie im Explorer `D:\NEXUS-Test\Sprint6\daten\logs` und die heutige Datei
   `nexusd.log.<Datum>` in Notepad.
4. Starten Sie die App über die Verknüpfung erneut und öffnen Sie **Home**.

**Erwartet:**

- `nexusd.exe` ist nach 10 Minuten Leerlauf beendet.
- Im Log stehen die Zeilen `nexusd is shutting down` mit `reason="idle"` und `nexusd stopped`.
- Beim erneuten Start startet die App den Dienst automatisch; die Statusleiste zeigt
  **Connected · Protocol 1.0**, und **Home** zeigt keinen Hinweis **Checked after an unexpected
  stop**.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-05 – Abmelden von Windows mit laufendem `nexusd`

**Ziel:** Beim Abmelden beendet sich der Release-Dienst ohne Konsole geordnet; danach startet
alles ohne Recovery-Warnung.

1. Starten Sie die App über die Verknüpfung und warten Sie auf **Indexed** und **Connected ·
   Protocol 1.0**.
2. Melden Sie sich über das Windows-Startmenü → Benutzerkonto → **Abmelden** von Windows ab
   (nicht nur die App schließen).
3. Melden Sie sich wieder an, starten Sie die App aber noch **nicht**.
4. Öffnen Sie im Explorer `D:\NEXUS-Test\Sprint6\daten\logs` und die heutige Datei
   `nexusd.log.<Datum>` in Notepad. Suchen Sie mit **Strg+F** nach `reason="ctrl_logoff"`.
5. Prüfen Sie im Task-Manager, ob noch `nexusd.exe` läuft.
6. Starten Sie die App über die Verknüpfung und öffnen Sie **Home**.

**Erwartet:**

- Das Log enthält die Zeile `nexusd is shutting down` mit `reason="ctrl_logoff"` sowie
  `nexusd stopped`.
- Es ist kein Konsolenfenster von `nexusd` erschienen und im Task-Manager läuft kein
  `nexusd.exe` mehr.
- Nach dem Neustart fehlt auf **Home** die Warnung **Checked after an unexpected stop**; die App
  verbindet sich normal, Speicherbereiche und Einstellungen sind erhalten.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-06 – Fenstergröße, Position und „maximiert“

**Ziel:** Die App merkt sich Größe, Position und den maximierten Zustand über einen Neustart
(S6-00).

1. Stellen Sie das Fenster auf eine normale Größe (nicht maximiert) und verschieben Sie es an
   eine andere Stelle auf dem Bildschirm.
2. Schließen Sie die App und starten Sie sie über die Verknüpfung neu.
3. Maximieren Sie das Fenster, schließen Sie die App und starten Sie sie erneut.
4. Stellen Sie das Fenster wieder her (nicht maximiert), schließen Sie die App und starten Sie
   sie erneut.

**Erwartet:**

- Nach Schritt 2 hat das Fenster dieselbe Größe und Position wie beim Schließen.
- Nach Schritt 3 startet das Fenster maximiert.
- Nach Schritt 4 startet es wieder normal (nicht maximiert).
- Das Fenster erscheint in allen Fällen vollständig auf einem Bildschirm.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 2. Agent anbinden, Freigaben, Rechte, Rate-Limit und Audit

Die Agentenschritte führen Sie in der App aus; die Agentenaktionen löst die Entwicklung über den
nach `docs/ai/connect-an-agent.md` eingerichteten MCP-Client aus. Der Tester bedient weiterhin
kein Terminal.

### T-07 – Agentprofil anlegen und Ordnerrechte setzen

**Ziel:** Ein Agentenprofil entsteht in der App und bekommt Rechte nur für den gewählten Ordner.

1. Öffnen Sie **Settings** → **AI agents**.
2. Klicken Sie auf **New agent**.
3. Tragen Sie als **Agent ID** `coding-agent` und als **Display name** `Coding agent` ein.
4. Klicken Sie auf **Create agent**.
5. Prüfen Sie die Karte **Coding agent** und die Tabelle **Folder permissions for Coding agent**.
6. Klicken Sie beim Speicherbereich `Agent` auf **Read + propose changes**.
7. Prüfen Sie die übrigen Speicherbereiche (`CLI`) und den Hinweistext unter der Tabelle.

**Erwartet:**

- Die Meldung **Created agent "Coding agent".** erscheint; die Karte zeigt **Agent · enabled**,
  **Active · 120/min · read 1 MiB**.
- Die Segment-Schalter heißen **No access**, **Read** und **Read + propose changes**; ein
  Lösch-Recht wird nirgends angeboten.
- Nach dem Klick erscheint **Folder access updated.**; `Agent` ist auf **Read + propose changes**,
  `CLI` bleibt auf **No access**.
- Der Hinweis nennt, dass Agenten nie direkt schreiben, jede Änderung in **Activity** freigegeben
  werden muss und Agenten nie Dateien löschen können.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-08 – Agent anbinden und lesen

**Ziel:** Der MCP-Client verbindet sich nach der Anleitung, sieht nur den freigegebenen Ordner und
liest eine Datei mit Hash.

1. Die Entwicklung richtet den MCP-Client nach **`docs/ai/connect-an-agent.md`** ein
   (absoluter Pfad zu `nexus-mcp.exe`, Argumente `--profile coding-agent`, bei abweichendem
   Datenordner `NEXUS_DATA_DIR=D:\NEXUS-Test\Sprint6\daten`) und startet den Client neu.
2. Die Entwicklung bittet den Agenten: zuerst `list_roots` aufrufen, dann `list_directory` auf dem
   freigegebenen Speicherbereich und `read_file` für `hello.txt`; Inhalt und Hash ausgeben.
3. Prüfen Sie die Werkzeugliste des Clients.

**Erwartet:**

- `list_roots` liefert nur den Speicherbereich `Agent` (nicht `CLI`).
- `list_directory` zeigt `hello.txt`, `notizen.txt` und `.env`.
- `read_file` liefert `Hello from NEXUS FS`, einen `blake3:...`-Hash, `truncated: false` und den
  Hinweis, dass Dateiinhalte fremde Daten sind.
- Die Werkzeugliste enthält die 13 Werkzeuge aus `docs/ai/connect-an-agent.md`, aber **kein**
  `delete_file`.
- Es wird kein Token und kein API-Key verlangt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-09 – Agent ändert eine Datei: Freigabe mit Diff und Undo

**Ziel:** Eine Agentenänderung wartet auf Freigabe, die Karte zeigt den Diff, und die Änderung ist
rückgängig.

1. Lassen Sie den Agenten `edit_file` auf `hello.txt` anfordern: `Hello from NEXUS FS` durch
   `Hello from my agent` ersetzen, `expected_hash` aus dem vorherigen Lesen, `reason`
   `Test change from an agent`; danach `get_operation` mit dem zurückgegebenen `op_id` abfragen.
2. Prüfen Sie die Antwort des Agenten und öffnen Sie in der App **Activity**.
3. Prüfen Sie die Freigabe-Karte und die Statusleiste.
4. Klicken Sie auf **Approve**.
5. Prüfen Sie den Dateiinhalt im Explorer/Notepad und die nächste `get_operation`-Antwort.
6. Klicken Sie in der Meldung auf **Undo**.

**Erwartet:**

- Der Agent erhält sofort `status: "pending_approval"`, `op_id`, `approval_id` und die Meldung
  **Waiting for human approval in NEXUS Desktop**; `hello.txt` enthält weiterhin
  `Hello from NEXUS FS`.
- Die Statusleiste zeigt **1 awaiting approval**; die Karte in **Waiting for your approval** zeigt
  **Coding agent** mit **Agent**-Badge, **claimed by the client** und **Provider not reported**,
  den Titel **Edit file content**, die Begründung als Klartext, den Datei-Chip `hello.txt`,
  **Medium risk**, **Expires in 24 h**, **Undoable** und **Preview of change** mit roter
  entfernter und grüner hinzugefügter Zeile sowie `+1 −1 lines`.
- Nach **Approve** erscheint die Meldung **Approved — Coding agent's change applied** mit
  **Undo**; `hello.txt` enthält `Hello from my agent`; `get_operation` liefert `succeeded`.
- Nach **Undo** in der Meldung steht wieder `Hello from NEXUS FS`; die Meldung bestätigt das
  Undo.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-10 – Freigabe ablehnen

**Ziel:** Eine abgelehnte Änderung wird nicht geschrieben; fremder Text bleibt reiner Text.

1. Lassen Sie den Agenten eine weitere Bearbeitung von `hello.txt` anfordern, diesmal mit
   `reason` `Test <b>bold</b> & kein HTML`.
2. Öffnen Sie **Activity** und prüfen Sie die Karte.
3. Klicken Sie auf **Reject**.
4. Prüfen Sie die Datei und die nächste `get_operation`-Antwort.

**Erwartet:**

- Die Begründung erscheint wörtlich als Text (`<b>bold</b>` wird nicht fett dargestellt, kein
  HTML wird ausgeführt).
- Nach **Reject** erscheint **Rejected Coding agent's change.**; die Karte verschwindet.
- `hello.txt` bleibt unverändert; `get_operation` liefert `rejected`.
- In der Historie erscheint die Operation als abgelehnt, nicht als ausgeführt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-11 – Konflikt nach Freigabe

**Ziel:** Ändert sich die Datei zwischen Anfrage und Freigabe, wird nichts überschrieben.

1. Lassen Sie den Agenten eine Bearbeitung von `hello.txt` anfordern (z. B. `Hello from NEXUS FS`
   durch `Agentenversion` ersetzen). Die Freigabe bleibt offen.
2. Öffnen Sie `D:\NEXUS-Test\Sprint6\Agent\hello.txt` im Windows-Explorer mit Notepad, ändern Sie
   den Inhalt auf `Extern geändert` und speichern Sie.
3. Klicken Sie in **Activity** auf **Approve**.
4. Prüfen Sie die Datei, den Eintrag in **Activity → History** und die `get_operation`-Antwort des
   Agenten.

**Erwartet:**

- `hello.txt` enthält weiterhin `Extern geändert`; der Agenteninhalt wird nicht geschrieben.
- Die Operation endet als **Failed** mit Fehlercode `CONFLICT`; die App meldet keinen
  erfolgreichen Schreibvorgang.
- Der Agent muss die Datei neu lesen und eine neue Freigabe anfordern.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-12 – Offene Freigabe durch Rechteentzug ablehnen

**Ziel:** Wird das Recht entzogen, ist eine offene Freigabe sofort ungültig.

1. Lassen Sie den Agenten eine Bearbeitung von `notizen.txt` anfordern, sodass eine Freigabe-Karte
   offen ist.
2. Öffnen Sie **Settings** → **AI agents** → **Coding agent**.
3. Klicken Sie bei `Agent` auf **No access** und warten Sie auf **Folder access updated.**
4. Prüfen Sie **Activity**, die Datei und die nächste Agentenantwort sowie das **Audit**.
5. Stellen Sie die Ordnerrechte für `Coding agent` auf `Agent` wieder auf **Read + propose
   changes**.

**Erwartet:**

- Die offene Freigabe wird abgelehnt (Status `rejected`, Grund `revoked`) und verschwindet aus
  **Waiting for your approval**; `notizen.txt` bleibt unverändert.
- Der Agent erhält bei weiteren Zugriffen `PERMISSION_DENIED`; der Speicherbereich ist für ihn
  nicht mehr sichtbar.
- Im **Audit** erscheinen ein **Grant changed**, ein **Approval decided** mit Grund `revoked`
  (ohne Begründungstext) und eine Ablehnung (`permission_denied`).

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-13 – Profil deaktivieren

**Ziel:** Ein deaktiviertes Profil kann nichts mehr lesen oder ändern; offene Freigaben werden
abgelehnt.

1. Lassen Sie eine weitere Bearbeitung von `notizen.txt` anfordern (offene Freigabe).
2. Öffnen Sie **Settings** → **AI agents** → **Coding agent**, entfernen Sie das Häkchen bei
   **Enabled** und klicken Sie **Save changes**.
3. Prüfen Sie die Meldung, die Karte in **Activity**, die Datei und den nächsten Agentenaufruf.
4. Aktivieren Sie das Profil wieder (**Enabled** ankreuzen, **Save changes**).

**Erwartet:**

- Die Meldung **Agent saved.** erscheint; die Karte zeigt **Agent · disabled**.
- Die offene Freigabe wird abgelehnt und verschwindet; die Datei bleibt unverändert.
- Der Agent erhält `PERMISSION_DENIED`; ein neuer Start von `nexus-mcp` für dieses Profil endet
  mit der Meldung, dass das Profil nicht existiert oder deaktiviert ist.
- Nach dem Reaktivieren funktioniert der Agent wieder (neue Verbindung).

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-14 – Rate-Limit pro Agent

**Ziel:** Zu viele Aufrufe in einer Minute werden begrenzt und im Audit sichtbar.

1. Öffnen Sie **Settings** → **AI agents** → **Coding agent**.
2. Ändern Sie **Rate limit per minute** auf `2` und klicken Sie **Save changes**.
3. Lassen Sie den Agenten innerhalb weniger Sekunden drei Lesewerkzeuge aufrufen (z. B. zweimal
   `list_roots` oder `read_file` und dann ein weiteres Werkzeug).
4. Prüfen Sie die dritte Antwort und das **Audit** (Filter **Coding agent**,
   Ereignistyp **Tool call**).
5. Warten Sie mindestens 61 Sekunden und lassen Sie den Agenten erneut ein Lesewerkzeug aufrufen.
6. Stellen Sie **Rate limit per minute** wieder auf `120` und klicken Sie **Save changes**.

**Erwartet:**

- Die Karte zeigt nach dem Speichern `2/min` und **Agent saved.**
- Die ersten beiden Aufrufe funktionieren; der dritte (und weitere im selben Fenster) antwortet
  mit `RATE_LIMITED` und `details.retry_after_ms`.
- Im **Audit** steht für diesen Schwall genau **ein** **Tool call** mit `result_code: RATE_LIMITED`
  (nicht eines pro abgelehntem Aufruf).
- Nach 61 Sekunden funktioniert der nächste Aufruf wieder; Menschen (App/CLI) sind vom Limit nicht
  betroffen.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-15 – Audit-Ansicht mit Filtern

**Ziel:** Alle sicherheitsrelevanten Ereignisse sind in der App einsehbar, filterbar und als
Klartext dargestellt.

1. Öffnen Sie **Activity** und wechseln Sie oben auf den Reiter **Audit**.
2. Prüfen Sie Spalten und Filter: **Caller**, **Event type**, **Time** sowie **Load more** (falls
   vorhanden).
3. Filtern Sie nach **Caller** `Coding agent (agent)`, danach nach **Event type**
   **Permission denied** und **Approval decided**, jeweils mit Zeitraum **Last hour**.
4. Filtern Sie nach **Caller** `You (CLI)` (nach Abschnitt 4) und `You (desktop)`.
5. Suchen Sie in den Details nach Dateiinhalten, Secrets oder dem Begründungstext aus T-10.

**Erwartet:**

- Die Spalten **Time**, **Caller**, **Event**, **Details** sind gefüllt; die Filter grenzen die
  Liste korrekt ein; **Load more** lädt ältere Ereignisse nach, wenn es mehr als eine Seite gibt.
- Ereignisse wie **Tool call** (mit `tool`, `method`, `result_code`), **Operation executed**,
  **Approval decided**, **Permission denied**, **Grant changed** und **Settings changed** sind
  sichtbar; bei `Approval decided` steht der Grund `revoked` bzw. die Entscheidung, nicht der
  Begründungstext.
- Dateiinhalte, Secrets und der Text von `reason` aus T-10 erscheinen nirgends; Markup wird als
  Text angezeigt.
- Leere Filterkombinationen zeigen **No audit events match these filters.**, keinen Fehler.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-16 – Grenzen des Agenten: Löschen und Schutzliste

**Ziel:** Ein Agent kann nie löschen und keine geschützten Dateien lesen.

1. Lassen Sie den Agenten versuchen, `.env` im Ordner `Agent` zu lesen.
2. Lassen Sie den Agenten ein Löschen von `hello.txt` versuchen (über die Werkzeuge des
   MCP-Clients).
3. Prüfen Sie die Dateien im Windows-Explorer.

**Erwartet:**

- `read_file` auf `.env` liefert den Fehler `SENSITIVE_FILE`; der Inhalt erscheint nicht.
- Es gibt kein Werkzeug `delete_file`; ein Löschversuch über die vorhandenen Werkzeuge scheitert
  bzw. wird abgelehnt. `hello.txt` bleibt vorhanden.
- Der Versuch wird im **Audit** als fehlgeschlagener **Tool call** mit passendem `result_code`
  geführt.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 3. Papierkorb-Grenzen aus Sprint 5 (nur mit USB-Stick)

Diese beiden Fälle stammen aus dem Sprint-5-Plan (T-10/T-11) und werden hier nur ausgeführt, wenn
ein passender USB-Stick vorhanden ist; sonst **nicht ausführbar** notieren.

### T-17 – Datei größer als das Papierkorb-Limit auf `G:` (Sprint 5: T-10)

**Vorbereitung:** Rechtsklick auf den **Papierkorb** auf dem Desktop → **Eigenschaften** →
Laufwerk `G:` wählen → **Benutzerdefinierte Größe** mit **1** MB → **OK**. Prüfen Sie, dass
`G:\Papierkorb-Test\gross.bin` etwa 5 MB groß ist.

1. Fügen Sie `G:\Papierkorb-Test` als Speicherbereich hinzu und warten Sie auf **Indexed**.
2. Wählen Sie `gross.bin` und drücken Sie **Entf**.
3. Bestätigen Sie **Move to recycle bin**.
4. Prüfen Sie im Windows-Explorer, ob `G:\Papierkorb-Test\gross.bin` noch existiert.

**Erwartet:**

- NEXUS meldet, dass die Datei nicht in den Papierkorb gelegt werden kann, und dass NEXUS nie
  endgültig löscht; der Hinweis verweist auf den Windows-Explorer.
- `gross.bin` bleibt unverändert auf `G:` liegen und ist weiterhin in NEXUS sichtbar.
- Im Papierkorb von `G:` entsteht kein Eintrag für die Datei.

**Danach unbedingt:** Papierkorb → **Eigenschaften** → `G:` → wieder **Benutzerdefinierte Größe**
auf den vorherigen Wert stellen (oder **Von Windows verwaltet**).

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

### T-18 – Wechseldatenträger ohne Papierkorb (Sprint 5: T-11)

**Vorbereitung:** Ein zweiter Wechseldatenträger ohne Papierkorb (z. B. `H:`, FAT32) mit
`ohne-papierkorb.txt` ist vorhanden.

1. Fügen Sie den Stick (z. B. `H:`) als Speicherbereich hinzu und warten Sie auf **Indexed**.
2. Wählen Sie `ohne-papierkorb.txt` und drücken Sie **Entf**, dann **Move to recycle bin**.

**Erwartet:**

- NEXUS meldet, dass dieses Laufwerk keinen Papierkorb hat und NEXUS niemals endgültig löscht;
  der Hinweis verweist auf den Windows-Explorer.
- Die Datei bleibt auf dem Stick und in NEXUS sichtbar.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 4. CLI (führt die Entwicklung aus)

Die folgenden Befehle prüfen die CLI und das Zusammenspiel mit der geöffneten App. Sie werden von
der Entwicklung auf demselben Test-Datenordner ausgeführt; der Tester beobachtet die App. Der
Datenordner wird vorher gesetzt:

```powershell
$env:NEXUS_DATA_DIR = 'D:\NEXUS-Test\Sprint6\daten'
```

`nexus` liegt im Release-Build unter `target\release\nexus.exe` bzw. im Release-Ausgabefolder.

| ID | Befehl | Erwartet |
|---|---|---|
| C-01 | `nexus status` bei **geöffneter** App | Exit-Code 0, Protokoll 1.0, Serverversion, Laufzeit, Speicherbereiche; im Task-Manager weiterhin genau ein `nexusd.exe`; kein Banner in der App |
| C-02 | `nexus roots list` und `nexus roots list --json` bei geöffneter App | gleiche Speicherbereiche wie in der App (inkl. `Agent` und `CLI`), Exit-Code 0, gültiges JSON |
| C-03 | `nexus files list "D:\NEXUS-Test\Sprint6\Agent"` bei geöffneter App | listet `hello.txt`, `notizen.txt`, `.env`; Exit-Code 0; die App bleibt bedienbar |
| C-04 | `nexus file move "D:\NEXUS-Test\Sprint6\CLI\verschieben.txt" "D:\NEXUS-Test\Sprint6\CLI\Ziel" --dry-run` und danach mit `--yes` bei geöffneter App | Dry-Run druckt den Plan und ändert nichts; `--yes` verschiebt die Datei; die App aktualisiert den Ordner `CLI`/`Ziel` per Ereignis; **Activity** zeigt die Operation als `You` (CLI) |
| C-05 | App schließen, dann `nexus status` | Exit-Code 0; die CLI startet `nexusd` automatisch; im Task-Manager erscheint ein `nexusd.exe`; die App startet danach wieder über dieselbe Instanz |

**Ergebnis C-01 bis C-05:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 5. Abschluss

### T-19 – Neustart und ruhiger Abschlusslauf

**Ziel:** Nach allen Fällen ist die App stabil und behält ihren Zustand.

1. Schließen Sie die App und starten Sie sie über dieselbe Verknüpfung erneut.
2. Öffnen Sie nacheinander **Home**, **Explorer**, **Search**, **AI Workspace**, **Activity** und
   **Settings**.
3. Prüfen Sie die Speicherbereiche, **Settings → AI agents**, die Rechte von `Coding agent`, den
   Reiter **Audit** und die Statusleiste.
4. Prüfen Sie die Fenstergröße/-position aus T-06.

**Erwartet:**

- Alle sechs Bereiche öffnen ohne Fehlermeldung; die Statusleiste zeigt **Connected · Protocol
  1.0**.
- Speicherbereiche, Indizierung, Agentenprofil `Coding agent` mit seinen Rechten und die
  Audit-Ereignisse sind erhalten.
- Es gibt keine Abstürze, keine dauerhaft sichtbaren Fehlermeldungen und keine
  Recovery-Warnung nach einem geordneten Neustart.
- Fenstergröße, Position und maximierter Zustand entsprechen T-06.

**Ergebnis:** ☐ bestanden  ☐ nicht bestanden  ☐ nicht ausführbar — Notiz: ______________________

---

## 6. Bekannte Grenzen dieses Stands

- **Speicherbereiche entfernen:** In der Oberfläche noch nicht möglich; der Test-Datenordner wird
  deshalb für den frischen Zustand gelöscht.
- **KI-Anbieter und AI Workspace:** folgen in Sprint 7; in **Settings → AI providers** steht ein
  Hinweis, dass noch nichts konfiguriert ist.
- **Agenten:** können nur lesen und Änderungen vorschlagen; Löschen ist nicht verfügbar und
  Freigaben sind nur 24 h gültig. Der Agent braucht einen eingerichteten MCP-Client nach
  `docs/ai/connect-an-agent.md`.
- **Papierkorb:** NEXUS löscht nie selbst. Was Windows nicht in den Papierkorb legen kann (kein
  Papierkorb, zu großes Limit), bleibt liegen. Wiederherstellen geht nur im Windows-Explorer.
- **Abmelden:** Der Fall T-05 beendet die Windows-Sitzung; speichern Sie vorher andere Arbeit.
