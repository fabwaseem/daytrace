// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Unpacks the WOFF files from @fontsource into the TTF files the PDF writer
// needs. WOFF is a TTF with each table deflated, so nothing is lost.
import { readFileSync, writeFileSync } from "node:fs";
import { inflateSync } from "node:zlib";

const jobs = [
  ["instrument-sans", "latin-400", "InstrumentSans-Regular"],
  ["instrument-sans", "latin-ext-400", "InstrumentSans-RegularExt"],
  ["instrument-sans", "latin-600", "InstrumentSans-SemiBold"],
  ["instrument-sans", "latin-ext-600", "InstrumentSans-SemiBoldExt"],
  ["spectral", "latin-400", "Spectral-Regular"],
  ["spectral", "latin-ext-400", "Spectral-RegularExt"],
];

for (const [pkg, file, out] of jobs) {
  const src = readFileSync(`node_modules/@fontsource/${pkg}/files/${pkg}-${file}-normal.woff`);
  const n = src.readUInt16BE(12);
  const tables = [];
  for (let i = 0; i < n; i++) {
    const o = 44 + i * 20;
    const [offset, comp, orig] = [src.readUInt32BE(o + 4), src.readUInt32BE(o + 8), src.readUInt32BE(o + 12)];
    const raw = src.subarray(offset, offset + comp);
    tables.push({
      tag: src.subarray(o, o + 4),
      sum: src.readUInt32BE(o + 16),
      data: comp < orig ? inflateSync(raw) : raw,
    });
  }
  const head = Buffer.alloc(12 + n * 16);
  src.copy(head, 0, 4, 8);
  const pow = Math.floor(Math.log2(n));
  head.writeUInt16BE(n, 4);
  head.writeUInt16BE(2 ** pow * 16, 6);
  head.writeUInt16BE(pow, 8);
  head.writeUInt16BE(n * 16 - 2 ** pow * 16, 10);
  const parts = [head];
  let at = head.length;
  tables.forEach((t, i) => {
    const o = 12 + i * 16;
    t.tag.copy(head, o);
    head.writeUInt32BE(t.sum, o + 4);
    head.writeUInt32BE(at, o + 8);
    head.writeUInt32BE(t.data.length, o + 12);
    const pad = Buffer.alloc((4 - (t.data.length % 4)) % 4);
    parts.push(t.data, pad);
    at += t.data.length + pad.length;
  });
  writeFileSync(`src-tauri/fonts/${out}.ttf`, Buffer.concat(parts));
}
