// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// The only place that talks to the backend. Types mirror the Rust structs.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Kind = "active" | "private" | "idle" | "locked" | "asleep" | "paused";
export type RoundMode = "none" | "up" | "nearest" | "down";
export interface Rounding {
  mode: RoundMode;
  minutes: number;
  scope: "entry" | "day";
}

export interface Settings {
  onboarded: boolean;
  theme: "system" | "light" | "dark";
  idleMinutes: number;
  detail: "calm" | "balanced" | "fine";
  recordTitles: boolean;
  recordDomains: boolean;
  retentionDays: number;
  breakMinutes: number;
  reviewAt: number | null;
  focusMinutes: number;
  currency: string;
  rounding: Rounding;
  weekStart: number;
  businessName: string;
  businessDetails: string;
  trayHintShown: boolean;
}

export interface FocusStatus {
  id: number;
  start: number;
  endsAt: number;
  projectId: number | null;
}
export interface Status {
  mode: "recording" | "paused" | "off";
  kind: Kind | null;
  appName: string;
  todayMs: number;
  pausedUntil: number | null;
  focus: FocusStatus | null;
  source: string;
  problem: string | null;
}

export interface Boot {
  version: string;
  settings: Settings;
  status: Status | null;
  sample: boolean;
  view: string | null;
  problem: { message: string; needsKey: boolean } | null;
  updates: boolean;
  dataFolder: string;
}

export interface Part {
  label: string;
  ms: number;
}
export interface Block {
  kind: "work" | "private" | "away" | "paused";
  start: number;
  end: number;
  activeMs: number;
  label: string;
  title: string;
  apps: Part[];
  titles: Part[];
  suggestedProject: number | null;
  suggestedTask: number | null;
  suggestedRule: number | null;
}
export interface Entry {
  id: number;
  start: number;
  end: number;
  projectId: number | null;
  taskId: number | null;
  note: string;
  billable: boolean;
  rateMinor: number;
  currency: string;
  /** The rule that made this entry by itself. */
  byRule: number | null;
}
export interface CalendarEvent {
  id: number;
  title: string;
  start: number;
  end: number;
}
export interface FocusSession {
  id: number;
  start: number;
  end: number | null;
  plannedMs: number;
  projectId: number | null;
}
export interface Day {
  date: string;
  start: number;
  end: number;
  activeMs: number;
  assignedMs: number;
  openMs: number;
  blocks: Block[];
  entries: Entry[];
  events: CalendarEvent[];
  clockChanges: { at: number; deltaMs: number }[];
  focusSessions: FocusSession[];
  tide: number[];
}
export interface DayTotal {
  date: string;
  activeMs: number;
  assignedMs: number;
  openMs: number;
}
export interface Activity {
  kind: Kind;
  start: number;
  end: number;
  app: string;
  appName: string;
  title: string;
  domain: string | null;
}
export interface AssignInput {
  start: number;
  end: number;
  projectId: number | null;
  taskId?: number | null;
  note?: string;
  billable?: boolean;
}
export type EntryPatch = Omit<Entry, "id" | "rateMinor" | "currency" | "byRule">;

export interface Client {
  id: number;
  name: string;
  rateMinor: number | null;
  currency: string;
  archived: boolean;
  details: string;
}
export type ClientInput = Omit<Client, "id"> & { id: number | null };
export interface Task {
  id: number;
  projectId: number;
  name: string;
  rateMinor: number | null;
  archived: boolean;
}
export type TaskInput = Omit<Task, "id"> & { id: number | null };
export interface Project {
  id: number;
  clientId: number | null;
  name: string;
  color: string;
  rateMinor: number | null;
  currency: string;
  billable: boolean;
  budgetKind: "none" | "hours" | "money";
  budgetValue: number;
  budgetPeriod: "total" | "month";
  budgetUsed: number;
  rounding: Rounding;
  archived: boolean;
  totalMs: number;
  monthMs: number;
  tasks: Task[];
}
export type ProjectInput = Omit<Project, "id" | "budgetUsed" | "totalMs" | "monthMs" | "tasks"> & {
  id: number | null;
  reprice: boolean;
};
export interface Rule {
  id: number;
  projectId: number;
  taskId: number | null;
  app: string | null;
  domain: string | null;
  titleContains: string | null;
  learned: boolean;
  enabled: boolean;
  hits: number;
  misses: number;
  /** Assigns time without asking. */
  auto: boolean;
}
export interface ReportQuery {
  from: string;
  to: string;
  clientId: number | null;
  projectId: number | null;
  billableOnly: boolean;
}
/** What the client gets to see on the PDF. */
export interface SheetOptions {
  reference: string;
  message: string;
  rates: boolean;
  notes: boolean;
  days: boolean;
}
export interface ReportLine {
  date: string;
  projectId: number;
  project: string;
  color: string;
  clientId: number | null;
  client: string;
  taskId: number | null;
  task: string;
  notes: string;
  billable: boolean;
  exactMs: number;
  ms: number;
  rateMinor: number;
  amountMinor: number;
  currency: string;
}
export interface Money {
  currency: string;
  minor: number;
}
export interface DayWorth {
  date: string;
  activeMs: number;
  openMs: number;
  billableMs: number;
  earned: Money[];
  waiting: Money[];
}
export interface Worth {
  days: DayWorth[];
  billableMs: number;
  earned: Money[];
  waiting: Money[];
  smallCount: number;
  small: Money[];
  entries: number;
  byRule: number;
}
/** Measured against the user's own guesses. */
export interface Proof {
  asked: string[];
  days: number;
  guessMs: number;
  billableMs: number;
  found: Money[];
  totalMs: number;
  total: Money[];
}
export interface Report {
  from: string;
  to: string;
  lines: ReportLine[];
  totalMs: number;
  billableMs: number;
  exactMs: number;
  amounts: Money[];
}
/** Finished work of one client that is on no timesheet yet. */
export interface Due {
  clientId: number | null;
  client: string;
  from: string;
  to: string;
  ms: number;
  amounts: Money[];
  noRateMs: number;
  lastSheet: string | null;
  lateMs: number;
  late: Money[];
}
export interface LeftOut {
  text: string;
  why: string;
}
export interface DeskLine extends ReportLine {
  text: string;
  suggested: boolean;
  included: boolean;
  late: boolean;
  leftOut: LeftOut[];
  concerns: LeftOut[];
}
export interface Desk {
  clientId: number | null;
  client: string;
  lastSheet: string | null;
  lines: DeskLine[];
  ms: number;
  amounts: Money[];
}
export interface Sent {
  id: number;
  client: string;
  from: string;
  to: string;
  createdAt: number;
  reference: string;
  ms: number;
  amounts: Money[];
  outside: boolean;
  changedMs: number;
}
export interface AppPref {
  app: string;
  name: string;
  private: boolean;
  keepActive: boolean;
  ms: number;
}
export interface Calendar {
  id: number;
  name: string;
  importedAt: number;
  events: number;
}

/** A failure from the backend. The message is written for the user. */
export class AppError extends Error {
  code: string;
  constructor(code: string, message: string) {
    super(message);
    this.code = code;
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    if (e && typeof e === "object" && "code" in e && "message" in e) {
      throw new AppError(String(e.code), String(e.message));
    }
    throw new AppError("internal", `Something went wrong inside Daytrace. Restart it and try again. (${e})`);
  }
}

export const ipc = {
  boot: () => call<Boot>("boot"),
  showWindow: () => call<void>("show_window"),
  placeMaximize: (r: { x: number; y: number; width: number; height: number }) =>
    call<void>("place_maximize", r),
  unlock: (key: string) => call<void>("unlock", { key }),
  recoveryKey: () => call<string>("recovery_key"),
  saveSettings: (settings: Settings) => call<void>("save_settings", { settings }),
  status: () => call<Status>("status"),
  pause: (minutes: number | null) => call<Status>("pause", { minutes }),
  resume: () => call<Status>("resume"),
  startFocus: (minutes: number, projectId: number | null) =>
    call<Status>("start_focus", { minutes, projectId }),
  stopFocus: () => call<Status>("stop_focus"),
  openPlace: (place: "author" | "source" | "notices" | "data" | "saved" | "savedFolder") =>
    call<void>("open_place", { place }),
  autostart: () => call<boolean>("autostart"),
  setAutostart: (on: boolean) => call<void>("set_autostart", { on }),
  checkUpdate: () => call<string | null>("check_update"),
  installUpdate: () => call<void>("install_update"),

  day: (day: string) => call<Day>("day", { day }),
  dayTotals: (from: string, to: string) => call<DayTotal[]>("day_totals", { from, to }),
  settle: () => call<number>("settle"),
  worth: (from: string, to: string) => call<Worth>("worth", { from, to }),
  proof: () => call<Proof>("proof", { day: null }),
  /** The same comparison for one day. */
  guess: (day: string) => call<Proof>("proof", { day }),
  saveGuess: (day: string, ms: number | null) => call<void>("save_guess", { day, ms }),
  activities: (start: number, end: number) => call<Activity[]>("activities", { start, end }),
  assign: (items: AssignInput[]) => call<number>("assign", { items }),
  updateEntry: (id: number, patch: EntryPatch) => call<void>("update_entry", { id, patch }),
  deleteEntry: (id: number) => call<void>("delete_entry", { id }),
  deleteActivity: (start: number, end: number) => call<void>("delete_activity", { start, end }),

  clients: () => call<Client[]>("clients"),
  projects: () => call<Project[]>("projects"),
  saveClient: (client: ClientInput) => call<number>("save_client", { client }),
  deleteClient: (id: number) => call<void>("delete_client", { id }),
  saveProject: (project: ProjectInput) => call<number>("save_project", { project }),
  deleteProject: (id: number) => call<void>("delete_project", { id }),
  saveTask: (task: TaskInput) => call<number>("save_task", { task }),
  deleteTask: (id: number) => call<void>("delete_task", { id }),
  rules: () => call<Rule[]>("rules"),
  saveRule: (rule: Rule) => call<void>("save_rule", { rule }),
  deleteRule: (id: number) => call<void>("delete_rule", { id }),
  report: (query: ReportQuery) => call<Report>("report", { query }),
  exportReport: (query: ReportQuery, format: "csv" | "xlsx" | "pdf", options?: SheetOptions) =>
    call<string | null>("export_report", { query, format, options: options ?? null }),

  due: (until: string) => call<Due[]>("due", { until }),
  desk: (clientId: number | null, until: string) => call<Desk>("desk", { clientId, until }),
  saveLine: (l: ReportLine, text: string | null, included: boolean) =>
    call<void>("save_line", { day: l.date, projectId: l.projectId, taskId: l.taskId, text, included }),
  makeSheet: (clientId: number | null, until: string, options: SheetOptions) =>
    call<string | null>("make_sheet", { clientId, until, options }),
  markSent: (clientId: number | null, until: string) => call<void>("mark_sent", { clientId, until }),
  sentSheets: () => call<Sent[]>("sent_sheets"),
  saveSheetAgain: (id: number, format: "csv" | "xlsx" | "pdf") =>
    call<string | null>("save_sheet_again", { id, format }),
  reopenSheet: (id: number) => call<void>("reopen_sheet", { id }),

  exportAll: () => call<string | null>("export_all"),
  importCalendar: () =>
    call<{ name: string; events: number; allDay: number; skipped: number } | null>("import_calendar"),
  calendars: () => call<Calendar[]>("calendars"),
  deleteCalendar: (id: number) => call<void>("delete_calendar", { id }),
  apps: () => call<AppPref[]>("apps"),
  setAppPref: (p: { app: string; name: string; private: boolean; keepActive: boolean }) =>
    call<void>("set_app_pref", p),
  excluded: () => call<{ id: number; pattern: string }[]>("excluded"),
  addExcluded: (pattern: string) => call<void>("add_excluded", { pattern }),
  removeExcluded: (id: number) => call<void>("remove_excluded", { id }),
  undo: () => call<string | null>("undo"),
  redo: () => call<string | null>("redo"),
  undoState: () => call<{ undo: string | null; redo: string | null }>("undo_state"),
  openSample: () => call<void>("open_sample"),
  closeSample: () => call<void>("close_sample"),
  moveData: () => call<string | null>("move_data"),
};

export const on = {
  status: (f: (s: Status) => void): Promise<UnlistenFn> => listen<Status>("status", (e) => f(e.payload)),
  go: (f: (view: string) => void): Promise<UnlistenFn> => listen<string>("go", (e) => f(e.payload)),
  maximizeButton: (f: (what: string) => void): Promise<UnlistenFn> =>
    listen<string>("maximize-button", (e) => f(e.payload)),
};
