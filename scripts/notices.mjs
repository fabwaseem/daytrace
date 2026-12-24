// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Writes src-tauri/THIRD-PARTY.txt: every package that ends up in the installed app, with its licence.
// Run it after changing dependencies: node scripts/notices.mjs
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const found = new Map();
const texts = (dir, depth = 0) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((f) => {
    if (f.isDirectory() && depth > 0) return texts(join(dir, f.name), depth - 1);
    if (!f.isFile() || !/^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f.name)) return [];
    return [readFileSync(join(dir, f.name), "utf8").replace(/\r\n/g, "\n").trim()];
  });
const add = (name, version, licence, by, dir) =>
  found.set(`${name} ${version}`, {
    licence: licence || "see text",
    by,
    texts: texts(dir, name.endsWith("-src") ? 3 : 0),
  });

// Rust: what is linked on Windows, without build tools and tests.
const meta = JSON.parse(
  execFileSync(
    "cargo",
    ["metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"],
    { cwd: join(root, "src-tauri"), maxBuffer: 1 << 28 },
  ),
);
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const packages = new Map(meta.packages.map((p) => [p.id, p]));
const seen = new Set();
const walk = (id) => {
  if (seen.has(id)) return;
  seen.add(id);
  // Packages named -src are build tools on paper, but their C code ends up in the app.
  for (const d of nodes.get(id).deps)
    if (d.dep_kinds.some((k) => k.kind === null) || packages.get(d.pkg).name.endsWith("-src")) walk(d.pkg);
};
walk(meta.resolve.root);
for (const id of seen) {
  const p = packages.get(id);
  if (p.source)
    add(
      p.name,
      p.version,
      p.license,
      p.authors.map((a) => a.replace(/ *<[^>]*>/, "")).join(", "),
      dirname(p.manifest_path),
    );
}

// The page: runtime dependencies and theirs.
const visit = (name, from) => {
  let at = from;
  while (!existsSync(join(at, "node_modules", name, "package.json"))) {
    if (dirname(at) === at) return;
    at = dirname(at);
  }
  const dir = realpathSync(join(at, "node_modules", name));
  const p = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
  if (found.has(`${p.name} ${p.version}`)) return;
  add(p.name, p.version, p.license, typeof p.author === "string" ? p.author : p.author?.name, dir);
  for (const d of Object.keys(p.dependencies ?? {})) visit(d, dir);
};
const own = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
for (const d of [...Object.keys(own.dependencies), "tailwindcss"]) visit(d, root);

// Some packages name a licence but ship no text. They get the standard one, with the authors they name.
const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;
const all = [...found.values()].flatMap((p) => p.texts);
const mpl = all.find((t) => t.startsWith("Mozilla Public License"));
// Same family and authors as alloc-stdlib.
const bsd = found.get([...found.keys()].find((k) => k.startsWith("alloc-no-stdlib ")) ?? "")?.texts[0];
const missing = [];
for (const [name, p] of found) {
  if (p.texts.length) continue;
  const text = /MIT/.test(p.licence)
    ? `MIT License\n\nCopyright (c) ${p.by || `the authors of ${name}`}\n\n${MIT}`
    : p.licence === "MPL-2.0"
      ? mpl
      : name.startsWith("alloc-stdlib ")
        ? bsd
        : undefined;
  if (text) p.texts = [text];
  else missing.push(`${name} (${p.licence})`);
}

// Same text once, with everything it covers.
const list = [...found].sort(([a], [b]) => a.localeCompare(b));
const byText = new Map();
for (const [name, p] of list) for (const t of p.texts) byText.set(t, [...(byText.get(t) ?? []), name]);
const line = "=".repeat(78);
const out = [
  "Third-party software in Daytrace",
  "Each part stays under its own licence. The names come first, the licence texts after.",
  "",
  ...list.map(([n, p]) => `${n}: ${p.licence}${p.by ? `, by ${p.by}` : ""}`),
  ...[...byText].flatMap(([t, names]) => ["", line, names.join(", "), line, "", t]),
  "",
].join("\n");
writeFileSync(join(root, "src-tauri/THIRD-PARTY.txt"), out);

const kinds = new Map();
for (const [, p] of list) kinds.set(p.licence, (kinds.get(p.licence) ?? 0) + 1);
console.log(`${list.length} packages, ${byText.size} licence texts`);
console.log([...kinds].map(([k, n]) => `${n} x ${k}`).join("\n"));
console.log(`Still without a text: ${missing.join(", ") || "none"}`);
if (missing.length) process.exitCode = 1;
