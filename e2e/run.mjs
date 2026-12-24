// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Fresh data, start the app, run the tests, stop the app, remove the test keys.
// Only the process started here is stopped.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync } from "node:fs";
import { data, env, files, PORT, root } from "./env.mjs";

if (existsSync(data)) rmSync(data, { recursive: true, force: true, maxRetries: 5, retryDelay: 400 });
mkdirSync(files, { recursive: true });

const app = spawn("pnpm", ["tauri", "dev", "--no-watch"], { cwd: root, env, stdio: "ignore", shell: true });
let code = 1;
try {
  for (let i = 0; ; i++) {
    const ready = await fetch(`http://127.0.0.1:${PORT}/json/list`)
      .then((r) => r.text())
      .catch(() => "");
    if (ready.includes("localhost:1437")) break;
    if (i > 300) throw new Error("The app did not start within five minutes.");
    await new Promise((r) => setTimeout(r, 1000));
  }
  const args = ["playwright", "test", ...(process.argv.length > 2 ? process.argv.slice(2) : ["app.spec"])];
  code = spawnSync("npx", args, { cwd: root, env, stdio: "inherit", shell: true }).status ?? 1;
} finally {
  try {
    execFileSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  } catch {
    // It had already stopped.
  }
  for (const what of ["database key"]) {
    spawnSync("cmdkey", [`/delete:"${what} ${data}.Daytrace"`], {
      stdio: "ignore",
      windowsVerbatimArguments: true,
    });
  }
}
process.exit(code);
