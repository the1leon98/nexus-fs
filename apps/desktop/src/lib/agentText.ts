import type {
  ApprovalDto,
  AuditEventTypeDto,
  GrantDto,
  PermissionDto,
} from "../generated/protocol";
import { describeError } from "./errors";
import { NexusCallError } from "./nexus";

/** Desktop access level of one agent on one storage root (D-127, SECURITY.md 3.1). */
export type AccessLevel = "no_access" | "read" | "propose";

/** The three levels shown in the settings table; Delete is never offered to agents (D-107). */
export const ACCESS_LEVELS: readonly {
  readonly id: AccessLevel;
  readonly label: string;
}[] = [
  { id: "no_access", label: "No access" },
  { id: "read", label: "Read" },
  { id: "propose", label: "Read + propose changes" },
];

/** The five grantable permissions; `filesystem.delete` is never written by the UI. */
export const GRANTABLE_PERMISSIONS: readonly PermissionDto[] = [
  "filesystem.read",
  "filesystem.search",
  "filesystem.create",
  "filesystem.modify",
  "filesystem.move",
];

/** Translate a profile or grant error of the core into a readable sentence. */
export function describeAgentError(error: unknown): string {
  if (error instanceof NexusCallError) {
    const reason = error.details?.["reason"];
    switch (error.code) {
      case "INVALID_ARGUMENT":
        switch (reason) {
          case "invalid_profile_id":
            return "The identifier must have 2 to 40 characters: lowercase letters, digits and hyphens.";
          case "invalid_display_name":
            return "Enter a name with 1 to 100 characters.";
          case "duplicate_profile":
            return "An agent with this identifier already exists.";
          case "invalid_rate_limit":
            return "The rate limit must be between 1 and 1,000,000 calls per minute.";
          case "invalid_max_read_bytes":
            return "The read limit must be between 4 bytes and 64 MiB.";
          case "delete_not_grantable":
            return "Agents can never be allowed to delete files.";
          default:
            break;
        }
        break;
      case "PERMISSION_DENIED":
        return "Only the desktop app can manage agents and permissions.";
      case "NOT_FOUND":
        return reason === "unknown_profile"
          ? "This agent no longer exists. Reload the list."
          : "The entry no longer exists. Reload and try again.";
      case "RATE_LIMITED": {
        const retryAfter = error.details?.["retry_after_ms"];
        const seconds =
          typeof retryAfter === "number"
            ? Math.max(1, Math.ceil(retryAfter / 1000))
            : null;
        return seconds === null
          ? "Too many requests from this agent. Try again in a minute."
          : `Too many requests from this agent. Try again in ${seconds} s.`;
      }
      case "APPROVAL_EXPIRED":
        return "This approval has expired. The agent has to ask again.";
      case "APPROVAL_REJECTED":
        return "This approval was rejected.";
      case "CONFLICT":
        return reason === "already_decided"
          ? "This approval was already decided."
          : `This change conflicts with a newer state (${error.code}).`;
      default:
        break;
    }
    return `${describeError(error)} (${error.code})`;
  }
  return describeError(error);
}

/** Maps the grants of one profile on one root to the three UI levels (D-127). */
export function accessLevelOf(
  grants: readonly GrantDto[],
  profileId: string,
  rootId: string,
): AccessLevel {
  const mine = grants.filter(
    (grant) => grant.profile_id === profileId && grant.root_id === rootId,
  );
  if (
    mine.some(
      (grant) =>
        grant.permission === "filesystem.create" ||
        grant.permission === "filesystem.modify" ||
        grant.permission === "filesystem.move",
    )
  ) {
    return "propose";
  }
  if (
    mine.some(
      (grant) =>
        grant.permission === "filesystem.read" ||
        grant.permission === "filesystem.search",
    )
  ) {
    return "read";
  }
  return "no_access";
}

/** The grant modes that correspond to one UI level (SECURITY.md 3.1). */
export function desiredGrants(level: AccessLevel): Readonly<
  Record<PermissionDto, "allow" | "approval_required" | null>
> {
  return {
    "filesystem.read": level === "no_access" ? null : "allow",
    "filesystem.search": level === "no_access" ? null : "allow",
    "filesystem.create": level === "propose" ? "approval_required" : null,
    "filesystem.modify": level === "propose" ? "approval_required" : null,
    "filesystem.move": level === "propose" ? "approval_required" : null,
    "filesystem.delete": null,
  };
}

/** Name shown for an agent principal, using the profile list when it is known. */
export function agentName(
  principal: string,
  profiles: readonly { readonly profile_id: string; readonly display_name: string }[],
): string {
  const profileId = principal.replace(/^agent:/, "");
  const profile = profiles.find((entry) => entry.profile_id === profileId);
  if (profile !== undefined) {
    return profile.display_name;
  }
  return profileId.length === 0
    ? "Agent"
    : profileId.charAt(0).toUpperCase() + profileId.slice(1);
}

/** "4 min ago" style label for approval cards. */
export function relativeTime(unixMs: number, now = Date.now()): string {
  const minutes = Math.max(0, Math.floor((now - unixMs) / 60_000));
  if (minutes < 1) {
    return "just now";
  }
  if (minutes < 60) {
    return `${minutes} min ago`;
  }
  const hours = Math.floor(minutes / 60);
  if (hours < 24) {
    return `${hours} h ago`;
  }
  const days = Math.floor(hours / 24);
  return `${days} ${days === 1 ? "day" : "days"} ago`;
}

/** Short human title of an approval request derived from its preview only. */
export function approvalTitle(approval: ApprovalDto): string {
  const actions = approval.preview.paths.map((path) => path.action);
  const count = approval.preview.paths.length;
  if (actions.every((action) => action === "write")) {
    return count === 1 ? "Edit file content" : `Edit ${count} files`;
  }
  if (actions.every((action) => action === "mkdir" || action === "create")) {
    return count === 1 ? "Create a new item" : `Create ${count} items`;
  }
  if (actions.every((action) => action === "rename" || action === "move")) {
    return `Rename and move ${count} ${count === 1 ? "file" : "files"}`;
  }
  if (actions.every((action) => action === "copy")) {
    return `Copy ${count} ${count === 1 ? "file" : "files"}`;
  }
  if (actions.every((action) => action === "rename")) {
    return `Rename ${count} ${count === 1 ? "file" : "files"}`;
  }
  return `Propose changes to ${count} ${count === 1 ? "file" : "files"}`;
}

/** Statistics line shown in the preview header. */
export function approvalStats(approval: ApprovalDto): string {
  const stats = approval.preview.stats;
  if (approval.preview.diff !== null && approval.preview.diff !== undefined) {
    return `+${stats.added_lines} −${stats.removed_lines} lines`;
  }
  const actions = approval.preview.paths.map((path) => path.action);
  if (actions.every((action) => action === "move" || action === "rename")) {
    return `${stats.entries} ${stats.entries === 1 ? "move" : "moves"}`;
  }
  if (stats.files > 0 && stats.folders === 0) {
    return `${stats.files} ${stats.files === 1 ? "file" : "files"}`;
  }
  return `${stats.entries} ${stats.entries === 1 ? "item" : "items"}`;
}

/** Labels for the audit event types of the core (DATABASE.md 6.14). */
export const AUDIT_EVENT_TYPES: readonly {
  readonly id: AuditEventTypeDto;
  readonly label: string;
}[] = [
  { id: "tool_call", label: "Tool call" },
  { id: "op_executed", label: "Operation executed" },
  { id: "op_failed", label: "Operation failed" },
  { id: "permission_denied", label: "Permission denied" },
  { id: "approval_decided", label: "Approval decided" },
  { id: "settings_changed", label: "Settings changed" },
  { id: "tags_changed", label: "Tags changed" },
  { id: "ui_changed", label: "UI data changed" },
  { id: "grant_changed", label: "Grant changed" },
  { id: "provider_used", label: "Provider used" },
  { id: "cloud_transfer", label: "Cloud transfer" },
  { id: "root_changed", label: "Storage area changed" },
  { id: "recovery", label: "Recovery" },
];

/** Short label of an audit event type. */
export function auditEventLabel(eventType: string): string {
  return (
    AUDIT_EVENT_TYPES.find((entry) => entry.id === eventType)?.label ??
    eventType
  );
}

/** One readable line from the audit details, shown as plain text only. */
export function auditDetailText(details: unknown): string {
  if (details === null || details === undefined) {
    return "";
  }
  if (typeof details !== "object" || Array.isArray(details)) {
    return String(details);
  }
  const record = details as Record<string, unknown>;
  const parts: string[] = [];
  for (const key of ["tool", "method", "result_code", "action", "permission", "reason", "status"]) {
    const value = record[key];
    if (typeof value === "string" || typeof value === "number") {
      parts.push(`${key}: ${String(value)}`);
    }
  }
  return parts.join(" · ");
}


