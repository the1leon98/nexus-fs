/**
 * Verifies that the generated protocol artifacts match the Rust contract (D-110, S1-09).
 *
 * Steps:
 *   1. Export the JSON schemas into a temporary directory (`tools/schema-export`).
 *   2. Compare them with the committed `generated/schema/*.json` files.
 *   3. Regenerate the TypeScript types from those schemas and compare them with
 *      `apps/desktop/src/generated/protocol.ts`.
 *
 * Any difference (changed, missing or outdated file) exits with code 1 and prints what to run.
 *
 * Usage: node scripts/check-generated-types.mjs  (from the repository root)
 * Requires cargo on `PATH`; set the `CARGO` environment variable otherwise.
 */

import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { renderProtocolTypes, runSchemaExport } from "../apps/desktop/scripts/gen-types.mjs";

const repoRoot = fileURLToPath(new URL("..", import.meta.url));
const committedSchemaDir = join(repoRoot, "generated", "schema");
const committedTypesPath = join(repoRoot, "apps", "desktop", "src", "generated", "protocol.ts");

const REGENERATE_HINT = "Run `npm --prefix apps/desktop run gen:types` and commit the result.";

/** Returns the `.json` file names of a directory in stable order. */
function listSchemaFiles(dir) {
  let entries;
  try {
    entries = readdirSync(dir);
  } catch (error) {
    throw new Error(`cannot read ${dir}: ${error.message}`);
  }
  return entries
    .filter((name) => name.endsWith(".json") && statSync(join(dir, name)).isFile())
    .sort();
}

/** Compares the committed schema directory with a fresh export. */
function compareSchemas(committedDir, exportedDir) {
  const findings = [];
  const committed = listSchemaFiles(committedDir);
  const exported = listSchemaFiles(exportedDir);

  for (const name of exported) {
    if (!committed.includes(name)) {
      findings.push(`generated/schema/${name} is missing in the working tree.`);
      continue;
    }
    const expected = readFileSync(join(exportedDir, name), "utf8");
    const actual = readFileSync(join(committedDir, name), "utf8");
    if (expected !== actual) {
      findings.push(`generated/schema/${name} is outdated.`);
    }
  }

  for (const name of committed) {
    if (!exported.includes(name)) {
      findings.push(`generated/schema/${name} is no longer produced by the exporter.`);
    }
  }

  return findings;
}

const workDir = mkdtempSync(join(tmpdir(), "nexus-check-generated-types-"));
const exportedSchemaDir = join(workDir, "schema");

try {
  runSchemaExport({ outputDir: exportedSchemaDir });

  const findings = compareSchemas(committedSchemaDir, exportedSchemaDir);

  const expectedTypes = await renderProtocolTypes(exportedSchemaDir);
  let committedTypes = null;
  try {
    committedTypes = readFileSync(committedTypesPath, "utf8");
  } catch (error) {
    findings.push(`apps/desktop/src/generated/protocol.ts cannot be read: ${error.message}`);
  }
  if (committedTypes !== null && expectedTypes !== committedTypes) {
    findings.push("apps/desktop/src/generated/protocol.ts is outdated.");
  }

  if (findings.length > 0) {
    console.error("check-generated-types: generated protocol files are out of date:");
    for (const finding of findings) {
      console.error(`  ${finding}`);
    }
    console.error(REGENERATE_HINT);
    process.exitCode = 1;
  } else {
    console.log(
      `check-generated-types: OK (${listSchemaFiles(committedSchemaDir).length} schemas and protocol.ts are up to date)`,
    );
  }
} catch (error) {
  console.error(`check-generated-types: ${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
} finally {
  rmSync(workDir, { recursive: true, force: true });
}
