// @vitest-environment jsdom
import { fireEvent, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { renderWithWorkspace } from "../test/workspace";
import { HomePage, formatHomeDate, greetingForHour } from "./Home";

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

describe("formatHomeDate", () => {
  it("formats the date line like the design", () => {
    expect(formatHomeDate(new Date(2026, 11, 4))).toBe("Friday, 4 December");
  });
});

describe("HomePage", () => {
  it("renders empty pinned and recent sections and the activity overview", () => {
    renderWithWorkspace(<HomePage onOpenFolder={vi.fn()} />);

    expect(screen.getByRole("heading", { name: "Home" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Pinned" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Recently opened" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Activity" })).toBeTruthy();
    expect(screen.getByText(/Good (morning|afternoon|evening), Leon/)).toBeTruthy();
    expect(screen.getByText("No pinned folders yet")).toBeTruthy();
    expect(screen.getByText("Nothing opened yet")).toBeTruthy();
    expect(screen.getByText("Waiting for approval")).toBeTruthy();
    expect(screen.getByText("From Scribe, Ledger, Curator")).toBeTruthy();
  });

  it("opens the Explorer from the empty state", () => {
    const onOpenFolder = vi.fn();
    renderWithWorkspace(<HomePage onOpenFolder={onOpenFolder} />);

    fireEvent.click(screen.getAllByRole("button", { name: "Open Explorer" })[0]!);
    expect(onOpenFolder).toHaveBeenCalledTimes(1);
  });
});
