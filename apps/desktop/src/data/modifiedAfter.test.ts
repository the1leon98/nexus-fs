import { describe, expect, it } from "vitest";
import { modifiedAfter } from "./useSearch";

describe("modifiedAfter", () => {
  const now = new Date(2026, 11, 11, 8, 30, 0);

  it("starts Today at local midnight", () => {
    expect(modifiedAfter("today", now)).toBe(
      new Date(2026, 11, 11, 0, 0, 0).getTime(),
    );
  });

  it("counts the past days from now", () => {
    const day = 24 * 60 * 60 * 1000;
    expect(modifiedAfter("week", now)).toBe(now.getTime() - 7 * day);
    expect(modifiedAfter("month", now)).toBe(now.getTime() - 30 * day);
    expect(modifiedAfter("any", now)).toBeNull();
  });
});
