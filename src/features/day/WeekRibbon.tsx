// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { addDays, hm, longDate, parseDate, startOfWeek, today } from "../../lib/format.ts";
import { ipc } from "../../lib/ipc.ts";
import { set, useApp } from "../../lib/store.ts";

/** Seven days at a glance; a lamp marks days with time left to review. */
export function WeekRibbon() {
  const date = useApp((s) => s.date);
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const from = startOfWeek(date, weekStart);
  const { data = [] } = useQuery({
    queryKey: ["totals", from],
    queryFn: () => ipc.dayTotals(from, addDays(from, 6)),
    placeholderData: (old) => old,
  });
  const days = Array.from({ length: 7 }, (_, i) => addDays(from, i));
  return (
    <nav aria-label="Days of this week" className="flex">
      {days.map((d) => {
        const t = data.find((t) => t.date === d);
        const open = (t?.openMs ?? 0) >= 5 * 60_000;
        return (
          <button
            key={d}
            type="button"
            aria-current={d === date ? "date" : undefined}
            title={longDate(d)}
            disabled={d > today() && !t?.assignedMs}
            onClick={() => set({ date: d })}
            className="relative flex h-10 w-[56px] flex-col items-center justify-center rounded-ctl text-xs leading-tight hover:bg-hover disabled:opacity-45 disabled:hover:bg-transparent aria-[current]:bg-picked"
          >
            <span className={d === today() ? "font-semibold" : "text-soft"}>
              {parseDate(d).toLocaleDateString("en-GB", { weekday: "short", day: "numeric" })}
            </span>
            <span className="sr-only">, </span>
            <span className="tnum">{t?.activeMs ? hm(t.activeMs) : "–"}</span>
            {open && (
              <span className="absolute top-[3px] right-[3px] size-1.5 rounded-full bg-lamp">
                <span className="sr-only">, not fully reviewed</span>
              </span>
            )}
          </button>
        );
      })}
    </nav>
  );
}
