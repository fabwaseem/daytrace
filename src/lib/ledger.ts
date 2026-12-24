// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Joins what was recorded (blocks) with what was decided (entries) into the
// lines of the day. No two lines ever cover the same minute.
import type { Block, CalendarEvent, Day, Entry } from "./ipc.ts";

export interface Line {
  key: string;
  start: number;
  end: number;
  /** Time to show: in use for untouched blocks, the whole span otherwise. */
  ms: number;
  entry: Entry | null;
  block: Block | null;
  kind: "entry" | "work" | "private" | "away" | "paused";
}

const SHORTEST = 60_000;

const overlap = (a: { start: number; end: number }, b: { start: number; end: number }) =>
  Math.min(a.end, b.end) - Math.max(a.start, b.start);

/** The block that covers most of a stretch. */
export function mainBlock(blocks: Block[], span: { start: number; end: number }): Block | null {
  let best: Block | null = null;
  let most = 0;
  for (const b of blocks) {
    const ms = overlap(b, span) * (b.kind === "work" ? 1 : 0.25);
    if (ms > most) {
      best = b;
      most = ms;
    }
  }
  return best;
}

export function ledger(day: Day): Line[] {
  const lines: Line[] = [];
  const entries = [...day.entries].sort((a, b) => a.start - b.start);
  for (const e of entries) {
    const start = Math.max(e.start, day.start);
    const end = Math.min(e.end, day.end);
    lines.push({
      key: `e${e.id}`,
      start,
      end,
      ms: end - start,
      entry: e,
      block: mainBlock(day.blocks, { start, end }),
      kind: "entry",
    });
  }

  for (const b of day.blocks) {
    let at = b.start;
    const pieces: [number, number][] = [];
    for (const e of entries) {
      if (e.end <= at || e.start >= b.end) continue;
      if (e.start > at) pieces.push([at, e.start]);
      at = Math.max(at, e.end);
    }
    if (at < b.end) pieces.push([at, b.end]);
    for (const [start, end] of pieces) {
      const whole = start === b.start && end === b.end;
      if (end - start < SHORTEST) continue;
      lines.push({
        key: `b${start}`,
        start,
        end,
        ms: whole && b.activeMs > 0 ? b.activeMs : end - start,
        entry: null,
        block: b,
        kind: b.kind,
      });
    }
  }
  lines.sort((a, b) => a.start - b.start);

  // Breaks before the first and after the last work of the day say nothing.
  const matters = (l: Line) => l.kind === "entry" || l.kind === "work" || l.kind === "private";
  const first = lines.findIndex(matters);
  if (first < 0) return [];
  return lines.slice(first, lines.findLastIndex(matters) + 1);
}

/** Work still waiting for a decision, plus breaks that were really meetings. */
export function toReview(day: Day): Line[] {
  return ledger(day).filter(
    (l) =>
      l.kind === "work" || l.kind === "private" || (l.kind === "away" && meetingFor(day.events, l) !== null),
  );
}

/** A calendar event that fills at least half of a stretch. */
export function meetingFor(
  events: CalendarEvent[],
  span: { start: number; end: number },
): CalendarEvent | null {
  let best: CalendarEvent | null = null;
  let most = (span.end - span.start) / 2;
  for (const e of events) {
    const ms = overlap(e, span);
    if (ms >= most) {
      best = e;
      most = ms;
    }
  }
  return best;
}

/** The hours worth showing: the busy part of the day with some air around it. */
export function visibleRange(day: Day, wholeDay: boolean, now: number): [number, number] {
  if (wholeDay) return [day.start, day.end];
  const hour = 3_600_000;
  const spans = [
    ...day.blocks.filter((b) => b.kind !== "away" && b.kind !== "paused"),
    ...day.entries,
    ...day.events,
  ];
  let lo = day.start + 8 * hour;
  let hi = day.start + 18 * hour;
  for (const s of spans) {
    lo = Math.min(lo, s.start - hour / 4);
    hi = Math.max(hi, s.end + hour / 4);
  }
  if (now > day.start && now < day.end) hi = Math.max(hi, now + hour / 4);
  lo = day.start + Math.floor((lo - day.start) / hour) * hour;
  hi = day.start + Math.ceil((hi - day.start) / hour) * hour;
  return [Math.max(day.start, lo), Math.min(day.end, hi)];
}
