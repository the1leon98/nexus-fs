import { describe, expect, it } from "vitest";
import type { ApprovalDto } from "../generated/protocol";
import { pendingAgentsByPath } from "./useAgentAccess";

describe("pendingAgentsByPath", () => {
  it("covers source and target and ignores the case of Windows paths", () => {
    const approval = {
      requested_by: "agent:scribe",
      preview: { paths: [{ action: "move", path: "D:\\A\\Neu.txt", source_path: "D:\\A\\Alt.txt" }] },
    } as unknown as ApprovalDto;
    const map = pendingAgentsByPath([approval], []);
    expect(map.has("d:\\a\\neu.txt")).toBe(true);
    expect(map.has("d:\\a\\alt.txt")).toBe(true);
    expect(map.size).toBe(2);
  });
});
