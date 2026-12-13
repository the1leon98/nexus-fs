// @vitest-environment jsdom
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Toast } from "./Toast";

/**
 * Toast lifetimes (S6-00).
 *
 * The timers run on the page clock; the tests freeze it, so no wait is measured with the real
 * clock and the screenshots stay reproducible.
 */
describe("Toast", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("closes a success after 4 s and an error after 8 s", () => {
    const onClose = vi.fn();
    const { unmount } = render(
      <Toast message="Saved" tone="success" onClose={onClose} />,
    );

    act(() => {
      vi.advanceTimersByTime(3999);
    });
    expect(onClose).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(onClose).toHaveBeenCalledTimes(1);
    unmount();

    const failing = vi.fn();
    render(<Toast message="Failed" tone="error" onClose={failing} />);
    act(() => {
      vi.advanceTimersByTime(7999);
    });
    expect(failing).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(failing).toHaveBeenCalledTimes(1);
  });

  it("pauses while the mouse is over it and closes on the close button", () => {
    const onClose = vi.fn();
    render(
      <Toast message="Renamed" tone="success" actionLabel="Undo" onAction={vi.fn()} onClose={onClose} />,
    );

    act(() => {
      vi.advanceTimersByTime(3000);
    });
    fireEvent.mouseEnter(screen.getByRole("status"));
    act(() => {
      // The remaining second of a success does not run while the toast is hovered.
      vi.advanceTimersByTime(10_000);
    });
    expect(onClose).not.toHaveBeenCalled();

    fireEvent.mouseLeave(screen.getByRole("status"));
    act(() => {
      vi.advanceTimersByTime(999);
    });
    expect(onClose).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(1);
    });
    expect(onClose).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole("button", { name: "Close notification" }));
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});
