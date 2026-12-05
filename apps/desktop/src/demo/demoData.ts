/**
 * Static demo data for the Sprint 1 application shell.
 *
 * The values mirror the approved design (docs/ui/UI_SPEC.md) and the interactive prototype.
 * They are presentation-only placeholders: real storage areas, folders and counters arrive with
 * the file engine. Names and sizes are invented for demonstration purposes.
 */

/** User-selectable folder colors from `design/tokens.json` (`color.folder.*`). */
export type FolderColor = "grey" | "red" | "blue" | "green" | "yellow";

/** Color keys available for tags (`color.tag.*`). */
export type TagColor = "blue" | "green" | "yellow" | "purple" | "gray" | "red";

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

/** Name shown in the sidebar header. */
export const demoWorkspaceName = "Halden Studio";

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

/** Counters and connection state shown in the status bar. */
export const demoStatus = {
  folders: 4,
  filesHere: 14,
  filesTotal: 40,
  selection: "2 selected · 3.0 MB",
  index: "184,212 files",
  agentsConnected: 3,
  pendingApprovals: 3,
} as const;
