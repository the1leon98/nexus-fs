---
title: NEXUS FS – Sicherheitsarchitektur
version: 0.1-draft
---

# Sicherheit

Priorität 1 laut Brief. Jede Regel hier ist **verbindlich**, sobald die zugehörige Entscheidung
in DECISIONS.md `accepted` ist. Abweichungen nur über DECISIONS.md.

## 1. Schutzziele

1. Keine Datei außerhalb freigegebener Roots wird gelesen oder verändert.
2. Keine Änderung ohne nachvollziehbaren Eintrag (wer, was, wann).
3. Keine inhaltliche Änderung ohne Rückweg (Snapshot oder Papierkorb).
4. Keine Dateiinhalte und keine Secrets verlassen den Rechner ohne ausdrückliche Freigabe.
5. KI-Agenten können nur mit definierten Werkzeugen und ihren Rechten arbeiten.

## 2. Bedrohungsmodell

| Akteur | Vertrauen | Beispielhafte Gefahr |
|---|---|---|
| Mensch über Desktop/CLI | vertrauenswürdig, kann sich irren | versehentliches Überschreiben |
| KI-Agent über MCP | **nicht vertrauenswürdig** | Fehlbedienung, Halluzination, Prompt-Injection aus gelesenen Dateien |
| Internes KI-Modell (AI Workspace) | nicht vertrauenswürdig | Antwort enthält schädliche Vorschläge |
| Cloud-Anbieter | eingeschränkt | Datenabfluss, Aufbewahrung beim Anbieter |
| Dateiinhalte | **nicht vertrauenswürdig** | Dateien mit eingebetteten Anweisungen, präparierte Junctions |
| Andere Windows-Benutzer | nicht vertrauenswürdig | Zugriff auf Pipe |
| Schadsoftware als derselbe Benutzer | **außerhalb des Modells** | hätte ohnehin Vollzugriff auf alle Benutzerdateien |

**Ausdrückliche Grenze:** Ein Prozess, der als derselbe Windows-Benutzer läuft, kann sich gegenüber
`nexusd` als Desktop ausgeben. NEXUS verhindert das nicht und behauptet das auch nicht.
Der Schutz richtet sich gegen Fehlverhalten **über die NEXUS-Werkzeuge**, nicht gegen kompromittierte
Benutzerkonten.

Vertrauensgrenzen: (1) Pipe zwischen Clients und nexusd, (2) MCP-stdio zwischen Agent und `nexus-mcp`,
(3) Dateisystem (Inhalt und Struktur), (4) Netzwerk zu KI-Anbietern, (5) WebView ↔ Tauri-Host.

## 3. Rechte- und Freigabemodell

Rechte (Brief 9): `filesystem.read`, `.search`, `.create`, `.modify`, `.move`, `.delete`.
Gebunden an **(Principal, Root)**, Modus `allow` oder `approval_required` (DATABASE.md 6.13).

Standardrechte beim Anlegen eines Agentenprofils (änderbar nur durch Mensch in der Desktop-App):

| Recht | Standard für `agent:*` |
|---|---|
| read, search | `allow` – aber nur für ausdrücklich zugewiesene Roots |
| create | `approval_required` |
| modify | `approval_required` |
| move | `approval_required` |
| delete | **nicht vergebbar in v0.1** [D-107] |

### 3.1 Darstellung in der UI (D-127)
| UI-Stufe | Grants je Root |
|---|---|
| No access | keine |
| Read | `read`, `search` = `allow` |
| Read + propose changes | `read`, `search` = `allow`; `create`, `modify`, `move` = `approval_required`; Tag-Änderungen nur mit Freigabe |

Weitere Regeln:
- Ohne Grant kein Zugriff, auch nicht lesend (Deny by default).
- Rate-Limit pro Profil (Standard 120 Aufrufe/Minute, gleitendes 60-Sekunden-Fenster im Speicher, S6-08),
  Lesegröße pro Aufruf (Standard 1 MiB). Menschen sind ausgenommen; darüber `RATE_LIMITED` mit
  `retry_after_ms`, die erste Überschreitung je Minute wird einmal im Audit vermerkt.
- Freigaben laufen nach 24 h ab. Freigeben kann nur `user:desktop` (nicht CLI, damit ein Agent mit
  Shell-Zugriff nicht über `nexus approvals …` sich selbst freigeben kann – es gibt diesen CLI-Befehl nicht).
- Die Freigabeansicht zeigt: Agent, Operation, betroffene Pfade, bei Textänderungen einen Diff,
  Größenänderung, Risiko-Einstufung.
- Risiko `high`: > 20 Dateien betroffen, Ziel außerhalb des Quellroots, Datei mit `link_count > 1`,
  ausführbare Dateien (`.exe`, `.dll`, `.ps1`, `.bat`, `.cmd`, `.vbs`, `.js` außerhalb von Projektordnern).
  Umsetzung S6-05: `create` = `low`, `edit`/`rename`/`move`/`copy` = `medium`, `high` bei einem Ziel mit
  mehreren Hardlinks oder mehr als 100 betroffenen Elementen.
- Freigabeablauf (S6-05): `approval_required` speichert die Operation mit `pending_approval`, Plan und
  `pre_*`-Werten; Dateiinhalte offener Operationen liegen nur gestagt unter `<Datenordner>\safety\pending`.
  Approve prüft unter der Pfadsperre Existenz, Art und Hash erneut gegen die `pre_*`-Werte; eine Abweichung
  ergibt `CONFLICT` ohne Dateiänderung. Die Begründung des Agenten (`reason`) ist fremder Text, höchstens
  500 Zeichen, wird nie geloggt und im Audit nur als Länge geführt. Ein Undo durch einen Agenten braucht
  dasselbe Recht wie das Original, auch die Freigabe. Wird ein Profil deaktiviert oder gelöscht oder ein
  benötigtes Recht entzogen, lehnt der Core offene Freigaben ab (`rejected`, Audit `approval_decided` mit Grund
  `revoked`, gestagte Inhalte entfernt); Approve prüft Profil und Recht zusätzlich erneut.
- Rechte über zwei Roots: `files.copy` prüft `read` im Quell-Root und `create` im Ziel-Root, `files.move`
  `move` in beiden; jede Quelle einer Mehrfachaktion wird einzeln geprüft und die strengste Entscheidung
  gilt (`Deny` vor `ApprovalRequired` vor `Allow`).

**Schutzliste (sensible Dateien):** Für Agenten und Cloud-Übertragung standardmäßig gesperrt,
Fehler `SENSITIVE_FILE`: `.env`, `.env.*`, `*.pem`, `*.key`, `*.pfx`, `*.p12`, `id_rsa*`, `id_ed25519*`,
`*.kdbx`, `credentials*`, `*.sqlite`/`*.db` in `%APPDATA%`, Browser-Profile, `.git\config`.
Erweiterbar in den Einstellungen; Ausnahmen nur pro Datei durch Menschen.
Die Liste gilt für **jeden Namen** einer Datei: Hat eine Datei mehrere Hardlinks, prüft `nexus-filesystem::is_protected`
alle, auch solche außerhalb des Speicherbereichs. Lassen sich die Namen nicht vollständig ermitteln, gilt die Datei als
geschützt. Das betrifft Lesen, Hash, Bearbeiten und Kopieren durch Agenten, den KI-Kontext (Vorschau und Prüfung direkt vor
dem Senden) und den Inhaltsindex (SEC-25). Eine **Kopie** des Inhalts unter anderem Namen, die ein Mensch oder ein anderes
Programm anlegt, erkennt NEXUS nicht.

## 4. Pfadsicherheit

### 4.1 Validierung (vor jedem Zugriff, in `nexus-filesystem::NormalizedPath::parse`)
Ablehnen mit `PATH_INVALID`:
- Relative Pfade, wenn kein Root-Kontext angegeben ist.
- Gerätepfade und Sonderformen: `\\.\…`, `\\?\GLOBALROOT…`, `\\?\Volume{…}` von außen, `\??\`.
- UNC-Pfade `\\server\share` (v0.1, Annahme A-02).
- Alternate Data Streams: `:` außer nach dem Laufwerksbuchstaben.
- Reservierte Namen in jeder Komponente (auch mit Endung): `CON PRN AUX NUL COM1–COM9 LPT1–LPT9`
  sowie `COM¹²³`/`LPT¹²³`.
- Komponenten mit Punkt oder Leerzeichen am Ende (beim **Anlegen**; vorhandene Dateien dürfen gelesen werden).
- Steuerzeichen (U+0000–U+001F) und `< > " | ? *`.
- 8.3-Kurznamen (`PROGRA~1`) werden **nicht** als Schutzmechanismus vertraut – Prüfung erfolgt am finalen
  Pfad (4.2).

Lexikalische Normalisierung: `/` → `\`, doppelte Trenner entfernen, `.` entfernen, `..` auflösen.
Ein `..`, das über den Root hinausführt → `PATH_OUTSIDE_ROOT`.

Festlegungen der Umsetzung (S2-02):
- Von außen wird **jede** `\\?\`-Form abgelehnt, auch `\\?\C:\…`. Intern erzeugt `to_win32_long()` sie selbst.
- Jede Komponente wird geprüft, auch wenn ein späteres `..` sie wieder entfernt.
- Verlässt ein relativer Pfad den Root, wird er abgelehnt, auch wenn er danach zurückführt (`..\Projects\x`).
- `..` oberhalb des Laufwerks (`C:\..`) → `PATH_INVALID`.
- Komponenten nur aus Punkten und Leerzeichen (`...`, `.. `) → `PATH_INVALID`, auch beim Lesen. Win32 schneidet
  solche Zeichen am Ende ab; ein anderes Programm könnte `.. ` deshalb als `..` verstehen.

### 4.2 Auflösung gegen den Root (Path Traversal, Links, TOCTOU)
Lexikalische Prüfung allein reicht **nicht**, weil Junctions/Symlinks aus dem Root herauszeigen können
und sich der Zustand zwischen Prüfen und Benutzen ändern kann (TOCTOU). Verbindliches Verfahren:

1. Root-Ordner als Handle öffnen (`FILE_FLAG_BACKUP_SEMANTICS`).
2. Pfad **komponentenweise** ab dem Root öffnen, jeweils mit `FILE_FLAG_OPEN_REPARSE_POINT`
   (dem Link wird **nicht** gefolgt).
3. Ist eine Komponente ein Reparse Point:
   - **Schreibend:** abbrechen mit `REPARSE_POINT_DENIED`.
   - **Lesend:** nur wenn `storage_roots.follow_reparse_points = 1` **und** das aufgelöste Ziel
     (per `GetFinalPathNameByHandleW` am geöffneten Ziel-Handle) innerhalb **eines** Roots liegt,
     für den der Principal dasselbe Recht hat.
   - OneDrive-Platzhalter (Cloud-Files-Reparse-Tags) sind normale Dateien, kein Link – aber Lesen kann
     einen Download auslösen. Lesen erlaubt, Inhaltsindizierung für nicht lokal vorhandene Dateien aus.
4. Die eigentliche Operation wird **am Handle** ausgeführt (`SetFileInformationByHandle` mit
   `FileRenameInfoEx`, `FileDispositionInfoEx` usw.), nicht erneut über den Pfadstring.
5. Nach dem Öffnen: `GetFinalPathNameByHandleW` + Volume-Vergleich als zweite Sicherung.

Umgesetzt in `nexus-filesystem` ohne `cap-std` [D-132]: `NtCreateFile` relativ zum Handle des Elternordners, jede Komponente mit
`FILE_OPEN_REPARSE_POINT`. Festlegungen (S2-05):
- **Links folgen:** Das Ziel wird nur aus dem Link **ausgelesen**, nie geöffnet. Liegt es in einem erlaubten Root, beginnt die Auflösung ab dessen
  Handle neu. So wird nie etwas außerhalb geöffnet, auch kein Netzwerkpfad. Schritt 5 prüft danach den wirklichen Ort. Ziele ohne
  Laufwerksbuchstaben gelten als außerhalb, nach 32 Links wird abgebrochen.
- **Erlaubte Roots** gibt der Core bei jeder Auflösung mit (`Links::FollowInto`), weil sie vom Principal abhängen.
- **Root-Pfad:** Er darf selbst über keinen Link führen, sonst `REPARSE_POINT_DENIED`. Beim Anlegen löst `canonical_dir` Links auf.
- **Dateisysteme ohne Reparse Points** (exFAT, FAT32): Meldet eines trotzdem einen, gilt er als Link und wird abgelehnt.
- **Mit Standardprogramm öffnen:** Windows nimmt hier nur einen Pfad an. Die Datei wird deshalb bis zum Start so gehalten, dass niemand sie umbenennen
  oder ersetzen kann. Programme, Skripte, Verknüpfungen und ähnliche Typen werden abgelehnt (eigene Liste und `AssocIsDangerous`).

### 4.3 Hardlinks
Hat eine Datei `link_count > 1`, kann ein anderer Name (auch außerhalb des Roots) auf denselben Inhalt
zeigen. Schreiben durch Agenten → Risiko `high`, immer Freigabe, Hinweis im Dialog.
Das atomare Schreiben (temp + replace) bricht den Hardlink auf – das ist hier **gewünscht** und wird
in der Freigabe erwähnt.

## 5. Schreib-, Lösch- und Überschreiboperationen

- **Atomar schreiben:** Inhalt in `<ziel>.nexus-tmp-<zufall>` im **selben Ordner** schreiben → `FlushFileBuffers`
  → `ReplaceFileW` (bestehend) bzw. `MoveFileExW(MOVEFILE_WRITE_THROUGH)` (neu). Nie direkt in die Zieldatei.
  Temp-Dateien, die beim Start älter als 1 h sind und zu keiner laufenden Operation gehören, werden entfernt.
- **Überschreiben:** Standard-Konfliktstrategie `fail`. `replace` nur durch `user:*`, nur **Datei über Datei** und nur
  mit Snapshot der ersetzten Datei (S5-05). Ordner und Links ergeben `NOT_SUPPORTED`; Agenten können nicht `replace`
  wählen.
- **Löschen:** ausschließlich in den Windows-Papierkorb [D-109, D-141]. Kein endgültiges Löschen in v0.1.
  Datenträger ohne Papierkorb: Löschen wird abgelehnt (`NOT_SUPPORTED`, `reason = "no_recycle_bin"`) [D-142].
  Undo einer Löschung ist in v0.1 manuell über den Windows-Papierkorb [D-141].
- **Gesperrte Dateien** (von anderem Programm geöffnet): `LOCKED`, kein erzwungenes Schließen.
- **Massenoperationen:** > 1000 Elemente pro Operation werden abgelehnt (`TOO_LARGE`); UI teilt auf.

## 6. Race Conditions und parallele Zugriffe

- Pfadsperren im Core (ARCHITECTURE.md 5): eine ändernde Operation pro Pfad zur selben Zeit;
  Verschieben sperrt Quelle, Ziel und beide Elternordner.
- Optimistische Sperre über `expected_hash` für alle Inhaltsänderungen.
- Vor der Ausführung einer **freigegebenen** Operation wird der Ist-Zustand erneut gegen den Zustand
  bei der Freigabe geprüft. Abweichung → `CONFLICT`, neue Freigabe nötig.
- Undo prüft, dass der aktuelle Zustand dem `post_*`-Zustand entspricht. Sonst `UNDO_NOT_POSSIBLE`.
- `recycle` hält den Elternordner des Elements ohne `FILE_SHARE_DELETE` offen, damit dieser Ordner und seine Vorfahren während des Shell-Aufrufs nicht umbenannt oder ersetzt werden können. Nach dem Festhalten wird der Pfad erneut aus dem Element-Handle gelesen; weicht er vom vorher gelesenen Pfad ab (das Element selbst wurde z. B. umbenannt), bricht NEXUS ab, ohne etwas an die Shell zu geben. Restrisiko: Zwischen dem ersten Lesen des Handle-Pfads und dem Öffnen des Elternordners bleibt ein kurzes Fenster, in dem ein Vorfahr ausgetauscht werden kann.
- Externe Programme können jederzeit ändern – NEXUS garantiert nur Konsistenz der **eigenen** Schritte
  und erkennt Abweichungen.

## 7. Geheimnisse

- API-Schlüssel ausschließlich im **Windows Credential Manager** (Crate `keyring`, Windows-Backend),
  Zielname `NEXUS/ai-provider/<provider_id>`. In SQLite nur dieser Verweis (`secret_ref`).
- Der Credential Manager ist pro Windows-Benutzer per DPAPI geschützt. Grenze: Jeder Prozess desselben
  Benutzers kann ihn lesen (siehe 2).
- Secrets werden: nie geloggt (Log-Filter ersetzt `Authorization`-Header), nie an Clients zurückgegeben
  (`ai.providers.list` liefert nur `has_secret: bool`), nie in Fehlermeldungen übernommen.
- Im Repository: keine Secrets. `.gitignore` enthält `.env*`, `*.pem`, `*.key`.
  Empfehlung: Pre-Commit-Prüfung mit `gitleaks` (optional, O-09).

## 8. Cloud-Datenübertragung

Drei Schlüssel, alle müssen offen sein (ARCHITECTURE.md 8.2):
1. Anbieter: `allow_file_content = 1` (Standard 0).
2. Root jeder betroffenen Datei: `ai_cloud_allowed = 1` (Standard 0).
3. Mensch bestätigt die konkrete Anfrage mit sichtbarer Liste (Dateien, Bytes, Anbieter).

Zusätzlich: Schutzliste (3) gilt immer. Pro Anfrage max. 200 KB Dateiinhalt (Einstellung `ai.max_context_bytes`,
Standard 200 KiB, höchstens 8 MiB; Überschreitung ist `TOO_LARGE`). `ai.prepare_context` hält den Kontext nur im
Speicher von `nexusd` (keine Datei, keine SQLite-Zeile), zehn Minuten und einmal benutzbar; geschützte Dateien werden
ohne Inhalt und ohne Hash als `SENSITIVE_FILE` übersprungen, Nicht-UTF-8 als `BINARY_CONTENT`. `ai.chat` prüft
**direkt vor dem Senden im Core** erneut alle Schlüssel (Anbieter `allow_file_content`, jeder betroffene Root
`ai_cloud_allowed`, `confirmed = true`) und die Datei-Hashes (`CONFLICT` bei Änderung). Fehlt ein Schlüssel, antwortet
der Core mit `CLOUD_TRANSFER_DENIED` und `details.missing_keys`; es wird nichts gesendet und keine Verbindung geöffnet
(SEC-22). Audit-Event `cloud_transfer` mit Dateiliste, Hashes, Bytes, Anbieter, Modell; lokal `provider_used` – nie
Dateiinhalt, Chattext oder Schlüssel. Das Request-Log schwärzt das Feld `content` jeder Chat-Nachricht zentral.
Lokale Anbieter (`locality=local` **und** Loopback-URL) brauchen nur Schlüssel 1 (`allow_file_content = 1` am
Anbieter); Schlüssel 2 und 3 entfallen, weil nichts den PC verlässt. Die Vorschau „Before you send“ wird trotzdem
immer angezeigt. Ein als `local` konfigurierter Anbieter mit Nicht-Loopback-URL wird überall wie `cloud` behandelt
(`effective_locality = cloud`, D-146). Jeder Dateiblock im KI-Kontext trägt eine Zufallskennung, die für jede
Anfrage neu entsteht; Anfangs- und Endzeile sowie der Daten-Hinweis davor nennen sie, damit eine Datei ihre
Rahmung nicht selbst schließen kann. SSE-Zeilen (64 KiB), gestreamte Antworten (4 MiB) und `/v1/models`-Antworten
(1 MiB) sind begrenzt und enden bei Überschreitung mit einem Fehler statt unbegrenztem Speicher.

## 9. Wiederherstellungsstrategie (Undo ist kein Backup)

| Ebene | Schützt vor | Grenzen |
|---|---|---|
| 1 Operationsprotokoll + Undo | Fehlbedienung bei Umbenennen/Verschieben/Anlegen | wirkt nur auf NEXUS-Operationen |
| 2 Snapshots vor Inhaltsänderung | Überschreiben/Bearbeiten durch NEXUS (Mensch oder Agent) | gleicher Datenträger; 30 Tage / 5 GB; Dateien > 512 MB ohne Snapshot → Änderung braucht ausdrückliche Bestätigung |
| 3 Windows-Papierkorb | Löschen | Papierkorb kann geleert werden; Wechseldatenträger oft ohne |
| 4 DB-Sicherung (täglich, `VACUUM INTO`, 7 Stück) | Verlust von Historie, Tags, Projekten, Rechten | enthält keine Dateien |
| 5 Externes Backup (Windows-Dateiversionsverlauf, externe Platte, Cloud) | Hardwareausfall, Ransomware, alles andere | **nicht Teil von NEXUS** |

NEXUS zeigt in den Einstellungen an, welche Ebenen aktiv sind, und weist darauf hin, dass Ebene 5
nur durch ein echtes Backup abgedeckt wird. Snapshots liegen in `%LOCALAPPDATA%` und sind **kein**
Ersatz dafür.

Wiederherstellungstest (TESTING.md): mindestens einmal pro Release Snapshot → Wiederherstellung,
Papierkorb → Undo, DB-Sicherung → Rückspielen.

## 10. Audit-Logging

Protokolliert wird (DATABASE.md 6.14): jeder Agenten-Werkzeugaufruf (Werkzeug, Parameter ohne Inhalt,
Ergebnis-Code), jede ausgeführte/fehlgeschlagene Operation, jede Ablehnung wegen Rechten, jede
Freigabeentscheidung, jede Änderung an Rechten, Einstellungen, Roots, Anbietern, jede KI-Anfrage.
Nicht protokolliert: Dateiinhalte, Secrets, Prompt-Texte/Chatnachrichten (weder im Log noch im Audit).
Append-only per Trigger, Aufbewahrung 90 Tage. Die Desktop-App exportiert die nach denselben Filtern wie
`audit.list` ausgewählten Ereignisse als JSONL (`audit.export`, nur `user:desktop`): eine Zeile je Ereignis mit
den Feldern aus DATABASE.md 6.14, ohne neue Felder und ohne Dateiinhalte, Chattexte oder Secrets; vorhandene
Dateien werden nie überschrieben (Neu-Anlage per Temp-Datei und Umbenennen ohne Ersetzen, vorhandenes Ziel ergibt
`ALREADY_EXISTS`). Das „Problem melden“-Paket (`diagnostics.report`, nur `user:desktop`) ist ein lokaler Ordner
`nexus-report-<JJJJMMTT-HHMMSS>` (UTC, kein ZIP) mit Version, Windows-Build, nicht geheimen Einstellungen ohne
`user.display_name` und den letzten Logs von `nexusd`. In Log-Pfaden wird das Benutzerprofil durch `%USERPROFILE%`
ersetzt; Datei- und Ordnernamen können in Logs vorkommen, Schlüssel, Dateiinhalte und Chattexte nie. Die App zeigt
vor dem Speichern die Liste der enthaltenen Dateien ohne Ordnerpräfix, und NEXUS versendet nichts. Bricht das
Schreiben nach dem Anlegen des Ordners ab, nennt die Fehlermeldung den unvollständigen Ordner; NEXUS löscht dort
nichts.

## 11. Tauri / WebView

- Keine Plugins mit System-Zugriff im Frontend (`fs`, `shell`, `http`, `process`).
- Capability-Datei erlaubt nur die eigenen Kommandos `nexus_call` und (ab S2-08) `pick_folder` sowie das Event
  `nexus://event`. `tauri-plugin-dialog` läuft nur im Host; das Frontend erhält keine `dialog:*`-Permission [D-131].
- CSP: `default-src 'self'; img-src 'self' data: asset:; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost` (genaue Werte bei S1-06 gegen Tauri-2-Doku prüfen).
- Keine entfernten Inhalte, keine CDN-Schriften (Inter wird lokal gebündelt).
- DevTools nur in Debug-Builds.
- Dateivorschauen: HTML/SVG aus Benutzerdateien **niemals** im App-Kontext rendern (Skriptausführung);
  nur als Text oder in isoliertem `iframe sandbox` ohne Skripte (Sprint 4 Entscheidung).

## 12. Named Pipe

- Name: `\\.\pipe\nexus-v1-<Benutzer-SID>`; ist `NEXUS_DATA_DIR` gesetzt, zusätzlich
  `-<erste 16 Hex-Zeichen von blake3(normalisierter Datenordner)>`. So spricht eine Test-App nie mit dem
  echten Dienst. Zwei Datenordner ergeben zwei getrennte Pipes.
- Security Descriptor: geschützte DACL mit genau einem Eintrag für die aktuelle Benutzer-SID (Vollzugriff,
  `GA`); kein Eintrag für `Everyone`, Administratoren oder andere Principals. Jede Pipe-Instanz nutzt
  denselben Descriptor.
- `FILE_FLAG_FIRST_PIPE_INSTANCE` (Schutz vor Pipe-Squatting, SEC-21), `PIPE_REJECT_REMOTE_CLIENTS`.
- Client prüft per `GetNamedPipeServerProcessId` und `QueryFullProcessImageNameW`, dass der Server-Prozess
  genau die erwartete EXE ist (normalisiert, ohne Beachtung der Groß-/Kleinschreibung); kein Schalter über
  Umgebungsvariablen umgeht die Prüfung.
- Rahmung: 4-Byte-Längenpräfix (little endian) + JSON-RPC 2.0, Nachrichtenlimit 16 MiB. Die Länge wird vor
  jeder Speicherreservierung geprüft; Überschreitung schließt die Verbindung.
- Erste Nachricht jeder Verbindung ist `session.hello`; Zeitlimit 5 s. Den Principal bestimmt ausschließlich der
  Server über den vom Host übergebenen Resolver, nie ein Feld eines Requests (SEC-20).
- Events werden je Verbindung nur in einem begrenzten Puffer gehalten; ist er voll, wird das Event verworfen
  (Zähler und Logzeile), statt den Server oder andere Clients zu blockieren.

## 13. Sicherheits-Checkliste für Code-Reviews

- [ ] Neuer Dateizugriff läuft über `ScopedPath`/Handle-Verfahren (4.2)?
- [ ] Keine direkten `std::fs`-Aufrufe außerhalb `nexus-filesystem` (Ausnahmen: D-134, Werkzeuge in `tools/` nach D-136)?
- [ ] Ändernde Methode erzeugt Operation + Items (Write-Ahead) + Audit?
- [ ] Rechteprüfung **vor** jeder Wirkung, auch bei `dry_run`?
- [ ] Keine Secrets/Inhalte in Logs, Fehlern, Audit?
- [ ] Neue `unsafe`-Blöcke mit `// SAFETY:`?
- [ ] Neue Tauri-Capabilities/Plugins? (ablehnen ohne DECISIONS-Eintrag)
- [ ] Tests für Fehlerfälle (Traversal, Junction, Konflikt), nicht nur Erfolgsfall?
