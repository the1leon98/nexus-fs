/**
 * Fails when the fixture transport leaked into the production bundle.
 *
 * `src/lib/nexus.ts` loads `src/lib/nexus.mock.ts` with a dynamic `import()` only when the
 * build-time flag `VITE_NEXUS_MOCK` is `"1"`. Without that flag Rollup must drop the module and
 * its fixtures, so a production build never ships demo data or the mock transport.
 *
 * Run after `vite build` (it is part of `npm run build`). Scanned: JavaScript, HTML and CSS files
 * under `dist/`.
 */

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const appRoot = fileURLToPath(new URL("..", import.meta.url));
const distRoot = join(appRoot, "dist");

/** Unique strings that only exist in the fixtures or the fixture transport. */
const MARKERS = [
  { label: "fixture data", value: "0.1.0-mock" },
  { label: "fixture transport", value: "No mock fixture for" },
];

function* walk(directory) {
  for (const entry of readdirSync(directory)) {
    const fullPath = join(directory, entry);
    if (statSync(fullPath).isDirectory()) {
      yield* walk(fullPath);
    } else if (/\.(?:js|mjs|css|html)$/.test(entry)) {
      yield fullPath;
    }
  }
}

let distExists = true;
try {
  statSync(distRoot);
} catch {
  distExists = false;
}

if (!distExists) {
  console.error("check:mock-bundle: dist/ is missing. Run `npm run build` first.");
  process.exit(1);
}

const findings = [];

for (const file of walk(distRoot)) {
  const content = readFileSync(file, "utf8");
  for (const { label, value } of MARKERS) {
    if (content.includes(value)) {
      findings.push(`${relative(appRoot, file)}: contains ${label} marker ${JSON.stringify(value)}`);
    }
  }
}

if (findings.length > 0) {
  console.error("check:mock-bundle: fixture transport found in the production bundle:");
  for (const finding of findings) {
    console.error(`  ${finding}`);
  }
  process.exitCode = 1;
} else {
  console.log("check:mock-bundle: OK (no fixture transport in dist/)");
}
