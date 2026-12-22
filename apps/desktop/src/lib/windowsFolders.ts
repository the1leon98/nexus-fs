import { invoke } from "@tauri-apps/api/core";
import type { RootDto, VolumeDto } from "../generated/protocol";

export type PersonalFolderKind =
  "desktop" | "documents" | "downloads" | "pictures" | "music" | "videos";

/** Answer of the host command `windows_folders`. */
export interface WindowsFolders {
  readonly folders: readonly {
    readonly kind: PersonalFolderKind;
    readonly path: string;
  }[];
  readonly system_drive: string | null;
}

/** A folder or drive that can be offered as a storage area. */
export interface FolderSuggestion {
  readonly path: string;
  readonly label: string;
  readonly kind: PersonalFolderKind | "drive";
  /** Set when the folder cannot be added, with the reason for the user. */
  readonly blocked: string | null;
}

const LABELS: Record<PersonalFolderKind, string> = {
  desktop: "Desktop",
  documents: "Documents",
  downloads: "Downloads",
  pictures: "Pictures",
  music: "Music",
  videos: "Videos",
};

/** Asks the desktop host where Windows keeps the personal folders of this user. */
export async function loadWindowsFolders(): Promise<WindowsFolders> {
  if (import.meta.env.VITE_NEXUS_MOCK === "1") {
    const { MOCK_WINDOWS_FOLDERS } = await import("./nexus.mock");
    return MOCK_WINDOWS_FOLDERS;
  }
  return invoke<WindowsFolders>("windows_folders");
}

/** Comparable form of a Windows path; always ends with a separator. */
function pathKey(path: string): string {
  return `${path.replace(/[\\/]+$/, "").toLowerCase()}\\`;
}

function blockedBy(path: string, roots: readonly RootDto[]): string | null {
  const key = pathKey(path);
  for (const root of roots) {
    const other = pathKey(root.path);
    if (key === other) {
      return "Already in NEXUS";
    }
    if (key.startsWith(other)) {
      return `Already part of "${root.display_name}"`;
    }
    if (other.startsWith(key)) {
      return `Contains "${root.display_name}"`;
    }
  }
  return null;
}

/**
 * Personal folders first, then every other drive. The Windows drive itself is left out: NEXUS
 * never manages system folders.
 */
export function folderSuggestions(
  windows: WindowsFolders,
  volumes: readonly VolumeDto[],
  roots: readonly RootDto[],
): FolderSuggestion[] {
  const system =
    windows.system_drive === null ? null : pathKey(windows.system_drive);
  const personal = windows.folders.map((folder) => ({
    path: folder.path,
    label: LABELS[folder.kind],
    kind: folder.kind,
    blocked: blockedBy(folder.path, roots),
  }));
  const drives = volumes.flatMap((volume) => {
    const path = volume.mount_points.find((mount) =>
      /^[a-z]:\\?$/i.test(mount),
    );
    if (path === undefined || pathKey(path) === system) {
      return [];
    }
    const letter = path.slice(0, 2).toUpperCase();
    const name =
      volume.label ?? (volume.is_removable ? "Removable drive" : "Drive");
    return [
      {
        path,
        label: `${name} (${letter})`,
        kind: "drive" as const,
        blocked: blockedBy(path, roots),
      },
    ];
  });
  return [...personal, ...drives];
}
