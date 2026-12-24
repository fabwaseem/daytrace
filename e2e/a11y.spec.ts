// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Every main screen and dialog against WCAG 2.2 AA, in both themes, with axe.
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { connect, disconnect, setting, tab } from "./app.ts";

let page: Page;
const found: string[] = [];
const check = async (what: string) => {
  await page.waitForTimeout(350);
  const r = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"])
    .setLegacyMode()
    .analyze();
  for (const v of r.violations)
    found.push(
      `${what}: ${v.id}, ${v.nodes.length} x ${v.nodes[0]?.html.slice(0, 160)} ${v.nodes[0]?.any[0]?.message ?? ""}`,
    );
};
test.beforeAll(async () => {
  page = await connect();
});
test.afterAll(disconnect);

test("the first screen", async () => {
  await check("welcome");
  await page.getByRole("switch", { name: "Start with Windows" }).click();
  await page.getByRole("button", { name: "Start recording" }).click();
  await expect(page.getByRole("heading", { name: "The tide is coming in" })).toBeVisible();
  await check("empty day");
  expect(found).toEqual([]);
});

for (const theme of ["Light", "Dark"]) {
  test(`all screens, ${theme.toLowerCase()}`, async () => {
    test.setTimeout(90_000);
    found.length = 0;
    const close = page.getByRole("button", { name: "Close sample" });
    if (await close.isVisible()) await close.click();
    await setting(page, "General");
    await page.getByRole("button", { name: theme, exact: true }).click();
    await setting(page, "Data");
    await page.getByRole("button", { name: "Look at sample data" }).click();
    await page.getByRole("option").first().click();
    await check("day");
    await page.keyboard.press("Enter");
    await check("assign");
    await page.keyboard.press("Escape");
    await tab(page, "Review");
    await check("guess");
    await page.getByRole("button", { name: "Skip" }).click();
    await expect(page.getByText(/blocks left/)).toBeVisible();
    await check("review");
    await page.keyboard.press("Control+Enter");
    for (let i = 0; i < 9 && (await page.getByText(/blocks? left/).isVisible()); i++) {
      await page.keyboard.press("0");
      await page.waitForTimeout(250);
    }
    await expect(page.getByRole("heading", { name: "The day is accounted for" })).toBeVisible();
    await check("review done");
    for (const t of ["Week", "Timesheets", "Reports", "Projects", "Rules"]) {
      await tab(page, t);
      await check(t);
    }
    await page.getByRole("button", { name: "Rule", exact: true }).click();
    await check("rule");
    await page.keyboard.press("Escape");
    for (const t of ["General", "Privacy", "Breaks and reminders", "Calendar", "Data", "About"]) {
      await setting(page, t);
      await check(t);
    }
    await page.keyboard.press("Control+k");
    await check("commands");
    await page.keyboard.press("Escape");
    expect(found).toEqual([]);
  });
}

test("a closed dialog gives the keyboard back", async () => {
  await tab(page, "Timesheets");
  for (const [opener, how] of [
    ["Make timesheet…", "Escape"],
    ["Already invoiced…", "Cancel"],
  ] as const) {
    const button = page.getByRole("button", { name: opener });
    await button.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    // Tab never leaves the dialog.
    for (let i = 0; i < 14; i++) await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest("[role=dialog]"))).toBe(true);
    if (how === "Escape") await page.keyboard.press("Escape");
    else {
      await dialog.getByRole("button", { name: how }).focus();
      await page.keyboard.press("Enter");
    }
    await expect(dialog).toBeHidden();
    await expect(button).toBeFocused();
  }
});

test("the main job works in Windows high contrast", async () => {
  await page.emulateMedia({ forcedColors: "active" });
  await tab(page, "Day");
  await page.getByRole("option").first().click();
  const outline = (e: Element) => getComputedStyle(e).outlineStyle;
  // Colours are replaced, so what is chosen must still be drawn.
  expect(await page.getByRole("option", { selected: true }).evaluate(outline)).toBe("solid");
  expect(await page.getByRole("button", { name: "Day", exact: true }).evaluate(outline)).toBe("solid");
  await page.screenshot({ path: ".fixtures/contrast.png" });
  await tab(page, "Week");
  await page.waitForTimeout(400);
  await page.screenshot({ path: ".fixtures/contrast-week.png" });
  await page.emulateMedia({ forcedColors: "none" });
});
