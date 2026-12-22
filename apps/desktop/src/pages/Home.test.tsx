// @vitest-environment jsdom
import { fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import {
  HomePage,
  formatHomeDate,
  formatOpenedAgo,
  greetingForHour,
  greetingLine,
} from "./Home";

describe("greetingForHour", () => {
  it("picks the greeting by local hour", () => {
    expect(greetingForHour(0)).toBe("Good morning");
    expect(greetingForHour(11)).toBe("Good morning");
    expect(greetingForHour(12)).toBe("Good afternoon");
    expect(greetingForHour(17)).toBe("Good afternoon");
    expect(greetingForHour(18)).toBe("Good evening");
    expect(greetingForHour(23)).toBe("Good evening");
  });
});

describe("greetingLine", () => {
  it("adds the display name when one is set", () => {
    expect(greetingLine(8, "Leon")).toBe("Good morning, Leon");
  });

  it("keeps the greeting complete without a name", () => {
    expect(greetingLine(8, null)).toBe("Good morning");
    expect(greetingLine(8, "   ")).toBe("Good morning");
  });
});

describe("formatHomeDate", () => {
  it("formats the date line like the design", () => {
    expect(formatHomeDate(new Date(2026, 11, 4))).toBe("Friday, 4 December");
  });
});

describe("formatOpenedAgo", () => {
  const now = new Date(2026, 11, 11, 12, 0, 0).getTime();

  it("formats minutes, hours and days", () => {
    expect(formatOpenedAgo(now - 25 * 60_000, now)).toBe("25 min ago");
    expect(formatOpenedAgo(now - 3 * 60 * 60_000, now)).toBe("3 h ago");
    expect(formatOpenedAgo(now - 24 * 60 * 60_000, now)).toBe("yesterday");
    expect(formatOpenedAgo(now - 3 * 24 * 60 * 60_000, now)).toBe("3 days ago");
  });
});

describe("HomePage", () => {
  beforeEach(() => {
    vi.stubEnv("VITE_NEXUS_MOCK", "1");
  });

  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it("shows pinned and recent folders from the core and the approvals that wait", async () => {
    const onOpenActivity = vi.fn();
    renderWithWorkspace(<HomePage onOpenFolder={vi.fn()} onOpenActivity={onOpenActivity} />);

    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Pinned" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Recently opened" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    expect(screen.getByText(/Good (morning|afternoon|evening)$/)).toBeTruthy();
    expect(screen.queryByText(/Leon/)).toBeNull();

    // Logos is pinned on Home and appears in Recently opened as well.
    expect((await screen.findAllByText("Logos")).length).toBeGreaterThanOrEqual(2);
    expect(screen.getAllByText(/Opened /).length).toBeGreaterThan(0);

    // The card counts the pending approvals of the core instead of showing a fixed number.
    fireEvent.click(await screen.findByRole("button", { name: "Review changes" }));
    expect(onOpenActivity).toHaveBeenCalledTimes(1);
    expect(screen.getByText("3")).toBeTruthy();
    expect(screen.getByText(/^From /)).toBeTruthy();
    expect(await screen.findByText(/Rename Invoice_HS-2026-014\.pdf/)).toBeTruthy();
  });

  it("opens a pinned folder and asks the shell to show the Explorer", async () => {
    const onOpenFolder = vi.fn();
    renderWithWorkspace(<HomePage onOpenFolder={onOpenFolder} onOpenActivity={vi.fn()} />);

    const logos = await screen.findAllByText("Logos");
    const card = logos[0]?.closest("button");
    if (!card) {
      throw new Error("Pinned folder card missing");
    }
    fireEvent.click(card);
    expect(onOpenFolder).toHaveBeenCalledTimes(1);
  });
});
