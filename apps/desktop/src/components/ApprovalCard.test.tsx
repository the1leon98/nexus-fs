// @vitest-environment jsdom
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { ApprovalDto } from "../generated/protocol";
import { ApprovalCard } from "./ApprovalCard";

function approvalWithReason(text: string): ApprovalDto {
  return {
    approval_id: "approval-test",
    op_id: "op-test",
    requested_by: "agent:scribe",
    risk: "medium",
    status: "pending",
    created_at: 1_790_000_000_000,
    expires_at: 1_790_000_000_000 + 24 * 60 * 60 * 1000,
    preview: {
      paths: [
        {
          path: "D:\\Projects\\Copy Deck Website.docx",
          action: "write",
          size_before: 100,
          size_after: 120,
        },
      ],
      sizes: { before_bytes: 100, after_bytes: 120 },
      stats: {
        files: 1,
        folders: 0,
        entries: 1,
        added_lines: 1,
        removed_lines: 1,
      },
      diff: {
        path: "Copy Deck Website.docx",
        text: "--- a/Copy Deck Website.docx\n+++ b/Copy Deck Website.docx\n@@ -1 +1 @@\n-old\n+new\n",
        truncated: false,
        limit_bytes: 65536,
      },
      reason: { text, untrusted: true, length: [...text].length },
      claimed_display: {
        provider: "Anthropic",
        model: "Claude",
        locality: "cloud",
      },
    },
  };
}

describe("ApprovalCard", () => {
  it("shows an agent reason with script and Markdown as plain text", () => {
    const reason = "<script>alert('x')</script> **bold** [link](https://example.invalid)";
    const { container } = render(
      <ApprovalCard
        approval={approvalWithReason(reason)}
        agentName="Scribe"
        onApprove={vi.fn()}
        onReject={vi.fn()}
      />,
    );

    expect(screen.getByText(reason).textContent).toBe(reason);
    expect(container.querySelector("script")).toBeNull();
    expect(container.querySelector("a")).toBeNull();
    expect(container.querySelector("strong")).toBeNull();
    expect(container.innerHTML).not.toContain("<script>alert");
    expect(screen.getByText(/claimed by the client/)).toBeTruthy();
    expect(screen.getByText(/Anthropic · Claude/)).toBeTruthy();
  });

  it("shows hidden characters in paths, reason and content", () => {
    const approval = approvalWithReason("ok\u202Eko");
    const path = { path: "D:\\report\u202Etxt.bat", action: "create" as const };
    const { container } = render(
      <ApprovalCard
        approval={{ ...approval, preview: { ...approval.preview, paths: [path], diff: null } }}
        agentName="Scribe"
        onApprove={vi.fn()}
        onReject={vi.fn()}
      />,
    );

    expect(container.innerHTML).not.toContain("\u202E");
    expect(screen.getByText("D:\\report[U+202E]txt.bat")).toBeTruthy();
    expect(screen.getByText("ok[U+202E]ko")).toBeTruthy();
  });

  it("calls approve and reject with the approval", () => {
    const onApprove = vi.fn();
    const onReject = vi.fn();
    const approval = approvalWithReason("Fix typo");
    render(
      <ApprovalCard
        approval={approval}
        agentName="Scribe"
        onApprove={onApprove}
        onReject={onReject}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Approve Scribe's change" }));
    fireEvent.click(screen.getByRole("button", { name: "Reject Scribe's change" }));
    expect(onApprove).toHaveBeenCalledWith(approval);
    expect(onReject).toHaveBeenCalledWith(approval);
  });
});
