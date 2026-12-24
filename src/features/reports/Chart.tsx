// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useMemo, useState } from "react";
import { Swatch } from "../../components/ui/index.tsx";
import { hm, longDate, shortDate } from "../../lib/format.ts";
import { useSize } from "../../lib/hooks.ts";
import type { Report } from "../../lib/ipc.ts";
import { type Bucket, buckets } from "../../lib/report.ts";

const TOP = 10;
const BOTTOM = 22;
const LEFT = 40;
const NAMED = 7;
const HOUR = 3_600_000;

/** Hours over time, stacked by project. The table below holds the same numbers. */
export function Chart({
  report,
  weekStart,
  height: H,
}: {
  report: Report;
  weekStart: number;
  height: number;
}) {
  const [box, width] = useSize<HTMLDivElement>();
  const [over, setOver] = useState<number | null>(null);
  const data = useMemo(() => buckets(report, weekStart), [report, weekStart]);

  // A project keeps its colour whatever is filtered. Small ones share one grey.
  const projects = useMemo(() => {
    const sum = new Map<number, { id: number; name: string; color: string; ms: number }>();
    for (const l of report.lines) {
      const p = sum.get(l.projectId) ?? { id: l.projectId, name: l.project, color: l.color, ms: 0 };
      p.ms += l.ms;
      sum.set(l.projectId, p);
    }
    return [...sum.values()].sort((a, b) => b.ms - a.ms);
  }, [report]);
  const named = projects.slice(0, projects.length > NAMED + 1 ? NAMED : NAMED + 1);
  const rest = projects.length - named.length;

  const most = Math.max(HOUR, ...data.map((b) => b.ms));
  const step = [1, 2, 4, 8, 20, 40, 80, 200].map((h) => h * HOUR).find((s) => most / s <= 4) ?? 400 * HOUR;
  const max = Math.ceil(most / step) * step;
  const y = (ms: number) => TOP + (1 - ms / max) * (H - TOP - BOTTOM);
  const slot = Math.max(1, (width - LEFT) / data.length);
  const bar = Math.min(36, Math.max(3, slot * 0.62));
  const every = Math.ceil(56 / slot);
  const shown = over === null ? undefined : data[over];

  const stack = (b: Bucket) => {
    const parts = named.flatMap((p) => {
      const ms = b.parts.find((x) => x.projectId === p.id)?.ms ?? 0;
      return ms > 0 ? [{ key: p.id, name: p.name, color: p.color as string | null, ms }] : [];
    });
    const other = b.ms - parts.reduce((n, p) => n + p.ms, 0);
    if (other > 0) parts.push({ key: 0, name: "Other projects", color: null, ms: other });
    return parts;
  };

  return (
    <figure className="px-5 pt-2 pb-3" aria-label="Hours over time by project">
      <div ref={box} className="relative" style={{ height: H }} onPointerLeave={() => setOver(null)}>
        <svg width={width} height={H} role="img" aria-label="Stacked bars; the table below lists every value">
          {Array.from({ length: Math.round(max / step) + 1 }, (_, i) => i * step).map((v) => (
            <g key={v}>
              <path d={`M${LEFT} ${y(v)}H${width}`} stroke="var(--line)" />
              <text x={LEFT - 8} y={y(v) + 4} textAnchor="end" fontSize="11" fill="var(--soft)">
                {v / HOUR} h
              </text>
            </g>
          ))}
          {data.map((b, i) => {
            const x = LEFT + slot * i + (slot - bar) / 2;
            let base = 0;
            const parts = stack(b);
            return (
              <g key={b.from} opacity={over === null || over === i ? 1 : 0.55}>
                {parts.map((p, n) => {
                  const [bottom, top] = [y(base), y(base + p.ms)];
                  base += p.ms;
                  const h = Math.max(1, bottom - top - (n ? 2 : 0));
                  const r = n === parts.length - 1 ? Math.min(3, bar / 2, h) : 0;
                  return (
                    <path
                      key={p.key}
                      d={`M${x} ${top + h}V${top + r}q0 ${-r} ${r} ${-r}h${bar - 2 * r}q${r} 0 ${r} ${r}V${top + h}Z`}
                      fill={p.color ? `var(--${p.color})` : "var(--quiet)"}
                    />
                  );
                })}
                {i % every === 0 && (
                  <text x={x + bar / 2} y={H - 6} textAnchor="middle" fontSize="11" fill="var(--soft)">
                    {b.label}
                  </text>
                )}
                <rect
                  x={LEFT + slot * i}
                  width={slot}
                  height={H}
                  fill="transparent"
                  onPointerEnter={() => setOver(i)}
                />
              </g>
            );
          })}
        </svg>
        {shown && over !== null && shown.ms > 0 && (
          <div
            className="popup pointer-events-none absolute top-1 z-10 w-56 px-3 py-2"
            style={
              LEFT + slot * over > width / 2
                ? { right: width - LEFT - slot * over + 6 }
                : { left: LEFT + slot * (over + 1) + 6 }
            }
          >
            <div className="flex justify-between font-medium">
              <span>
                {shown.from === shown.to
                  ? longDate(shown.from)
                  : `${shortDate(shown.from)} – ${shortDate(shown.to)}`}
              </span>
              <span className="tnum">{hm(shown.ms)}</span>
            </div>
            {stack(shown).map((p) => (
              <div key={p.key} className="mt-1 flex items-center gap-2">
                <Swatch color={p.color} />
                <span className="truncate">{p.name}</span>
                <span className="tnum ml-auto text-soft">{hm(p.ms)}</span>
              </div>
            ))}
          </div>
        )}
      </div>
      {projects.length > 1 && (
        <figcaption className="mt-2 flex flex-wrap gap-x-4 gap-y-1 pl-10">
          {named.map((p) => (
            <span key={p.id} title={p.name} className="flex max-w-52 items-center gap-1.5 text-soft">
              <Swatch color={p.color} /> <span className="truncate">{p.name}</span>
            </span>
          ))}
          {rest > 0 && (
            <span className="flex items-center gap-1.5 text-soft">
              <Swatch color={null} /> {rest} other projects
            </span>
          )}
        </figcaption>
      )}
    </figure>
  );
}
