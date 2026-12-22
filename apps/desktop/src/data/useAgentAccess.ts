import { useEffect, useMemo, useState } from "react";
import type { AgentProfileDto, ApprovalDto, GrantDto } from "../generated/protocol";
import { accessLevelOf, agentName, type AccessLevel } from "../lib/agentText";
import { nexusCall } from "../lib/nexus";

/** What one enabled agent may do in a storage area. */
export interface AgentAccess {
  readonly id: string;
  readonly name: string;
  readonly level: AccessLevel;
}

export interface AgentAccessState {
  /** Enabled agents with their level; `null` while loading or when the core did not answer. */
  readonly agents: readonly AgentAccess[] | null;
  readonly profiles: readonly AgentProfileDto[];
  readonly failed: boolean;
}

/** Loads agents and grants when a storage area opens (UI_SPEC.md 3.7, SECURITY.md 3.1). */
export function useAgentAccess(rootId: string | null): AgentAccessState {
  const [data, setData] = useState<{
    readonly profiles: readonly AgentProfileDto[];
    readonly grants: readonly GrantDto[];
  } | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let active = true;
    if (rootId === null) {
      return;
    }
    void Promise.all([
      nexusCall({ method: "profiles.list", params: {} }),
      nexusCall({ method: "grants.list", params: {} }),
    ])
      .then(([profiles, grants]) => {
        if (active) {
          setData({ profiles: profiles.profiles, grants: grants.grants });
          setFailed(false);
        }
      })
      .catch(() => {
        // Never show old rights as current ones.
        if (active) {
          setData(null);
          setFailed(true);
        }
      });
    return () => {
      active = false;
    };
  }, [rootId]);

  return useMemo(
    () => ({
      agents:
        data === null || rootId === null
          ? null
          : data.profiles
              .filter((profile) => profile.enabled)
              .map((profile) => ({
                id: profile.profile_id,
                name: profile.display_name,
                level: accessLevelOf(data.grants, profile.profile_id, rootId),
              })),
      profiles: data?.profiles ?? [],
      failed,
    }),
    [data, failed, rootId],
  );
}

/** Maps every path a waiting approval touches to the agent that asked, in lower case. */
export function pendingAgentsByPath(
  approvals: readonly ApprovalDto[],
  profiles: readonly AgentProfileDto[],
): ReadonlyMap<string, string> {
  const result = new Map<string, string>();
  for (const approval of approvals) {
    const name = agentName(approval.requested_by, profiles);
    for (const entry of approval.preview.paths) {
      for (const path of [entry.path, entry.source_path]) {
        if (path !== null && path !== undefined) {
          result.set(path.toLowerCase(), name);
        }
      }
    }
  }
  return result;
}
