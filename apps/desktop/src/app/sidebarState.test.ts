import { describe, expect, it } from "vitest";
import {
  readSidebarPreference,
  SIDEBAR_STORAGE_KEY,
  writeSidebarPreference,
  type PreferenceStorage,
} from "./sidebarState";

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

describe("sidebar preference", () => {
  it("falls back to open when storage is unavailable", () => {
    expect(readSidebarPreference(null)).toBe(true);
    expect(readSidebarPreference(null, false)).toBe(false);
  });

  it("reads stored values and ignores unknown ones", () => {
    expect(readSidebarPreference(memoryStorage("false"))).toBe(false);
    expect(readSidebarPreference(memoryStorage("true"))).toBe(true);
    expect(readSidebarPreference(memoryStorage("maybe"), false)).toBe(false);
    expect(readSidebarPreference(memoryStorage("maybe"), true)).toBe(true);
  });

  it("writes the current state under the stable key", () => {
    const storage = memoryStorage();
    writeSidebarPreference(storage, false);
    expect(storage.value).toBe("false");
    writeSidebarPreference(storage, true);
    expect(storage.value).toBe("true");
    expect(SIDEBAR_STORAGE_KEY).toBe("nexus.sidebar.open");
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

    expect(readSidebarPreference(throwing, false)).toBe(false);
    expect(() => writeSidebarPreference(throwing, true)).not.toThrow();
  });
});
