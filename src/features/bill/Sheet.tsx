// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useId, useRef, useState } from "react";
import { Down, Lock } from "../../components/ui/icons.tsx";
import { Swatch } from "../../components/ui/index.tsx";
import { change } from "../../lib/data.ts";
import { duration, hm, longDate, money, sum } from "../../lib/format.ts";
import { type Desk, type DeskLine, ipc, type LeftOut } from "../../lib/ipc.ts";
import { set } from "../../lib/store.ts";

const COLS = "grid grid-cols-[18px_minmax(130px,1fr)_minmax(0,2.6fr)_52px_92px] gap-x-4 px-6";

/** The timesheet as the client will read it, with what stays behind. */
export function Sheet({ desk }: { desk: Desk }) {
  const days = new Map<string, DeskLine[]>();
  for (const l of desk.lines) days.set(l.date, [...(days.get(l.date) ?? []), l]);
  const kept = desk.lines.reduce((n, l) => n + l.leftOut.length, 0);
  const wrong = desk.lines.filter((l) => l.included && l.concerns.length > 0).length;
  const off = desk.lines.filter((l) => !l.included).length;
  return (
    <section aria-label={`Timesheet for ${desk.client || "no client"}`} className="max-w-[1040px] pb-10">
      <div className="flex items-start gap-8 px-6 pt-5 pb-4">
        <div className="min-w-0 flex-1">
          <h2 className="truncate font-figure text-[25px] leading-tight">
            {desk.client || "Without a client"}
          </h2>
          <p className="mt-1 max-w-[66ch] text-soft">
            These are the words your client will read, drafted from what you had open. Change any of them.
          </p>
        </div>
        <div className="flex-none text-right">
          <div className="figure text-[25px] leading-tight">
            {desk.amounts.length ? sum(desk.amounts) : hm(desk.ms)}
          </div>
          <div className="mt-1 text-soft">
            {duration(desk.ms)}
            {off > 0 && `, ${off} ${off === 1 ? "line" : "lines"} kept back`}
          </div>
        </div>
      </div>
      {wrong > 0 && (
        <p className="mx-6 mb-3 rounded-ctl bg-lamp-bg px-3 py-2" role="status">
          {wrong === 1 ? "One line has" : `${wrong} lines have`} something your client may not need to see. It
          is marked below.
        </p>
      )}
      {kept > 0 && (
        <p className="flex items-center gap-2 px-6 pb-4 text-soft">
          <Lock />
          <span>
            {kept} window {kept === 1 ? "title was" : "titles were"} left out: mail, other clients, contact
            details, amounts and websites without a rule. Names of people are not recognised, so read it once.
          </span>
        </p>
      )}
      {[...days].map(([date, lines]) => (
        <section
          key={date}
          aria-label={longDate(date)}
          className="[contain-intrinsic-size:auto_110px] [content-visibility:auto]"
        >
          <h3 className="mt-3 flex items-baseline gap-3 border-line border-b px-6 pb-1.5 font-medium">
            <button
              type="button"
              className="hover:text-tide hover:underline"
              onClick={() => set({ view: "day", date })}
            >
              {longDate(date)}
            </button>
            {lines[0]?.late && <span className="font-normal text-lamp">Missed on the last timesheet</span>}
          </h3>
          {lines.map((l) => (
            <Line key={`${l.projectId}-${l.taskId}-${l.rateMinor}`} l={l} />
          ))}
        </section>
      ))}
    </section>
  );
}

function Line({ l }: { l: DeskLine }) {
  const [text, setText] = useState(l.text);
  const [open, setOpen] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const id = useId();
  const what = [l.project, l.task].filter(Boolean).join(", ");
  useEffect(() => setText(l.text), [l.text]);
  // Grows with its text. The read of `text` is what makes it run again.
  useEffect(() => {
    const el = area.current;
    if (!el || text === null) return;
    el.style.height = "0";
    el.style.height = `${el.scrollHeight + 2}px`;
  }, [text]);

  const save = (t: string | null, included = l.included) => void change(() => ipc.saveLine(l, t, included));
  const written = l.suggested ? null : l.text;
  const leave = () => {
    if (text.trim() !== l.text) save(text.trim());
  };
  return (
    <div className={`${COLS} row items-start py-2`}>
      <input
        type="checkbox"
        aria-label={`Put ${what} on this timesheet`}
        checked={l.included}
        onChange={(e) => save(written, e.target.checked)}
        className="mt-1.5 size-4 accent-(--tide)"
      />
      <span className={`mt-1 flex min-w-0 items-baseline gap-2 ${l.included ? "" : "text-soft"}`}>
        <Swatch color={l.color} />
        <span className="min-w-0">
          <span className="block truncate">{l.project}</span>
          {l.task && <span className="block truncate text-soft">{l.task}</span>}
        </span>
      </span>
      <div className="min-w-0">
        <textarea
          ref={area}
          rows={1}
          maxLength={500}
          aria-label={`Description of ${what}, ${longDate(l.date)}`}
          aria-describedby={l.concerns.length ? `${id}-c` : undefined}
          placeholder="No description"
          value={text}
          disabled={!l.included}
          onChange={(e) => setText(e.target.value.replace(/\n/g, " "))}
          onBlur={leave}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              e.currentTarget.blur();
            } else if (e.key === "Escape") setText(l.text);
          }}
          className="field block resize-none overflow-hidden border-transparent! bg-transparent! py-1 leading-normal hover:border-line! focus:border-tide! focus:bg-raised! disabled:text-soft disabled:line-through"
        />
        {l.concerns.length > 0 && l.included && (
          <p id={`${id}-c`} className="mt-1 px-2 text-lamp">
            {l.concerns.map((c) => `“${c.text}” looks like ${named(c.why)}`).join(". ")}.
          </p>
        )}
        <div className="flex gap-4 px-2">
          {l.leftOut.length > 0 && (
            <button
              type="button"
              aria-expanded={open}
              onClick={() => setOpen(!open)}
              className="flex h-6 items-center gap-1 text-soft text-xs hover:text-ink"
            >
              {l.leftOut.length} left out
              <span className={open ? "rotate-180" : ""}>
                <Down />
              </span>
            </button>
          )}
          {!l.suggested && (
            <button
              type="button"
              onClick={() => save(null)}
              className="h-6 text-soft text-xs hover:text-ink hover:underline"
            >
              Use the draft again
            </button>
          )}
        </div>
        {open && <LeftOutList list={l.leftOut} />}
      </div>
      <span className={`tnum mt-1 text-right ${l.included ? "" : "text-soft"}`}>{hm(l.ms)}</span>
      <span className={`tnum mt-1 text-right ${l.included ? "" : "text-soft"}`}>
        {l.rateMinor ? money(l.amountMinor, l.currency) : "No rate"}
      </span>
    </div>
  );
}

const named = (why: string) => {
  if (why === "another client" || why === "hidden word")
    return why === "hidden word" ? "a word you hide" : why;
  return `${/^[aeiou]/.test(why) ? "an" : "a"} ${why}`;
};

function LeftOutList({ list }: { list: LeftOut[] }) {
  return (
    <ul className="mt-1 mb-1 border-line border-l-2 pl-3 text-xs">
      {list.map((o) => (
        <li key={o.text} className="flex gap-3 py-0.5">
          <span className="min-w-0 flex-1 truncate text-soft line-through" title={o.text}>
            {o.text}
          </span>
          <span className="flex-none">{o.why}</span>
        </li>
      ))}
    </ul>
  );
}
