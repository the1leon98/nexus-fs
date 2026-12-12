// @vitest-environment jsdom
import { renderHook, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useDisplayName } from "./useSettings";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

describe("useDisplayName", () => {
  beforeEach(() => {
    nexusCall.mockReset();
  });

  it("returns the stored name for the greeting", async () => {
    nexusCall.mockResolvedValue({
      settings: [{ key: "user.display_name", value: "Leon" }],
    });

    const { result } = renderHook(() => useDisplayName());

    await waitFor(() => expect(result.current).toBe("Leon"));
    expect(nexusCall).toHaveBeenCalledWith({
      method: "settings.get",
      params: { keys: ["user.display_name"] },
    });
  });

  it("stays without a name when the setting is empty or missing", async () => {
    nexusCall.mockResolvedValue({
      settings: [{ key: "user.display_name", value: "" }],
    });

    const { result } = renderHook(() => useDisplayName());

    await waitFor(() => expect(nexusCall).toHaveBeenCalled());
    expect(result.current).toBeNull();
  });
});
