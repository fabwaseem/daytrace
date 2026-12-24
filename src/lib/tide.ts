// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Day } from "./ipc.ts";
import type { Line } from "./ledger.ts";

export const STEP = 5 * 60_000;
const BY_HAND = 62;

/** Softens the five-minute steps so the day reads as water, not as bars. */
export function smooth(v: number[]): number[] {
  const at = (i: number) => v[Math.min(v.length - 1, Math.max(0, i))] ?? 0;
  return v.map((_, i) => (at(i - 2) + 3 * at(i - 1) + 4 * at(i) + 3 * at(i + 1) + at(i + 2)) / 12);
}

/** A curve through the points that never overshoots them (monotone cubic). */
export function curve(points: [number, number][]): string {
  const n = points.length;
  const p0 = points[0];
  if (!p0 || n < 2) return "";
  const slope: number[] = [];
  for (let i = 0; i < n - 1; i++) {
    const [a, b] = [points[i] as [number, number], points[i + 1] as [number, number]];
    slope.push((b[1] - a[1]) / (b[0] - a[0] || 1));
  }
  const tangent = points.map((_, i) => {
    const [l, r] = [slope[i - 1], slope[i]];
    if (l === undefined) return r ?? 0;
    if (r === undefined) return l;
    return l * r <= 0 ? 0 : (2 * l * r) / (l + r);
  });
  let d = `M${p0[0].toFixed(1)} ${p0[1].toFixed(1)}`;
  for (let i = 0; i < n - 1; i++) {
    const [a, b] = [points[i] as [number, number], points[i + 1] as [number, number]];
    const h = (b[0] - a[0]) / 3;
    d += `C${(a[0] + h).toFixed(1)} ${(a[1] + (tangent[i] ?? 0) * h).toFixed(1)} ${(b[0] - h).toFixed(1)} ${(b[1] - (tangent[i + 1] ?? 0) * h).toFixed(1)} ${b[0].toFixed(1)} ${b[1].toFixed(1)}`;
  }
  return d;
}

type Stop = [hour: number, light: string, dark: string];
/** The sky by the hour. */
export const SKY: Stop[] = [
  [0, "#c3cfe0", "#121b29"],
  [4.5, "#cdd3e3", "#1a2436"],
  [6.2, "#ecd3c8", "#43394a"],
  [7.5, "#f3e3cf", "#4b4750"],
  [9.5, "#e6eeea", "#33495a"],
  [13, "#d9ebf0", "#2c4a5b"],
  [16, "#e2ebe6", "#30485a"],
  [18, "#f1ddc6", "#4d434e"],
  [19.5, "#e6c6c3", "#463850"],
  [21, "#cbcbde", "#1f2940"],
  [24, "#c3cfe0", "#121b29"],
];

/** Where the water stands: its filled shape and its crest. */
export function waterShape(
  day: Day,
  lines: Line[],
  [lo, hi]: [number, number],
  { width, height, base, top }: { width: number; height: number; base: number; top: number },
): [water: string, crest: string] {
  if (width === 0) return ["", ""];
  // Time assigned without recorded use, such as a meeting, still shows as water.
  const tide = [...day.tide];
  for (const l of lines) {
    if (!l.entry?.projectId) continue;
    const last = Math.min(tide.length, Math.ceil((l.end - day.start) / STEP));
    for (let i = Math.floor((l.start - day.start) / STEP); i < last; i++)
      tide[i] = Math.max(BY_HAND, tide[i] ?? 0);
  }
  const level = smooth(tide);
  const pts: [number, number][] = [];
  for (let i = 0; i < level.length; i++) {
    const t = day.start + (i + 0.5) * STEP;
    if (t < lo - STEP || t > hi + STEP) continue;
    pts.push([((t - lo) / (hi - lo)) * width, base - ((level[i] ?? 0) / 100) * (base - top)]);
  }
  const line = curve(pts);
  const [a, b] = [pts[0], pts.at(-1)];
  return a && b ? [`${line}L${b[0]} ${height}L${a[0]} ${height}Z`, line] : ["", ""];
}
