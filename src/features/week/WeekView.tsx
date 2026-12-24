// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQueries, useQuery } from "@tanstack/react-query";
import { useId, useMemo } from "react";
import { Left, Right } from "../../components/ui/icons.tsx";
import { Button, Failed, IconButton } from "../../components/ui/index.tsx";
import { useProjects, useSettled } from "../../lib/data.ts";
import {
  addDays,
  hm,
  hourLabel,
  longDate,
  parseDate,
  rough,
  startOfWeek,
  sum,
  today,
} from "../../lib/format.ts";
import { useNow, useSize } from "../../lib/hooks.ts";
import { type Day, type DayWorth, ipc, type Project, type Worth } from "../../lib/ipc.ts";
import { ledger, visibleRange } from "../../lib/ledger.ts";
import { go, set, useApp } from "../../lib/store.ts";
import { useDark } from "../../lib/theme.ts";
import { SKY, waterShape } from "../../lib/tide.ts";
import { Found } from "./Found.tsx";

const HOUR = 3_600_000;
const LEFT_TO_DO = 5 * 60_000;
const COLS = "grid grid-cols-[128px_minmax(0,1fr)_64px_112px_188px] items-center gap-x-4 px-5";

/** Seven tides under one clock, and what they are worth. */
export function WeekView() {
  const date = useApp((s) => s.date);
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const from = startOfWeek(date, weekStart);
  const dates = useMemo(() => Array.from({ length: 7 }, (_, i) => addDays(from, i)), [from]);
  const settled = useSettled();
  const {
    data: worth,
    error,
    refetch,
  } = useQuery({
    queryKey: ["worth", from],
    queryFn: () => ipc.worth(from, addDays(from, 6)),
    enabled: settled,
  });
  const { data: proof } = useQuery({ queryKey: ["proof"], queryFn: ipc.proof });
  const { data: projects = [] } = useProjects();
  const days = useQueries({
    queries: dates.map((d) => ({ queryKey: ["day", d], queryFn: () => ipc.day(d), enabled: d <= today() })),
  });
  const now = useNow(60_000);
  const dark = useDark();

  if (error) return <Failed error={error} retry={() => void refetch()} />;

  // One clock for all seven, as minutes of the day.
  const ranges = days.flatMap(({ data: d }) => {
    if (!d || ledger(d).length === 0) return [];
    const [lo, hi] = visibleRange(d, false, now);
    return [[lo - d.start, hi - d.start] as const];
  });
  const lo = Math.min(9 * HOUR, ...ranges.map((r) => r[0]));
  const hi = Math.max(17 * HOUR, ...ranges.map((r) => r[1]));
  const waiting = worth?.days.filter((d) => d.openMs >= LEFT_TO_DO) ?? [];
  const thisWeek = from === startOfWeek(today(), weekStart);
  const review = (d: string) => set({ date: d, view: "review" });
  const first = waiting[0];

  return (
    <div className="flex h-full flex-col">
      <div className="flex h-[68px] flex-none items-center gap-0.5 px-4">
        <IconButton label="Previous week" onClick={() => set({ date: addDays(from, -7) })}>
          <Left />
        </IconButton>
        <IconButton
          label="Next week"
          disabled={thisWeek}
          onClick={() => set({ date: [addDays(from, 7), today()].sort()[0] as string })}
        >
          <Right />
        </IconButton>
        <h1 className="ml-1.5 whitespace-nowrap font-figure text-[25px] leading-none">
          {thisWeek ? "This week" : "Week"}{" "}
          <span className="text-soft">
            {thisWeek ? "from" : "of"}{" "}
            {parseDate(from).toLocaleDateString("en-GB", { day: "numeric", month: "long" })}
          </span>
        </h1>
        {!thisWeek && (
          <Button look="ghost" className="ml-2 h-7! px-2! text-tide" onClick={() => set({ date: today() })}>
            This week
          </Button>
        )}
        <div className="ml-auto flex gap-2">
          <Button onClick={() => go("bill")}>Open timesheets</Button>
          {first && (
            <Button look="main" onClick={() => review(first.date)}>
              Review {waiting.length === 1 ? longDate(first.date) : `${waiting.length} days`}
            </Button>
          )}
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto border-line border-t bg-sheet" aria-busy={!worth}>
        {worth && (
          <>
            <dl className="flex flex-wrap items-baseline gap-x-10 gap-y-2 px-5 pt-5 pb-5">
              <Figure
                value={worth.earned.length ? sum(worth.earned) : hm(worth.billableMs)}
                label="earned"
                big
              />
              {worth.waiting.length > 0 && (
                <Figure value={sum(worth.waiting)} label="waiting for your review" lamp big />
              )}
              <Figure value={hm(worth.billableMs)} label="for clients" />
            </dl>
            <Axis lo={lo} hi={hi} day={days.find((d) => d.data)?.data} />
            <ol aria-label="Days">
              {dates.map((d, i) => (
                <Row
                  key={d}
                  date={d}
                  day={days[i]?.data}
                  worth={worth.days[i]}
                  projects={projects}
                  range={[lo, hi]}
                  dark={dark}
                  review={() => review(d)}
                />
              ))}
            </ol>
            <Learned worth={worth} />
            {proof && proof.days > 0 && (
              <p className="max-w-[74ch] px-5 pb-6 text-[14px]">
                <Found p={proof} />
              </p>
            )}
          </>
        )}
      </div>
    </div>
  );
}

function Learned({ worth: w }: { worth: Worth }) {
  const lines = [
    w.smallCount > 0 &&
      `${w.smallCount} ${w.smallCount === 1 ? "piece" : "pieces"} of client work took less than 15 minutes${w.small.length ? `, together about ${rough(w.small)}` : ""}.`,
    w.byRule > 0 && `Your rules assigned ${w.byRule} of ${w.entries} entries by themselves.`,
  ].filter(Boolean);
  if (lines.length === 0) return <div className="h-5" />;
  return <p className="max-w-[74ch] px-5 pt-5 pb-3 text-[14px]">{lines.join(" ")}</p>;
}

function Figure({
  value,
  label,
  big,
  lamp,
}: {
  value: string;
  label: string;
  big?: boolean;
  lamp?: boolean;
}) {
  return (
    <div className="flex flex-row-reverse items-baseline gap-2 whitespace-nowrap">
      <dt className="text-soft">{label}</dt>
      <dd className={`figure leading-none ${big ? "text-[32px]" : "text-[25px]"} ${lamp ? "text-lamp" : ""}`}>
        {value}
      </dd>
    </div>
  );
}

function Axis({ lo, hi, day }: { lo: number; hi: number; day: Day | undefined }) {
  const start = day?.start ?? parseDate(today()).setHours(0, 0, 0, 0);
  const step = hi - lo > 12 * HOUR ? 3 * HOUR : 2 * HOUR;
  const hours: number[] = [];
  for (let t = Math.ceil(lo / step) * step; t < hi; t += step) hours.push(t);
  return (
    <div className={`${COLS} h-6 text-[11px] text-soft`} aria-hidden="true">
      <span />
      <span className="tnum relative h-4">
        {hours.map((t) => (
          <span key={t} className="absolute" style={{ left: `${((t - lo) / (hi - lo)) * 100}%` }}>
            {hourLabel(start + t)}
          </span>
        ))}
      </span>
      <span className="text-right">In use</span>
      <span className="text-right">Earned</span>
      <span />
    </div>
  );
}

function Row(props: {
  date: string;
  day: Day | undefined;
  worth: DayWorth | undefined;
  projects: Project[];
  range: [number, number];
  dark: boolean;
  review: () => void;
}) {
  const { date, day, worth: w } = props;
  const open = (w?.openMs ?? 0) >= LEFT_TO_DO;
  const used = !!day && (day.activeMs > 0 || day.entries.length > 0);
  const d = parseDate(date);
  return (
    <li className={`${COLS} row ${used ? "h-[58px]" : "h-9"}`}>
      <button
        type="button"
        disabled={date > today()}
        onClick={() => set({ date, view: "day" })}
        className="truncate text-left enabled:hover:underline disabled:opacity-45"
        aria-label={`Open ${longDate(date)}`}
      >
        <span className={date === today() ? "font-semibold" : "font-medium"}>
          {d.toLocaleDateString("en-GB", { weekday: "long" })}
        </span>{" "}
        <span className="text-soft">{d.getDate()}</span>
      </button>
      {used ? <Tide day={day} projects={props.projects} range={props.range} dark={props.dark} /> : <span />}
      <span className="tnum text-right">{used ? hm(day.activeMs) : ""}</span>
      <span className="figure truncate text-right text-[17px]">{w?.earned.length ? sum(w.earned) : ""}</span>
      <span className="text-right">
        {open ? (
          <Button className="max-w-full" onClick={props.review}>
            <span className="size-1.5 flex-none rounded-full bg-lamp" />
            <span className="truncate">Review {w?.waiting.length ? sum(w.waiting) : hm(w?.openMs ?? 0)}</span>
            <span className="sr-only">, {longDate(date)}</span>
          </Button>
        ) : (
          used && <span className="pr-3 text-soft">Reviewed</span>
        )}
      </span>
    </li>
  );
}

/** The day strip in small. */
function Tide(props: { day: Day; projects: Project[]; range: [number, number]; dark: boolean }) {
  const { day } = props;
  const [box, width] = useSize<HTMLDivElement>();
  const id = useId().replace(/[^a-z0-9]/gi, "");
  const height = 46;
  const lines = useMemo(() => ledger(day), [day]);
  const [lo, hi] = [day.start + props.range[0], day.start + props.range[1]];
  const x = (t: number) => ((t - lo) / (hi - lo)) * width;
  const [water, crest] = useMemo(
    () => waterShape(day, lines, [lo, hi], { width, height, base: height - 4, top: 9 }),
    [day, lines, lo, hi, width],
  );
  const names = [...new Set(lines.map((l) => l.entry?.projectId).filter((p) => p != null))]
    .map((p) => props.projects.find((q) => q.id === p)?.name)
    .filter(Boolean);
  return (
    <div
      ref={box}
      role="img"
      aria-label={names.length ? names.join(", ") : "Not assigned"}
      title={names.join(", ")}
      className="overflow-hidden rounded-[3px]"
      style={{ height }}
    >
      <svg width={width} height={height} aria-hidden="true">
        <defs>
          <linearGradient
            id={`${id}s`}
            gradientUnits="userSpaceOnUse"
            x1={x(day.start)}
            x2={x(day.end)}
            y1="0"
            y2="0"
          >
            {SKY.map(([h, light, dark]) => (
              <stop
                key={h}
                offset={(h * HOUR) / (day.end - day.start)}
                stopColor={props.dark ? dark : light}
              />
            ))}
          </linearGradient>
          <pattern
            id={`${id}h`}
            width="6"
            height="6"
            patternUnits="userSpaceOnUse"
            patternTransform="rotate(45)"
          >
            <rect width="6" height="6" fill="var(--water-bg)" />
            <path d="M0 0v6" stroke="var(--water)" strokeWidth="2" opacity=".5" />
          </pattern>
          <clipPath id={`${id}c`}>
            <path d={water} />
          </clipPath>
        </defs>
        <rect width={width} height={height} fill={`url(#${id}s)`} />
        <g clipPath={`url(#${id}c)`}>
          <rect width={width} height={height} fill="var(--water-bg)" />
          {lines.map((l) => {
            const p = props.projects.find((p) => p.id === l.entry?.projectId);
            const fill = p
              ? `var(--${p.color})`
              : l.entry || l.kind === "private"
                ? "var(--quiet)"
                : l.kind === "work"
                  ? `url(#${id}h)`
                  : "none";
            return (
              <rect
                key={l.key}
                x={x(l.start)}
                width={Math.max(1, x(l.end) - x(l.start) - 1)}
                height={height}
                fill={fill}
              />
            );
          })}
        </g>
        <path d={crest} fill="none" stroke="var(--ink)" opacity=".5" />
      </svg>
    </div>
  );
}
