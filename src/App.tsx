// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useCallback, useEffect, useState } from "react";
import { Button, Notice } from "./components/ui/index.tsx";
import { BillView } from "./features/bill/BillView.tsx";
import { AssignDialog } from "./features/day/AssignDialog.tsx";
import { DayView } from "./features/day/DayView.tsx";
import { Locked } from "./features/onboarding/Locked.tsx";
import { Welcome } from "./features/onboarding/Welcome.tsx";
import { ProjectsView } from "./features/projects/ProjectsView.tsx";
import { ReportsView } from "./features/reports/ReportsView.tsx";
import { ReviewView } from "./features/review/ReviewView.tsx";
import { RulesView } from "./features/rules/RulesView.tsx";
import { SettingsView } from "./features/settings/SettingsView.tsx";
import { Banner } from "./features/shell/Banner.tsx";
import { Palette } from "./features/shell/Palette.tsx";
import { Shortcuts } from "./features/shell/Shortcuts.tsx";
import { TitleBar } from "./features/shell/TitleBar.tsx";
import { Toaster } from "./features/shell/Toaster.tsx";
import { WeekView } from "./features/week/WeekView.tsx";
import { redoLast, refresh, undoLast } from "./lib/data.ts";
import { today } from "./lib/format.ts";
import { type Boot, ipc, on } from "./lib/ipc.ts";
import { complain, go, set, useApp, VIEWS, type View } from "./lib/store.ts";
import { useTheme } from "./lib/theme.ts";

const SCREENS: Record<View, () => React.ReactNode> = {
  day: DayView,
  review: ReviewView,
  week: WeekView,
  bill: BillView,
  reports: ReportsView,
  projects: ProjectsView,
  rules: RulesView,
  settings: SettingsView,
};

function open(view: string): void {
  if (!VIEWS.includes(view as View)) return;
  set(view === "review" ? { view, date: today() } : { view: view as View });
}

export function App() {
  const [boot, setBoot] = useState<Boot | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const onboarded = useApp((s) => s.settings?.onboarded ?? false);
  const Screen = SCREENS[useApp((s) => s.view)];
  useTheme();

  const load = useCallback(async () => {
    try {
      const b = await ipc.boot();
      const { settings, status, sample, version, updates, dataFolder } = b;
      set({ settings, status, sample, version, updates, dataFolder });
      if (b.view) open(b.view);
      setBoot(b);
    } catch (e) {
      setFailed(e instanceof Error ? e.message : String(e));
    }
  }, []);
  useEffect(() => void load(), [load]);

  const drawn = boot !== null || failed !== null;
  useEffect(() => {
    // Not an animation frame: a hidden window may never get one.
    if (drawn) setTimeout(() => void ipc.showWindow().catch(() => {}), 0);
  }, [drawn]);

  useLiveStatus();
  useShortcuts(onboarded && !boot?.problem);

  if (failed) {
    return (
      <div className="flex h-full flex-col">
        <TitleBar bare />
        <Notice title="Daytrace did not start" text={failed}>
          <Button onClick={() => window.location.reload()}>Try again</Button>
        </Notice>
      </div>
    );
  }
  if (!boot) return null;
  if (boot.problem) return <Locked problem={boot.problem} retry={() => void load()} />;
  if (!onboarded) {
    return (
      <>
        <Welcome />
        <Toaster />
      </>
    );
  }
  return (
    <div className="flex h-full flex-col">
      <TitleBar />
      <Banner />
      <main className="min-h-0 flex-1">
        <Screen />
      </main>
      <AssignDialog />
      <Palette />
      <Shortcuts />
      <Toaster />
    </div>
  );
}

function useLiveStatus() {
  useEffect(() => {
    const offs = [on.status((status) => set({ status })), on.go(open)];
    // Past midnight, "today" moves along if it was on screen.
    let day = today();
    const t = setInterval(() => {
      if (today() === day) return;
      if (useApp.getState().date === day) set({ date: today() });
      day = today();
      void refresh();
    }, 20_000);
    return () => {
      clearInterval(t);
      for (const o of offs) void o.then((f) => f());
    };
  }, []);
}

function useShortcuts(active: boolean) {
  useEffect(() => {
    if (!active) return;
    const keys = (e: KeyboardEvent) => {
      const el = e.target instanceof Element ? e.target : null;
      const typing = el?.closest("input, textarea");
      const written = typing instanceof HTMLInputElement && typing.value !== "";
      const dialog = document.querySelector("[role=dialog][data-open]");
      const k = e.key.toLowerCase();
      if (e.ctrlKey && !e.altKey) {
        if (k === "k") set((s) => ({ palette: !s.palette, assign: null, shortcuts: false }));
        else if (dialog) return;
        else if (k === ",") go("settings");
        else if (e.shiftKey && k === "p") togglePause();
        else if (/^[1-7]$/.test(k)) go(VIEWS[Number(k) - 1] ?? "day");
        // Inside a field with text, these undo the typing.
        else if (k === "z" && !written) void (e.shiftKey ? redoLast() : undoLast());
        else if (k === "y" && !written) void redoLast();
        else return;
      } else if (e.key === "?" && !typing && !dialog) set({ shortcuts: true });
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [active]);
}

function togglePause() {
  const mode = useApp.getState().status?.mode;
  if (mode !== "paused" && mode !== "recording") return;
  (mode === "paused" ? ipc.resume() : ipc.pause(null)).then((status) => set({ status }), complain);
}
