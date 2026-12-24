// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { addDays, isoDate, parseDate, startOfWeek } from "./format.ts";
import type { Money, Report, ReportLine } from "./ipc.ts";

export type Preset = "week" | "lastWeek" | "month" | "lastMonth" | "year" | "custom";
export type Group = "day" | "project" | "client";

export function presetRange(p: Preset, today: string, weekStart: number): [string, string] | null {
  const d = parseDate(today);
  const [y, m] = [d.getFullYear(), d.getMonth()];
  const monday = startOfWeek(today, weekStart);
  switch (p) {
    case "week":
      return [monday, addDays(monday, 6)];
    case "lastWeek":
      return [addDays(monday, -7), addDays(monday, -1)];
    case "month":
      return [isoDate(new Date(y, m, 1, 12)), isoDate(new Date(y, m + 1, 0, 12))];
    case "lastMonth":
      return [isoDate(new Date(y, m - 1, 1, 12)), isoDate(new Date(y, m, 0, 12))];
    case "year":
      return [`${y}-01-01`, `${y}-12-31`];
    default:
      return null;
  }
}

export interface Bucket {
  from: string;
  to: string;
  label: string;
  parts: { projectId: number; ms: number }[];
  ms: number;
}

/** Days for up to six weeks, then weeks, then months. */
export function buckets(r: Report, weekStart: number): Bucket[] {
  const days = Math.round((parseDate(r.to).getTime() - parseDate(r.from).getTime()) / 86_400_000) + 1;
  const unit = days <= 42 ? "day" : days <= 200 ? "week" : "month";
  const keyOf = (date: string) =>
    unit === "day" ? date : unit === "week" ? startOfWeek(date, weekStart) : `${date.slice(0, 7)}-01`;
  const out: Bucket[] = [];
  const byKey = new Map<string, Bucket>();
  for (let d = r.from; d <= r.to; d = addDays(d, 1)) {
    const key = keyOf(d);
    let b = byKey.get(key);
    if (!b) {
      const date = parseDate(key);
      const label =
        unit === "month"
          ? date.toLocaleDateString("en-GB", { month: "short" })
          : unit === "week" || days > 8
            ? date.toLocaleDateString("en-GB", { day: "numeric", month: "short" })
            : date.toLocaleDateString("en-GB", { weekday: "short", day: "numeric" });
      b = { from: d, to: d, label, parts: [], ms: 0 };
      byKey.set(key, b);
      out.push(b);
    }
    b.to = d;
  }
  for (const l of r.lines) {
    const b = byKey.get(keyOf(l.date));
    if (!b) continue;
    b.ms += l.ms;
    const part = b.parts.find((p) => p.projectId === l.projectId);
    if (part) part.ms += l.ms;
    else b.parts.push({ projectId: l.projectId, ms: l.ms });
  }
  return out;
}

export function addMoney(list: Money[], minor: number, currency: string): void {
  if (minor === 0) return;
  const m = list.find((m) => m.currency === currency);
  if (m) m.minor += minor;
  else list.push({ currency, minor });
}

export type Row =
  | { kind: "head"; key: string; label: string; color: string | null; ms: number; amounts: Money[] }
  | { kind: "line"; key: string; line: ReportLine };

export function rows(r: Report, by: Group): Row[] {
  const groups = new Map<string, { head: Extract<Row, { kind: "head" }>; lines: ReportLine[] }>();
  for (const l of r.lines) {
    const key = by === "day" ? l.date : by === "project" ? `${l.projectId}` : `${l.clientId ?? 0}`;
    let g = groups.get(key);
    if (!g) {
      const label = by === "day" ? l.date : by === "project" ? l.project : l.client || "No client";
      g = {
        head: {
          kind: "head",
          key: `h${key}`,
          label,
          color: by === "project" ? l.color : null,
          ms: 0,
          amounts: [],
        },
        lines: [],
      };
      groups.set(key, g);
    }
    g.head.ms += l.ms;
    addMoney(g.head.amounts, l.amountMinor, l.currency);
    g.lines.push(l);
  }
  const list = [...groups.values()];
  if (by !== "day") list.sort((a, b) => b.head.ms - a.head.ms);
  return list.flatMap((g) => [
    g.head,
    ...g.lines.map((line, i): Row => ({ kind: "line", key: `${g.head.key}-${i}`, line })),
  ]);
}
