// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Pictures of every main screen in both themes, with invented data only.
import { resolve } from "node:path";
import { expect, type Page, test } from "@playwright/test";
import { connect, disconnect, setting, tab } from "./app.ts";
import { root } from "./env.mjs";

test.describe.configure({ mode: "serial" });
let page: Page;
const shot = async (name: string, theme: string) => {
  await page.mouse.move(2, 700);
  await page.waitForTimeout(450);
  await page.screenshot({ path: resolve(root, "docs/screenshots", `${name}-${theme}.png`) });
};
test.beforeAll(async () => {
  page = await connect();
});
test.afterAll(disconnect);

test("welcome", async () => {
  await expect(page.getByRole("heading", { name: "Your day, written down for you" })).toBeVisible();
  for (const theme of ["light", "dark"]) {
    await page.evaluate((t) => {
      document.documentElement.dataset.theme = t;
    }, theme);
    await shot("welcome", theme);
  }
  await page.reload();
  await page.getByRole("switch", { name: "Start with Windows" }).click();
  await page.getByRole("button", { name: "Start recording" }).click();
  await expect(page.getByRole("heading", { name: "The tide is coming in" })).toBeVisible();
});

for (const theme of ["light", "dark"]) {
  test(`screens, ${theme}`, async () => {
    const close = page.getByRole("button", { name: "Close sample" });
    if (await close.isVisible()) await close.click();
    await setting(page, "General");
    await page.getByRole("button", { name: theme === "light" ? "Light" : "Dark", exact: true }).click();
    await shot("settings", theme);
    await tab(page, "Day");
    if (theme === "light") await shot("day-empty", theme);
    await setting(page, "Data");
    await page.getByRole("button", { name: "Look at sample data" }).click();
    await expect(page.getByRole("option").first()).toBeVisible();
    await page.getByRole("button", { name: /^Previous day/ }).click();
    await page.waitForTimeout(500);
    await page.getByRole("option").nth(5).click();
    await shot("day", theme);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog", { name: "Assign time" })).toBeVisible();
    await shot("assign", theme);
    await page.keyboard.press("Escape");
    await tab(page, "Review");
    await expect(page.getByText(/blocks left/)).toBeVisible();
    await shot("review", theme);
    await page.keyboard.press("Control+Enter");
    await expect(page.getByRole("heading", { name: "The day is accounted for" })).toBeVisible();
    await page.getByRole("button", { name: "Dismiss" }).click();
    await shot("review-done", theme);
    await tab(page, "Week");
    await expect(page.getByRole("list", { name: "Days" })).toBeVisible();
    await shot("week", theme);
    await page
      .getByRole("listitem")
      .getByRole("button", { name: /^Review / })
      .last()
      .click();
    await expect(page.getByRole("heading", { name: /^How many hours/ })).toBeVisible();
    await shot("guess", theme);
    await tab(page, "Day");
    await page.getByRole("button", { name: /^Previous day/ }).click();
    await page.waitForTimeout(500);
    await shot("day-assigned", theme);
    await tab(page, "Timesheets");
    await page.getByRole("button", { name: /^Harbour & Finch/ }).click();
    await page
      .getByRole("button", { name: /left out$/ })
      .first()
      .click();
    await shot("bill", theme);
    await tab(page, "Reports");
    await expect(page.getByRole("table", { name: "Report lines" })).toBeVisible();
    await shot("reports", theme);
    await page.getByRole("combobox", { name: "Client" }).click();
    await page.getByRole("option", { name: "Harbour & Finch" }).click();
    await page.getByRole("button", { name: "Export" }).click();
    await page.getByRole("menuitem", { name: "PDF timesheet…" }).click();
    await expect(page.getByRole("dialog", { name: /Harbour/ })).toBeVisible();
    await shot("timesheet", theme);
    await page.keyboard.press("Escape");
    await tab(page, "Projects");
    await page.getByRole("button", { name: /^Booking site/ }).click();
    await shot("projects", theme);
    await tab(page, "Rules");
    await shot("rules", theme);
    await page.getByRole("button", { name: "Rule", exact: true }).click();
    await shot("rule", theme);
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: "Recording", exact: true }).click();
    await page.getByRole("menuitem", { name: "Focus session…" }).click();
    await shot("focus", theme);
    await page.keyboard.press("Escape");
    for (const t of ["Breaks and reminders", "Calendar", "About"]) {
      await setting(page, t);
      await shot(`settings-${t.split(" ")[0]?.toLowerCase()}`, theme);
    }
    await setting(page, "Privacy");
    await shot("privacy", theme);
    await page.getByRole("button", { name: "Delete activity…" }).click();
    await shot("confirm", theme);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+k");
    await shot("palette", theme);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
    await page.keyboard.press("?");
    await page.waitForTimeout(200);
    if (await page.getByRole("dialog").isVisible()) await shot("shortcuts", theme);
    await page.keyboard.press("Escape");
  });
}
