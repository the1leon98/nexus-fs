// Collects the license texts of all third-party packages that are part of the installed programs.
//
//   node scripts/third-party-notices.mjs           writes THIRD-PARTY-NOTICES.txt
//   node scripts/third-party-notices.mjs --check   fails when the file is out of date
//
// Rust packages come from `cargo metadata` (normal dependencies of the four programs on Windows,
// no build or test tools), desktop packages from package-lock.json. The texts are read from the
// downloaded packages. Packages without a license file get the MIT text with their authors, or
// stop the script when MIT is not offered. No network access and no extra dependency.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const output = path.join(root, "THIRD-PARTY-NOTICES.txt");
const target = "x86_64-pc-windows-msvc";
const programs = ["nexusd", "nexus-cli", "nexus-mcp", "nexus-desktop"];
const licenseFile = /^(licen[cs]e|copying|unlicense|copyright|notice)/i;

// These packages ship without their license file; the named package has the same license text.
// alloc-no-stdlib comes from the same authors, cssparser uses the MPL-2.0 as well.
const sameTextAs = {
  "alloc-stdlib": "alloc-no-stdlib",
  selectors: "cssparser",
};

const mitText = (holders) => `MIT License

Copyright (c) ${holders}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense,
and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN
NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;

/** License files of a package folder. Where MIT is one of several choices, its text is enough. */
function textsOf(folder, license, holders) {
  const files = fs
    .readdirSync(folder, { withFileTypes: true })
    .flatMap((entry) =>
      entry.isDirectory() && /^licen[cs]es?$/i.test(entry.name)
        ? fs
            .readdirSync(path.join(folder, entry.name))
            .map((name) => path.join(entry.name, name))
        : entry.isFile() && licenseFile.test(entry.name)
          ? [entry.name]
          : [],
    )
    .filter((name) => fs.statSync(path.join(folder, name)).isFile())
    .sort();
  const choice =
    /\bOR\b|\//.test(license) &&
    !/\bAND\b/.test(license) &&
    /\bMIT\b/.test(license);
  const mit = files.filter((name) => /mit/i.test(path.basename(name)));
  const notices = files.filter((name) =>
    /^(notice|copyright)/i.test(path.basename(name)),
  );
  const chosen =
    choice && mit.length > 0 ? [...new Set([...mit, ...notices])] : files;
  const texts = chosen
    .map((name) => fs.readFileSync(path.join(folder, name), "utf8"))
    .map((text) =>
      text
        .replace(/^\uFEFF/, "")
        .replace(/\r\n?/g, "\n")
        .replace(/[ \t]+$/gm, "")
        .trim(),
    )
    .filter((text) => text.length > 0);
  if (texts.length > 0) return texts;
  if (/\bMIT\b/.test(license)) return [mitText(holders)];
  return null;
}

const metadata = JSON.parse(
  execFileSync(
    "cargo",
    [
      "metadata",
      "--format-version",
      "1",
      "--locked",
      "--filter-platform",
      target,
    ],
    {
      cwd: root,
      encoding: "utf8",
      maxBuffer: 256 * 1024 * 1024,
      stdio: ["ignore", "pipe", "ignore"],
    },
  ),
);
const packages = new Map(metadata.packages.map((entry) => [entry.id, entry]));
const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
const open = metadata.packages.filter(
  (entry) => entry.source === null && programs.includes(entry.name),
);
if (open.length !== programs.length)
  throw new Error("not all programs were found in the workspace");
const seen = new Set();
for (const queue = open.map((entry) => entry.id); queue.length > 0;) {
  const id = queue.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const dependency of nodes.get(id).deps) {
    if (dependency.dep_kinds.some((kind) => kind.kind === null))
      queue.push(dependency.pkg);
  }
}

const list = [];
const missing = [];
const borrowed = [];
const add = (name, version, license, url, folder, authors) => {
  const holders =
    authors.length > 0
      ? authors.map((author) => author.replace(/\s*<[^>]*>/, "")).join(", ")
      : `the ${name} authors`;
  const texts = textsOf(folder, license, holders);
  if (texts === null && sameTextAs[name] !== undefined)
    borrowed.push({ name, version, license, url });
  else if (texts === null) missing.push(`${name} ${version} (${license})`);
  else list.push({ name, version, license, url, texts });
};
for (const id of seen) {
  const entry = packages.get(id);
  if (entry.source === null) continue;
  const url =
    entry.repository ??
    entry.homepage ??
    `https://crates.io/crates/${entry.name}`;
  add(
    entry.name,
    entry.version,
    entry.license ?? "see text",
    url,
    path.dirname(entry.manifest_path),
    entry.authors,
  );
}

const desktop = path.join(root, "apps", "desktop");
const lock = JSON.parse(
  fs.readFileSync(path.join(desktop, "package-lock.json"), "utf8"),
);
for (const [location, entry] of Object.entries(lock.packages)) {
  if (
    location === "" ||
    entry.dev === true ||
    entry.devOptional === true ||
    entry.optional === true
  )
    continue;
  const folder = path.join(desktop, location);
  const manifest = JSON.parse(
    fs.readFileSync(path.join(folder, "package.json"), "utf8"),
  );
  const repository =
    typeof manifest.repository === "string"
      ? manifest.repository
      : manifest.repository?.url;
  const author =
    typeof manifest.author === "string"
      ? manifest.author
      : manifest.author?.name;
  add(
    manifest.name,
    manifest.version,
    manifest.license ?? "see text",
    (repository ?? manifest.homepage ?? "")
      .replace(/^git\+/, "")
      .replace(/\.git$/, ""),
    folder,
    author ? [author] : [],
  );
}
for (const entry of borrowed) {
  const source = list.find(
    (other) =>
      other.name === sameTextAs[entry.name] && other.license === entry.license,
  );
  if (source === undefined)
    missing.push(`${entry.name} ${entry.version} (${entry.license})`);
  else list.push({ ...entry, texts: source.texts });
}

// The bundled font is a file of this repository, not a package.
const fontLicense = path.join(desktop, "public", "fonts", "OFL.txt");
list.push({
  name: "Inter",
  version: "(font)",
  license: "OFL-1.1",
  url: "https://github.com/rsms/inter",
  texts: [fs.readFileSync(fontLicense, "utf8").replace(/\r\n?/g, "\n").trim()],
});
if (missing.length > 0) {
  console.error(`No license text for:\n  ${missing.join("\n  ")}`);
  process.exit(1);
}

const byName = (a, b) =>
  a.name < b.name ? -1 : a.name > b.name ? 1 : a.version < b.version ? -1 : 1;
list.sort(byName);
const groups = new Map();
for (const entry of list) {
  for (const text of entry.texts) {
    const key = text.replace(/\s+/g, " ");
    if (!groups.has(key)) groups.set(key, { text, users: [] });
    groups.get(key).users.push(`${entry.name} ${entry.version}`);
  }
}
const line = "=".repeat(96);
const result = [
  "THIRD-PARTY NOTICES",
  "",
  "NEXUS FS contains the following third-party packages. Their license texts follow the list.",
  "Generated by scripts/third-party-notices.mjs; do not edit by hand.",
  "",
  ...list.map(
    (entry) =>
      `- ${entry.name} ${entry.version} | ${entry.license} | ${entry.url}`,
  ),
  "",
  ...[...groups.values()].flatMap((group) => [
    line,
    `Used by: ${group.users.join(", ")}`,
    line,
    "",
    group.text,
    "",
  ]),
].join("\n");

if (process.argv.includes("--check")) {
  const current = fs.existsSync(output)
    ? fs.readFileSync(output, "utf8").replace(/\r\n/g, "\n")
    : "";
  if (current !== result) {
    console.error(
      "THIRD-PARTY-NOTICES.txt is out of date. Run: node scripts/third-party-notices.mjs",
    );
    process.exit(1);
  }
  console.log(`third-party notices: OK (${list.length} packages)`);
} else {
  fs.writeFileSync(output, result);
  console.log(
    `wrote ${path.relative(root, output)}: ${list.length} packages, ${groups.size} texts, ${(result.length / 1024).toFixed(0)} KiB`,
  );
}
