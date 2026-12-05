/**
 * Fails when a source file uses a literal colour instead of a design token.
 *
 * Scanned: TypeScript, TSX and CSS files under src/.
 * Excluded: src/styles/tokens.css (generated from design/tokens.json).
 *
 * Components must reference `--nx-*` variables or Tailwind token classes. Adding a token to
 * design/tokens.json is the supported way to introduce a new value (docs/ui/UI_SPEC.md).
 */

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = fileURLToPath(new URL("..", import.meta.url));
const sourceRoot = join(appRoot, "src");
const generatedTokens = join(sourceRoot, "styles", "tokens.css");

const COLOUR_PATTERNS = [
  { label: "hex colour", pattern: /#[0-9a-fA-F]{3,8}\b/g },
  { label: "rgb()/rgba()", pattern: /\brgba?\(/g },
  { label: "hsl()/hsla()", pattern: /\bhsla?\(/g },
];

function* walk(directory) {
  for (const entry of readdirSync(directory)) {
    const fullPath = join(directory, entry);
    if (statSync(fullPath).isDirectory()) {
      yield* walk(fullPath);
    } else if (/\.(?:tsx?|css)$/.test(entry)) {
      yield fullPath;
    }
  }
}

const findings = [];

for (const file of walk(sourceRoot)) {
  if (file === generatedTokens) {
    continue;
  }
  const lines = readFileSync(file, "utf8").split(/\r?\n/);
  lines.forEach((line, index) => {
    for (const { label, pattern } of COLOUR_PATTERNS) {
      pattern.lastIndex = 0;
      if (pattern.test(line)) {
        findings.push(`${relative(appRoot, file)}:${index + 1}: ${label} -> ${line.trim()}`);
      }
    }
  });
}

if (findings.length > 0) {
  console.error("lint:colors: literal colours found. Use design tokens instead:");
  for (const finding of findings) {
    console.error(`  ${finding}`);
  }
  process.exitCode = 1;
} else {
  console.log("lint:colors: OK (no literal colours outside the generated token stylesheet)");
}
