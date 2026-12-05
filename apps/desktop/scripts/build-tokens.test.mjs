import { describe, expect, it } from "vitest";
import { collectTokens, cssVariableName, renderTokensCss } from "./build-tokens.mjs";

const fixture = {
  $meta: { name: "Test Tokens", version: "9.9.9" },
  color: {
    $note: "group comment, not a token",
    bg: {
      window: { value: "#0E0E0E", note: "main background" },
    },
    accent: {
      default: { value: "#E5383B" },
    },
  },
  font: {
    family: {
      sans: { value: '"Inter", system-ui, sans-serif' },
    },
    size: {
      base: { value: "12.5px" },
    },
    weight: {
      semibold: { value: "600" },
    },
  },
  radius: {
    xl: { value: "12px" },
  },
  size: {
    titlebar: { value: "40px" },
    "default-window": { value: "1440x900" },
  },
  shadow: {
    window: { value: "0 40px 100px rgba(0,0,0,.55)" },
  },
  motion: {
    duration: { fast: { value: "120ms" } },
    easing: { standard: { value: "cubic-bezier(0.2, 0, 0, 1)" } },
  },
};

describe("collectTokens", () => {
  it("returns every leaf in document order and skips $-prefixed metadata", () => {
    const entries = collectTokens(fixture);

    expect(entries.map((entry) => entry.path.join("."))).toEqual([
      "color.bg.window",
      "color.accent.default",
      "font.family.sans",
      "font.size.base",
      "font.weight.semibold",
      "radius.xl",
      "size.titlebar",
      "size.default-window",
      "shadow.window",
      "motion.duration.fast",
      "motion.easing.standard",
    ]);
  });

  it("keeps values and notes from the token file", () => {
    const entries = collectTokens(fixture);
    const window = entries.find((entry) => entry.path.join(".") === "color.bg.window");

    expect(window?.value).toBe("#0E0E0E");
    expect(window?.note).toBe("main background");
  });
});

describe("cssVariableName", () => {
  it("flattens nested groups into --nx- names", () => {
    expect(cssVariableName(["color", "folder", "blue", "front"])).toBe(
      "--nx-color-folder-blue-front",
    );
    expect(cssVariableName(["font", "size", "2xs"])).toBe("--nx-font-size-2xs");
  });

  it("normalises unsafe path segments", () => {
    expect(cssVariableName(["color", "Surface Hover", "x"])).toBe("--nx-color-surface-hover-x");
  });
});

describe("renderTokensCss", () => {
  const css = renderTokensCss(collectTokens(fixture), fixture.$meta);

  it("emits the generated-file header and the root variable block", () => {
    expect(css).toContain("GENERATED FILE");
    expect(css).toContain("Test Tokens 9.9.9");
    expect(css).toContain(":root {");
    expect(css).toContain("color-scheme: dark;");
    expect(css).toContain("--nx-color-bg-window: #0E0E0E;");
    expect(css).toContain("--nx-font-size-base: 12.5px;");
  });

  it("maps tokens to Tailwind theme namespaces through the generated variables", () => {
    expect(css).toContain("@theme inline {");
    expect(css).toContain("--color-bg-window: var(--nx-color-bg-window);");
    expect(css).toContain("--color-accent-default: var(--nx-color-accent-default);");
    expect(css).toContain("--font-sans: var(--nx-font-family-sans);");
    expect(css).toContain("--text-base: var(--nx-font-size-base);");
    expect(css).toContain("--font-weight-semibold: var(--nx-font-weight-semibold);");
    expect(css).toContain("--spacing-titlebar: var(--nx-size-titlebar);");
    expect(css).toContain("--radius-xl: var(--nx-radius-xl);");
    expect(css).toContain("--shadow-window: var(--nx-shadow-window);");
    expect(css).toContain("--ease-standard: var(--nx-motion-easing-standard);");
  });

  it("does not turn documentation-only sizes into spacing values", () => {
    expect(css).not.toContain("--spacing-default-window");
    expect(css).not.toContain("--spacing-min-window");
    expect(css).toContain("--nx-size-default-window: 1440x900;");
  });

  it("changes the output when a token value changes", () => {
    const changed = structuredClone(fixture);
    changed.color.bg.window.value = "#123456";
    const changedCss = renderTokensCss(collectTokens(changed), changed.$meta);

    expect(changedCss).toContain("--nx-color-bg-window: #123456;");
    expect(changedCss).not.toContain("#0E0E0E");
  });

  it("does not emit duplicate CSS variable declarations", () => {
    const names = [...css.matchAll(/^\s+(--[a-z0-9-]+):/gm)].map((match) => match[1]);
    expect(new Set(names).size).toBe(names.length);
  });
});
