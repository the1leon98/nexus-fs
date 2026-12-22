---
title: NEXUS FS – UI-Spezifikation
version: 1.0
status: accepted – freigegebenes Design (D-119), verbindliche Vorlage für die Desktop-App
---

# UI-Spezifikation

**Ziel:** Die Desktop-App soll **so genau wie möglich** wie die Entwürfe in [`screens/`](screens/) aussehen.
Dieses Dokument beschreibt Aufbau, Komponenten, Zustände und Verhalten. Exakte Werte (Farben, Radien,
Schriftgrößen, Maße) stehen in [`../../design/tokens.json`](../../design/tokens.json). Die Dateityp-Icons
liegen in [`../../design/icons/filetypes/`](../../design/icons/filetypes/).

**Regel für die Umsetzung:** Keine Hex-Werte in Komponenten. Braucht eine Komponente einen Wert, der nicht
in `tokens.json` steht, wird ein Token ergänzt (mit Kommentar, woher der Wert stammt).

## 1. Bildschirme (Referenz)

| Datei | Inhalt |
|---|---|
| `screens/home.png` | Home: Begrüßung, angeheftete Ordner, zuletzt geöffnet, Aktivitätsübersicht |
| `screens/explorer.png` | Explorer, Listenansicht, Details-Panel, Mehrfachauswahl |
| `screens/explorer-grid.png` | Explorer, Grid-Ansicht |
| `screens/context-menu-file.png` | Rechtsklick-Menü auf Datei |
| `screens/context-menu-folder.png` | Rechtsklick auf Ordnerkarte: Öffnen, An Home anheften, Ordnerfarbe |
| `screens/sidebar-collapsed.png` | Seitenleiste eingeklappt |
| `screens/search.png` | Suche mit Filtern und Trefferliste |
| `screens/ai-workspace.png` | AI Workspace: Chat, Modellwahl, Kontext, „Before you send“ |
| `screens/activity.png` | Activity: offene Freigaben + Verlauf |
| `screens/approve-toast.png` | Nach dem Freigeben: Toast mit Undo |
| `screens/settings.png` | Settings → AI agents mit Ordnerrechten |

## 2. Fenster und Grundlayout

```
┌──────────────────────────────── Titelleiste 40 px (eigene, Windows-Buttons rechts) ──────────────────────┐
├──────┬──────────────────────┬───────────────────────────────────────────────────────────────────────────┤
│ Icon │ Seitenleiste 248 px  │ Toolbar: [Sidebar] ‹ › Breadcrumb …            [Suche … Ctrl K] [Details] │
│ Rail │ Kopf 52 px:          ├──────────────────────────────────────────────────────────┬────────────────┤
│ 56px │ Workspace-Name  [+]  │ Inhaltsbereich (je Ansicht)                              │ Details-Panel  │
│      │ Storage              │                                                          │ ~300 px        │
│      │ Favorites            │                                                          │ (umschaltbar)  │
│      │ Folders (Baum)       │                                                          │                │
│ ⚙ 👤 │ Tags                 ├──────────────────────────────────────────────────────────┴────────────────┤
│      │                      │ Statusleiste: Zähler · Auswahl        ✓ Index · Agenten · ● Freigaben      │
└──────┴──────────────────────┴───────────────────────────────────────────────────────────────────────────┘
```

- **Standardgröße** 1440×900, Mindestgröße 960×600. Unter ~1200 px Breite wird das Details-Panel
  automatisch geschlossen, unter ~1040 px die Seitenleiste eingeklappt.
- **Eigene Titelleiste** (Tauri `decorations: false`, D-126): links App-Logo (Quadrat mit rot leuchtendem Punkt)
  + „NEXUS FS“ in Versalien mit Laufweite; rechts Minimieren, Maximieren, Schließen (je 46×40 px;
  Schließen-Hover `accent.close-hover` mit weißem Symbol). Die freie Fläche ist Ziehbereich
  (`data-tauri-drag-region`), Doppelklick maximiert. Runde Fensterecken nur, wenn nicht maximiert.
- **Hintergründe:** Titelleiste, Icon-Leiste, Statusleiste `bg.chrome`; Seitenleiste `bg.sidebar`;
  Inhalt `bg.window`. Bereichsgrenzen 1 px `border.subtle`.

## 3. Globale Komponenten

### 3.1 Icon-Leiste (Rail)
- Einträge (je 44 px Slot, 40×40 Button, Radius `lg`): Home, Explorer, Search (Tooltip „Search (Ctrl K)“),
  AI Workspace, Activity; unten Settings und Benutzer-Avatar (Initiale, 32 px).
- **Aktiver Eintrag:** heller Hintergrund + **roter Balken links** (3 px, `accent.default`) mit Glow
  (`accent.glow`). Das ist die wichtigste Stelle für Rot.
- **Activity-Icon hat zwei Zustände:** keine offenen Freigaben → Umriss-Icon (Quadrat mit Kurve);
  offene Freigaben → gefülltes rotes Icon. Tooltip nennt die Anzahl.

### 3.2 Seitenleiste
- Kopf (52 px): Name des Workspaces, „+“ (neuer Speicherbereich).
- **Storage:** Das **+** öffnet „Add storage areas“ mit den Windows-Ordnern und Laufwerken zum Anhaken. Entfernen per
  Rechtsklick oder **×** in der Zeile, immer mit Rückfrage; Dateien bleiben liegen (S9-01, S9-02).
- **Storage, Zeile:** Speicherbereiche mit Laufwerks-Icon und rechts freiem Platz bzw. Status
  („212 GB free“, „Offline“). In v0.1 nur lokale Laufwerke und Ordner (siehe 6).
- **Favorites:** frei angeheftete Ordner.
- **Folders:** Baum mit Einrückung, Verbindungslinien, Ordner in ihrer Ordnerfarbe, Zähler rechts in
  kleiner Pill. Aktueller Ordner: neutral hervorgehoben + kurzer roter Balken links.
- **Tags:** Liste der Tags mit Farbpunkt.
- Zeilenhöhe 32 px, Radius `md`, Hover `surface.hover`. Einklappbar (Toolbar-Button oder Strg+B),
  Zustand bleibt gespeichert.

### 3.3 Toolbar
Seitenleiste ein/aus · Zurück (Alt+←) · Vor (Alt+→) · Breadcrumb (Segmente klickbar, letztes Segment
hervorgehoben, Überlauf „…“) · Suchfeld rechts mit `Ctrl` `K`-Tasten · Details-Panel ein/aus.

### 3.4 Statusleiste
Links: „4 folders · 14 files here · 40 in total“, Auswahl „2 selected · 3.0 MB“.
Rechts: grüner Haken „Index up to date · 184,212 files“ (während Indizierung Fortschritt),
„3 agents connected“, roter Punkt „3 awaiting approval“ (klickbar → Activity).

### 3.5 Ordnerkarte (Glass Folder)
Karte `surface.card`, Radius `xl`; darin die Ordnergrafik: hinteres Blatt (`folder.<farbe>.tab`),
herausschauende Papierblätter mit zwei Dateityp-Labels (die zwei häufigsten Typen im Ordner,
z. B. „SVG“/„PNG“), vordere halbtransparente Glasfront (`folder.<farbe>.front`) mit weichem Glanz.
Darunter Name (semibold) und Meta („6 files · 7.4 MB“). Als **CSS-Komponente** umsetzen, kein Bild.
Ordnerfarben: grey, red, blue, green, yellow (Rechtsklick → „Folder color“).

### 3.6 Dateitabelle
Container `surface.panel`, Radius `xl`. Spalten: Checkbox · Name (Typ-Icon + Name, Endung in Typfarbe) ·
Modified · Size · Tags · „…“-Menü. Sortierbare Spaltenköpfe mit Pfeil. Zeilenhöhe 42 px.
Ausgewählte Zeile: `surface.selected` (**neutral**). Ausstehende Agentenänderung: Badge
„● Scribe · needs approval“ (Rot-Tint). Lange Namen werden abgeschnitten (Tooltip).
Virtualisiert ab 200 Zeilen.

### 3.7 Details-Panel
Großes Typ-Icon, Name, Typ + Größe, Hinweis bei Mehrfachauswahl, Buttons „Open“ und „Add to AI context“,
Metadaten (Modified, Modified by, Location, Tags mit „+ Tag“), **Agent access** (welche Agenten was in diesem
Ordner dürfen, „Manage“), Hinweisbox „Agents can only propose changes here. Nothing is written until you approve it.“

### 3.8 Weitere
- **Kontextmenü Datei:** Open (Enter) · Open with… · Add to AI context · Share with agent… · Rename (F2) ·
  Copy (Ctrl C) · Move to… (Ctrl Shift M) · Add tag · Show history · Properties (Alt Enter) · Delete (Del, rot).
- **Kontextmenü Ordnerkarte:** Open · Pin to Home · Folder color (5 Farbpunkte).
- **Toast** unten mittig mit Aktion „Undo“ und `Ctrl Z`-Hinweis.
- **Badges/Chips:** Tag-Chips mit Farbpunkt; Agenten-Badge „Agent“ mit Roboter-Symbol.
- **Avatare:** Initiale in dunklem Quadrat (Benutzer „L“, Agenten „S“, „L“, „C“).
- **Fokus:** nur `:focus-visible`, 2 px `focus-ring`, Offset 2 px. Scrollbars dünn, `border.strong`.
- **Schrift:** Inter lokal gebündelt, Basis 13 px; Seitentitel 22 px semibold.

## 4. Ansichten

### 4.1 Home (`screens/home.png`)
Datum + Begrüßung „Good morning, <Name>“ (Tageszeit-abhängig) · **Pinned** (Ordnerkarten, 4 je Zeile) ·
**Recently opened** (Ordnerkarten mit „Opened 25 min ago“) · **Activity**: Karte „Waiting for approval“ mit Zahl
und Agentennamen + letzte Verlaufseinträge.

### 4.2 Explorer (`screens/explorer.png`, `explorer-grid.png`)
Titel = Ordnername, Untertitel „40 files in total — 14 here, 26 in 4 subfolders · Shared with 3 agents“.
Rechts: Segment „List | Grid“, „New folder“, Primärknopf (rot) „Upload“ (= Dateien in diesen Ordner importieren).
Abschnitt **Folders** (Unterordner als Karten), Abschnitt **Files in this folder** (Tabelle bzw. Grid-Karten mit
großem Typ-Icon), Hinweis „Right-click for actions · Ctrl+click to multi-select“. Details-Panel rechts.

### 4.3 Search (`screens/search.png`)
Großes Suchfeld mit Modus „Name + content | Name | Content“. Linke Filterspalte: Type (Checkboxen mit Zählern),
Modified (Any time/Today/Past 7 days/Past 30 days), Size, Storage. Kopfzeile „10 results across 4 storage areas ·
0.04 s“, „Sorted by relevance“. Treffer: Icon, Name mit hervorgehobenem Suchbegriff, Badge Name/Content,
Pfad, Datum, Größe; bei Inhaltstreffern eine Zeile Kontext mit Hervorhebung.

### 4.4 AI Workspace (`screens/ai-workspace.png`)
Chatverlauf (Benutzer rechts als Blase, Antwort links mit Anbieterzeile „Anthropic Claude · Cloud“).
Antworten können Datei-Chips und einen **Vorschlag** enthalten („Proposed: move 6 assets … Not applied yet —
sent to Activity for your approval“, Button „Review“) – siehe D-125.
Rechte Spalte: **Model** (Liste der Anbieter mit Lokal/Cloud-Badge und Erklärung „Runs on this PC – nothing leaves
the device“ bzw. „Sent to … over an encrypted connection“), **Context** (gewählte Dateien, „+ Add files“, entfernen),
**Before you send** (Dateien, Größe, Anbieter, „Leaves this PC“). Über dem Eingabefeld Hinweiszeile
„3 files · 3,508 KB will be sent to <Anbieter> (Cloud). Nothing else leaves this PC.“; Senden-Button rot.

### 4.5 Activity (`screens/activity.png`, `approve-toast.png`)
Titel + „Undo last (Ctrl Z)“. **Waiting for your approval** (Zähler): Karten je Vorschlag mit Agent
(Avatar, Name, Badge „Agent“, Anbieter · Modell · Zeit), Aktion, Begründung, betroffene Dateien als Chips,
**Preview of change** (Diff in Monospace, rote/grüne Zeilen, Statistik „+2 −2 lines“ / „3 moves“),
Fußzeile „Undoable“ + „Reject“ + „Approve“ (rot). **History**: Filter All/You/Agents, Gruppierung nach Tag,
Einträge mit Zeit, Avatar, Text, Unterzeile („Approved by you · Finance › 2026“), Button „Undo“ (bzw. „Redo“).

### 4.6 Settings (`screens/settings.png`)
Unternavigation: Storage areas · AI agents · AI providers · Security & backup.
**AI agents:** Karten je Agent (Name, Rolle, Anbieter/Modell, Verbindungsstatus) und Tabelle
**Folder permissions for <Agent>** mit Segment je Ordner: **No access | Read | Read + propose changes**
(Abbildung auf Rechte siehe SECURITY.md 3.1). Hinweisbox „Agents never write directly…undoable for 30 days.“

## 5. Tastatur

| Taste | Aktion |
|---|---|
| Ctrl K | Suche fokussieren |
| Alt ← / Alt → | Zurück / Vor |
| Ctrl B | Seitenleiste ein/aus |
| Enter / Doppelklick | Öffnen |
| F2 | Umbenennen |
| Del | In den Papierkorb (mit Bestätigung) |
| Ctrl C / Ctrl Shift M | Kopieren / Verschieben nach… |
| Ctrl Z | Letzte Aktion rückgängig |
| Alt Enter | Eigenschaften |
| Ctrl Klick / Shift Klick | Mehrfachauswahl / Bereich |
| Pfeiltasten | Navigation in Tabelle und Baum |

## 6. Abweichungen und Einschränkungen in v0.1

Das Design zeigt die Produktvision. Folgendes wird in v0.1 **anders oder später** umgesetzt – die UI bleibt
optisch gleich, zeigt aber nur, was wirklich funktioniert:

| Im Design | v0.1 |
|---|---|
| Speicherbereiche „Studio NAS (Network)“, „Cloud Vault (Synced)“ | Nur lokale Laufwerke/Ordner (O-06). Netz/Cloud später. |
| Agent bearbeitet `.docx` mit Text-Diff | Agenten-Bearbeitung nur für Textdateien; Office-Dateien nur lesen/verschieben/taggen |
| „Saved version 4.3“ im Verlauf | Keine Versionsnummern; stattdessen „Undoable“ über Snapshots (30 Tage) |
| Agenten mit Anbieter/Modell („Local · Llama 3.1 8B“) | Angezeigt aus den Angaben des Clients beim Verbinden (nicht überprüfbar, nur Anzeige) |
| „Share with agent…“ | Öffnet die Rechteverwaltung des Ordners (kein eigenes Freigabesystem) |
| „Upload“ | Importiert Dateien per Windows-Dateidialog in den Ordner (Kopie) |
| Live-Daten in Home/Explorer | Sprint 1: statische Demodaten; echte Daten ab Sprint 2–5 |

## 7. Zuordnung zu den Sprints

| Bereich | Sprint |
|---|---|
| Fenster, Titelleiste, Rail, Seitenleiste, Toolbar, Statusleiste, Tokens, alle Ansichten als statische Hüllen mit Demodaten | S1 |
| Speicherbereiche, Explorer-Liste mit echten Ordnern, Breadcrumb | S2 |
| Index-Status in der Statusleiste, Live-Aktualisierung | S3 |
| Suche, Grid, Tags, Details-Panel, Ordnerfarben, Pinned/Recent, Kontextmenüs | S4 |
| Aktionen (Rename, Move, Delete, New folder, Upload), Toast + Undo, Activity-Verlauf | S5 |
| Freigabe-Karten, Agentenrechte in Settings, Activity-Icon-Zustände | S6 |
| AI Workspace | S7 |
