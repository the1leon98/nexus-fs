// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AuditView } from "./AuditView";

const { nexusCall } = vi.hoisted(() => ({ nexusCall: vi.fn() }));
vi.mock("../lib/nexus", () => ({ nexusCall }));

describe("AuditView", () => {
  beforeEach(() => {
    nexusCall.mockReset();
  });

  it("renders audit targets and details as text, including hostile markup", async () => {
    const hostile = "<script>alert('x')</script> **bold**";
    nexusCall.mockResolvedValue({
      events: [
        {
          event_id: 1,
          ts: Date.now(),
          principal: "agent:scribe",
          event_type: "permission_denied",
          target: hostile,
          details: { method: "files.read", permission: "filesystem.read" },
        },
      ],
      next_cursor: null,
    });

    const { container } = render(<AuditView profiles={[]} />);
    expect(await screen.findByText(hostile)).toBeTruthy();
    const row = container.querySelector('[data-audit-id="1"]');
    expect(row?.textContent).toContain("Permission denied");
    expect(row?.textContent).toContain("files.read");
    expect(container.querySelector("script")).toBeNull();
    expect(container.querySelector("strong")).toBeNull();
    expect(container.innerHTML).not.toContain("<script>alert");
    await waitFor(() =>
      expect(nexusCall).toHaveBeenCalledWith({
        method: "audit.list",
        params: {},
      }),
    );
  });

  it("passes the filters to audit.list", async () => {
    nexusCall.mockResolvedValue({ events: [], next_cursor: null });
    render(<AuditView profiles={[]} />);
    await waitFor(() => expect(nexusCall).toHaveBeenCalled());
    nexusCall.mockClear();

    fireEvent.change(screen.getByLabelText("Event type"), {
      target: { value: "tool_call" },
    });
    fireEvent.change(screen.getByLabelText("Filter by caller"), {
      target: { value: "user:desktop" },
    });
    await waitFor(() =>
      expect(nexusCall).toHaveBeenCalledWith({
        method: "audit.list",
        params: { principal: "user:desktop", event_type: "tool_call" },
      }),
    );
  });
});
