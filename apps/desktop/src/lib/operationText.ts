import type { OperationKindDto, OperationStatusDto } from "../generated/protocol";
import { describeError } from "./errors";
import { NexusCallError } from "./nexus";

/** A sentence for every `UNDO_NOT_POSSIBLE` reason of the core (S5-06). */
export function undoReasonText(reason: unknown): string {
  switch (reason) {
    case "changed_since":
      return "The entry changed after that operation. NEXUS will not overwrite your newer change.";
    case "target_exists":
      return "The original name is taken again. Rename or remove that entry first.";
    case "snapshot_missing":
      return "The saved copy of the earlier content is no longer available.";
    case "already_undone":
      return "This operation was already undone.";
    case "restore_from_recycle_bin":
      return "Deleted files can only be restored from the Windows recycle bin.";
    default:
      return "This operation cannot be undone in its current state.";
  }
}

/** A readable sentence for a failed step of an operation, including recovery results. */
export function itemErrorText(code: string | null | undefined): string | null {
  switch (code) {
    case null:
    case undefined:
    case "":
      return null;
    case "RECOVERY_UNCLEAR":
      return "NEXUS could not tell whether this step ran. Please check the file yourself.";
    case "RECOVERY_NOT_EXECUTED":
      return "This step did not run. Please check the file yourself.";
    case "LOCKED":
    case "BUSY":
      return "A file is open in another program. Close it and try again.";
    case "CONFLICT":
      return "The file changed since NEXUS read it. Reload the folder and try again.";
    case "ALREADY_EXISTS":
      return "An entry with this name already exists.";
    case "PERMISSION_DENIED":
      return "Only the user may change files in NEXUS.";
    case "NOT_FOUND":
      return "The entry no longer exists.";
    case "TOO_LARGE":
      return "The operation touches too many entries or a file that is too large.";
    case "SENSITIVE_FILE":
      return "The protection list does not allow changing this file.";
    case "UNDO_NOT_POSSIBLE":
      return "This operation cannot be undone.";
    default:
      return `The step failed (${code}).`;
  }
}

/**
 * A readable sentence for anything a changing `files.*` or `ops.*` call throws.
 *
 * The messages name the next step a person can take instead of repeating a code (UI_SPEC.md 4.2,
 * task S5-10). Codes that the protocol already describes are mapped here; everything else falls
 * back to the message of the core.
 */
export function describeOperationError(error: unknown): string {
  if (error instanceof NexusCallError) {
    switch (error.code) {
      case "LOCKED":
        return "The file is open in another program. Close it and try again.";
      case "CONFLICT":
        return "The file changed since NEXUS read it. Reload the folder and try again.";
      case "ALREADY_EXISTS":
        return "An entry with this name already exists.";
      case "NOT_SUPPORTED":
        return notSupportedText(error.details?.["reason"]);
      case "UNDO_NOT_POSSIBLE":
        return undoReasonText(error.details?.["reason"]);
      case "TOO_LARGE":
        return "This operation touches more than 1000 entries or a file larger than the limit.";
      case "PERMISSION_DENIED":
        return "Only the user may change files in NEXUS.";
      case "NOT_FOUND":
        return "The entry no longer exists. Reload the folder and try again.";
      case "ROOT_OFFLINE":
        return "The storage area is not available right now. Reconnect the drive and try again.";
      case "IO_ERROR":
        return "Windows could not complete the change. Check the file and try again.";
      case "SENSITIVE_FILE":
        return "The protection list does not allow changing this file.";
      default:
        break;
    }
  }
  return describeError(error);
}

function notSupportedText(reason: unknown): string {
  switch (reason) {
    case "no_recycle_bin":
      return "This drive has no recycle bin, and NEXUS never deletes files permanently. Please delete the file in the Windows Explorer instead.";
    case "confirm_no_snapshot":
      return "The file is larger than the snapshot limit, so NEXUS cannot keep a safety copy.";
    case "cross_volume":
      return "The entry cannot be moved to another drive. Copy it instead.";
    case "disk_full":
      return "The drive is full. Free some space and try again.";
    default:
      return "NEXUS does not support this change here.";
  }
}

/** Short label of what an operation did (API.md 5). */
export function operationKindLabel(kind: OperationKindDto): string {
  switch (kind) {
    case "create_file":
      return "Create file";
    case "create_dir":
      return "Create folder";
    case "edit":
    case "write":
      return "Edit";
    case "rename":
      return "Rename";
    case "move":
      return "Move";
    case "copy":
      return "Copy";
    case "delete":
      return "Delete";
    case "undo":
      return "Undo";
    default:
      return "Change";
  }
}

/** Short label of an operation status (API.md 5). */
export function operationStatusLabel(status: OperationStatusDto): string {
  switch (status) {
    case "succeeded":
      return "Done";
    case "failed":
      return "Failed";
    case "partially_failed":
      return "Partly done";
    case "undone":
      return "Undone";
    case "running":
      return "Running";
    case "previewed":
      return "Preview";
    case "pending_approval":
      return "Waiting for approval";
    case "approved":
      return "Approved";
    case "rejected":
      return "Rejected";
    case "expired":
      return "Expired";
    default:
      return "Change";
  }
}

/** One sentence about the outcome of an operation for the list in Activity and Home. */
export function operationOutcomeText(status: OperationStatusDto, errorCode?: string | null): string | null {
  if (status === "failed" || status === "partially_failed") {
    return itemErrorText(errorCode) ?? null;
  }
  return null;
}

/** Whether an operation of the history may still be undone. */
export function isUndoable(summary: {
  readonly status: OperationStatusDto;
  readonly kind: OperationKindDto;
  readonly undone_by?: string | null;
}): boolean {
  return (
    summary.status === "succeeded" &&
    summary.kind !== "undo" &&
    summary.kind !== "delete" &&
    (summary.undone_by === null || summary.undone_by === undefined)
  );
}
