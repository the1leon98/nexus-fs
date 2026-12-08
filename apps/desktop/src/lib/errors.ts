import { NexusCallError } from "./nexus";

/** A readable sentence for anything thrown by the core or the host. */
export function describeError(error: unknown): string {
  if (error instanceof Error && error.message.length > 0) {
    return error.message;
  }
  return "Something went wrong.";
}

/** Turns `roots.add` details.reason into a sentence a user can act on. */
export function describeRootAddError(error: unknown): string {
  if (error instanceof NexusCallError && error.code === "INVALID_ARGUMENT") {
    switch (error.details?.["reason"]) {
      case "already_added":
        return "This folder is already a storage area.";
      case "overlaps_root":
        return "This folder overlaps an existing storage area.";
      case "system_folder":
        return "Windows system folders cannot be storage areas.";
      case "nexus_data":
        return "The NEXUS data folder cannot be a storage area.";
      default:
        break;
    }
  }
  return describeError(error);
}
