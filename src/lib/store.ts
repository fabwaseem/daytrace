// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { create } from "zustand";
import { today } from "./format.ts";
import type { Settings, Status } from "./ipc.ts";

export type View = "day" | "review" | "week" | "bill" | "reports" | "projects" | "rules" | "settings";
export const VIEWS: View[] = ["day", "review", "week", "bill", "reports", "projects", "rules", "settings"];

export interface AssignTarget {
  start: number;
  end: number;
  /** Set when changing an existing entry. */
  entryId?: number;
  projectId?: number | null;
  taskId?: number | null;
  note?: string;
  billable?: boolean;
}

export interface Toast {
  id: number;
  text: string;
  tone: "plain" | "bad";
  undo: boolean;
  /** Offers to open the file that was just saved. */
  file: boolean;
}

interface State {
  view: View;
  date: string;
  settingsTab: string;
  settings: Settings | null;
  status: Status | null;
  sample: boolean;
  version: string;
  updates: boolean;
  dataFolder: string;
  palette: boolean;
  shortcuts: boolean;
  /** The focus session panel. */
  focus: boolean;
  assign: AssignTarget | null;
  wholeDay: boolean;
  /** Width of the details pane. */
  details: number;
  toasts: Toast[];
}

const VIEW_KEY = "daytrace-view";
interface Kept {
  view: View;
  wholeDay: boolean;
  details: number;
}
function kept(): Partial<Kept> {
  try {
    return JSON.parse(localStorage.getItem(VIEW_KEY) ?? "{}");
  } catch {
    return {};
  }
}
const saved = kept();

export const useApp = create<State>(() => ({
  view: saved.view && VIEWS.includes(saved.view) && saved.view !== "review" ? saved.view : "day",
  date: today(),
  settingsTab: "general",
  settings: null,
  status: null,
  sample: false,
  version: "",
  updates: false,
  dataFolder: "",
  palette: false,
  shortcuts: false,
  focus: false,
  assign: null,
  wholeDay: saved.wholeDay ?? false,
  details: Math.min(520, Math.max(260, saved.details ?? 330)),
  toasts: [],
}));

useApp.subscribe((s) => {
  localStorage.setItem(
    VIEW_KEY,
    JSON.stringify({ view: s.view, wholeDay: s.wholeDay, details: s.details } satisfies Kept),
  );
});

export const set = useApp.setState;
export const go = (view: View): void => set({ view });
export const openSettings = (tab: string): void => set({ view: "settings", settingsTab: tab });

let nextToast = 1;
export function dismiss(id: number): void {
  set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
}
export function toast(
  text: string,
  options: { tone?: "plain" | "bad"; undo?: boolean; file?: boolean } = {},
): void {
  const id = nextToast++;
  const t: Toast = {
    id,
    text,
    tone: options.tone ?? "plain",
    undo: options.undo ?? false,
    file: options.file ?? false,
  };
  // Only the latest change can be undone from here, so older offers go away.
  set((s) => ({ toasts: [...s.toasts.filter((o) => !(t.undo && o.undo)).slice(-2), t] }));
  setTimeout(() => dismiss(id), t.tone === "bad" || t.file ? 10_000 : 6000);
}
export const complain = (e: unknown): void =>
  toast(e instanceof Error ? e.message : String(e), { tone: "bad" });
