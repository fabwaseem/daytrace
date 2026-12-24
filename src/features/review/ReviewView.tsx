// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useEffect, useId, useMemo, useRef, useState } from "react";
import { Button, Failed, Field, Kbd, Notice, Swatch } from "../../components/ui/index.tsx";
import { assign, change, undoLast, useClients, useDay, useProjects, useSettled } from "../../lib/data.ts";
import { addDays, duration, hm, longDate, parseHours, rough, span, sum, today } from "../../lib/format.ts";
import { type AssignInput, type Day, ipc } from "../../lib/ipc.ts";
import { type Line, meetingFor, toReview } from "../../lib/ledger.ts";
import { go, set, useApp } from "../../lib/store.ts";
import { useDark } from "../../lib/theme.ts";
import { NewProject } from "../day/AssignDialog.tsx";
import { type Choice, candidates, PickerList } from "../day/ProjectPicker.tsx";
import { Strip } from "../day/Strip.tsx";
import { When } from "../rules/RulesView.tsx";

const GUESSES = 5;
const PROVEN = 8;

/** The end-of-day review. One question at a time, answered from the keyboard. */
export function ReviewView() {
  const date = useApp((s) => s.date);
  const { data: day, error, refetch } = useDay(date);
  const { data: projects = [] } = useProjects();
  const dark = useDark();
  const current = day?.date === date ? day : undefined;
  const lines = useMemo(() => (current ? toReview(current) : []), [current]);
  const [skipped, setSkipped] = useState<{ date: string; keys: string[] }>({ date, keys: [] });
  const keys = skipped.date === date ? skipped.keys : [];
  const left = lines.filter((l) => !keys.includes(l.key));
  const line = left[0];
  const { data: proof } = useQuery({ queryKey: ["proof"], queryFn: ipc.proof });
  const settled = useSettled();

  if (error && !day) return <Failed error={error} retry={() => void refetch()} />;
  if (!current) return <div className="h-full bg-sheet" aria-busy="true" />;

  const skip = (l: Line) => setSkipped({ date, keys: [...keys, l.key] });
  const back = () => {
    if (keys.length) setSkipped({ date, keys: keys.slice(0, -1) });
    else void undoLast();
  };
  const sure = left.filter((l) => l.block?.suggestedProject);
  const acceptAll = () =>
    void assign(
      sure.map((l) => ({
        start: l.start,
        end: l.end,
        projectId: l.block?.suggestedProject ?? null,
        taskId: l.block?.suggestedTask,
      })),
    );
  // Asked only on the first few days, and before anything gives it away.
  const ask =
    !!line &&
    !!proof &&
    proof.asked.length < GUESSES &&
    !proof.asked.includes(date) &&
    keys.length === 0 &&
    !current.entries.some((e) => e.projectId);
  if (!proof || !settled) return <div className="h-full bg-sheet" aria-busy="true" />;
  if (ask) return <Guess key={date} date={date} />;
  const open = left.reduce((n, l) => n + l.ms, 0);

  return (
    <div className="flex h-full flex-col">
      <div className="flex h-[60px] flex-none items-center gap-4 px-5">
        <h1 className="font-figure text-[25px] leading-none">{longDate(date)}</h1>
        {line && (
          <p className="text-soft">
            {left.length} {left.length === 1 ? "block" : "blocks"} left, {duration(open)}
          </p>
        )}
        {sure.length > 1 && (
          <Button className="ml-auto" onClick={acceptAll}>
            Accept all {sure.length} suggestions <Kbd>Ctrl</Kbd>
            <Kbd>Enter</Kbd>
          </Button>
        )}
      </div>
      <Strip
        day={current}
        lines={lines.length ? [...lines, ...doneLines(current)] : doneLines(current)}
        projects={projects}
        dark={dark}
        wholeDay={false}
        height={104}
        selected={line?.key ?? null}
      />
      {line ? (
        <Question
          key={line.key}
          line={line}
          meeting={meetingFor(current.events, line)?.title ?? null}
          onSkip={() => skip(line)}
          onBack={back}
          onAll={sure.length > 0 ? acceptAll : undefined}
        />
      ) : (
        <Done skipped={keys.length} again={() => setSkipped({ date, keys: [] })} />
      )}
    </div>
  );
}

const doneLines = (day: Day): Line[] =>
  day.entries.map((e) => ({
    key: `e${e.id}`,
    start: Math.max(e.start, day.start),
    end: Math.min(e.end, day.end),
    ms: 0,
    entry: e,
    block: null,
    kind: "entry",
  }));

function Question(props: {
  line: Line;
  meeting: string | null;
  onSkip: () => void;
  onBack: () => void;
  onAll?: () => void;
}) {
  const { line, meeting } = props;
  const { data: projects = [] } = useProjects();
  const { data: clients = [] } = useClients();
  const [query, setQuery] = useState("");
  const [note, setNote] = useState(meeting ?? "");
  const [at, setAt] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const listId = useId();
  const suggested = line.block?.suggestedProject ?? null;
  const items = candidates(projects, clients, suggested, query);
  const first = query
    ? 0
    : Math.max(
        0,
        items.findIndex((c) => c.projectId === suggested && c.taskId === (line.block?.suggestedTask ?? null)),
      );
  // Without a suggestion nothing is marked, so Enter cannot pick by accident.
  const pick = at ?? (suggested || query ? Math.min(first, items.length - 1) : -1);
  const chosen = items[pick];

  useEffect(() => input.current?.focus(), []);

  const answer = async (c: Choice) => {
    if (busy) return;
    setBusy(true);
    const item: AssignInput = { start: line.start, end: line.end, projectId: c.projectId, taskId: c.taskId };
    if (note.trim()) item.note = note.trim();
    await assign([item]);
    setBusy(false);
  };

  const b = line.block;
  return (
    <div className="flex min-h-0 flex-1">
      <div className="min-w-0 flex-1 overflow-y-auto px-[max(2.5rem,7%)] pt-9 pb-6">
        <div className="figure text-[44px] leading-none">{span(line.start, line.end)}</div>
        <p className="mt-2 text-soft">
          {duration(line.ms)}
          {line.kind === "work" && line.end - line.start - line.ms > 60_000 ? " in use" : ""}
        </p>
        {line.kind === "away" ? (
          <p className="mt-7 max-w-[52ch] text-[15px]">
            You were away from the PC during <strong className="font-medium">{meeting}</strong>. Was it work?
          </p>
        ) : line.kind === "private" ? (
          <p className="mt-7 max-w-[52ch] text-[15px]">
            A private program was in front. Only the time was kept.
          </p>
        ) : (
          b && (
            <div className="mt-7 grid max-w-[720px] grid-cols-[minmax(0,2fr)_minmax(0,3fr)] gap-10">
              <Parts parts={b.apps} name="Programs" />
              <Parts parts={b.titles} name="Windows" />
            </div>
          )
        )}
        {meeting && line.kind !== "away" && (
          <p className="mt-6 text-soft">In your calendar at this time: {meeting}</p>
        )}
      </div>

      <div className="flex w-[372px] flex-none flex-col border-line border-l bg-sheet">
        <input
          ref={input}
          className="h-11 flex-none border-line border-b bg-transparent px-4 text-[14px] outline-none"
          placeholder={projects.length ? "Which project?" : "Type the name of your first project"}
          aria-label="Project for this block"
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-activedescendant={chosen ? `${listId}-${pick}` : undefined}
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setAt(null);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            const empty = query === "";
            const digit = empty && !e.ctrlKey && /^[1-9]$/.test(e.key) ? Number(e.key) : null;
            if (e.key === "Enter" && e.ctrlKey) props.onAll?.();
            else if (e.ctrlKey || e.altKey || e.metaKey) return;
            else if (e.key === "ArrowDown") setAt(Math.min(items.length - 1, pick + 1));
            else if (e.key === "ArrowUp") setAt(Math.max(0, pick - 1));
            else if (e.key === "Enter") {
              if (chosen) void answer(chosen);
            } else if (digit) {
              const c = items.find((c) => c.digit === digit);
              if (c) void answer(c);
            } else if (empty && e.key === "0") void answer({ projectId: null, taskId: null });
            else if (empty && e.key === "ArrowRight") props.onSkip();
            else if (empty && e.key === "ArrowLeft") props.onBack();
            else if (e.key === "Escape") {
              if (empty) go("day");
              else setQuery("");
            } else return;
            e.preventDefault();
          }}
        />
        <PickerList id={listId} items={items} at={pick} onHover={() => {}} onPick={(c) => void answer(c)} />
        <NewProject name={query.trim()} onAdded={(id) => void answer({ projectId: id, taskId: null })} />
        <div className="flex-none border-line border-t p-3">
          <input
            className="field"
            aria-label="Note"
            placeholder="Note, if it needs one"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && chosen) void answer(chosen);
              else if (e.key === "Escape" || e.key === "Enter") input.current?.focus();
              else return;
              e.preventDefault();
            }}
          />
          <div className="mt-3 flex gap-2">
            <Button onClick={props.onBack} title="Back (←)">
              Back
            </Button>
            <Button onClick={props.onSkip} title="Skip (→)">
              Skip
            </Button>
            <Button onClick={() => void answer({ projectId: null, taskId: null })}>
              Not work <Kbd>0</Kbd>
            </Button>
            <Button
              look="main"
              className="ml-auto"
              disabled={!chosen}
              onClick={() => chosen && void answer(chosen)}
            >
              Assign
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}

function Parts({ parts, name }: { parts: { label: string; ms: number }[]; name: string }) {
  if (parts.length === 0) return null;
  return (
    <section>
      <h2 className="mb-1.5 font-medium">{name}</h2>
      <ul>
        {parts.slice(0, 7).map((p) => (
          <li key={p.label} className="flex justify-between gap-4 border-line border-t py-1.5">
            <span className="line-clamp-2 break-words">{p.label}</span>
            <span className="tnum flex-none text-soft">{hm(p.ms)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Done({ skipped, again }: { skipped: number; again: () => void }) {
  const date = useApp((s) => s.date);
  const { data: projects = [] } = useProjects();
  const { data: day } = useDay(date);
  const { data: week = [] } = useQuery({
    queryKey: ["totals", "open", date],
    queryFn: () => ipc.dayTotals(addDays(today(), -13), today()),
  });
  const next = [...week].reverse().find((d) => d.date !== date && d.openMs >= 5 * 60_000);
  const sums = new Map<number | null, number>();
  for (const e of day?.entries ?? []) {
    const ms = Math.min(e.end, day?.end ?? e.end) - Math.max(e.start, day?.start ?? e.start);
    sums.set(e.projectId, (sums.get(e.projectId) ?? 0) + ms);
  }
  const rows = [...sums].sort((a, b) => b[1] - a[1]);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => button.current?.focus(), []);

  if (!day?.activeMs && rows.length === 0) {
    return (
      <Notice title="Nothing to review" text="No activity was recorded on this day.">
        <Button onClick={() => go("day")}>Back to the day</Button>
      </Notice>
    );
  }
  return (
    <div className="rise min-h-0 flex-1 overflow-y-auto px-[max(2.5rem,7%)] pt-9 pb-8">
      <h2 className="font-figure text-[32px] leading-tight">
        {skipped ? `Done, with ${skipped} skipped` : "The day is accounted for"}
      </h2>
      <div className="mt-5 flex gap-2">
        {next ? (
          <Button ref={button} look="main" onClick={() => set({ date: next.date })}>
            Review {longDate(next.date)}
          </Button>
        ) : (
          <Button ref={button} look="main" onClick={() => go("day")}>
            Back to the day
          </Button>
        )}
        {skipped > 0 && <Button onClick={again}>Go through skipped</Button>}
        <Button onClick={() => go("week")}>See the week</Button>
      </div>
      <Result />
      <Offer />
      <ul className="mt-8 max-w-[460px]">
        {rows.map(([id, ms]) => {
          const p = projects.find((p) => p.id === id);
          return (
            <li key={id ?? 0} className="flex items-center gap-2.5 border-line border-t py-2">
              <Swatch color={p?.color} />
              <span className={p ? "" : "text-soft"}>{p?.name ?? "Not work"}</span>
              <span className="figure ml-auto text-[17px]">{hm(ms)}</span>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** Asked before the day is shown, so the answer really comes from memory. */
function Guess({ date }: { date: string }) {
  const [text, setText] = useState("");
  const ms = parseHours(text);
  const save = (ms: number | null) => void change(() => ipc.saveGuess(date, ms));
  return (
    <form
      className="flex h-full flex-col justify-center bg-sheet px-[max(2.5rem,12%)] pb-16"
      onSubmit={(e) => {
        e.preventDefault();
        if (ms !== null) save(ms);
      }}
    >
      <h1 className="max-w-[22ch] font-figure text-[34px] leading-[1.15]">
        How many hours did you work for clients on {longDate(date)}?
      </h1>
      <p className="mt-3 max-w-[56ch] text-[14px] text-soft">
        Answer from memory, as you would on a timesheet. After the review you see what you would have missed.
        Daytrace asks this on your first {GUESSES} reviews only.
      </p>
      <div className="mt-7 flex items-start gap-2">
        <Field
          label="Hours"
          value={text}
          onChange={setText}
          placeholder="6:30"
          autoFocus
          error={text.trim() !== "" && ms === null ? "Use hours like 6.5 or 6:30." : null}
          className="w-44"
        />
        <Button type="submit" look="main" className="mt-[21px]" disabled={ms === null}>
          Start the review
        </Button>
        <Button className="mt-[21px]" onClick={() => save(null)}>
          Skip
        </Button>
      </div>
    </form>
  );
}

/** What the day brought, next to what memory had. */
function Result() {
  const date = useApp((s) => s.date);
  const { data: worth } = useQuery({ queryKey: ["worth", date], queryFn: () => ipc.worth(date, date) });
  const { data: guess } = useQuery({ queryKey: ["guess", date], queryFn: () => ipc.guess(date) });
  if (!worth || worth.billableMs === 0) return null;
  const more = guess ? guess.billableMs - guess.guessMs : 0;
  return (
    <p className="mt-6 max-w-[60ch] text-[15px]">
      {hm(worth.billableMs)} for clients{worth.earned.length > 0 && <>, worth {sum(worth.earned)}</>}.{" "}
      {guess &&
        guess.days > 0 &&
        (more >= 60_000 ? (
          <strong className="font-medium">
            From memory you had {hm(guess.guessMs)}, so {duration(more)}
            {guess.found.length > 0 && ` and about ${rough(guess.found)}`} would have been lost.
          </strong>
        ) : (
          `From memory you had ${hm(guess.guessMs)}, so nothing was missed.`
        ))}
    </p>
  );
}

const LATER = "daytrace-ask-later";

/** A rule that was never wrong may take over. */
function Offer() {
  const { data: rules = [] } = useQuery({ queryKey: ["rules"], queryFn: ipc.rules });
  const { data: apps = [] } = useQuery({ queryKey: ["apps"], queryFn: ipc.apps });
  const { data: projects = [] } = useProjects();
  const [later, setLater] = useState<number[]>(() => JSON.parse(localStorage.getItem(LATER) ?? "[]"));
  const r = rules
    .filter((r) => r.enabled && !r.auto && r.misses === 0 && r.hits >= PROVEN && !later.includes(r.id))
    .sort((a, b) => b.hits - a.hits)[0];
  const p = projects.find((p) => p.id === r?.projectId);
  if (!r || !p) return null;
  return (
    <section
      className="mt-6 max-w-[620px] rounded-ctl bg-picked px-4 py-3"
      aria-label="Rule that can take over"
    >
      <p>
        One rule was right {r.hits} of {r.hits} times:{" "}
        <When r={r} appName={(exe) => apps.find((a) => a.app === exe)?.name ?? exe} />, so{" "}
        <b className="font-medium">{p.name}</b>. It can assign that time by itself from now on. Correct it
        once and it asks again.
      </p>
      <div className="mt-3 flex gap-2">
        <Button
          onClick={() =>
            void change(() => ipc.saveRule({ ...r, auto: true }), "This rule now assigns by itself")
          }
        >
          Let it assign
        </Button>
        <Button
          look="ghost"
          onClick={() => {
            const next = [...later, r.id];
            localStorage.setItem(LATER, JSON.stringify(next));
            setLater(next);
          }}
        >
          Keep asking
        </Button>
      </div>
    </section>
  );
}
