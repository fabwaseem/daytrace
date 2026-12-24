// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { type Browser, chromium, type Page } from "@playwright/test";
import { PORT } from "./env.mjs";

let browser: Browser | undefined;
export async function connect(): Promise<Page> {
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
  const page = browser.contexts()[0]?.pages()[0];
  if (!page) throw new Error("No window is open.");
  page.setDefaultTimeout(8_000);
  return page;
}
export const disconnect = async (): Promise<void> => browser?.close();

export const tab = (page: Page, name: string) =>
  page.getByRole("navigation", { name: "Screens" }).getByRole("button", { name, exact: true }).click();
export async function setting(page: Page, name: string): Promise<void> {
  await page.getByRole("button", { name: /^Settings \(/ }).click();
  await page.getByRole("navigation", { name: "Settings" }).getByRole("button", { name, exact: true }).click();
}
/** Reads through the same commands the interface uses. */
export const ask = <T>(page: Page, command: string, args: Record<string, unknown> = {}): Promise<T> =>
  page.evaluate(
    ([c, a]) =>
      (
        window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: unknown) => Promise<never> } }
      ).__TAURI_INTERNALS__.invoke(c as string, a),
    [command, args] as const,
  );
