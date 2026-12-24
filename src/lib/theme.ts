// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useSyncExternalStore } from "react";
import { useApp } from "./store.ts";

const query = window.matchMedia("(prefers-color-scheme: dark)");
const subscribe = (f: () => void) => {
  query.addEventListener("change", f);
  return () => query.removeEventListener("change", f);
};

export function useDark(): boolean {
  const theme = useApp((s) => s.settings?.theme ?? "system");
  const system = useSyncExternalStore(subscribe, () => query.matches);
  return theme === "system" ? system : theme === "dark";
}

export function useTheme(): void {
  const dark = useDark();
  useEffect(() => {
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }, [dark]);
}
