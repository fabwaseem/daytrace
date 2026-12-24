// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The environment every test run uses: its own data, invented activity.
import { resolve } from "node:path";

export const root = resolve(import.meta.dirname, "..");
export const data = resolve(root, ".fixtures/e2e");
export const files = resolve(data, "files");
export const PORT = 9337;
export const env = {
  ...process.env,
  DAYTRACE_DATA_DIR: data,
  DAYTRACE_FILES_DIR: files,
  DAYTRACE_SOURCE: "synthetic",
  WEBVIEW2_USER_DATA_FOLDER: resolve(data, "webview"),
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
};
