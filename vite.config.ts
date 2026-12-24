// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1437,
    strictPort: true,
    host: "localhost",
    watch: { ignored: ["**/src-tauri/**", "**/.fixtures/**"] },
  },
  // The security policy allows fonts from files only, not written into the CSS.
  build: { assetsInlineLimit: 0, target: "edge111", chunkSizeWarningLimit: 900 },
});
