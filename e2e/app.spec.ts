// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import type {
  Day,
  Desk,
  Due,
  Entry,
  Project,
  Proof,
  Report,
  Rule,
  Sent,
  Status,
  Worth,
} from "../src/lib/ipc.ts";
import { ask, connect, disconnect, setting, tab } from "./app.ts";
import { data, files } from "./env.mjs";

let page: Page;
const problems: string[] = [];
const iso = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const today = () => iso(new Date());
const day = () => ask<Day>(page, "day", { day: today() });
const toast = (text: string | RegExp) =>
  expect(page.getByRole("status").getByText(text).last()).toBeVisible();
const read = (name: string) => readFileSync(resolve(files, name));

test.beforeAll(async () => {
  page = await connect();
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
});
test.afterAll(disconnect);

test("nothing is recorded before the welcome screen is answered", async () => {
  await expect(page.getByRole("heading", { name: "Your day, written down for you" })).toBeVisible();
  await page.waitForTimeout(2500);
  expect((await ask<Status>(page, "status")).mode).toBe("off");
  expect((await day()).activeMs).toBe(0);
  await page.getByRole("switch", { name: "Start with Windows" }).click();
  await page.getByRole("button", { name: "Start recording" }).click();
  await expect(page.getByRole("heading", { name: "The tide is coming in" })).toBeVisible();
  await expect.poll(async () => (await ask<Status>(page, "status")).mode).toBe("recording");
});

test("sample data is labelled and separate", async () => {
  await page.getByRole("button", { name: "Look at sample data" }).click();
  await expect(page.getByText("Every name here is invented")).toBeVisible();
  await expect(page.getByRole("option").first()).toBeVisible();
  const d = await day();
  expect(d.activeMs).toBeGreaterThan(4 * 3_600_000);
  expect(d.clockChanges).toEqual([]);
});

test("a stretch dragged on the strip is assigned, and undone", async () => {
  const box = await page.getByTestId("strip").boundingBox();
  if (!box) throw new Error("no strip");
  const y = box.y + box.height / 2;
  await page.mouse.move(box.x + box.width * 0.3, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.36, y, { steps: 6 });
  await page.mouse.move(box.x + box.width * 0.4, y, { steps: 4 });
  await page.mouse.up();
  const dialog = page.getByRole("dialog", { name: "Assign time" });
  await expect(dialog).toBeVisible();
  await dialog.getByLabel("Note").fill("Dragged");
  await dialog.getByRole("combobox").focus();
  await page.keyboard.type("brand");
  await page.keyboard.press("Enter");
  await expect(dialog).toBeHidden();
  await toast(/assigned to Brand refresh/);
  const made = (await day()).entries.find((e) => e.note === "Dragged");
  expect(made).toBeTruthy();
  expect(((made?.start ?? 1) / 60_000) % 1).toBe(0);
  await page.keyboard.press("Control+z");
  await toast(/^Undone/);
  expect((await day()).entries).toHaveLength(0);
  await page.keyboard.press("Control+y");
  await toast(/^Done again/);
  expect((await day()).entries).toHaveLength(1);
  await page.keyboard.press("Control+z");
  await expect.poll(async () => (await day()).entries.length).toBe(0);
});

test("the strip works from the keyboard", async () => {
  await page.getByTestId("strip").focus();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Shift+ArrowRight");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Assign time" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("lines: arrow keys, accept, change, remove", async () => {
  await tab(page, "Day");
  // The keys must also work after a click into the list.
  await page.getByRole("option").nth(1).click();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("a");
  await toast(/assigned to Office/);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Change entry" });
  await dialog.getByLabel("From", { exact: true }).fill("nonsense");
  await expect(dialog.getByText("Use times like 9:05.")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Save" })).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await page.keyboard.press("Delete");
  await toast("Assignment removed");
  expect((await day()).entries).toHaveLength(0);
});

test("the whole day is reviewed from the keyboard in under a minute", async () => {
  await page.keyboard.press("Control+2");
  await expect(page.getByRole("heading", { name: /^How many hours did you work for clients/ })).toBeVisible();
  const began = Date.now();
  await page.keyboard.type("lots");
  await expect(page.getByText("Use hours like 6.5 or 6:30.")).toBeVisible();
  await page.keyboard.press("Control+a");
  await page.keyboard.type("1:30"); // from memory
  await page.keyboard.press("Enter");
  await expect(page.getByText(/^8 blocks left/)).toBeVisible();
  await page.keyboard.press("Enter"); // the suggestion
  await expect(page.getByText(/^7 blocks left/)).toBeVisible();
  await page.keyboard.press("ArrowRight"); // skip
  await page.keyboard.press("ArrowLeft"); // and back
  await page.keyboard.press("Tab");
  await page.keyboard.type("Planning call");
  await page.keyboard.press("Escape");
  await page.keyboard.type("patient");
  await page.keyboard.press("Enter"); // by name
  await expect(page.getByText(/^6 blocks left/)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByText(/^5 blocks left/)).toBeVisible();
  await page.keyboard.press("0"); // not work
  await expect(page.getByText(/^4 blocks left/)).toBeVisible();
  await page.keyboard.press("Control+Enter"); // the remaining suggestions
  await expect(page.getByText(/^1 block left/)).toBeVisible();
  await page.keyboard.press("1"); // by number
  await expect(page.getByRole("heading", { name: "The day is accounted for" })).toBeVisible();
  expect(Date.now() - began).toBeLessThan(60_000);
  await expect(page.getByText(/From memory you had 1:30, so .* would have been lost/)).toBeVisible();
  const d = await day();
  expect(d.openMs).toBeLessThan(60_000);
  expect(d.entries.some((e) => e.note === "Planning call")).toBe(true);
  const sorted = [...d.entries].sort((a, b) => a.start - b.start);
  sorted.forEach((e, i) => {
    const next = sorted[i + 1];
    if (next) expect(next.start).toBeGreaterThanOrEqual(e.end);
  });
});

test("the week shows what is earned, waiting and found", async () => {
  await page.keyboard.press("Control+3");
  await expect(page.getByRole("list", { name: "Days" }).getByRole("listitem")).toHaveCount(7);
  const at = new Date();
  const back = (n: number) => iso(new Date(at.getFullYear(), at.getMonth(), at.getDate() - n, 12));
  const from = back((at.getDay() + 6) % 7);
  const w = await ask<Worth>(page, "worth", { from, to: today() });
  const r = await ask<Report>(page, "report", {
    query: { from, to: today(), clientId: null, projectId: null, billableOnly: false },
  });
  expect(w.earned).toEqual(r.amounts); // the same figures as in the reports
  expect(w.days.flatMap((d) => d.earned).reduce((n, m) => n + m.minor, 0)).toBe(
    r.amounts.reduce((n, m) => n + m.minor, 0),
  );
  const proof = await ask<Proof>(page, "proof", { day: null });
  expect(proof.days).toBeGreaterThan(3);
  await expect(page.getByText(/more client time than you would have written down/)).toBeVisible();
});

test("a proven rule takes over, and one correction makes it ask again", async () => {
  await page.keyboard.press("Control+2");
  const offer = page.getByRole("region", { name: "Rule that can take over" });
  await offer.getByRole("button", { name: "Let it assign" }).click();
  await toast("This rule now assigns by itself");
  const auto = () => ask<Rule[]>(page, "rules").then((l) => l.filter((r) => r.auto));
  expect(await auto()).toHaveLength(1);
  const rule = (await auto())[0];
  // Free what that rule stands for this week. Only blocks that are clearly its own come back.
  const week = async () => {
    const at = new Date();
    const days = Array.from({ length: 7 }, (_, n) =>
      iso(new Date(at.getFullYear(), at.getMonth(), at.getDate() - n, 12)),
    );
    const all = await Promise.all(days.map((d) => ask<Day>(page, "day", { day: d })));
    return all.flatMap((d) => d.entries);
  };
  for (const e of (await week()).filter((e) => e.projectId === rule?.projectId))
    await ask(page, "delete_entry", { id: e.id });
  await tab(page, "Day");
  await page.keyboard.press("Control+3");
  await toast(/assigned by your rules/);
  const mine = (await week()).find((e) => e.byRule === rule?.id);
  expect(mine).toBeTruthy();
  await ask(page, "assign", { items: [{ start: mine?.start, end: mine?.end, projectId: null, note: "" }] });
  await tab(page, "Rules");
  await tab(page, "Day");
  const other = (await ask<Project[]>(page, "projects")).find((p) => p.id !== rule?.projectId);
  await ask(page, "assign", {
    items: [{ start: mine?.start, end: mine?.end, projectId: other?.id, note: "" }],
  });
  expect(await auto()).toHaveLength(0);
});

test("corrections become visible, editable rules", async () => {
  await tab(page, "Rules");
  const learned = (await ask<Rule[]>(page, "rules")).filter((r) => r.learned);
  expect(learned.length).toBeGreaterThan(0);
  await expect(page.getByText(/^Learned/).first()).toBeVisible();
  await page.getByRole("button", { name: "Rule", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "New rule" });
  await dialog.getByLabel("Title contains").fill("quarterly");
  await dialog.getByRole("button", { name: "Save rule" }).click();
  await expect(page.getByText("“quarterly”")).toBeVisible();
  const row = page.getByRole("row", { name: /quarterly/ });
  await row.getByRole("switch", { name: "Use this rule" }).click();
  await toast("Rule off");
  await row.getByRole("button", { name: "Delete rule" }).click();
  await expect(page.getByText("“quarterly”")).toBeHidden();
});

test("reports add up and export to CSV, Excel and PDF", async () => {
  await tab(page, "Reports");
  await expect(page.getByRole("table", { name: "Report lines" })).toBeVisible();
  for (const by of ["By project", "By client", "By day"])
    await page.getByRole("button", { name: by }).click();
  const query = {
    from: `${today().slice(0, 8)}01`,
    to: today(),
    clientId: null,
    projectId: null,
    billableOnly: false,
  };
  const r = await ask<Report>(page, "report", { query });
  expect(r.lines.reduce((n, l) => n + l.ms, 0)).toBe(r.totalMs);
  expect(r.lines.reduce((n, l) => n + l.amountMinor, 0)).toBe(r.amounts.reduce((n, a) => n + a.minor, 0));
  const name = (ext: string) => readdirSync(files).find((f) => f.endsWith(ext)) ?? "";
  for (const [item, ext] of [
    ["CSV file…", ".csv"],
    ["Excel workbook…", ".xlsx"],
    ["PDF timesheet…", ".pdf"],
  ] as const) {
    await page.getByRole("button", { name: "Export" }).click();
    await page.getByRole("menuitem", { name: item }).click();
    if (ext === ".pdf") {
      const sheet = page.getByRole("dialog", { name: "Timesheet" });
      await sheet.getByLabel("From").fill("Mara Lind Consulting");
      await sheet.getByLabel("Your address and tax number").fill("Quay 4, Example Town");
      await sheet.getByLabel("Reference").fill("PO 4471");
      await sheet.getByRole("button", { name: "Save PDF…" }).click();
      await expect(sheet).toBeHidden();
    }
    await expect.poll(() => name(ext), { timeout: 15_000 }).not.toBe("");
    await toast(new RegExp(`^Saved .*\\${ext}`));
  }
  await expect(page.getByRole("button", { name: "Show in folder" }).last()).toBeVisible();
  expect(read(name(".csv")).toString("utf8")).toContain("Booking site");
  expect(read(name(".xlsx")).subarray(0, 2).toString()).toBe("PK");
  expect(read(name(".pdf")).subarray(0, 5).toString()).toBe("%PDF-");
});

test("work that was never billed is found, and goes out once without private details", async () => {
  await tab(page, "Timesheets");
  const until = today();
  const due = () => ask<Due[]>(page, "due", { until });
  const before = await due();
  const harbour = before.find((d) => d.client === "Harbour & Finch");
  // The sample has one sheet that went out with a piece missing.
  expect(harbour?.lateMs).toBeGreaterThan(0);
  await page
    .getByRole("complementary", { name: "Clients" })
    .getByRole("button", { name: /^Harbour & Finch/ })
    .click();
  await expect(page.getByText("Missed on the last timesheet").first()).toBeVisible();
  const desk = () => ask<Desk>(page, "desk", { clientId: harbour?.clientId, until });
  const first = await desk();
  expect(first.ms).toBe(harbour?.ms);
  expect(first.lines.some((l) => l.text !== "")).toBe(true);
  // Mail subjects are left out, and nothing left out is in the text.
  const kept = first.lines.flatMap((l) => l.leftOut);
  expect(kept.some((k) => k.why === "mail or chat")).toBe(true);
  const words = first.lines.map((l) => l.text).join(" ");
  for (const k of kept) expect(words).not.toContain(k.text);
  await page
    .getByRole("button", { name: /left out$/ })
    .first()
    .click();
  await expect(page.getByText(kept[0]?.why ?? "").first()).toBeVisible();

  // An address the user types is pointed out, not changed.
  const line = page.getByRole("textbox", { name: /^Description of/ }).first();
  await line.fill("Berth list for ines@example.org");
  await line.press("Enter");
  await expect(page.getByText("“ines@example.org” looks like an email address.")).toBeVisible();
  await line.fill("Berth list, second version");
  await line.press("Enter");
  await expect(page.getByText(/looks like an email address/)).toBeHidden();

  // One line stays behind.
  await page
    .getByRole("checkbox", { name: /on this timesheet$/ })
    .last()
    .click();
  await expect(page.getByText(/1 line kept back/)).toBeVisible();
  const chosen = await desk();
  const back = chosen.lines.find((l) => !l.included);
  expect(chosen.ms).toBe(first.ms - (back?.ms ?? 0));

  await page.getByRole("button", { name: "Make timesheet…" }).click();
  const sheet = page.getByRole("dialog", { name: "Timesheet for Harbour & Finch" });
  await sheet.getByLabel("Reference").fill("2026-015");
  await sheet.getByRole("button", { name: "Save PDF…" }).click();
  await expect(sheet).toBeHidden();
  await toast(/Its time is marked as sent/);
  const after = (await due()).find((d) => d.client === "Harbour & Finch");
  expect(after?.ms).toBe(back?.ms); // only the line that was kept back
  const sent = await ask<Sent[]>(page, "sent_sheets");
  expect(sent).toHaveLength(2);
  expect(sent[0]).toMatchObject({ reference: "2026-015", ms: chosen.ms, changedMs: 0 });

  // Printed again, it is the same sheet; taken back, its time is open again.
  await page
    .getByRole("button", { name: /^Timesheet for Harbour/ })
    .first()
    .click();
  await page.getByRole("menuitem", { name: "Save as CSV…" }).click();
  await toast(/^Saved .*\.csv/);
  const csv = readdirSync(files).filter((f) => f.startsWith("Timesheet Harbour") && f.endsWith(".csv"));
  expect(csv.some((f) => read(f).toString("utf8").includes("Berth list, second version"))).toBe(true);
  await page
    .getByRole("button", { name: /^Timesheet for Harbour/ })
    .first()
    .click();
  await page.getByRole("menuitem", { name: "Take back, it was not sent" }).click();
  await toast("Its time is open again");
  expect((await due()).find((d) => d.client === "Harbour & Finch")?.ms).toBe(first.ms);
  await page.getByRole("button", { name: "Already invoiced…" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Mark as sent" }).click();
  await toast("Marked as sent");
  expect((await ask<Sent[]>(page, "sent_sheets"))[0]).toMatchObject({ outside: true });
});

test("clients, projects, tasks, rates and budgets", async () => {
  await tab(page, "Projects");
  await page.getByRole("button", { name: "Client", exact: true }).click();
  await page.getByLabel("Name", { exact: true }).fill("Tern Pottery");
  await page.getByLabel("Hourly rate").fill("abc");
  await expect(page.getByText("Use a number such as 95")).toBeVisible();
  await page.getByLabel("Hourly rate").fill("72,50");
  await page.getByRole("button", { name: "Add client" }).click();
  await expect(page.getByText("€72.50 per hour")).toBeVisible();

  await page.getByRole("button", { name: "Project", exact: true }).click();
  await page.getByLabel("Name", { exact: true }).fill("Web shop");
  await page.getByRole("combobox", { name: "Client" }).click();
  await page.getByRole("option", { name: "Tern Pottery" }).click();
  await page.getByRole("combobox", { name: "Budget" }).click();
  await page.getByRole("option", { name: "Hours" }).click();
  await page.getByLabel("Hours", { exact: true }).fill("20");
  await page.getByRole("button", { name: "Add project" }).click();
  await expect(page.getByText("0% of budget")).toBeVisible();
  await page.getByLabel("New task").fill("Photos");
  await page.getByRole("button", { name: "Add task" }).click();
  await expect(page.getByLabel("Task name")).toHaveValue("Photos");

  // Edits that were not saved survive a look elsewhere, and can be dropped.
  const name = page.getByLabel("Name", { exact: true });
  await name.fill("Web shop, new name");
  await expect(page.getByText("Not saved yet")).toBeVisible();
  await tab(page, "Rules");
  await tab(page, "Projects");
  await page.getByRole("button", { name: /^Web shop/ }).click();
  await expect(name).toHaveValue("Web shop, new name");
  await page.getByRole("button", { name: "Discard" }).click();
  await expect(name).toHaveValue("Web shop");

  await page.getByRole("button", { name: "Delete project…" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete project" }).click();
  await toast("Project deleted");
  await expect(page.getByRole("button", { name: /Web shop/ })).toBeHidden();
  await page.keyboard.press("Control+z");
  await expect(page.getByRole("button", { name: /Web shop/ })).toBeVisible();
});

test("hostile names and odd arguments do no harm", async () => {
  const evil = "<img src=x onerror=window.pwned=1>";
  const id = await ask<number>(page, "save_client", {
    client: { id: null, name: evil, rateMinor: 100, currency: "EUR", archived: false, details: evil },
  });
  await page.reload();
  await tab(page, "Projects");
  await expect(page.getByRole("button", { name: evil })).toBeVisible();
  expect(await page.evaluate(() => (window as unknown as { pwned?: number }).pwned)).toBeUndefined();
  await ask(page, "delete_client", { id });
  const refused = (command: string, args: Record<string, unknown>) =>
    expect(ask(page, command, args)).rejects.toThrow();
  await refused("due", { until: "2026-13-45'; DROP TABLE entries" });
  await refused("save_line", {
    day: today(),
    projectId: 1,
    taskId: null,
    text: "x".repeat(501),
    included: true,
  });
  await refused("save_sheet_again", { id: 9999, format: "pdf" });
  // The page has no right to run a program or read a file.
  await refused("plugin:opener|open_path", { path: "C:/Windows/System32/calc.exe" });
  await refused("plugin:dialog|open", { options: {} });
});

test("back to own data: recorded activity is there and the sample is gone", async () => {
  test.setTimeout(100_000); // waits for a real minute of recording
  await page.getByRole("button", { name: "Close sample" }).click();
  await expect(page.getByText("Every name here is invented")).toBeHidden();
  expect(await ask<unknown[]>(page, "projects")).toHaveLength(0);
  await expect.poll(async () => (await day()).activeMs, { timeout: 70_000 }).toBeGreaterThan(65_000);
  const d = await day();
  // Never more than has passed since the start of the app.
  expect(d.activeMs).toBeLessThan(10 * 60_000);
  await page.reload();
  await expect(page.getByRole("option").first()).toBeVisible();
});

test("a first project can be made while assigning", async () => {
  await page.getByRole("option").first().dblclick();
  await page.getByRole("dialog").getByRole("combobox").fill("Harbour booking");
  await page.getByRole("button", { name: /as a new project/ }).click();
  await toast(/assigned to Harbour booking/);
  const entries: Entry[] = (await day()).entries;
  expect(entries).toHaveLength(1);
});

test("pausing stops the recording", async () => {
  await page.keyboard.press("Control+Shift+P");
  await expect(page.getByRole("button", { name: "Paused", exact: true })).toBeVisible();
  const before = (await day()).activeMs;
  await page.waitForTimeout(3000);
  expect((await day()).activeMs).toBe(before);
  await page.keyboard.press("Control+Shift+P");
  await expect(page.getByRole("button", { name: "Recording", exact: true })).toBeVisible();
});

test("a focus session runs and ends", async () => {
  await page.getByRole("button", { name: "Recording", exact: true }).click();
  await page.getByRole("menuitem", { name: "Focus session…" }).click();
  await page.getByRole("button", { name: "25 min" }).click();
  await page.getByRole("button", { name: "Start 25 minutes" }).click();
  await expect(page.getByRole("button", { name: /^Focus session, 25 min left/ })).toBeVisible();
  await page.getByRole("button", { name: /^Focus session,/ }).click();
  await page.getByRole("button", { name: "End session now" }).click();
  await toast("Session ended");
});

test("private programs and hidden words clean the past as well", async () => {
  await setting(page, "Privacy");
  await page.getByRole("switch", { name: "Figma is private" }).click();
  const confirm = page.getByRole("dialog");
  if (await confirm.isVisible()) await confirm.getByRole("button", { name: "Make private" }).click();
  await toast("Figma updated");
  await page.getByLabel("Word or phrase").fill("Date picker");
  await page.getByRole("button", { name: "Hide titles" }).click();
  await expect(page.getByRole("button", { name: "Stop hiding Date picker" })).toBeVisible();
  const { start, end } = await day();
  const list = await ask<{ title: string; appName: string; kind: string }[]>(page, "activities", {
    start,
    end,
  });
  expect(list.some((a) => /Lindqvist|Figma|Date picker/.test(a.title + a.appName))).toBe(false);
});

test("activity can be kept for a limited time", async () => {
  const kept = async () =>
    (await ask<{ settings: { retentionDays: number } }>(page, "boot")).settings.retentionDays;
  const pick = async (name: RegExp) => {
    await page.getByRole("combobox", { name: "Keep recorded activity" }).click();
    await page.getByRole("option", { name }).click();
  };
  await setting(page, "Privacy");
  await pick(/90 days/);
  await page.getByRole("dialog").getByRole("button", { name: "Erase older activity" }).click();
  await expect.poll(kept).toBe(90);
  expect((await day()).activeMs).toBeGreaterThan(0); // today is not older
  await pick(/Forever/);
  await expect.poll(kept).toBe(0);
});

test("a calendar file can be imported and removed", async () => {
  const at = (h: number) => `${today().replaceAll("-", "")}T${String(h).padStart(2, "0")}0000`;
  writeFileSync(
    resolve(files, "import.ics"),
    [
      "BEGIN:VCALENDAR",
      "VERSION:2.0",
      "BEGIN:VEVENT",
      "UID:a",
      "SUMMARY:Kiln visit",
      `DTSTART:${at(10)}`,
      `DTEND:${at(11)}`,
      "END:VEVENT",
      "END:VCALENDAR",
      "",
    ].join("\r\n"),
  );
  await setting(page, "Calendar");
  await page.getByRole("button", { name: "Import a calendar file…" }).click();
  await toast(/1 events? imported/);
  expect((await day()).events.map((e) => e.title)).toEqual(["Kiln visit"]);
  await page.getByRole("button", { name: /^Remove/ }).click();
  await toast("Calendar removed");
  expect((await day()).events).toHaveLength(0);
});

test("data: encrypted file, recovery key, full export, move", async () => {
  await setting(page, "Data");
  await page.getByRole("button", { name: "Show recovery key" }).click();
  await expect(page.getByRole("button", { name: "Hide" })).toBeVisible();
  await page.getByRole("button", { name: "Export all data…" }).click();
  await toast(/^Saved .*json/);
  await page.getByRole("button", { name: "Move to another folder…" }).click();
  await toast(/^Data moved to/);
  const moved = resolve(files, "moved", "daytrace.db");
  expect(existsSync(moved)).toBe(true);
  expect(existsSync(resolve(data, "daytrace.db"))).toBe(false);
  const head = readFileSync(moved).subarray(0, 4096).toString("latin1");
  expect(head).not.toContain("SQLite format 3");
  expect((await day()).entries).toHaveLength(1);
});

test("about: author, licence and source", async () => {
  await setting(page, "About");
  await expect(page.getByText("Copyright © 2026 Waseem Anjum.")).toBeVisible();
  await expect(page.getByText("GNU Affero General Public License")).toBeVisible();
  await expect(page.getByRole("button", { name: "source code" })).toBeVisible();
});

test("palette, shortcuts sheet and settings are remembered", async () => {
  await page.keyboard.press("Control+k");
  await page.keyboard.type("keyb short");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Keyboard shortcuts" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await setting(page, "General");
  const auto = page.getByRole("switch", { name: "Start with Windows" });
  await auto.click();
  await expect.poll(() => ask<boolean>(page, "autostart")).toBe(true);
  await auto.click();
  await expect.poll(() => ask<boolean>(page, "autostart")).toBe(false);
  await page.getByRole("button", { name: "Dark" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await expect(page.getByRole("heading", { name: "Appearance" })).toBeVisible();
  await page.getByRole("button", { name: "Like Windows" }).click();
});

test("deleting activity erases it and keeps assigned time", async () => {
  await setting(page, "Privacy");
  await page.getByRole("button", { name: "Delete activity…" }).click();
  await page.getByRole("dialog").getByRole("button", { name: "Delete activity" }).click();
  await toast("Activity deleted");
  const d = await day();
  expect(d.activeMs).toBeLessThan(5_000);
  expect(d.entries).toHaveLength(1);
});

test("no errors were logged", () => {
  expect(problems).toEqual([]);
});
