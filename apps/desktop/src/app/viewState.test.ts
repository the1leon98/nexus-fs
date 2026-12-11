import { describe, expect, it } from "vitest";
import type { PreferenceStorage } from "./sidebarState";
import { VIEW_STORAGE_KEY, readViewPreference, writeViewPreference } from "./viewState";

function memoryStorage(initial?: string): PreferenceStorage & { value: string | null } {
  const store = {
    value: initial ?? null,
    getItem(): string | null {
      return store.value;
    },
    setItem(_key: string, value: string): void {
      store.value = value;
    },
  };
  return store;
}

describe("explorer view preference", () => {
  it("falls back to list when storage is unavailable", () => {
    expect(readViewPreference(null)).toBe("list");
    expect(readViewPreference(null, "grid")).toBe("grid");
  });

  it("reads valid values and ignores unknown ones", () => {
    expect(readViewPreference(memoryStorage("grid"))).toBe("grid");
    expect(readViewPreference(memoryStorage("list"))).toBe("list");
    expect(readViewPreference(memoryStorage("tiles"), "grid")).toBe("grid");
    expect(readViewPreference(memoryStorage(), "grid")).toBe("grid");
  });

  it("writes the current view under the stable key", () => {
    const storage = memoryStorage();
    writeViewPreference(storage, "grid");
    expect(storage.value).toBe("grid");
    expect(VIEW_STORAGE_KEY).toBe("nexus.explorer.view");
  });

  it("survives storage that throws", () => {
    const throwing: PreferenceStorage = {
      getItem() {
        throw new Error("denied");
      },
      setItem() {
        throw new Error("denied");
      },
    };

    expect(readViewPreference(throwing, "grid")).toBe("grid");
    expect(() => writeViewPreference(throwing, "grid")).not.toThrow();
  });
});
