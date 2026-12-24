// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// A state a normal run never reaches: data whose key Windows has lost. Uses its own folder and removes its keys afterwards.
// Needs the debug build, or another one named in EXE, and nothing on ports 1437 and 9337.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdirSync, rmSync } from "node:fs";
import { resolve } from "node:path";
import { chromium, expect } from "@playwright/test";
import { ask, setting, tab } from "./app.ts";
import { env as base, PORT, root } from "./env.mjs";

const data = resolve(root, ".fixtures/states");
const pictures = resolve(root, "docs/screenshots");
const env = {
  ...base,
  DAYTRACE_DATA_DIR: data,
  DAYTRACE_FILES_DIR: data,
  WEBVIEW2_USER_DATA_FOLDER: resolve(data, "webview"),
};
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const clear = () => rmSync(data, { recursive: true, force: true, maxRetries: 8, retryDelay: 400 });
const name = (what) => `${what} ${data}.Daytrace`;
const cmdkey = (...args) => spawnSync("cmdkey", args, { stdio: "ignore", windowsVerbatimArguments: true });
const stop = (p) => {
  try {
    execFileSync("taskkill", ["/PID", String(p.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // It had already stopped.
  }
};
let app;
let browser;
async function start() {
  app = spawn(process.env.EXE ?? resolve(root, "src-tauri/target/debug/daytrace.exe"), [], {
    cwd: root,
    env,
    stdio: "ignore",
  });
  for (let i = 0; i < 360; i++) {
    await wait(250);
    // Connecting before the page has loaded would hold on to a blank one.
    const pages = await fetch(`http://127.0.0.1:${PORT}/json/list`)
      .then((r) => r.text())
      .catch(() => "");
    if (!pages.includes("localhost")) continue;
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
    const page = browser.contexts()[0]?.pages()[0];
    if (!page) throw new Error("No window is open.");
    page.setDefaultTimeout(30000);
    await page.waitForSelector("h1, h2");
    return page;
  }
  throw new Error("The app did not start.");
}
async function end() {
  await browser?.close();
  stop(app);
  // A page engine that was killed holds its folder for a moment. Starting into that can hang.
  await wait(8000);
}
async function both(page, what) {
  for (const theme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme: theme });
    await page.waitForTimeout(250);
    await page.screenshot({ path: resolve(pictures, `${what}-${theme}.png`) });
  }
}
const done = (text) => console.log(`ok  ${text}`);

clear();
mkdirSync(data, { recursive: true });
const vite = spawn("pnpm", ["dev"], { cwd: root, shell: true, stdio: "ignore" });
try {
  await wait(1800);
  let page = await start();
  await page.getByRole("switch", { name: "Start with Windows" }).click();
  await page.getByRole("button", { name: "Start recording" }).click();
  await setting(page, "Data");
  await page.getByRole("button", { name: "Show recovery key" }).click();
  const key = await ask(page, "recovery_key");
  await tab(page, "Projects");
  await page.getByRole("button", { name: "Add a client" }).click();
  await page.getByLabel("Name", { exact: true }).fill("Tern Pottery");
  await page.getByRole("button", { name: "Add client" }).click();
  await expect(page.getByText("Tern Pottery").first()).toBeVisible();
  await end();

  // Windows loses the key.
  cmdkey(`/delete:"${name("database key")}"`);
  page = await start();
  await expect(page.getByRole("heading", { name: "Your data could not be opened" })).toBeVisible();
  await both(page, "locked");
  await page.getByLabel("Recovery key").fill("wrong wrong");
  await page.getByRole("button", { name: "Open my data" }).click();
  await expect(page.getByLabel("Recovery key")).toHaveAttribute("aria-invalid", "true");
  await page.getByLabel("Recovery key").fill(key);
  await page.getByRole("button", { name: "Open my data" }).click();
  await expect(page.getByRole("navigation", { name: "Screens" })).toBeVisible();
  await tab(page, "Projects");
  await expect(page.getByText("Tern Pottery").first()).toBeVisible();
  done("a lost key: refused with a wrong recovery key, opened with the right one");
  await end();
  page = await start();
  await expect(page.getByRole("navigation", { name: "Screens" })).toBeVisible();
  done("the key is stored again after recovery");
  await end();
} catch (e) {
  console.log(`FAILED  ${e.message}`);
  process.exitCode = 1;
} finally {
  if (app) stop(app);
  stop(vite);
  for (const what of ["database key"]) cmdkey(`/delete:"${name(what)}"`);
  await wait(800);
  clear();
}
