// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { defineConfig } from "@playwright/test";

// The tests drive the real app, started by e2e/run.mjs.
export default defineConfig({
  testDir: "e2e",
  timeout: 45_000,
  workers: 1,
  fullyParallel: false,
  reporter: [["list"]],
  outputDir: "test-results",
});
