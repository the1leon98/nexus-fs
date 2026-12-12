import type { OperationDetailDto } from "../generated/protocol";
import { nexusCall } from "./nexus";
import { formatModified } from "./fileRows";

/**
 * True when the operation created or copied a folder.
 *
 * Undoing such an operation moves the whole folder and everything inside it to the recycle bin, so
 * the caller has to warn first (S5-06 review, finding 1). The stored paths of an operation are
 * absolute; `files.get_metadata` accepts that form through `PathRef.path`.
 */
export async function operationTouchesFolder(
  detail: OperationDetailDto,
): Promise<boolean> {
  if (detail.kind === "create_dir") {
    return true;
  }
  for (const item of detail.items) {
    if (item.action !== "mkdir" && item.action !== "copy") {
      continue;
    }
    if (item.dst_path === null || item.dst_path === undefined) {
      continue;
    }
    try {
      const metadata = await nexusCall({
        method: "files.get_metadata",
        params: {
          target: { path: item.dst_path },
          include_hash: false,
        },
      });
      if (metadata.entry.kind === "folder") {
        return true;
      }
    } catch {
      // A path that is gone cannot be a folder that undo would remove.
    }
  }
  return false;
}

/** One line for the time of an operation in Activity and Home. */
export function operationTimeLabel(createdAt: number, now = new Date()): string {
  return formatModified(createdAt, now);
}

/** Just the clock time, used inside a day group in Activity. */
export function operationClockLabel(createdAt: number): string {
  return new Intl.DateTimeFormat("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date(createdAt));
}
