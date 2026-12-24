// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useRef } from "react";
import { Button, Swatch } from "../../components/ui/index.tsx";
import { clock, duration, hm, money, span, twelve } from "../../lib/format.ts";
import { type Activity, type Day, ipc, type Part, type Project } from "../../lib/ipc.ts";
import type { Line } from "../../lib/ledger.ts";

interface Props {
  line: Line | null;
  day: Day;
  projects: Project[];
  onAssign: (l: Line) => void;
  onAccept: (l: Line) => void;
  onRemove: (l: Line) => void;
}

export function Details({ line, day, projects, onAssign, onAccept, onRemove }: Props) {
  if (!line) {
    return <Summary day={day} projects={projects} />;
  }
  const { entry, block } = line;
  const project = projects.find((p) => p.id === entry?.projectId);
  const guess = entry ? undefined : projects.find((p) => p.id === block?.suggestedProject);
  return (
    <div className="flex h-full flex-col">
      <div className="flex-none px-5 pt-4 pb-4">
        <div className="figure text-[26px] leading-tight">{span(line.start, line.end)}</div>
        <div className="mt-0.5 text-soft">
          {duration(line.ms)}
          {!entry && line.kind === "work" && line.end - line.start - line.ms > 60_000 ? " in use" : ""}
          {entry && entry.rateMinor > 0 && entry.billable
            ? `, ${money(Math.round(((entry.end - entry.start) / 3_600_000) * entry.rateMinor), entry.currency)} before rounding`
            : ""}
        </div>
        {entry && (
          <div className="mt-3 flex items-center gap-2">
            <Swatch color={project?.color} />
            <span className="font-medium">{project?.name ?? "Not work"}</span>
            {project && <span className="text-soft">{entry.billable ? "Billable" : "Not billable"}</span>}
          </div>
        )}
        {entry?.byRule && <p className="mt-2 text-soft">Assigned by one of your rules.</p>}
        {entry?.note && <p className="selectable mt-2">{entry.note}</p>}
        <div className="mt-4 flex flex-wrap gap-2">
          {guess && (
            <Button look="main" onClick={() => onAccept(line)}>
              Assign to {guess.name}
            </Button>
          )}
          <Button look={guess || entry ? "plain" : "main"} onClick={() => onAssign(line)}>
            {entry ? "Change" : guess ? "Something else" : "Assign"}
          </Button>
          {entry && <Button onClick={() => onRemove(line)}>Remove</Button>}
        </div>
      </div>
      {block?.kind === "work" && (
        <>
          <Shares parts={block.apps} total={block.activeMs} />
          <Timeline start={line.start} end={line.end} />
        </>
      )}
      {line.kind === "away" && (
        <p className="border-line border-t px-5 py-4 text-soft">
          Nothing was recorded here. If this was a meeting or a call away from the PC, assign it to a project.
        </p>
      )}
      {block?.kind === "private" && (
        <p className="border-line border-t px-5 py-4 text-soft">
          A private program or browser window was in front. Only the time was kept.
        </p>
      )}
    </div>
  );
}

/** The day by project, for when no line is chosen. */
function Summary({ day, projects }: { day: Day; projects: Project[] }) {
  const sums = new Map<number | null, number>();
  const worth = new Map<string, number>();
  for (const e of day.entries) {
    const ms = Math.min(e.end, day.end) - Math.max(e.start, day.start);
    sums.set(e.projectId, (sums.get(e.projectId) ?? 0) + ms);
    if (e.projectId && e.billable && e.rateMinor)
      worth.set(e.currency, (worth.get(e.currency) ?? 0) + (ms / 3_600_000) * e.rateMinor);
  }
  const rows = [...sums].sort((a, b) => Number(a[0] === null) - Number(b[0] === null) || b[1] - a[1]);
  const most = Math.max(day.openMs, ...sums.values(), 1);
  const row = (key: string, name: string, color: string | null, ms: number, quiet: boolean) => (
    <li key={key} className="mt-3">
      <div className="flex items-center gap-2">
        {color && <Swatch color={color} />}
        <span className={`truncate ${quiet ? "text-soft" : ""}`}>{name}</span>
        <span className="figure ml-auto text-[15px]">{hm(ms)}</span>
      </div>
      <div
        className="mt-1 h-[3px] rounded-full"
        style={{ width: `${(ms / most) * 100}%`, background: color ? `var(--${color})` : "var(--quiet)" }}
      />
    </li>
  );
  return (
    <div className="h-full overflow-y-auto px-5 py-4">
      <h2 className="font-figure text-[19px]">The day by project</h2>
      {rows.length === 0 ? (
        <p className="mt-2 text-soft">Nothing is assigned yet. Choose a line, or start the review.</p>
      ) : (
        <ul>
          {rows.map(([id, ms]) => {
            const p = projects.find((p) => p.id === id);
            return row(String(id), p?.name ?? "Not work", p?.color ?? null, ms, !p);
          })}
          {day.openMs >= 60_000 && row("open", "Not assigned yet", null, day.openMs, true)}
        </ul>
      )}
      {worth.size > 0 && (
        <p className="mt-5 border-line border-t pt-3 text-soft">
          {[...worth].map(([c, minor]) => money(Math.round(minor), c)).join(" + ")} before rounding
        </p>
      )}
    </div>
  );
}

function Shares({ parts, total }: { parts: Part[]; total: number }) {
  return (
    <ul className="flex-none border-line border-t px-5 py-3">
      {parts.map((p) => (
        <li key={p.label} className="relative flex justify-between gap-3 py-1">
          <span className="truncate">{p.label}</span>
          <span className="tnum text-soft">{hm(p.ms)}</span>
          <span
            className="absolute bottom-0 left-0 h-0.5 bg-tide/60"
            style={{ width: `${Math.max(2, (p.ms / Math.max(1, total)) * 100)}%` }}
          />
        </li>
      ))}
    </ul>
  );
}

/** Every recorded window of the stretch, in order. */
function Timeline({ start, end }: { start: number; end: number }) {
  const { data = [] } = useQuery({
    queryKey: ["activities", start, end],
    queryFn: () => ipc.activities(start, end),
  });
  const box = useRef<HTMLDivElement>(null);
  const v = useVirtualizer({
    count: data.length,
    getScrollElement: () => box.current,
    estimateSize: () => 38,
    overscan: 6,
  });
  return (
    <div ref={box} className="min-h-0 flex-1 overflow-y-auto border-line border-t">
      <div className="relative" style={{ height: v.getTotalSize() }}>
        {v.getVirtualItems().map((i) => {
          const a = data[i.index];
          if (!a) return null;
          return (
            <div
              key={i.key}
              className="absolute inset-x-0 top-0 grid grid-cols-[auto_1fr_auto] items-baseline gap-2 px-5 py-1"
              style={{ translate: `0 ${i.start}px`, height: 38 }}
            >
              <span className={`tnum text-soft text-xs ${twelve ? "w-[58px] whitespace-nowrap" : "w-9"}`}>
                {clock(a.start)}
              </span>
              <span className="min-w-0">
                <span className="block truncate leading-4">{text(a)}</span>
                <span className="block truncate text-soft text-xs leading-4">{a.domain ?? a.appName}</span>
              </span>
              <span className="tnum text-soft text-xs">{short(a.end - a.start)}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

const text = (a: Activity) =>
  a.kind === "private"
    ? "Private"
    : a.kind === "active"
      ? a.title || a.appName || "Desktop"
      : { idle: "Away", locked: "Screen locked", asleep: "Computer asleep", paused: "Recording paused" }[
          a.kind
        ];

const short = (ms: number) => (ms < 60_000 ? `${Math.max(1, Math.round(ms / 1000))} s` : hm(ms));
