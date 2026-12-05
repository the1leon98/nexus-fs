import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { listSchemaFiles, renderProtocolTypes } from "./gen-types.mjs";

const created = [];

function schemaDir(files) {
  const dir = mkdtempSync(join(tmpdir(), "nexus-gen-types-test-"));
  created.push(dir);
  for (const [name, schema] of Object.entries(files)) {
    writeFileSync(join(dir, name), JSON.stringify(schema), "utf8");
  }
  return dir;
}

afterEach(() => {
  while (created.length > 0) {
    rmSync(created.pop(), { recursive: true, force: true });
  }
});

describe("gen-types", () => {
  it("renders one declaration per schema with the generated header", async () => {
    const dir = schemaDir({
      "Alpha.json": {
        title: "Alpha",
        type: "object",
        properties: { id: { type: "string" } },
        required: ["id"],
      },
      "Beta.json": { title: "Beta", type: "string" },
    });

    const output = await renderProtocolTypes(dir);

    expect(output.startsWith("/* GENERATED – DO NOT EDIT.")).toBe(true);
    expect(output).toContain("export interface Alpha {");
    expect(output).toContain("id: string;");
    expect(output).toContain("export type Beta = string;");
    expect(output.endsWith("\n")).toBe(true);
  });

  it("is deterministic", async () => {
    const dir = schemaDir({
      "Alpha.json": { title: "Alpha", type: "object", properties: {} },
    });

    expect(await renderProtocolTypes(dir)).toBe(await renderProtocolTypes(dir));
  });

  it("lists only json files in a stable order", () => {
    const dir = schemaDir({
      "Zulu.json": { title: "Zulu", type: "string" },
      "Alpha.json": { title: "Alpha", type: "string" },
      "notes.txt": { ignore: true },
    });

    expect(listSchemaFiles(dir)).toEqual(["Alpha.json", "Zulu.json"]);
  });

  it("fails when the schema directory is empty", async () => {
    const dir = schemaDir({});

    await expect(renderProtocolTypes(dir)).rejects.toThrow(/no protocol schemas found/);
  });
});
