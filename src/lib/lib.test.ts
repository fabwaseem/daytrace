// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { describe, expect, it } from "vitest";
import { addDays, hm, money, parseAmount, parseHours, parseTime, startOfWeek } from "./format.ts";
import type { Block, Day, Entry } from "./ipc.ts";
import { ledger, meetingFor, toReview, visibleRange } from "./ledger.ts";
import { curve, smooth } from "./tide.ts";

const MIN = 60_000;
const block = (start: number, end: number, kind: Block["kind"] = "work"): Block => ({
  kind,
  start: start * MIN,
  end: end * MIN,
  activeMs: kind === "work" ? (end - start) * MIN : 0,
  label: "Editor",
  title: "",
  apps: [],
  titles: [],
  suggestedProject: null,
  suggestedTask: null,
  suggestedRule: null,
});
const entry = (id: number, start: number, end: number): Entry => ({
  id,
  start: start * MIN,
  end: end * MIN,
  projectId: 1,
  taskId: null,
  note: "",
  billable: true,
  rateMinor: 0,
  byRule: null,
  currency: "EUR",
});
const day = (blocks: Block[], entries: Entry[] = []): Day => ({
  date: "2026-05-04",
  start: 0,
  end: 1440 * MIN,
  activeMs: 0,
  assignedMs: 0,
  openMs: 0,
  blocks,
  entries,
  events: [],
  clockChanges: [],
  focusSessions: [],
  tide: [],
});
const spans = (d: Day) => ledger(d).map((l) => [l.kind, l.start / MIN, l.end / MIN]);

describe("ledger", () => {
  it("cuts blocks around entries without overlap", () => {
    const d = day([block(0, 60), block(60, 120)], [entry(1, 20, 80)]);
    expect(spans(d)).toEqual([
      ["work", 0, 20],
      ["entry", 20, 80],
      ["work", 80, 120],
    ]);
  });
  it("drops breaks at the edges but keeps those in between", () => {
    const d = day([
      block(0, 480, "away"),
      block(480, 500),
      block(500, 560, "away"),
      block(560, 600),
      block(600, 1440, "away"),
    ]);
    expect(spans(d).map((s) => s[0])).toEqual(["work", "away", "work"]);
  });
  it("is empty for a day without work", () => {
    expect(ledger(day([block(0, 1440, "away")]))).toEqual([]);
  });
  it("reviews a break only when the calendar explains it", () => {
    const d = day([block(480, 500), block(500, 560, "away"), block(560, 600)]);
    expect(toReview(d)).toHaveLength(2);
    d.events = [{ id: 1, title: "Site visit", start: 500 * MIN, end: 550 * MIN }];
    expect(toReview(d)).toHaveLength(3);
    expect(meetingFor(d.events, { start: 540 * MIN, end: 600 * MIN })).toBeNull();
  });
  it("shows whole hours around the busy part", () => {
    const d = day([block(425, 500), block(1090, 1100)]);
    expect(visibleRange(d, false, 0).map((t) => t / MIN / 60)).toEqual([6, 19]);
    expect(visibleRange(d, true, 0)).toEqual([0, 1440 * MIN]);
  });
});

describe("format", () => {
  it("formats durations and money", () => {
    expect(hm(5_400_000)).toBe("1:30");
    expect(hm(59.6 * MIN)).toBe("1:00");
    expect(money(123_450, "EUR")).toBe("€1,234.50");
    expect(money(5_000, "JPY")).toContain("5,000");
  });
  it("reads amounts and times as people type them", () => {
    expect(parseAmount("95,50", "EUR")).toBe(9_550);
    expect(parseAmount("95", "JPY")).toBe(95);
    expect(parseAmount("abc", "EUR")).toBeNull();
    expect(parseTime("905")).toBe(545);
    expect(parseTime("17")).toBe(1020);
    expect(parseTime("25:00")).toBeNull();
    expect(parseTime("9:05 PM")).toBe(1265);
    expect(parseTime("12:10 am")).toBe(10);
    expect(parseTime("12 pm")).toBe(720);
    expect(parseTime("13:00 pm")).toBeNull();
  });
  it("handles weeks and month ends", () => {
    expect(addDays("2026-02-28", 1)).toBe("2026-03-01");
    expect(startOfWeek("2026-12-24", 1)).toBe("2026-12-21");
    expect(startOfWeek("2026-12-24", 7)).toBe("2026-12-20");
    expect(startOfWeek("2026-12-21", 1)).toBe("2026-12-21");
  });
});

describe("tide", () => {
  it("smooths without inventing water", () => {
    expect(smooth([0, 0, 0])).toEqual([0, 0, 0]);
    expect(Math.max(...smooth([0, 100, 100, 100, 100, 0]))).toBeLessThanOrEqual(100);
  });
  it("draws a finite path", () => {
    expect(
      curve([
        [0, 1],
        [10, 5],
        [20, 5],
        [30, 0],
      ]),
    ).toMatch(/^M0\.0 1\.0(C[\d. -]+)+$/);
    expect(curve([])).toBe("");
  });
});

it("hours are read the way people write them", () => {
  const h = 3_600_000;
  expect(parseHours("6.5")).toBe(6.5 * h);
  expect(parseHours("6,5")).toBe(6.5 * h);
  expect(parseHours("6:30")).toBe(6.5 * h);
  expect(parseHours("0")).toBe(0);
  for (const bad of ["", "abc", "25", "6:75", "-1"]) expect(parseHours(bad)).toBeNull();
});
