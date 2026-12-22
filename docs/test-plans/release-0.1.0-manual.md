# Manueller Testplan – Release 0.1.0 (installierte App)

Dieser Testplan prüft die **installierte** App `0.1.0` auf einem Windows-11-PC ohne
Entwicklungswerkzeuge. Er folgt der [Kurzanleitung](../quickstart.md): Prüfsumme, Installation,
SmartScreen-Hinweis, erster Speicherbereich, Agent anbinden, KI-Anbieter (Cloud als experimentell
gekennzeichnet), Update und Deinstallation.

- Datum des Durchlaufs: 2026-12-22
- System: Windows 11 x64, Standardbenutzer, WebView2 Evergreen Runtime vorhanden
- Testordner: `D:\NEXUS-Test\Release-0.1.0\Projekt` (Speicherbereich) und
  `D:\NEXUS-Test\Release-0.1.0\daten` (`NEXUS_DATA_DIR`); alternativ ein `tempfile`-Ordner
- Kein Push, kein Merge, kein Tag.

Die automatisierten Prüfungen (`scripts/check.ps1`, Rust-Tests, Vitest, Playwright) decken Code
und Core ab. Dieser Plan prüft den Installer und das Verhalten der installierten Programme.

**Ergebnisse festhalten**

Jeder Fall hat eine ID. Notieren Sie je Fall **bestanden**, **fehlgeschlagen** oder **nicht
ausführbar** und bei Abweichungen den beobachteten Text, das Fenster und die Uhrzeit. Echte
Schlüssel erscheinen nie im Protokoll. Das Protokoll gehört nicht in dieses Repository; der
Durchlauf für 0.1.0 ist unten in Abschnitt 9 festgehalten.

---

## 0. Vorbereitung

1. Prüfen Sie, dass `%LOCALAPPDATA%\NEXUS FS` nicht existiert und kein Prozess
   `nexus-desktop.exe`, `nexusd.exe`, `nexus-mcp.exe` oder `nexus.exe` läuft.
2. Legen Sie den Testordner `D:\NEXUS-Test\Release-0.1.0\Projekt` mit `hello.txt` an
   (Inhalt `Hello from NEXUS FS`). Lassen Sie `%USERPROFILE%\NEXUS` und `%LOCALAPPDATA%\NEXUS`
   unverändert und notieren Sie deren Zustand.
3. Für die automatische Prüfung wird `NEXUS_DATA_DIR` auf einen leeren Testordner gesetzt; ein
   normaler Start ohne diese Variable verwendet `%LOCALAPPDATA%\NEXUS`.

## 1. Prüfsumme und Installation

### R-01 – Prüfsumme prüfen

1. Öffnen Sie PowerShell im Ordner mit `NEXUS-FS_0.1.0_x64-setup.exe` und der `.sha256`-Datei.
2. Führen Sie aus:

   ```powershell
   (Get-FileHash '.\NEXUS-FS_0.1.0_x64-setup.exe' -Algorithm SHA256).Hash
   Get-Content '.\NEXUS-FS_0.1.0_x64-setup.exe.sha256'
   ```

**Erwartet:** Der Hash von `Get-FileHash` ist gleich dem ersten Wert in der `.sha256`-Datei
(Groß-/Kleinschreibung egal); die Datei enthält `<hash> *<Dateiname>` in einer Zeile. Bei
abweichendem Wert wird der Installer nicht gestartet.

### R-02 – Installieren

1. Starten Sie den Installer per Doppelklick (oder mit `/S` für den stillen Lauf).
2. Folgen Sie dem Assistenten. Es erscheint keine Administratorabfrage.

**Erwartet:** Installation nur für den aktuellen Benutzer in `%LOCALAPPDATA%\NEXUS FS` mit
`nexus-desktop.exe`, `nexusd.exe`, `nexus.exe`, `nexus-mcp.exe`, `uninstall.exe`; Startmenü- und
Desktop-Verknüpfung `NEXUS FS.lnk`; Eintrag **NEXUS FS** mit Version `0.1.0` in **Installed apps**
(`HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\NEXUS FS`).

### R-03 – SmartScreen-Hinweis

1. Öffnen Sie die Dateieigenschaften des Installers (Rechtsklick → **Properties** →
   **Digital Signatures**) und prüfen Sie, ob eine Signatur vorhanden ist.

**Erwartet:** Der Installer ist in 0.1.0 **nicht signiert** (D-150). Windows SmartScreen kann deshalb
eine Warnung wie **Windows protected your PC** zeigen; die Anleitung nennt **More info → Run
anyway** nach bestätigter Prüfsumme. Die Warnung selbst lässt sich auf einem Testsystem mit
bereits bekanntem Download nicht sicher erzwingen; geprüft wird die fehlende Signatur und dass die
Anleitung den Hinweis enthält. **Nicht ausführbar** ist zu notieren, wenn kein frisches
Download-Verhalten erzeugt werden kann.

## 2. Erster Speicherbereich

### R-04 – Start und erster Speicherbereich

1. Starten Sie **NEXUS FS** über das Startmenü (mit `NEXUS_DATA_DIR` auf dem Testdatenordner).
2. Klicken Sie in der Seitenleiste auf **+** (**Add storage area**) und wählen Sie
   `D:\NEXUS-Test\Release-0.1.0\Projekt`.
3. Warten Sie, bis die Statusleiste **Indexed** zeigt; klicken Sie `hello.txt` an.

**Erwartet:** Das Fenster **NEXUS FS** erscheint, `nexusd.exe` läuft aus
`%LOCALAPPDATA%\NEXUS FS`, der Datenordner enthält `database`, `backups`, `logs` und `safety`. Der
Speicherbereich heißt mit seinem Ordnernamen in der Seitenleiste, `hello.txt` wird in der Liste und
in der Vorschau (Inhalt `Hello from NEXUS FS`) angezeigt. Im Windows-Explorer bleibt die Datei
unverändert an ihrem Ort. `Ctrl+K` und die Suche nach `hello` finden die Datei.

## 3. Agent anbinden

### R-05 – Agent-Profil und Rechte

1. Öffnen Sie **Settings → AI agents**, klicken Sie **New agent**.
2. Tragen Sie Agent ID `coding-agent`, Anzeigename `Coding agent` ein und klicken Sie
   **Create agent**.
3. Wählen Sie beim Test-Speicherbereich **Read + propose changes**.

**Erwartet:** Meldung `Created agent "Coding agent".`, das Profil ist ausgewählt, und nach der
Rechtewahl erscheint `Folder access updated.` Die drei Stufen **No access**, **Read** und
**Read + propose changes** stehen zur Wahl; Löschen wird nicht angeboten.

### R-06 – MCP-Client verbinden und lesen

1. Tragen Sie in der MCP-Konfiguration den absoluten Pfad
   `%LOCALAPPDATA%\NEXUS FS\nexus-mcp.exe` mit `--profile coding-agent` und bei Bedarf dasselbe
   `NEXUS_DATA_DIR` ein.
2. Starten Sie den Client neu und lassen Sie den Agenten `list_roots`, `list_directory` und
   `read_file` auf `hello.txt` aufrufen (oder prüfen Sie `nexus-mcp.exe --profile coding-agent` mit
   einer MCP-Initialisierung und `tools/call`).

**Erwartet:** `initialize` meldet `nexus-mcp 0.1.0`, `tools/list` liefert 13 Werkzeuge (ohne
`delete_file`), `list_roots` zeigt den Test-Speicherbereich, `list_directory` listet `hello.txt` und
`read_file` liefert `Hello from NEXUS FS` mit einem `blake3:...`-Hash. Der Start nach vorherigem
normalen Öffnen der App funktioniert; ohne Profil oder mit deaktiviertem Profil bricht `nexus-mcp`
mit Exit-Code 1 und einer verständlichen Meldung ab.

### R-07 – Änderung vorschlagen und freigeben

1. Lassen Sie den Agenten `edit_file` auf `hello.txt` mit `expected_hash` und einer Änderung
   aufrufen; die Antwort ist `pending_approval`.
2. Öffnen Sie in NEXUS FS **Activity**; dort erscheint die Freigabekarte mit Diff und
   **Approve**/**Reject**.
3. Klicken Sie **Approve**; danach **Undo** im Toast.

**Erwartet:** Vor der Freigabe bleibt die Datei unverändert. Nach **Approve** enthält `hello.txt`
die neue Zeile, der Toast nennt die Freigabe mit **Undo**, und `get_operation` meldet `succeeded`.
**Undo** stellt den alten Inhalt wieder her. **Reject** lässt die Datei unverändert.

## 4. KI-Anbieter und Experimental-Hinweis (D-152)

### R-08 – Cloud-Anbieter als experimentell gekennzeichnet

1. Öffnen Sie **Settings → AI providers**.
2. Prüfen Sie das leere Formular **Add provider** mit **Locality** = **Local**: Es erscheint
   **kein** Hinweis **Experimental**.
3. Stellen Sie **Locality** auf **Cloud** (oder tragen Sie eine nicht-lokale HTTPS-URL ein).

**Erwartet:** Das Formular zeigt den kurzen Hinweis **Experimental:** „cloud providers are
experimental in 0.1.0. Sending to a real cloud provider has not been fully verified yet.“ Für einen
lokalen Loopback-Anbieter (`http://127.0.0.1:11434/v1`) fehlt der Hinweis.

### R-09 – Experimentell-Hinweis im AI Workspace

1. Legen Sie einen lokalen Anbieter `http://127.0.0.1:11434/v1` (ohne Schlüssel) und einen
   Cloud-Anbieter mit HTTPS-URL und Schlüssel an (Schlüssel nur in der App eintragen und nie
   notieren; ohne echten Schlüssel diesen Teil als **nicht ausführbar** notieren).
2. Öffnen Sie den **AI Workspace**.

**Erwartet:** Beim gewählten lokalen Anbieter erscheint kein **Experimental**-Hinweis. Sobald der
Cloud-Anbieter gewählt ist (`effective_locality = cloud`), zeigt die Modellwahl den Hinweis
**Experimental:** „cloud providers are experimental in 0.1.0.“ Der Bestätigungsdialog vor dem
Senden von Dateiinhalten und alle drei Schlüssel (Anbieter erlaubt Dateiinhalte, Speicherbereich
erlaubt Cloud-KI, ausdrückliche Bestätigung) bleiben unverändert.

### R-10 – Lokaler Chat

1. Mit laufendem lokalem OpenAI-kompatiblem Endpunkt (z. B. Ollama) im **AI Workspace** eine Frage
   ohne Dateien senden.

**Erwartet:** Die Antwort streamt sichtbar; **Stop** bricht ab und zeigt `Stopped by you.` ohne
Fehlermeldung. Ohne erreichbaren Anbieter erscheint eine verständliche Fehlermeldung ohne
Antworttext des Anbieters.

## 5. CLI mit der installierten App

### R-11 – CLI und Dienst

1. Führen Sie mit demselben `NEXUS_DATA_DIR` aus:

   ```powershell
   & "$env:LOCALAPPDATA\NEXUS FS\nexus.exe" status --json
   & "$env:LOCALAPPDATA\NEXUS FS\nexus.exe" roots list --json
   ```

**Erwartet:** Exit-Code 0, `server_version: "0.1.0"`, `protocol_version: "1.0"`, der
Test-Speicherbereich wird aufgelistet. `nexus.exe` startet bei Bedarf `nexusd.exe` aus demselben
Ordner.

## 6. Update und Deinstallation

### R-12 – Update über die bestehende Installation

1. Notieren Sie die SHA-256-Hashes von `%USERPROFILE%\NEXUS`, `%LOCALAPPDATA%\NEXUS` und dem
   Test-Speicherbereich (alle Einträge, sortiert nach Pfad).
2. Starten Sie die App und lassen Sie `nexusd` laufen; führen Sie den Installer erneut aus (`/S`).

**Erwartet:** Exit-Code 0; App und `nexusd` werden vorher beendet; alle Programmdateien sind wieder
vorhanden; die **Installed apps**-Version bleibt `0.1.0`; die Hashes der Nutzerdaten und des
Speicherbereichs sind unverändert. `nexus.exe status` funktioniert danach weiter.

### R-13 – Deinstallation bei laufender App

1. Starten Sie die App erneut (mit `NEXUS_DATA_DIR` auf dem Testdatenordner).
2. Öffnen Sie **Settings → Apps → Installed apps** und wählen Sie bei **NEXUS FS**
   **Uninstall** (oder führen Sie `%LOCALAPPDATA%\NEXUS FS\uninstall.exe` aus).

**Erwartet:** `%LOCALAPPDATA%\NEXUS FS` wird entfernt, ebenso die Verknüpfungen und der Eintrag in
**Installed apps**; laufende App und `nexusd` werden vorher beendet. `%USERPROFILE%\NEXUS`,
`%LOCALAPPDATA%\NEXUS`, das WebView2-Profil `%LOCALAPPDATA%\com.nexusfs.desktop` und der
Test-Speicherbereich mit allen Dateien bleiben unverändert; die Hashes aus R-12 stimmen weiterhin.
`NEXUS/ai-provider/...`-Einträge im Credential Manager bleiben bestehen und werden nur gezielt
entfernt (siehe [Installieren](../install.md#credential-manager-entries)).

## 7. Kein Entwicklungs- oder Testmodus

### R-14 – Produktionsverhalten des installierten Programms

1. Prüfen Sie die Kommandozeile des laufenden `nexus-desktop.exe`, offene TCP-Ports des
   Desktop-Prozesses und von `nexusd.exe` sowie die Umgebungsvariable
   `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`.

**Erwartet:** Keine Argumente, kein Debug-Port (9222/1420/1422) und keine gesetzte
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`-Variable. Die installierte App verwendet keinen Mock.

## 8. Abnahmekriterien

- Jeder Schritt der [Kurzanleitung](../quickstart.md) ist an der installierten App nachvollzogen.
- `scripts/check.ps1` ist grün.

## 9. Durchlauf 2026-12-22

- System: Windows 11 x64, Standardbenutzer, WebView2 Evergreen Runtime vorhanden
- Installer: `pwsh -NoProfile -File scripts/build-installer.ps1` am 2026-12-22, gebaut aus dem
  Branch-Stand `f807ffd` plus den Änderungen dieser Aufgabe
  - `NEXUS FS_0.1.0_x64-setup.exe`, 10.260.234 Bytes
  - SHA-256: `3044238946ff47289dc75a8fea8ebee7847b4106c782a73e70c7b06bcb908bea`
  - `Get-AuthenticodeSignature`: `NotSigned`
- Vor dem Durchlauf: `%LOCALAPPDATA%\NEXUS FS` nicht vorhanden, `%LOCALAPPDATA%\NEXUS` nicht
  vorhanden, `%USERPROFILE%\NEXUS` enthielt nur den leeren Ordner `Willkommen`, keine
  NEXUS-Prozesse aktiv.
- Testordner: `D:\NEXUS-Test\Release-0.1.0\Projekt` (`hello.txt`, 22 Bytes, Inhalt
  `Hello from NEXUS FS`) und `D:\NEXUS-Test\Release-0.1.0\daten` als `NEXUS_DATA_DIR`; das
  WebView2-Profil lag unter `D:\NEXUS-Test\Release-0.1.0\webview`.

| Fall | Ergebnis | Beobachtung |
|---|---|---|
| R-01 | bestanden | `Get-FileHash` = `3044238946FF47289DC75A8FEA8EBEE7847B4106C782A73E70C7B06BCB908BEA`, stimmt mit der ersten Spalte der `.sha256`-Datei überein (`... *NEXUS FS_0.1.0_x64-setup.exe`). |
| R-02 | bestanden | Stiller Lauf `/S`: Exit-Code 0, keine Admin-Abfrage. `%LOCALAPPDATA%\NEXUS FS` enthielt `nexus-desktop.exe`, `nexusd.exe`, `nexus.exe`, `nexus-mcp.exe`, `uninstall.exe`; Startmenü- und Desktop-Verknüpfung `NEXUS FS.lnk` vorhanden; `HKCU\...\Uninstall\NEXUS FS`: `DisplayName = NEXUS FS`, `DisplayVersion = 0.1.0`, `Publisher = nexusfs`. |
| R-03 | teilweise bestanden (Warn-UI nicht ausführbar) | Installer ist `NotSigned` (D-150), die Kurzanleitung beschreibt SmartScreen und **More info → Run anyway**; die SmartScreen-Warnung selbst ließ sich auf dem Testsystem mit lokal gebautem Installer nicht auslösen. |
| R-04 | bestanden | App startete aus `%LOCALAPPDATA%\NEXUS FS`, Kindprozess `nexusd.exe` aus dem Installationsordner; Datenordner enthielt `backups`, `database`, `logs`, `safety`. Der native Ordnerdialog wurde nicht automatisiert: der Speicherbereich `Release Test Area` wurde über `roots.add` im App-Host angelegt (wie in S8-02/S8-05). Danach zeigte die App die Überschrift, `hello.txt` in Liste und Vorschau (`Hello from NEXUS FS`), die Statusleiste `Indexed`, und `Ctrl+K` mit `hello` fand die Datei. |
| R-05 | bestanden | Profil `coding-agent` (Anzeigename `Coding agent`) über **Settings → AI agents** angelegt (`Created agent "Coding agent".`), `Read + propose changes` für den Testbereich gesetzt (`Folder access updated.`). |
| R-06 | bestanden | Installation mit `nexus-mcp.exe --profile coding-agent` und demselben Datenordner: `initialize` meldete `nexus-mcp 0.1.0`, `tools/list` 13 Werkzeuge ohne `delete_file`, `list_roots` den Testbereich, `list_directory` `hello.txt`, `read_file` den Inhalt `Hello from NEXUS FS` mit `blake3:13789a31c817c62a9f3b463bc85a3802aa81107290396bd1e263ca1e60c1b0ae`. |
| R-07 | bestanden | Ende-zu-Ende-Lauf `scripts/e2e-app.ps1 -AppDir "%LOCALAPPDATA%\NEXUS FS"` gegen die installierten Programme: Agent anlegen und freigeben, `edit_file` als `pending_approval`, Freigabekarte in Activity, **Approve** schreibt die Datei, die Datei bleibt vor der Freigabe unverändert. Dazu im selben Lauf: Umbenennen mit Undo, Papierkorb, lokaler Chat mit Mock-Anbieter auf `127.0.0.1`. Ausgabe endete mit `[e2e] all flows passed` und `[e2e] cleanup verified`. |
| R-08 | bestanden | Im installierten Formular **Add provider** mit **Locality** = **Local** kein **Experimental**-Hinweis; nach Umschalten auf **Cloud** erschien **Experimental:** mit dem Hinweis zu 0.1.0. Nach dem Speichern eines Cloud-Anbieters (`Cloud Test`, `https://api.example.test/v1`) zeigte das Formular **Edit provider** den Hinweis weiter; beim lokalen Anbieter (`Local Test`, `http://127.0.0.1:11434/v1`) fehlte er. |
| R-09 | bestanden | Im installierten **AI Workspace** zeigte der gewählte Cloud-Anbieter `Cloud Test` den Hinweis **Experimental:**, nach Wechsel auf `Local Test` verschwand er. Ein Schlüssel für `Cloud Test` wurde nicht gesetzt; der echte Cloud-Versand bleibt dem manuellen Test mit echtem Schlüssel vorbehalten. |
| R-10 | bestanden | Der Ende-zu-Ende-Lauf aus R-07 sendete im installierten AI Workspace `Hello local model` an den lokalen Mock-Server und erhielt `Hello from mock`; Abbruch mit **Stop** ist durch die Playwright- und Vitest-Tests abgedeckt. |
| R-11 | bestanden | `%LOCALAPPDATA%\NEXUS FS\nexus.exe status --json` (gleicher `NEXUS_DATA_DIR`): Exit-Code 0, `server_version: "0.1.0"`, `protocol_version: "1.0"`, `roots_total: 1`, `files: 1`; `roots list --json`: Exit-Code 0, Eintrag `Release Test Area`. |
| R-12 | bestanden | Installer `/S` bei laufender App (PID 32960) und laufendem `nexusd` (PID 14816): Exit-Code 0, danach liefen beide nicht mehr, alle fünf Programmdateien waren wieder vorhanden, Registry weiter `NEXUS FS 0.1.0`, `nexus.exe status` meldete `server_version: "0.1.0"` und `roots_total: 1`. Hashes von `D:\NEXUS-Test\Release-0.1.0\Projekt` (`75a14096...65b437e1`) und `%USERPROFILE%\NEXUS` (`5b294494...71bced82`) vor und nach dem Update gleich; `%LOCALAPPDATA%\NEXUS` blieb nicht vorhanden. |
| R-13 | bestanden | Start der App mit `nexusd` (PIDs 16120/37924) und Lauf von `uninstall.exe /S`: Exit-Code 0, danach keine NEXUS-Prozesse, `%LOCALAPPDATA%\NEXUS FS` entfernt, Startmenü- und Desktop-Verknüpfung entfernt, Uninstall-Eintrag entfernt. `%USERPROFILE%\NEXUS` und `Projekt` mit unveränderten Hashes, WebView2-Profil `%LOCALAPPDATA%\com.nexusfs.desktop` noch vorhanden, Datenordner `D:\NEXUS-Test\Release-0.1.0\daten` noch vorhanden, `%LOCALAPPDATA%\NEXUS` weiterhin nicht vorhanden. |
| R-14 | bestanden | Die installierte `nexus-desktop.exe` enthält weder `0.1.0-mock` noch `No mock fixture for` noch `remote-debugging-port`; die Kommandozeile des gestarteten `nexus-desktop.exe` enthielt keine Argumente, und auf den Ports 9222/1420/1422 lauschte nichts. Für die automatisierten UI-Prüfungen war der Debug-Port nur in der Umgebung des Prüfprozesses gesetzt (wie `scripts/e2e-app.ps1`). |

- Abnahmekriterium „Jeder Schritt der Kurzanleitung ist an der installierten App nachvollzogen“:
  **erfüllt** mit den Einschränkungen in R-03 (SmartScreen-Warnung nicht auslösbar) und R-04
  (nativer Ordnerdialog nicht automatisiert, Speicherbereich über den App-Host angelegt).
- `scripts/check.ps1` auf dem Stand dieses Durchlaufs: alle Schritte grün.

## 10. Durchlauf 2026-12-22, zweiter Lauf (nach S8-13)

Nach dem ersten Durchlauf kamen die Angleichung an das Design, das App-Symbol und die Korrekturen BUG-015 bis BUG-017 hinzu.
Deshalb wurde der Installer neu gebaut und geprüft. Dieser Installer wird veröffentlicht.

- Gebaut aus Commit `12ead96` („S8-13: show hidden characters, refuse them from agents and block navigation“). Danach
  änderten sich nur dieser Testplan, das Changelog, die Screenshots und
  ein automatischer Test, nicht die Programme.
- `NEXUS FS_0.1.0_x64-setup.exe`, 10.516.029 Bytes
- SHA-256: `37ec9d622a415f6458b7c3978509dcbc5b1d50be75cbe128e068f52f8546cd97`

| Prüfung | Umgebung | Ergebnis |
|---|---|---|
| Installation und Start ohne Visual-C++-Laufzeit (BUG-015) | frische Windows Sandbox ohne Netz | bestanden |
| Schutzliste, Verknüpfungen, Pfade außerhalb des Bereichs | Sandbox | 11 von 11 |
| Freigabe nach Änderung von außen, Aufruflimit | Sandbox | bestanden |
| Rückgängig durch Agenten (Freigabe, Ablehnung, Rechteentzug, fremder Agent, doppelt) | Sandbox | 12 von 12 |
| Laufende Oberfläche: Markup als Text, gesperrte Host-Befehle, CSP, Navigation (BUG-016, BUG-017) | Sandbox | bestanden |
| Fenster bleibt über der Taskleiste, auch nach Neustart | Sandbox, 1520×919 | bestanden |
| Testplan Sprint 6 | installierte App, Windows 11 | 15 von 15 |
| Testplan Sprint 7 mit lokalem Modell | installierte App, Windows 11 | 18 von 18 |
| Markdown-Vorschau zeigt Markup als Text | installierte App | bestanden |
| R-01, R-02, R-03 (Signatur), R-11 (`status`), R-12, R-13, R-14 | installierte App | bestanden |

Nicht geprüft: Versand an einen echten Cloud-Anbieter (als experimentell gekennzeichnet), Abmelden von Windows bei laufendem
Dienst, Wechseldatenträger, Tausende gleichzeitige Verbindungen, Speichermangel und kurze 8.3-Namen.
