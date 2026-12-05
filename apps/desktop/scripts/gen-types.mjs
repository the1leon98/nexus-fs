/**
 * Generates the TypeScript protocol types from the exported JSON schemas (D-110).
 *
 * Chain: `nexus-protocol` (schemars) -> `tools/schema-export` -> `generated/schema/*.json`
 *        -> this script -> `src/generated/protocol.ts`.
 *
 * Usage:
 *   npm run gen:types                      (from apps/desktop)
 *   node apps/desktop/scripts/gen-types.mjs (from the repository root)
 *
 * The Rust exporter is started through `cargo run --package schema-export`. Set the `CARGO`
 * environment variable when cargo is not on `PATH`.
 */

import { spawnSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { compile } from "json-schema-to-typescript";

const appRoot = fileURLToPath(new URL("..", import.meta.url));

/** Repository root (`nexus-fs`). */
export const REPO_ROOT = join(appRoot, "..", "..");
/** Directory with the committed JSON schemas produced by `schema-export`. */
export const SCHEMA_DIR = join(REPO_ROOT, "generated", "schema");
/** Generated TypeScript file used by the desktop frontend. */
export const OUTPUT_PATH = join(appRoot, "src", "generated", "protocol.ts");

const GENERATED_HEADER = [
  "/* GENERATED – DO NOT EDIT.",
  " * Source: crates/nexus-protocol JSON schemas in generated/schema/.",
  " * Generator: apps/desktop/scripts/gen-types.mjs (npm run gen:types). */",
].join("\n");

/**
 * Options for json-schema-to-typescript.
 *
 * `declareExternallyReferenced: false` emits one declaration per schema file and refers to the
 * other protocol types by name, so the combined file has exactly one declaration per type.
 * `additionalProperties: false` suppresses `[k: string]: unknown` index signatures; the protocol
 * rejects unknown fields where it matters (`RpcRequest`).
 */
const COMPILE_OPTIONS = Object.freeze({
  bannerComment: "",
  declareExternallyReferenced: false,
  additionalProperties: false,
  style: { singleQuote: false },
});

/**
 * Runs the Rust schema exporter for the current protocol crate.
 *
 * @param {{ outputDir?: string, cargo?: string, cwd?: string }} [options]
 * @returns {void}
 * @throws {Error} when cargo cannot be started or the exporter fails.
 */
export function runSchemaExport({
  outputDir = SCHEMA_DIR,
  cargo = process.env.CARGO ?? "cargo",
  cwd = REPO_ROOT,
} = {}) {
  const result = spawnSync(
    cargo,
    ["run", "--quiet", "--package", "schema-export", "--", outputDir],
    { cwd, stdio: "inherit" },
  );

  if (result.error) {
    throw new Error(
      `could not start "${cargo}" to export the protocol schemas; ` +
        `install the pinned Rust toolchain or set the CARGO environment variable ` +
        `(${result.error.message})`,
    );
  }
  if (result.status !== 0) {
    throw new Error(`schema-export failed with exit code ${result.status}`);
  }
}

/**
 * Lists the schema files of a directory in a stable order.
 *
 * @param {string} [schemaDir]
 * @returns {string[]}
 */
export function listSchemaFiles(schemaDir = SCHEMA_DIR) {
  return readdirSync(schemaDir)
    .filter((file) => file.endsWith(".json"))
    .sort();
}

/**
 * Renders the complete `protocol.ts` content from a schema directory.
 *
 * @param {string} [schemaDir]
 * @returns {Promise<string>}
 */
export async function renderProtocolTypes(schemaDir = SCHEMA_DIR) {
  const files = listSchemaFiles(schemaDir);
  if (files.length === 0) {
    throw new Error(
      `no protocol schemas found in ${schemaDir}; run "cargo run -p schema-export -- ${schemaDir}" first`,
    );
  }

  const blocks = [];
  for (const file of files) {
    const name = file.replace(/\.json$/, "");
    const schema = JSON.parse(readFileSync(join(schemaDir, file), "utf8"));
    const code = await compile(schema, name, COMPILE_OPTIONS);
    blocks.push(code.trim());
  }

  return `${GENERATED_HEADER}\n\n${blocks.join("\n\n")}\n`;
}

/**
 * Exports the schemas (unless `exportSchemas` is false) and writes `protocol.ts`.
 *
 * @param {{ schemaDir?: string, outputPath?: string, exportSchemas?: boolean }} [options]
 * @returns {Promise<{ outputPath: string }>}
 */
export async function generateProtocolTypes({
  schemaDir = SCHEMA_DIR,
  outputPath = OUTPUT_PATH,
  exportSchemas = true,
} = {}) {
  if (exportSchemas) {
    runSchemaExport({ outputDir: schemaDir });
  }

  const types = await renderProtocolTypes(schemaDir);
  mkdirSync(dirname(outputPath), { recursive: true });
  writeFileSync(outputPath, types, "utf8");

  return { outputPath };
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const { outputPath } = await generateProtocolTypes();
  console.log(`gen:types: wrote ${outputPath}`);
}
