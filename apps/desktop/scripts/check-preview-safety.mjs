/**
 * Fails when the file preview can execute content from a user file (D-139).
 *
 * The preview shows text as text and images through a `data:` URL in `<img>`. These constructs
 * must never appear in its source, even as a future refactoring accident:
 * `dangerouslySetInnerHTML`, `iframe`/`srcdoc`, and object/blob URLs.
 *
 * Scanned: the preview component, its hook and its pure rules.
 */

import { readFileSync } from "node:fs";
import { relative } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = fileURLToPath(new URL("..", import.meta.url));

const files = [
  "src/components/Preview.tsx",
  "src/data/usePreview.ts",
  "src/lib/preview.ts",
];

const forbidden = [
  { label: "dangerouslySetInnerHTML", pattern: /dangerouslySetInnerHTML/ },
  { label: "iframe", pattern: /<iframe\b/i },
  { label: "srcdoc", pattern: /\bsrcdoc\s*=/i },
  { label: "object URL", pattern: /createObjectURL|blob:/ },
];

const findings = [];

for (const file of files) {
  let source;
  try {
    source = readFileSync(new URL(`../${file}`, import.meta.url), "utf8");
  } catch {
    findings.push(`${relative(appRoot, file)}: file is missing`);
    continue;
  }
  const lines = source.split(/\r?\n/);
  lines.forEach((line, index) => {
    for (const { label, pattern } of forbidden) {
      if (pattern.test(line)) {
        findings.push(`${file}:${index + 1}: ${label} -> ${line.trim()}`);
      }
    }
  });
}

if (findings.length > 0) {
  console.error("check:preview: content from user files could be executed:");
  for (const finding of findings) {
    console.error(`  ${finding}`);
  }
  process.exitCode = 1;
} else {
  console.log("check:preview: OK (no markup, iframe or object URL in the preview)");
}
