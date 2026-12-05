/**
 * Generates the design-token stylesheet from design/tokens.json.
 *
 * Output: src/styles/tokens.css
 *   - one CSS custom property per token (`--nx-<path-with-dashes>`)
 *   - a Tailwind v4 `@theme inline` block that maps the tokens to Tailwind namespaces
 *     (`--color-*`, `--radius-*`, `--text-*`, ...)
 *
 * The JSON file is the single source of truth. Keys starting with `$` are metadata or
 * comments and are skipped. Run with `npm run tokens`.
 */

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = fileURLToPath(new URL("..", import.meta.url));

export const TOKENS_PATH = join(appRoot, "..", "..", "design", "tokens.json");
export const OUTPUT_PATH = join(appRoot, "src", "styles", "tokens.css");

const GENERATED_HEADER =
  "/* GENERATED FILE – DO NOT EDIT. Source: design/tokens.json, generator: scripts/build-tokens.mjs. */";

/** Converts a token path segment into a CSS-safe name. */
export function toCssSegment(segment) {
  const normalized = String(segment)
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  if (normalized.length === 0) {
    throw new Error(`Token path segment "${segment}" cannot be converted to a CSS name.`);
  }
  return normalized;
}

/**
 * Flattens the token tree into leaf entries.
 *
 * A leaf is an object with a `value` member. Keys starting with `$` are skipped at every
 * level. Returns entries in document order so the generated file is stable.
 */
export function collectTokens(node, path = [], entries = []) {
  if (node === null || typeof node !== "object" || Array.isArray(node)) {
    return entries;
  }

  if (Object.hasOwn(node, "value")) {
    entries.push({ path: [...path], value: node.value, note: node.note });
    return entries;
  }

  for (const [key, child] of Object.entries(node)) {
    if (key.startsWith("$")) {
      continue;
    }
    collectTokens(child, [...path, key], entries);
  }

  return entries;
}

/** Builds the `--nx-*` variable name for a token path. */
export function cssVariableName(path) {
  return `--nx-${path.map(toCssSegment).join("-")}`;
}

const LENGTH_PATTERN = /^-?\d+(?:\.\d+)?(?:px|rem|em|%|vh|vw)$/;

/**
 * Chooses the Tailwind theme namespace for a token path, if the token can be represented
 * there. Tokens without a matching namespace remain available as `--nx-*` variables.
 */
function themeTarget(path, value) {
  const [group, ...rest] = path;
  const name = rest.map(toCssSegment).join("-");

  if (name.length === 0) {
    return null;
  }

  switch (group) {
    case "color":
      return { namespace: "color", name };
    case "radius":
      return { namespace: "radius", name };
    case "shadow":
      return { namespace: "shadow", name };
    case "font":
      if (rest[0] === "family" && rest.length === 2) {
        return { namespace: "font", name: rest.slice(1).map(toCssSegment).join("-") };
      }
      if (rest[0] === "size" && rest.length === 2) {
        return { namespace: "text", name: rest.slice(1).map(toCssSegment).join("-") };
      }
      if (rest[0] === "weight" && rest.length === 2) {
        return { namespace: "font-weight", name: rest.slice(1).map(toCssSegment).join("-") };
      }
      return null;
    case "motion":
      if (rest[0] === "easing" && rest.length === 2) {
        return { namespace: "ease", name: rest.slice(1).map(toCssSegment).join("-") };
      }
      return null;
    case "size":
      // Window sizes ("1440x900") are documentation values, not CSS lengths.
      if (typeof value === "string" && LENGTH_PATTERN.test(value)) {
        return { namespace: "spacing", name };
      }
      return null;
    default:
      return null;
  }
}

const THEME_ORDER = [
  "color",
  "font",
  "text",
  "font-weight",
  "spacing",
  "radius",
  "shadow",
  "ease",
];

/**
 * Renders the complete stylesheet for a list of flattened token entries.
 */
export function renderTokensCss(entries, meta = {}) {
  const lines = [GENERATED_HEADER];

  if (meta.name || meta.version) {
    lines.push(`/* ${[meta.name, meta.version].filter(Boolean).join(" ")} */`);
  }

  lines.push("", ":root {", "  color-scheme: dark;");
  for (const entry of entries) {
    lines.push(`  ${cssVariableName(entry.path)}: ${entry.value};`);
  }
  lines.push("}", "");

  const targets = new Map();
  for (const entry of entries) {
    const target = themeTarget(entry.path, entry.value);
    if (target === null) {
      continue;
    }
    const themeName = `--${target.namespace}-${target.name}`;
    if (targets.has(themeName)) {
      throw new Error(`Duplicate Tailwind theme name ${themeName}.`);
    }
    targets.set(themeName, { namespace: target.namespace, variable: cssVariableName(entry.path) });
  }

  lines.push(
    "/* Tailwind v4 theme mapping. `inline` keeps the utilities pointing at the --nx-* variables,",
    "   so changing design/tokens.json and regenerating is enough to restyle the app. */",
    "@theme inline {",
  );

  for (const namespace of THEME_ORDER) {
    const group = [...targets.entries()].filter(([, target]) => target.namespace === namespace);
    if (group.length === 0) {
      continue;
    }
    for (const [name, target] of group) {
      lines.push(`  ${name}: var(${target.variable});`);
    }
  }

  lines.push("}");
  return `${lines.join("\n")}\n`;
}

/** Reads design/tokens.json, builds the stylesheet and writes src/styles/tokens.css. */
export function buildTokens() {
  const raw = readFileSync(TOKENS_PATH, "utf8");
  const document = JSON.parse(raw);
  const entries = collectTokens(document);
  if (entries.length === 0) {
    throw new Error("No design tokens found. Check design/tokens.json.");
  }
  const css = renderTokensCss(entries, document.$meta ?? {});
  mkdirSync(dirname(OUTPUT_PATH), { recursive: true });
  writeFileSync(OUTPUT_PATH, css, "utf8");
  return { entries, path: OUTPUT_PATH };
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const { entries, path } = buildTokens();
  console.log(`tokens: wrote ${entries.length} variables to ${path}`);
}
