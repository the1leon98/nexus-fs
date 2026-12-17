// @vitest-environment jsdom
import { fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import { ActivityPage } from "./Activity";

// The core answers an approval whose file changed in the meantime with an approved decision and a
// failed operation (`CONFLICT`). The mocked core always succeeds, so this file turns the operation
// of every decision into that conflict.
vi.mock("../lib/nexus.mock", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/nexus.mock")>();
  return {
    ...actual,
    mockNexusCall: async (
      envelope: Parameters<typeof actual.mockNexusCall>[0],
    ) => {
      const response = await actual.mockNexusCall(envelope);
      if (envelope.method !== "approvals.decide") {
        return response;
      }
      const typed = response as {
        result?: { operation: Record<string, unknown> };
      };
      if (typed.result === undefined) {
        return response;
      }
      return {
        ...typed,
        result: {
          ...typed.result,
          operation: {
            ...typed.result.operation,
            status: "failed",
            error_code: "CONFLICT",
            items: [],
          },
        },
      };
    },
  };
});

beforeEach(() => {
  vi.stubEnv("VITE_NEXUS_MOCK", "1");
});

afterEach(() => {
  vi.unstubAllEnvs();
});

describe("ActivityPage approvals", () => {
  it("reports a conflict instead of success when the approved change did not run (BUG-007)", async () => {
    renderWithWorkspace(<ActivityPage />);

    const approve = await screen.findAllByRole("button", { name: /^Approve / });
    fireEvent.click(approve[0]);

    await vi.waitFor(() => {
      expect(screen.getByRole("status").textContent).toContain(
        "The file changed since NEXUS read it.",
      );
    });
    const toast = screen.getByRole("status");
    expect(toast.textContent).not.toContain("change applied");
    expect(within(toast).queryByRole("button", { name: "Undo" })).toBeNull();
  });
});
