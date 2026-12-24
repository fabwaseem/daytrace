// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { type KeyboardEvent, type PointerEvent, useId, useMemo, useState } from "react";
import { Swatch } from "../../components/ui/index.tsx";
import { clock, duration, hourLabel, longDate, span } from "../../lib/format.ts";
import { useNow, useSize } from "../../lib/hooks.ts";
import type { Day, Project } from "../../lib/ipc.ts";
import type { Line } from "../../lib/ledger.ts";
import { visibleRange } from "../../lib/ledger.ts";
import { SKY, STEP, waterShape } from "../../lib/tide.ts";

const HOUR = 3_600_000;
const EDGE_PX = 7;

export interface Range {
  start: number;
  end: number;
}

interface Props {
  day: Day;
  lines: Line[];
  projects: Project[];
  dark: boolean;
  wholeDay: boolean;
  height: number;
  selected: string | null;
  range?: Range | null;
  onRange?: (r: Range | null) => void;
  onAssign?: (r: Range) => void;
  onSelect?: (key: string) => void;
}

/** The day as one strip of water under the sky of each hour. */
export function Strip(props: Props) {
  const { day, lines, height } = props;
  const [box, width] = useSize<HTMLDivElement>();
  const id = useId().replace(/[^a-z0-9]/gi, "");
  const now = useNow(30_000);
  const [drag, setDrag] = useState<{ from: number; moved: boolean } | null>(null);
  const [hover, setHover] = useState<number | null>(null);

  const [lo, hi] = visibleRange(day, props.wholeDay, now);
  const x = (t: number) => ((t - lo) / (hi - lo)) * width;
  const at = (px: number) => lo + (px / Math.max(1, width)) * (hi - lo);
  const colorOf = useMemo(() => new Map(props.projects.map((p) => [p.id, p.color])), [props.projects]);

  const base = height - 10;
  const top = 34;
  const [water, crest] = useMemo(
    () => waterShape(day, lines, [lo, hi], { width, height, base, top }),
    [day, lines, lo, hi, width, base, height],
  );

  const edges = useMemo(() => lines.flatMap((l) => [l.start, l.end]), [lines]);
  const snap = (t: number) => {
    const near = edges.find((e) => Math.abs(x(e) - x(t)) < EDGE_PX);
    const stepped = day.start + Math.round((t - day.start) / STEP) * STEP;
    return Math.min(day.end, Math.max(day.start, near ?? stepped));
  };

  const pointer = (e: PointerEvent) => at(e.clientX - (box.current?.getBoundingClientRect().left ?? 0));
  const active = !!props.onRange;
  const down = (e: PointerEvent) => {
    if (!active || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setDrag({ from: pointer(e), moved: false });
  };
  const move = (e: PointerEvent) => {
    const t = pointer(e);
    setHover(t);
    if (!drag) return;
    if (!drag.moved && Math.abs(x(t) - x(drag.from)) < 4) return;
    if (!drag.moved) setDrag({ ...drag, moved: true });
    const [a, b] = [snap(Math.min(drag.from, t)), snap(Math.max(drag.from, t))];
    props.onRange?.(b > a ? { start: a, end: b } : null);
  };
  const up = () => {
    if (!drag) return;
    if (drag.moved) {
      if (props.range) props.onAssign?.(props.range);
    } else {
      props.onRange?.(null);
      const l = lines.find((l) => l.start <= drag.from && l.end > drag.from);
      if (l) props.onSelect?.(l.key);
    }
    setDrag(null);
  };
  const keys = (e: KeyboardEvent) => {
    if (!active) return;
    const first = lines.find((l) => l.kind === "work") ?? lines[0];
    const r = props.range ?? (first ? { start: first.start, end: first.end } : null);
    if (!r) return;
    const d = e.key === "ArrowLeft" ? -STEP : e.key === "ArrowRight" ? STEP : 0;
    if (d !== 0) {
      if (!props.range) props.onRange?.(r);
      else if (e.shiftKey) props.onRange?.({ start: r.start, end: Math.max(r.start + STEP, r.end + d) });
      else props.onRange?.({ start: r.start + d, end: r.end + d });
    } else if (e.key === "Enter" && props.range) props.onAssign?.(props.range);
    else if (e.key === "Escape") props.onRange?.(null);
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  const hours: number[] = [];
  const wide = width / ((hi - lo) / HOUR) > 46;
  for (let t = lo; t <= hi; t += HOUR) hours.push(t);

  const over = hover !== null && !drag ? lines.find((l) => l.start <= hover && l.end > hover) : undefined;
  const name = (l: Line) =>
    l.entry
      ? (props.projects.find((p) => p.id === l.entry?.projectId)?.name ?? "Not work")
      : l.kind === "work"
        ? `${l.block?.label ?? ""}, not assigned`
        : (l.block?.label ?? "");
  const shown = props.range ?? over ?? null;

  // Names under the water. Neighbours that belong together share one.
  const names: {
    key: string;
    start: number;
    end: number;
    text: string;
    color: string | null;
    open: boolean;
  }[] = [];
  for (const l of [...lines].sort((a, b) => a.start - b.start)) {
    if (l.kind === "away" || l.kind === "paused") continue;
    const p = l.entry ? props.projects.find((p) => p.id === l.entry?.projectId) : undefined;
    const text = l.entry
      ? (p?.name ?? "Not work")
      : l.kind === "private"
        ? "Private"
        : (l.block?.label ?? "");
    const last = names.at(-1);
    if (last && last.text === text && last.open === !l.entry && l.start - last.end < 3 * STEP)
      last.end = l.end;
    else
      names.push({ key: l.key, start: l.start, end: l.end, text, color: p?.color ?? null, open: !l.entry });
  }

  return (
    <div className="flex-none border-line border-y">
      {/* biome-ignore lint/a11y/noStaticElementInteractions: the role below is a slider or an image */}
      {/* biome-ignore lint/a11y/useAriaPropsSupportedByRole: both roles take a label */}
      <div
        ref={box}
        role={active ? "slider" : "img"}
        tabIndex={active ? 0 : undefined}
        aria-label={`${longDate(day.date)}, ${duration(day.activeMs)} in use. ${active ? "Arrow keys choose a stretch, Enter assigns it." : ""}`}
        aria-valuemin={active ? 0 : undefined}
        aria-valuemax={active ? 1440 : undefined}
        aria-valuenow={active ? Math.round(((props.range?.start ?? lo) - day.start) / 60_000) : undefined}
        aria-valuetext={
          active
            ? props.range
              ? `${clock(props.range.start)} to ${clock(props.range.end)}`
              : "Nothing chosen"
            : undefined
        }
        className="relative touch-none overflow-hidden outline-offset-[-2px]!"
        style={{ height }}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerLeave={() => setHover(null)}
        onKeyDown={keys}
        data-testid="strip"
      >
        <svg width={width} height={height} className="absolute inset-0" aria-hidden="true">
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
          {hours.map((t) => (
            <path key={t} d={`M${x(t).toFixed(1)} 0v${height}`} stroke="var(--ink)" opacity=".07" />
          ))}

          <g clipPath={`url(#${id}c)`}>
            <rect width={width} height={height} fill="var(--water-bg)" />
            {lines.map((l) => {
              const color = l.entry?.projectId ? colorOf.get(l.entry.projectId) : null;
              const fill = color
                ? `var(--${color})`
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
                  y="0"
                  height={height}
                  fill={fill}
                  opacity={props.selected && props.selected !== l.key ? 0.72 : 0.94}
                  style={{ transition: "fill 200ms ease-out, opacity 140ms ease-out" }}
                />
              );
            })}
          </g>
          <path d={crest} fill="none" stroke="var(--ink)" strokeWidth="1.2" opacity=".55" />

          {lines
            .filter((l) => l.key === props.selected)
            .map((l) => (
              <rect
                key={l.key}
                x={x(l.start)}
                width={Math.max(2, x(l.end) - x(l.start))}
                y={height - 4}
                height="4"
                fill="var(--ink)"
              />
            ))}
          {props.range && (
            <g>
              <rect
                x={x(props.range.start)}
                width={x(props.range.end) - x(props.range.start)}
                height={height}
                fill="var(--tide)"
                opacity=".18"
              />
              <path
                d={`M${x(props.range.start)} 0v${height}M${x(props.range.end)} 0v${height}`}
                stroke="var(--tide)"
                strokeWidth="2"
              />
            </g>
          )}
          {now > day.start && now < day.end && (
            <g>
              <path d={`M${x(now)} 8v${height}`} stroke="var(--lamp)" strokeWidth="1.5" />
              <circle cx={x(now)} cy="8" r="4" fill="var(--lamp)" />
            </g>
          )}
        </svg>

        {day.events.map((e) => (
          <div
            key={e.id}
            title={`${e.title}, ${clock(e.start)} to ${clock(e.end)}`}
            className="absolute top-2 h-5 overflow-hidden border-ink/50 border-l-2 bg-sheet/70 pl-1.5 text-[11px] leading-5"
            style={{ left: x(e.start), width: Math.max(6, x(e.end) - x(e.start)) }}
          >
            <span className="block truncate">{e.title}</span>
          </div>
        ))}
        {shown && (
          <div
            className="pointer-events-none absolute top-8 z-10 whitespace-nowrap rounded-[4px] bg-raised px-2 py-0.5 shadow-float"
            style={
              x(shown.start) > width - 260
                ? { right: Math.max(4, width - x(shown.end)) }
                : { left: Math.max(4, x(shown.start)) }
            }
          >
            <span className="tnum">{span(shown.start, shown.end)}</span>
            <span className="ml-2 text-soft">
              {props.range ? duration(shown.end - shown.start) : over ? name(over) : ""}
            </span>
          </div>
        )}
      </div>
      <div className="relative h-[22px] overflow-hidden border-line border-b bg-sheet" aria-hidden="true">
        {names.map((n, i) => {
          // A name may run on over a break, but not into the next one.
          const next = names[i + 1];
          const w = (next ? x(next.start) : width) - x(n.start);
          const needs = n.text.length * 6.4 + (n.color ? 24 : 8);
          return w < Math.min(needs, 90) ? null : (
            <span
              key={n.key}
              className={`absolute top-0 flex h-full items-center gap-1.5 overflow-hidden pr-2 text-xs ${n.open ? "text-soft" : "font-medium"}`}
              style={{ left: x(n.start), width: w }}
            >
              {n.color && <Swatch color={n.color} />}
              <span className="truncate">{n.text}</span>
            </span>
          );
        })}
      </div>
      <div className="tnum relative h-5 bg-sheet text-[11px] text-soft" aria-hidden="true">
        {hours.slice(0, -1).map((t, i) =>
          wide || i % 2 === 0 ? (
            <span key={t} className="absolute top-0.5 pl-1" style={{ left: x(t) }}>
              {hourLabel(t)}
            </span>
          ) : null,
        )}
      </div>
    </div>
  );
}
