import { describe, expect, it } from "vitest";
import {
  ACCESS_LEVELS,
  accessLevelOf,
  describeAgentError,
  desiredGrants,
} from "./agentText";
import { NexusCallError } from "./nexus";

describe("agent permissions in the UI", () => {
  it("offers only No access, Read and Read + propose changes (never Delete)", () => {
    expect(ACCESS_LEVELS.map((level) => level.label)).toEqual([
      "No access",
      "Read",
      "Read + propose changes",
    ]);
    expect(ACCESS_LEVELS.some((level) => /delete/i.test(level.id))).toBe(false);
    for (const level of ACCESS_LEVELS) {
      expect(desiredGrants(level.id)["filesystem.delete"]).toBeNull();
    }
  });

  it("maps grants to the three levels", () => {
    expect(accessLevelOf([], "scribe", "root")).toBe("no_access");
    expect(
      accessLevelOf(
        [
          {
            profile_id: "scribe",
            root_id: "root",
            permission: "filesystem.read",
            mode: "allow",
          },
        ],
        "scribe",
        "root",
      ),
    ).toBe("read");
    expect(
      accessLevelOf(
        [
          {
            profile_id: "scribe",
            root_id: "root",
            permission: "filesystem.read",
            mode: "allow",
          },
          {
            profile_id: "scribe",
            root_id: "root",
            permission: "filesystem.modify",
            mode: "approval_required",
          },
        ],
        "scribe",
        "root",
      ),
    ).toBe("propose");
  });

  it("explains core error codes in readable sentences", () => {
    expect(
      describeAgentError(
        new NexusCallError("INVALID_ARGUMENT", "bad", false, {
          reason: "duplicate_profile",
        }),
      ),
    ).toContain("already exists");
    expect(describeAgentError(new NexusCallError("PERMISSION_DENIED", "no"))).toContain(
      "Only the desktop app",
    );
    expect(
      describeAgentError(
        new NexusCallError("RATE_LIMITED", "slow", true, { retry_after_ms: 2500 }),
      ),
    ).toContain("3 s");
    expect(describeAgentError(new NexusCallError("APPROVAL_EXPIRED", "old"))).toContain(
      "expired",
    );
  });
});
