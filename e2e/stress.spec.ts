// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Long names, a year of time and every size the interface has to fit.
import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import type { Day, Desk, Due, Report } from "../src/lib/ipc.ts";
import { ask, connect, disconnect, setting, tab } from "./app.ts";
import { root } from "./env.mjs";

let page: Page;
const out = resolve(root, ".fixtures/stress");
const iso = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const LONG =
  "Donaudampfschifffahrtsgesellschaft Hauptniederlassung Regensburg, Redesign of the booking portal";
const COLORS = ["azurite", "malachite", "ochre", "rhodonite", "lapis", "carnelian", "olivine", "amethyst"];

test.beforeAll(async () => {
  mkdirSync(out, { recursive: true });
  page = await connect();
});
test.afterAll(disconnect);

test("Windows finds our maximise button, so snap layouts appear", () => {
  const pid = execFileSync(
    "pwsh",
    [
      "-NoProfile",
      "-Command",
      '(Get-NetTCPConnection -State Listen -LocalPort 9337).OwningProcess | Select-Object -First 1 | % { (Get-CimInstance Win32_Process -Filter "ProcessId=$_").ParentProcessId }',
    ],
    { encoding: "utf8" },
  ).trim();
  const said = execFileSync("pwsh", ["-NoProfile", "-File", resolve(root, "e2e/native.ps1"), pid], {
    encoding: "utf8",
  }).trim();
  // On top of the page, says "maximise button" (9), and a click maximises and restores.
  expect(said).toBe("True 9 False True False");
});

test("a year of time is stored", async () => {
  test.setTimeout(100_000);
  if (await page.getByRole("button", { name: "Start recording" }).isVisible()) {
    await page.getByRole("switch", { name: "Start with Windows" }).click();
    await page.getByRole("button", { name: "Start recording" }).click();
  }
  const made = await page.evaluate(
    async ([LONG, COLORS]) => {
      const call = (
        window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<number> } }
      ).__TAURI_INTERNALS__.invoke;
      const rounding = { mode: "nearest", minutes: 15, scope: "day" };
      const projects: number[] = [];
      for (let i = 0; i < 40; i++) {
        const client = i % 4 ? null : i;
        const clientId =
          client === null
            ? null
            : await call("save_client", {
                client: {
                  id: null,
                  name: `${i ? "Client" : LONG} ${i}`,
                  rateMinor: 12_345_67,
                  currency: "EUR",
                  archived: false,
                },
              });
        projects.push(
          await call("save_project", {
            project: {
              id: null,
              clientId,
              name: i % 5 ? `Project ${i}` : `${LONG} ${i}`,
              color: COLORS[i % COLORS.length],
              rateMinor: null,
              currency: "EUR",
              billable: true,
              budgetKind: "hours",
              budgetValue: 36_000_000,
              budgetPeriod: "total",
              rounding,
              archived: false,
            },
          }),
        );
      }
      let n = 0;
      const start = new Date();
      start.setHours(0, 0, 0, 0);
      const began = performance.now();
      for (let d = 1; d <= 330; d++) {
        const day = new Date(start);
        day.setDate(day.getDate() - d);
        const count = d === 1 ? 70 : 8;
        const step = d === 1 ? 10 : 60;
        const items = Array.from({ length: count }, (_, i) => ({
          start: day.getTime() + (8 * 60 + i * step) * 60_000,
          end: day.getTime() + (8 * 60 + (i + 1) * step) * 60_000,
          projectId: projects[(i * 7 + d) % projects.length],
          taskId: null,
          note: i % 3 ? "" : `${LONG}. A long note about what was done.`,
        }));
        await call("assign", { items });
        n += count;
      }
      return [n, Math.round(performance.now() - began)];
    },
    [LONG, COLORS] as const,
  );
  console.log(`${made[0]} entries in ${made[1]} ms`);
  await page.reload();
});

test("a year is quick to read", async () => {
  const d = new Date();
  const yesterday = new Date(d.getTime() - 86_400_000);
  const timed = async <T>(what: string, run: () => Promise<T>) => {
    const t = Date.now();
    const v = await run();
    console.log(`${what}: ${Date.now() - t} ms`);
    return [v, Date.now() - t] as const;
  };
  const query = {
    from: iso(new Date(d.getTime() - 340 * 86_400_000)),
    to: iso(d),
    clientId: null,
    projectId: null,
    billableOnly: false,
  };
  const [report, ms] = await timed("report over a year", () => ask<Report>(page, "report", { query }));
  expect(report.lines.length).toBeGreaterThan(2000);
  expect(ms).toBeLessThan(1500);
  const [day, dayMs] = await timed("one full day", () => ask<Day>(page, "day", { day: iso(yesterday) }));
  expect(day.entries).toHaveLength(70);
  expect(dayMs).toBeLessThan(300);
  const [due, dueMs] = await timed("never billed, over a year", () =>
    ask<Due[]>(page, "due", { until: iso(d) }),
  );
  expect(due.length).toBeGreaterThan(8);
  expect(dueMs).toBeLessThan(3000);
  const most = due.reduce((a, b) => (b.ms > a.ms ? b : a));
  const [desk, deskMs] = await timed("its longest timesheet", () =>
    ask<Desk>(page, "desk", { clientId: most.clientId, until: iso(d) }),
  );
  console.log(`${desk.lines.length} lines`);
  expect(deskMs).toBeLessThan(6000);
  for (const format of ["csv", "xlsx", "pdf"]) {
    const [, t] = await timed(`${format} of a year`, () =>
      ask(page, "export_report", { query, format, options: null }),
    );
    // The debug build writes PDFs about ten times slower than the one people get.
    expect(t).toBeLessThan(20_000);
  }
});

/** Text that is cut off without "…", and anything sticking out of the window. */
const faults = () =>
  page.evaluate(() => {
    const bad: string[] = [];
    const [w, h] = [window.innerWidth, window.innerHeight];
    if (document.documentElement.scrollWidth > w) bad.push("the page scrolls sideways");
    for (const e of document.querySelectorAll<HTMLElement>("body *")) {
      if (e.closest("svg,[aria-hidden=true],.sr-only")) continue;
      const r = e.getBoundingClientRect();
      const s = getComputedStyle(e);
      if (r.width < 1 || r.height < 1 || s.visibility === "hidden" || s.clipPath !== "none") continue;
      const own = [...e.childNodes].some((c) => c.nodeType === 3 && c.textContent?.trim());
      const name = `${e.tagName.toLowerCase()} "${(e.textContent ?? "").slice(0, 40).replaceAll("\n", " ")}"`;
      let clip: HTMLElement | null = e.parentElement;
      while (clip && !/auto|scroll/.test(getComputedStyle(clip).overflowY + getComputedStyle(clip).overflowX))
        clip = clip.parentElement;
      if (!clip && (r.right > w + 1 || r.left < -1 || r.bottom > h + 1))
        bad.push(`outside the window: ${name}`);
      if (
        own &&
        s.overflow === "hidden" &&
        s.textOverflow !== "ellipsis" &&
        e.scrollWidth > e.clientWidth + 1 &&
        s.webkitLineClamp === "none"
      )
        bad.push(`cut off: ${name}`);
      if (own && s.display !== "inline" && s.overflow === "visible" && e.scrollWidth > e.clientWidth + 2)
        bad.push(`spills over: ${name}`);
      if (e.matches("button") && r.height > 60 && own) bad.push(`wrapped button: ${name}`);
    }
    return [...new Set(bad)];
  });

const SIZES = [
  { name: "1024x700", width: 1024, height: 700, scale: 1 },
  { name: "1440x900", width: 1440, height: 900, scale: 1 },
  { name: "2560x1440", width: 2560, height: 1440, scale: 1 },
  // A 1536 x 1050 window at 150%.
  { name: "150pc", width: 1024, height: 700, scale: 1.5 },
];
for (const size of SIZES) {
  test(`nothing clips at ${size.name}`, async () => {
    test.setTimeout(60_000);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: size.width,
      height: size.height,
      deviceScaleFactor: size.scale,
      mobile: false,
    });
    const found: string[] = [];
    const look = async (what: string) => {
      await page.waitForTimeout(260);
      found.push(...(await faults()).map((f) => `${what}: ${f}`));
      await page.screenshot({ path: resolve(out, `${size.name}-${what}.png`) });
    };
    await tab(page, "Day");
    await page.keyboard.press("t");
    await page.keyboard.press("ArrowLeft");
    await expect(page.getByRole("option").nth(3)).toBeVisible();
    await page.getByRole("option").nth(3).click();
    await look("day");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog")).toBeVisible();
    await look("assign");
    await page.keyboard.press("Escape");
    await tab(page, "Week");
    await expect(page.getByRole("list", { name: "Days" })).toBeVisible();
    await look("week");
    await tab(page, "Timesheets");
    await expect(page.getByRole("textbox", { name: /^Description of/ }).first()).toBeVisible();
    await look("bill");
    await tab(page, "Review");
    await look("review");
    await tab(page, "Reports");
    await page.getByRole("combobox", { name: "Period" }).click();
    await page.getByRole("option", { name: "This year" }).click();
    await expect(page.getByRole("table")).toBeVisible();
    await expect(page.getByRole("button", { name: /billable without a rate$/ })).toBeVisible();
    await look("reports");
    await page.getByRole("button", { name: "By project" }).click();
    await look("reports-project");
    await page.getByRole("button", { name: "By day" }).click();
    await page.getByRole("button", { name: "Export" }).click();
    await page.getByRole("menuitem", { name: "PDF timesheet…" }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    await look("sheet");
    await page.keyboard.press("Escape");
    await tab(page, "Projects");
    await page
      .getByRole("button", { name: /^Donau/ })
      .first()
      .click();
    await look("projects");
    await tab(page, "Rules");
    await look("rules");
    for (const t of ["General", "Privacy", "Calendar", "Data", "About"]) {
      await setting(page, t);
      await look(`settings-${t.split(" ")[0]?.toLowerCase()}`);
    }
    await page.keyboard.press("Control+k");
    await look("palette");
    await page.keyboard.press("Escape");
    await cdp.send("Emulation.clearDeviceMetricsOverride");
    await cdp.detach();
    expect(found).toEqual([]);
  });
}
