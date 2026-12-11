/**
 * Static demo data for the Sprint 1 application shell and the static views.
 *
 * The values mirror the approved design (docs/ui/UI_SPEC.md) and the interactive prototype.
 * They are presentation-only placeholders: real storage areas, folders, files and counters
 * arrive with the file engine. Names and sizes are invented for demonstration purposes.
 */

/** User-selectable folder colors from `design/tokens.json` (`color.folder.*`). */
export type FolderColor = "grey" | "red" | "blue" | "green" | "yellow";

/** Color keys available for tags (`color.tag.*`). */
export type TagColor = "blue" | "green" | "yellow" | "purple" | "gray" | "red";

/** Visual file-type families from `design/tokens.json` (`color.filetype.*`). */
export type FileKind =
  | "document"
  | "pdf"
  | "image"
  | "code"
  | "spreadsheet"
  | "archive"
  | "audio"
  | "video"
  | "system";

export interface StorageArea {
  readonly id: string;
  readonly name: string;
  readonly detail: string;
  readonly kind: "drive" | "network" | "cloud";
  readonly current: boolean;
}

export interface FolderTreeNode {
  readonly id: string;
  readonly name: string;
  readonly count: number;
  /** Nesting level, 0 for a top-level folder. */
  readonly depth: number;
  readonly color: FolderColor;
  readonly expanded: boolean;
  readonly current: boolean;
  /** Whether the node has children (controls the chevron). */
  readonly branch: boolean;
}

export interface TagItem {
  readonly id: string;
  readonly name: string;
  readonly color: TagColor;
  readonly count: number;
}

export interface BreadcrumbItem {
  readonly label: string;
  readonly current: boolean;
}

/** A folder card as shown on Home and in the Explorer (UI_SPEC.md 3.5). */
export interface FolderCardData {
  readonly id: string;
  readonly name: string;
  /** Meta line, e.g. "40 files · Projects (D:)" or "Opened 25 min ago". */
  readonly meta: string;
  readonly color: FolderColor;
  /** The two most common file-type labels on the paper sheets. */
  readonly labels: readonly [string, string];
}

/** A tag attached to a file row. */
export interface FileTag {
  readonly id?: string;
  readonly name: string;
  readonly color: TagColor;
  /** Stored `#rrggbb` colour from the core, used instead of the token fallback. */
  readonly hex?: string | null;
}

/** One file row. Sizes and timestamps keep numeric sort keys alongside the display labels. */
export interface FileEntry {
  readonly id: string;
  readonly name: string;
  readonly kind: FileKind;
  /** File-type icon key without the `file-icon-` prefix, e.g. `docx`. */
  readonly icon: string;
  readonly modifiedIso: string;
  readonly modifiedLabel: string;
  readonly sizeBytes: number;
  readonly sizeLabel: string;
  readonly tags: readonly FileTag[];
  /** Agent whose pending change affects this file, if any. */
  readonly approvalAgent?: string;
}

/** A diff line in an approval preview. */
export interface DiffLine {
  readonly kind: "context" | "remove" | "add";
  readonly text: string;
}

export interface ApprovalFile {
  readonly name: string;
  readonly icon: string;
}

/** One pending agent proposal in the Activity view (UI_SPEC.md 4.5). */
export interface ApprovalData {
  readonly id: string;
  readonly agent: string;
  readonly initial: string;
  readonly provider: string;
  readonly model: string;
  readonly time: string;
  readonly title: string;
  readonly description: string;
  readonly files: readonly ApprovalFile[];
  readonly diffTitle: string;
  readonly stats: string;
  readonly lines: readonly DiffLine[];
}

/** One entry in the Activity history. */
export interface HistoryEntry {
  readonly id: string;
  readonly time: string;
  readonly initial: string;
  readonly actor: "you" | "agents";
  readonly text: string;
  readonly subtitle: string;
}

/** Folder-level agent access shown in the details panel (UI_SPEC.md 3.7). */
export interface AgentAccess {
  readonly initial: string;
  readonly name: string;
  readonly scope: string;
}

/** Name shown in the sidebar header. */
export const demoWorkspaceName = "Halden Studio";

/** Display name used by the Home greeting (D-128 `user.display_name`). */
export const demoUserName = "Leon";

/** Storage areas in the sidebar (static demo values). */
export const demoStorageAreas: readonly StorageArea[] = [
  { id: "c", name: "Local Disk (C:)", detail: "212 GB free", kind: "drive", current: false },
  { id: "d", name: "Projects (D:)", detail: "388 GB free", kind: "drive", current: true },
  { id: "nas", name: "Studio NAS", detail: "Network", kind: "network", current: false },
  { id: "cloud", name: "Cloud Vault", detail: "Synced", kind: "cloud", current: false },
];

/** Pinned folders in the sidebar. */
export const demoFavorites: readonly string[] = [
  "Desktop",
  "Downloads",
  "Documents",
  "Brand Refresh 2026",
];

/** Folder tree shown in the sidebar. */
export const demoFolderTree: readonly FolderTreeNode[] = [
  { id: "clients", name: "Clients", count: 80, depth: 0, color: "grey", expanded: true, current: false, branch: true },
  { id: "halden", name: "Halden Studio", count: 63, depth: 1, color: "grey", expanded: true, current: false, branch: true },
  { id: "brand", name: "Brand Refresh 2026", count: 40, depth: 2, color: "grey", expanded: true, current: true, branch: true },
  { id: "logos", name: "Logos", count: 6, depth: 3, color: "red", expanded: false, current: false, branch: false },
  { id: "photography", name: "Photography", count: 8, depth: 3, color: "blue", expanded: false, current: false, branch: false },
  { id: "print", name: "Print", count: 5, depth: 3, color: "yellow", expanded: false, current: false, branch: false },
  { id: "web", name: "Web", count: 7, depth: 3, color: "green", expanded: false, current: false, branch: false },
  { id: "archive", name: "Archive 2025", count: 23, depth: 1, color: "grey", expanded: false, current: false, branch: true },
  { id: "nordlicht", name: "Nordlicht Bakery", count: 17, depth: 1, color: "yellow", expanded: false, current: false, branch: true },
  { id: "internal", name: "Internal", count: 64, depth: 0, color: "grey", expanded: false, current: false, branch: true },
  { id: "templates", name: "Templates", count: 22, depth: 0, color: "red", expanded: false, current: false, branch: true },
];

/** Tags shown at the bottom of the sidebar. */
export const demoTags: readonly TagItem[] = [
  { id: "client", name: "Client", color: "blue", count: 12 },
  { id: "review", name: "Review", color: "yellow", count: 8 },
  { id: "final", name: "Final", color: "green", count: 5 },
  { id: "finance", name: "Finance", color: "purple", count: 4 },
  { id: "draft", name: "Draft", color: "gray", count: 6 },
];

/** Breadcrumb of the demo folder shown in the content area. */
export const demoBreadcrumb: readonly BreadcrumbItem[] = [
  { label: "Projects (D:)", current: false },
  { label: "Clients", current: false },
  { label: "Halden Studio", current: false },
  { label: "Brand Refresh 2026", current: true },
];

/** Title and meta line of the demo folder. */
export const demoFolder = {
  name: "Brand Refresh 2026",
  meta: "40 files in total — 14 here, 26 in 4 subfolders · Shared with 3 agents",
} as const;

/**
 * Static connection facts for the status bar. Folder, file, selection and approval counts are
 * derived live from the demo workspace state; only `filesTotal` stays illustrative because the
 * 26 files inside the subfolders are not modelled yet.
 */
export const demoStatus = {
  filesTotal: 40,
  index: "184,212 files",
  agentsConnected: 3,
} as const;

/** Pinned folders on Home (UI_SPEC.md 4.1). */
export const demoPinnedFolders: readonly FolderCardData[] = [
  { id: "pinned-brand", name: "Brand Refresh 2026", meta: "40 files · Projects (D:)", color: "blue", labels: ["DOC", "PDF"] },
  { id: "pinned-finance", name: "Finance 2026", meta: "138 items · Projects (D:)", color: "green", labels: ["PDF", "XLS"] },
  { id: "pinned-nordlicht", name: "Nordlicht Bakery", meta: "17 items · Studio NAS", color: "yellow", labels: ["JPG", "PDF"] },
  { id: "pinned-templates", name: "Templates", meta: "22 items · Cloud Vault", color: "red", labels: ["DOC", "PPT"] },
];

/** Recently opened folders on Home (UI_SPEC.md 4.1). */
export const demoRecentFolders: readonly FolderCardData[] = [
  { id: "recent-photography", name: "Photography", meta: "Opened 25 min ago", color: "blue", labels: ["JPG", "RAW"] },
  { id: "recent-print", name: "Print", meta: "Opened 1 h ago", color: "yellow", labels: ["PDF", "AI"] },
  { id: "recent-downloads", name: "Downloads", meta: "Opened 3 h ago", color: "grey", labels: ["PDF", "ZIP"] },
  { id: "recent-archive", name: "Archive 2025", meta: "Opened yesterday", color: "grey", labels: ["DOC", "JPG"] },
];

/** Subfolders of the demo folder in the Explorer (UI_SPEC.md 4.2). */
export const demoSubfolders: readonly FolderCardData[] = [
  { id: "sub-logos", name: "Logos", meta: "6 files · 7.4 MB", color: "red", labels: ["SVG", "PNG"] },
  { id: "sub-photography", name: "Photography", meta: "8 files · 43.9 MB", color: "blue", labels: ["JPG", "PDF"] },
  { id: "sub-print", name: "Print", meta: "5 files · 38.4 MB", color: "yellow", labels: ["PDF", "DOC"] },
  { id: "sub-web", name: "Web", meta: "7 files · 2.6 MB", color: "green", labels: ["HTML", "JS"] },
];

const tagClient: FileTag = { name: "Client", color: "blue" };
const tagReview: FileTag = { name: "Review", color: "yellow" };
const tagFinal: FileTag = { name: "Final", color: "green" };
const tagFinance: FileTag = { name: "Finance", color: "purple" };
const tagDraft: FileTag = { name: "Draft", color: "gray" };

/** The 14 files of the demo folder (UI_SPEC.md 3.6, 4.2). */
export const demoFiles: readonly FileEntry[] = [
  {
    id: "file-brand-guidelines",
    name: "Brand Guidelines v4.docx",
    kind: "document",
    icon: "docx",
    modifiedIso: "2026-12-04T09:42:00",
    modifiedLabel: "Today, 09:42",
    sizeBytes: 2_516_582,
    sizeLabel: "2.4 MB",
    tags: [tagClient, tagFinal],
  },
  {
    id: "file-copy-deck",
    name: "Copy Deck Website.docx",
    kind: "document",
    icon: "docx",
    modifiedIso: "2026-12-04T09:18:00",
    modifiedLabel: "Today, 09:18",
    sizeBytes: 655_360,
    sizeLabel: "640 KB",
    tags: [tagReview],
    approvalAgent: "Scribe",
  },
  {
    id: "file-campaign-brief",
    name: "Campaign Brief Q1.pdf",
    kind: "pdf",
    icon: "pdf",
    modifiedIso: "2026-12-04T08:05:00",
    modifiedLabel: "Today, 08:05",
    sizeBytes: 1_153_434,
    sizeLabel: "1.1 MB",
    tags: [tagClient],
  },
  {
    id: "file-moodboard-01",
    name: "Moodboard_Coast_01.jpg",
    kind: "image",
    icon: "jpg",
    modifiedIso: "2026-12-03T17:30:00",
    modifiedLabel: "Yesterday, 17:30",
    sizeBytes: 7_130_317,
    sizeLabel: "6.8 MB",
    tags: [],
    approvalAgent: "Curator",
  },
  {
    id: "file-moodboard-02",
    name: "Moodboard_Coast_02.jpg",
    kind: "image",
    icon: "jpg",
    modifiedIso: "2026-12-03T17:30:00",
    modifiedLabel: "Yesterday, 17:30",
    sizeBytes: 6_186_598,
    sizeLabel: "5.9 MB",
    tags: [],
    approvalAgent: "Curator",
  },
  {
    id: "file-color-tokens",
    name: "color-tokens.json",
    kind: "code",
    icon: "json",
    modifiedIso: "2026-12-03T14:12:00",
    modifiedLabel: "Yesterday, 14:12",
    sizeBytes: 12_288,
    sizeLabel: "12 KB",
    tags: [tagDraft],
  },
  {
    id: "file-invoice-hs",
    name: "Invoice_HS-2026-014.pdf",
    kind: "pdf",
    icon: "pdf",
    modifiedIso: "2026-12-03T11:02:00",
    modifiedLabel: "Yesterday, 11:02",
    sizeBytes: 225_280,
    sizeLabel: "220 KB",
    tags: [tagFinance],
  },
  {
    id: "file-meeting-notes",
    name: "Meeting Notes 2026-11-28.md",
    kind: "document",
    icon: "md",
    modifiedIso: "2026-11-28T10:00:00",
    modifiedLabel: "28 Nov 2026",
    sizeBytes: 8_192,
    sizeLabel: "8 KB",
    tags: [],
  },
  {
    id: "file-build-palette",
    name: "build-palette.py",
    kind: "code",
    icon: "py",
    modifiedIso: "2026-11-27T16:20:00",
    modifiedLabel: "27 Nov 2026",
    sizeBytes: 4_096,
    sizeLabel: "4 KB",
    tags: [tagDraft],
  },
  {
    id: "file-budget",
    name: "Budget Overview.xlsx",
    kind: "spreadsheet",
    icon: "xlsx",
    modifiedIso: "2026-11-26T09:30:00",
    modifiedLabel: "26 Nov 2026",
    sizeBytes: 98_304,
    sizeLabel: "96 KB",
    tags: [tagFinance],
  },
  {
    id: "file-hero-desktop",
    name: "Hero_Desktop_4k.png",
    kind: "image",
    icon: "png",
    modifiedIso: "2026-11-25T13:45:00",
    modifiedLabel: "25 Nov 2026",
    sizeBytes: 19_084_083,
    sizeLabel: "18.2 MB",
    tags: [tagFinal],
  },
  {
    id: "file-logo-mark",
    name: "Logo_Mark_Black.svg",
    kind: "image",
    icon: "svg",
    modifiedIso: "2026-11-24T11:10:00",
    modifiedLabel: "24 Nov 2026",
    sizeBytes: 24_576,
    sizeLabel: "24 KB",
    tags: [tagClient],
  },
  {
    id: "file-press-kit",
    name: "Press Kit 2026.zip",
    kind: "archive",
    icon: "zip",
    modifiedIso: "2026-11-22T15:00:00",
    modifiedLabel: "22 Nov 2026",
    sizeBytes: 138_412_032,
    sizeLabel: "132 MB",
    tags: [],
  },
  {
    id: "file-brand-book",
    name: "Brand Book.pdf",
    kind: "pdf",
    icon: "pdf",
    modifiedIso: "2026-11-20T10:25:00",
    modifiedLabel: "20 Nov 2026",
    sizeBytes: 50_960_794,
    sizeLabel: "48.6 MB",
    tags: [tagFinal],
  },
];

/** Folder-level agent access shown in the details panel (UI_SPEC.md 3.7, D-127). */
export const demoAgentAccess: readonly AgentAccess[] = [
  { initial: "S", name: "Scribe", scope: "Read · propose edits" },
  { initial: "C", name: "Curator", scope: "Read · propose tags" },
  { initial: "L", name: "Ledger", scope: "No access" },
];

/** Pending agent proposals shown in the Activity view (UI_SPEC.md 4.5). */
export const demoApprovals: readonly ApprovalData[] = [
  {
    id: "approval-scribe",
    agent: "Scribe",
    initial: "S",
    provider: "Cloud",
    model: "Anthropic",
    time: "4 min ago",
    title: "Edit file content",
    description: "Tightened the hero copy and fixed 3 spelling errors.",
    files: [{ name: "Copy Deck Website.docx", icon: "docx" }],
    diffTitle: "Preview of change",
    stats: "+2 −2 lines",
    lines: [
      { kind: "context", text: "## Hero" },
      { kind: "remove", text: "Brands that speak quietly, but carry f…" },
      { kind: "add", text: "Brands that speak quietly — and carry f…" },
      { kind: "remove", text: "We help companies find their voice." },
      { kind: "add", text: "We help companies find their voice." },
    ],
  },
  {
    id: "approval-ledger",
    agent: "Ledger",
    initial: "L",
    provider: "Local",
    model: "Llama 3.1 8B",
    time: "12 min ago",
    title: "Rename and move 3 files",
    description: "Files scanned invoices from Downloads into Finance › 2026.",
    files: [
      { name: "scan_0042.pdf", icon: "pdf" },
      { name: "scan_0043.pdf", icon: "pdf" },
      { name: "scan_0044.pdf", icon: "pdf" },
    ],
    diffTitle: "Preview of change",
    stats: "3 moves",
    lines: [
      { kind: "remove", text: "Downloads\\scan_0042.pdf" },
      { kind: "add", text: "Finance\\2026\\Invoice_HS-2026-015.pdf" },
      { kind: "remove", text: "Downloads\\scan_0043.pdf" },
      { kind: "add", text: "Finance\\2026\\Invoice_NB-2026-007.pdf" },
      { kind: "remove", text: "Downloads\\scan_0044.pdf" },
      { kind: "add", text: "Finance\\2026\\Receipt_2026-11-30.pdf" },
    ],
  },
  {
    id: "approval-curator",
    agent: "Curator",
    initial: "C",
    provider: "Local",
    model: "Qwen2.5-VL 7B",
    time: "38 min ago",
    title: "Add tags to 2 files",
    description: "Detected coastal photography and suggests two tags.",
    files: [
      { name: "Moodboard_Coast_01.jpg", icon: "jpg" },
      { name: "Moodboard_Coast_02.jpg", icon: "jpg" },
    ],
    diffTitle: "Preview of change",
    stats: "2 files · 4 tags",
    lines: [
      { kind: "context", text: "Moodboard_Coast_01.jpg" },
      { kind: "add", text: "+ tags: Photography, Coast" },
      { kind: "context", text: "Moodboard_Coast_02.jpg" },
      { kind: "add", text: "+ tags: Photography, Coast" },
    ],
  },
];

/** History entries for Activity and the Home activity panel (UI_SPEC.md 4.1, 4.5). */
export const demoHistory: readonly HistoryEntry[] = [
  {
    id: "history-edit",
    time: "09:42",
    initial: "L",
    actor: "you",
    text: "You edited Brand Guidelines v4.docx",
    subtitle: "Saved version 4.3 · Brand Refresh 2026",
  },
  {
    id: "history-rename",
    time: "09:31",
    initial: "L",
    actor: "you",
    text: "Ledger renamed scan_0041.pdf → Invoice_HS-2026-014.pdf",
    subtitle: "Approved by you · Finance › 2026",
  },
  {
    id: "history-move",
    time: "09:05",
    initial: "L",
    actor: "you",
    text: "You moved 3 files to Archive 2025",
    subtitle: "Archive 2025",
  },
  {
    id: "history-scribe",
    time: "08:58",
    initial: "S",
    actor: "agents",
    text: "Scribe edited Copy Deck Website.docx",
    subtitle: "Approved by you · snapshot kept for 30 days",
  },
];
