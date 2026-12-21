# E2E-Prüfprotokoll – Sprint 8 (S8-02)

Dieses Protokoll hält die echten Ende-zu-Ende-Läufe an der gebauten Desktop-App fest
(D-116). Die Läufe verbinden sich über WebView2-CDP mit der echten App, dem echten Tauri-Host
und dem echten `nexusd`; nur der KI-Anbieter ist ein lokaler Mock-Server auf `127.0.0.1`.

- Datum: 2026-12-21
- System: Windows 11 x64, WebView2 Evergreen Runtime vorhanden, NTFS-Systemlaufwerk
- Gebaute Programme: Release-Build unter `%LOCALAPPDATA%\NEXUS_dev\target\release`
  (`nexus-desktop.exe`, `nexusd.exe`, `nexus-mcp.exe`, Stand `6c3f356` aus S8-05)
- Aufruf: `pwsh -NoProfile -File scripts/e2e-app.ps1`
- Kein Push, kein Merge, kein Tag.

## 1. Ablauf je Lauf

Das Skript legt ein eigenes temporäres Arbeitsverzeichnis unter `%TEMP%` an und darin:

- `data` als `NEXUS_DATA_DIR` für `nexusd.exe`, die App und `nexus-mcp.exe`,
- `webview` als eigenes WebView2-Profil (`WEBVIEW2_USER_DATA_FOLDER`),
- `area` mit den vorher angelegten Dateien `notes.txt`, `rename-me.txt` und `trash-me.txt`.

Der Windows-Ordnerdialog wird nicht geöffnet: Der Speicherbereich wird über `roots.add` durch den
App-Host angelegt, bevor die sichtbaren Abläufe beginnen. Der Debug-Port wird ausschließlich über
`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<freier Port>` für den von Skript
gestarteten App-Prozess gesetzt; die Variable wird danach wieder zurückgesetzt. Die gebaute App
selbst enthält keinen Schalter für einen Debug-Port.

Der Node-Läufer `apps/desktop/e2e/app/real-app.mjs` prüft in einem Durchlauf:

1. **Speicherbereich öffnen:** Eintrag in der Seitenleiste wählen, Überschrift, Dateien und
   Statusleiste `Indexed` prüfen.
2. **Suchen:** `Ctrl+K`, `notes` eingeben, Treffer `notes.txt` in der Ergebnisliste prüfen.
3. **Umbenennen und Undo:** `rename-me.txt` per `F2` zu `renamed.txt` umbenennen, Toast und Datei
   auf der Platte prüfen; Undo über den Toast, alter Name und Datei auf der Platte wieder da.
4. **Papierkorb:** `trash-me.txt` löschen, Bestätigungsdialog `Move to the recycle bin?`,
   Datei ist aus dem Bereich verschwunden und liegt im Windows-Papierkorb
   (`System.Recycle.DeletedFrom` = Testbereich); der Toast bietet kein Undo an, sondern verweist
   auf den Windows-Explorer.
5. **Agenten-Freigabe:** In `Settings > AI agents` das Profil `E2E Agent` anlegen und für den
   Testbereich `Read + propose changes` setzen. `nexus-mcp --profile e2e-agent` liest
   `notes.txt`, beantragt eine Textänderung per `edit_file` (`pending_approval`), die Datei bleibt
   vor der Freigabe unverändert. In `Activity` erscheint die Freigabekarte mit dem Diff; nach
   `Approve` enthält die Datei auf der Platte `hello approved`, und `get_operation` meldet
   `succeeded`.
6. **Lokaler KI-Chat:** In `Settings > AI providers` den lokalen Anbieter `Mock Local` mit
   `http://127.0.0.1:<Port>` und Modell `mock-model` anlegen (ohne API-Schlüssel), `Test` gegen
   `/v1/models` ausführen und im `AI Workspace` `Hello local model` senden. Der Mock-Server
   streamt `Hello from mock` per SSE; geprüft werden die Anzeige im Chatverlauf und die
   Anfrage am Mock-Server (`stream: true`, Modell, letzte Nachricht).

Nach dem Node-Läufer beendet das Skript App und `nexusd` samt WebView2-Kindprozessen, stellt die
Papierkorb-Datei über den Shell-Befehl wieder her, löscht das Arbeitsverzeichnis und prüft, dass
kein Testprozess, kein Arbeitsverzeichnis und kein Listener auf dem Debug-Port zurückbleibt.

## 2. Läufe

Drei Läufe hintereinander am 2026-12-21:

| Lauf | Ergebnis | Dauer | Abläufe | Aufräumen |
|---|---|---|---|---|
| 1 | grün (Exit-Code 0) | 9,1 s | alle 6 bestanden | keine Prozesse, kein Arbeitsverzeichnis, Debug-Port geschlossen |
| 2 | grün (Exit-Code 0) | 8,9 s | alle 6 bestanden | keine Prozesse, kein Arbeitsverzeichnis, Debug-Port geschlossen |
| 3 | grün (Exit-Code 0) | 8,8 s | alle 6 bestanden | keine Prozesse, kein Arbeitsverzeichnis, Debug-Port geschlossen |

Jeder Lauf gab aus:

```
[e2e] storage area opened and indexed
[e2e] search found notes.txt
[e2e] rename and undo verified on disk
[e2e] recycle bin holds trash-me
[e2e] agent profile created and folder access granted
[e2e] agent change approved and applied
[e2e] local AI chat streamed the mock answer
[e2e] cleanup verified: no test processes, no work directory, debug port closed
[e2e] passed
```

Nach den drei Läufen geprüft: 0 Prozesse `nexus-desktop.exe`/`nexusd.exe`/`nexus-mcp.exe`,
0 Verzeichnisse `nexus-e2e-*` unter `%TEMP%`, kein Listener auf den drei Debug-Ports und kein
Eintrag `trash-me*` mehr im Windows-Papierkorb.

## 3. Abnahmekriterien

- Drei Läufe hintereinander grün, ohne zurückbleibende Prozesse oder Testdateien: erfüllt.
- Der Debug-Port ist nur über die Umgebungsvariable des Tests offen: erfüllt; gesetzt wird
  `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` nur im Skript für den App-Start und danach
  zurückgesetzt.
- `check.ps1` grün: wird vor dem Merge mit `scripts/check.ps1` geprüft.
