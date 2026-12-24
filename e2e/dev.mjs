// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Starts `tauri dev` for the tests. `node e2e/dev.mjs`, stop with Ctrl C.
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { data, env, root } from "./env.mjs";

const p = spawn("pnpm", ["tauri", "dev", "--no-watch"], { cwd: root, env, stdio: "inherit", shell: true });
writeFileSync(resolve(data, "dev.pid"), String(p.pid));
p.on("exit", (code) => process.exit(code ?? 0));
