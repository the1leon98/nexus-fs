// @vitest-environment jsdom
import { fireEvent, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import { ActivityPage } from "./Activity";

describe("ActivityPage", () => {
  it("renders three pending approvals and the history", () => {
    renderWithWorkspace(<ActivityPage />);

    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Waiting for your approval" })).toBeTruthy();
    expect(screen.getAllByRole("article")).toHaveLength(3);
    expect(screen.getByRole("region", { name: "History" })).toBeTruthy();
    expect(screen.getByText("You edited Brand Guidelines v4.docx")).toBeTruthy();
  });

  it("approves a change: card disappears, history entry is added and Undo restores both", () => {
    renderWithWorkspace(<ActivityPage />);
    const scribe = screen
      .getAllByRole("article")
      .find((card) => card.textContent?.includes("Scribe"));
    if (!scribe) {
      throw new Error("Scribe card missing");
    }

    expect(screen.getAllByText("Scribe edited Copy Deck Website.docx")).toHaveLength(1);

    fireEvent.click(within(scribe).getByRole("button", { name: /Approve Scribe/ }));

    expect(screen.getAllByRole("article")).toHaveLength(2);
    expect(screen.getByLabelText("2 pending approvals")).toBeTruthy();
    const toast = screen.getByRole("status");
    expect(toast.textContent).toContain("Approved — Scribe's change applied");
    expect(screen.getAllByText("Scribe edited Copy Deck Website.docx")).toHaveLength(2);

    fireEvent.click(within(toast).getByRole("button", { name: /Undo/ }));
    expect(screen.getAllByRole("article")).toHaveLength(3);
    expect(screen.getAllByText("Scribe edited Copy Deck Website.docx")).toHaveLength(1);
  });

  it("rejects a change and records it in the history", () => {
    renderWithWorkspace(<ActivityPage />);
    const ledger = screen
      .getAllByRole("article")
      .find((card) => card.textContent?.includes("Ledger"));
    if (!ledger) {
      throw new Error("Ledger card missing");
    }

    fireEvent.click(within(ledger).getByRole("button", { name: /Reject Ledger/ }));

    expect(screen.getAllByRole("article")).toHaveLength(2);
    expect(screen.getByRole("status").textContent).toContain("Rejected — Ledger's change discarded");
    expect(screen.getByText("Rejected Ledger's rename and move 3 files")).toBeTruthy();
  });

  it("undoes the last decision with Ctrl+Z", () => {
    renderWithWorkspace(<ActivityPage />);
    const curator = screen
      .getAllByRole("article")
      .find((card) => card.textContent?.includes("Curator"));
    if (!curator) {
      throw new Error("Curator card missing");
    }

    fireEvent.click(within(curator).getByRole("button", { name: /Approve Curator/ }));
    expect(screen.getAllByRole("article")).toHaveLength(2);

    fireEvent.keyDown(window, { key: "z", ctrlKey: true });
    expect(screen.getAllByRole("article")).toHaveLength(3);
  });

  it("filters the history by actor", () => {
    renderWithWorkspace(<ActivityPage />);
    const history = screen.getByRole("region", { name: "History" });

    fireEvent.click(within(history).getByRole("button", { name: "Agents" }));
    expect(within(history).getByText("Scribe edited Copy Deck Website.docx")).toBeTruthy();
    expect(within(history).queryByText("You edited Brand Guidelines v4.docx")).toBeNull();

    fireEvent.click(within(history).getByRole("button", { name: "You" }));
    expect(within(history).getByText("You edited Brand Guidelines v4.docx")).toBeTruthy();
    expect(within(history).queryByText("Scribe edited Copy Deck Website.docx")).toBeNull();
  });

  it("reports unavailable history undo instead of faking a success", () => {
    renderWithWorkspace(<ActivityPage />);
    const history = screen.getByRole("region", { name: "History" });
    fireEvent.click(within(history).getByRole("button", { name: /Undo You edited/ }));
    expect(screen.getByRole("status").textContent).toContain("Available in a later version");
  });
});
