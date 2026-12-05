import { afterEach } from "vitest";
import { cleanup } from "@testing-library/react";

// Component tests opt into jsdom with `// @vitest-environment jsdom`. The setup file also runs for
// the plain Node scripts tests, so DOM access stays guarded.
if (typeof window !== "undefined") {
  // The design targets a 1440×900 window; jsdom otherwise reports 1024×768 and would hide the
  // sidebar through the responsive rule.
  Object.defineProperty(window, "innerWidth", {
    configurable: true,
    writable: true,
    value: 1440,
  });
}

afterEach(() => {
  cleanup();
  if (typeof window !== "undefined") {
    window.localStorage.clear();
  }
});
