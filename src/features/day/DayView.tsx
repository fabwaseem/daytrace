// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useMemo, useState } from "react";
import { Left, Right } from "../../components/ui/icons.tsx";
import { Button, Confirm, Failed, IconButton, type MenuEntry, Notice } from "../../components/ui/index.tsx";
import { assign, change, useDay, useProjects } from "../../lib/data.ts";
import { addDays, clock, duration, longDate, parseDate, startOfWeek, today } from "../../lib/format.ts";
import { useKeys, useSize } from "../../lib/hooks.ts";
import { ipc } from "../../lib/ipc.ts";
import { type Line, ledger, meetingFor } from "../../lib/ledger.ts";
import { openSample } from "../../lib/sample.ts";
import { go, openSettings, set, toast, useApp } from "../../lib/store.ts";
import { useDark } from "../../lib/theme.ts";
import { Details } from "./Details.tsx";
import { Ledger } from "./Ledger.tsx";
import { type Range, Strip } from "./Strip.tsx";
import { WeekRibbon } from "./WeekRibbon.tsx";

export function DayView() {
  const date = useApp((s) => s.date);
  const wholeDay = useApp((s) => s.wholeDay);
  const details = useApp((s) => s.details);
  const sample = useApp((s) => s.sample);
  const status = useApp((s) => s.status);
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const { data: day, error, refetch } = useDay(date);
  const { data: projects = [] } = useProjects();
  const dark = useDark();
  // By time, so the choice stays on the line when it is assigned or freed.
  const [at, setAt] = useState<number | null>(null);
  const [range, setRange] = useState<Range | null>(null);
  const [wipe, setWipe] = useState<Range | null>(null);

  const current = day?.date === date ? day : undefined;
  const lines = useMemo(() => (current ? ledger(current) : []), [current]);
  const line = lines.find((l) => at !== null && l.start <= at && l.end > at) ?? null;
  const picked = line?.key ?? null;
  const setPicked = (key: string | null) => setAt(lines.find((l) => l.key === key)?.start ?? null);
  const isToday = date === today();
  const [root, , tall] = useSize<HTMLDivElement>();
  const height = Math.round(Math.min(290, Math.max(150, tall * 0.2)));

  const move = (n: number) => {
    const next = addDays(date, n);
    if (next > today()) return;
    setPicked(null);
    setRange(null);
    set({ date: next });
  };
  const open = (l: Line) => {
    const meeting = !l.entry && l.kind === "away" && current ? meetingFor(current.events, l) : null;
    set({
      assign: l.entry
        ? {
            start: l.entry.start,
            end: l.entry.end,
            entryId: l.entry.id,
            projectId: l.entry.projectId,
            taskId: l.entry.taskId,
            note: l.entry.note,
            billable: l.entry.billable,
          }
        : {
            start: l.start,
            end: l.end,
            projectId: l.block?.suggestedProject,
            taskId: l.block?.suggestedTask,
            note: meeting?.title,
          },
    });
  };
  const accept = (l: Line) => {
    if (l.entry || !l.block?.suggestedProject) return;
    void assign([
      { start: l.start, end: l.end, projectId: l.block.suggestedProject, taskId: l.block.suggestedTask },
    ]);
  };
  const notWork = (l: Line) => void assign([{ start: l.start, end: l.end, projectId: null }]);
  const remove = (l: Line) => {
    if (l.entry) void change(() => ipc.deleteEntry(l.entry?.id ?? 0), "Assignment removed");
  };

  useKeys((e) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return;
    const now = line ? lines.indexOf(line) : -1;
    const pick = (i: number) => setPicked(lines[Math.max(0, Math.min(lines.length - 1, i))]?.key ?? null);
    const onButton = e.target instanceof Element && !!e.target.closest("button");
    switch (e.key) {
      case "ArrowDown":
        pick(now + 1);
        break;
      case "ArrowUp":
        pick(now < 0 ? lines.length - 1 : now - 1);
        break;
      case "ArrowLeft":
        move(-1);
        break;
      case "ArrowRight":
        move(1);
        break;
      case "t":
        set({ date: today() });
        break;
      case "Enter":
        if (!line || onButton) return;
        open(line);
        break;
      case "a":
        if (line) accept(line);
        break;
      case "x":
        if (line && !line.entry) notWork(line);
        break;
      case "Delete":
        if (line) remove(line);
        break;
      default:
        return;
    }
    e.preventDefault();
  });

  const menu = (l: Line): MenuEntry[] => {
    const app = l.block?.kind === "work" && !l.entry ? l.block.label : null;
    return [
      { label: l.entry ? "Change…" : "Assign…", onSelect: () => open(l), keys: "Enter" },
      ...(l.block?.suggestedProject && !l.entry
        ? [{ label: "Accept suggestion", onSelect: () => accept(l), keys: "A" }]
        : []),
      ...(l.entry
        ? [{ label: "Remove assignment", onSelect: () => remove(l), keys: "Delete" }]
        : [{ label: "Not work", onSelect: () => notWork(l), keys: "X" }]),
      "line" as const,
      ...(app ? [{ label: "Privacy for this program…", onSelect: () => openSettings("privacy") }] : []),
      {
        label: "Delete recorded activity…",
        onSelect: () => setWipe({ start: l.start, end: l.end }),
        bad: true,
      },
    ];
  };

  if (error && !day) return <Failed error={error} retry={() => void refetch()} />;

  const open_ms = current?.openMs ?? 0;
  return (
    <div ref={root} className="flex h-full flex-col">
      <div className="flex h-[68px] flex-none items-center gap-4 px-4">
        <div className="flex items-center gap-0.5">
          <IconButton label="Previous day (←)" onClick={() => move(-1)}>
            <Left />
          </IconButton>
          <IconButton label="Next day (→)" disabled={isToday} onClick={() => move(1)}>
            <Right />
          </IconButton>
          <h1 className="ml-1.5 whitespace-nowrap font-figure text-[25px] leading-none">
            {parseDate(date).toLocaleDateString("en-GB", { weekday: "long" })}{" "}
            <span className="text-soft">
              {parseDate(date).toLocaleDateString("en-GB", { day: "numeric", month: "long" })}
            </span>
          </h1>
          {startOfWeek(date, weekStart) !== startOfWeek(today(), weekStart) && (
            <Button look="ghost" className="ml-2 h-7! px-2! text-tide" onClick={() => set({ date: today() })}>
              Today
            </Button>
          )}
        </div>
        <div className="mx-auto max-[1190px]:hidden">
          <WeekRibbon />
        </div>
        <div className="flex items-center gap-4 max-[1190px]:ml-auto">
          <Figure ms={current?.activeMs ?? 0} label="in use" />
          <Figure ms={current?.assignedMs ?? 0} label="assigned" />
          <Button
            look={open_ms >= 60_000 ? "main" : "plain"}
            disabled={open_ms < 60_000}
            onClick={() => go("review")}
          >
            {open_ms >= 60_000
              ? `Review ${duration(open_ms)}`
              : current?.activeMs || current?.assignedMs
                ? "Reviewed"
                : "Nothing to review"}
          </Button>
        </div>
      </div>

      {current ? (
        <Strip
          day={current}
          lines={lines}
          projects={projects}
          dark={dark}
          wholeDay={wholeDay}
          height={height}
          selected={picked}
          range={range}
          onRange={setRange}
          onAssign={(r) => {
            set({ assign: { ...r } });
            setRange(null);
          }}
          onSelect={setPicked}
        />
      ) : (
        <div
          style={{ height: height + 44 }}
          className="flex-none border-line border-y bg-sheet"
          aria-busy="true"
        />
      )}

      {current?.clockChanges.map((c) => (
        <p key={c.at} className="flex-none border-line border-b bg-lamp-bg px-4 py-1.5">
          The PC's clock moved {c.deltaMs < 0 ? "back" : "forward"} by {duration(Math.abs(c.deltaMs))} at{" "}
          {clock(c.at)}.
          {c.deltaMs < 0
            ? " Hours that came round twice keep their first recording and were not counted again."
            : " The skipped time was not counted."}
        </p>
      ))}

      {lines.length === 0 && current ? (
        <Empty today={isToday} sample={sample} mode={status?.mode ?? "off"} />
      ) : (
        <div className="flex min-h-0 flex-1">
          <div className="flex min-w-0 flex-1 flex-col">
            <div className="min-h-0 flex-1">
              <Ledger
                lines={lines}
                projects={projects}
                selected={picked}
                onSelect={setPicked}
                onOpen={open}
                onAccept={accept}
                menu={menu}
              />
            </div>
            <div className="flex h-7 flex-none items-center gap-4 border-line border-t bg-sheet px-4 text-soft text-xs">
              <span>Drag across the strip to assign any stretch</span>
              <button
                type="button"
                className="ml-auto text-tide hover:underline"
                onClick={() => set({ wholeDay: !wholeDay })}
              >
                {wholeDay ? "Show busy hours" : "Show all 24 hours"}
              </button>
            </div>
          </div>
          <Splitter width={details} />
          <aside
            style={{ width: details }}
            className="flex-none overflow-hidden bg-sheet"
            aria-label="Details"
          >
            {current && (
              <Details
                line={line}
                day={current}
                projects={projects}
                onAssign={open}
                onAccept={accept}
                onRemove={remove}
              />
            )}
          </aside>
        </div>
      )}
      <Confirm
        open={wipe !== null}
        title="Delete recorded activity?"
        text={
          wipe && (
            <>
              Everything recorded on {longDate(date)} from {clock(wipe.start)} to {clock(wipe.end)} will be
              erased. This cannot be undone. Time you already assigned stays.
            </>
          )
        }
        action="Delete activity"
        onClose={() => setWipe(null)}
        onConfirm={() => {
          if (wipe)
            void change(() => ipc.deleteActivity(wipe.start, wipe.end)).then(
              (ok) => ok && toast("Activity deleted"),
            );
        }}
      />
    </div>
  );
}

function Figure({ ms, label }: { ms: number; label: string }) {
  const m = Math.round(ms / 60_000);
  return (
    <div className="whitespace-nowrap">
      <span className="figure text-[25px] leading-none">
        {Math.floor(m / 60)}
        <span className="text-[15px] text-soft"> h </span>
        {String(m % 60).padStart(2, "0")}
      </span>
      <span className="ml-1.5 text-soft">{label}</span>
    </div>
  );
}

function Splitter({ width }: { width: number }) {
  const resize = (w: number) => set({ details: Math.min(520, Math.max(260, w)) });
  return (
    // biome-ignore lint/a11y/useSemanticElements: a focusable separator is the pattern for a resizable pane
    <div
      role="separator"
      tabIndex={0}
      aria-orientation="vertical"
      aria-label="Resize details"
      aria-valuenow={width}
      aria-valuemin={260}
      aria-valuemax={520}
      className="relative w-px flex-none cursor-col-resize bg-line before:absolute before:inset-y-0 before:-left-1 before:w-2.5"
      onPointerDown={(e) => e.currentTarget.setPointerCapture(e.pointerId)}
      onPointerMove={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) resize(window.innerWidth - e.clientX);
      }}
      onKeyDown={(e) => {
        const d = e.key === "ArrowLeft" ? 20 : e.key === "ArrowRight" ? -20 : 0;
        if (d === 0) return;
        e.stopPropagation();
        e.preventDefault();
        resize(width + d);
      }}
    />
  );
}

function Empty({ today: isToday, sample, mode }: { today: boolean; sample: boolean; mode: string }) {
  const live = mode === "recording";
  if (!isToday) {
    return <Notice title="Nothing recorded" text="Daytrace did not see any activity on this day." />;
  }
  return (
    <Notice
      title={live ? "The tide is coming in" : "Not recording"}
      text={
        live
          ? "Daytrace is recording. Keep working, and your day appears here within a minute. You can close this window; recording goes on in the tray."
          : "Resume recording from the title bar to fill this day."
      }
    >
      {!sample && <Button onClick={() => void openSample()}>Look at sample data</Button>}
    </Notice>
  );
}
