// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { More } from "../../components/ui/icons.tsx";
import { Button, Confirm, Failed, IconButton, Menu, Notice, Select } from "../../components/ui/index.tsx";
import { change, refresh, useClients, useSettled } from "../../lib/data.ts";
import {
  addDays,
  duration,
  hm,
  isoDate,
  parseDate,
  shortDate,
  startOfWeek,
  sum,
  today,
} from "../../lib/format.ts";
import { type Due, ipc, type Money, type Sent, type SheetOptions } from "../../lib/ipc.ts";
import { complain, go, set, toast, useApp } from "../../lib/store.ts";
import { SheetDialog } from "../reports/SheetDialog.tsx";
import { Sheet } from "./Sheet.tsx";

const LEFT_TO_DO = 15 * 60_000;

/** The last day a timesheet may cover. */
function ends(weekStart: number): { value: string; label: string }[] {
  const now = parseDate(today());
  const month = isoDate(new Date(now.getFullYear(), now.getMonth(), 0));
  const week = addDays(startOfWeek(today(), weekStart), -1);
  const list = [
    { value: today(), label: "All work until today" },
    { value: week, label: `Until last week, ${shortDate(week)}` },
    { value: month, label: `Until last month, ${shortDate(month)}` },
  ];
  return list.filter((o, i) => list.findIndex((p) => p.value === o.value) === i);
}

function total(list: Money[][]): Money[] {
  const by = new Map<string, number>();
  for (const m of list.flat()) by.set(m.currency, (by.get(m.currency) ?? 0) + m.minor);
  return [...by].map(([currency, minor]) => ({ currency, minor }));
}

export function BillView() {
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const settled = useSettled();
  const [until, setUntil] = useState(today);
  const [picked, setPicked] = useState<number | null | undefined>();
  const { data: clients = [] } = useClients();
  const {
    data: due,
    error,
    refetch,
  } = useQuery({
    queryKey: ["due", until],
    queryFn: () => ipc.due(until),
    enabled: settled,
    placeholderData: (old) => old,
  });
  const { data: sent = [] } = useQuery({ queryKey: ["sent"], queryFn: ipc.sentSheets });
  const { data: worth } = useQuery({
    queryKey: ["worth", "bill", until],
    queryFn: () => ipc.worth(addDays(until, -6), until),
    enabled: settled,
  });
  const [dialog, setDialog] = useState(false);
  const [marking, setMarking] = useState(false);

  // The one with the most money first, unless something else is open.
  const list = [...(due ?? [])].sort((a, b) => (b.amounts[0]?.minor ?? 0) - (a.amounts[0]?.minor ?? 0));
  const current = list.find((d) => d.clientId === picked) ?? list[0];
  const id = current?.clientId ?? null;
  const { data: desk } = useQuery({
    queryKey: ["desk", id, until],
    queryFn: () => ipc.desk(id, until),
    enabled: !!current,
  });

  if (error) return <Failed error={error} retry={() => void refetch()} />;
  if (!due) return <div className="h-full bg-sheet" aria-busy="true" />;

  const open = worth?.days.filter((d) => d.openMs >= LEFT_TO_DO) ?? [];
  const late = total(list.map((d) => d.late));
  const lateMs = list.reduce((n, d) => n + d.lateMs, 0);
  const all = total(list.map((d) => d.amounts));
  const chosen = desk?.lines.filter((l) => l.included) ?? [];

  const make = async (o: SheetOptions) => {
    try {
      const file = await ipc.makeSheet(id, until, o);
      if (!file) return false;
      await refresh();
      toast(`Saved ${file}. Its time is marked as sent.`, { file: true });
      return true;
    } catch (e) {
      complain(e);
      return false;
    }
  };

  return (
    <div className="flex h-full flex-col">
      <div className="flex h-[68px] flex-none items-center gap-3 px-5">
        <h1 className="whitespace-nowrap font-figure text-[25px] leading-none">Timesheets</h1>
        <Select
          label="Cover"
          hideLabel
          className="w-60"
          value={until}
          onChange={setUntil}
          options={ends(weekStart)}
        />
        {current && desk && (
          <div className="ml-auto flex gap-2">
            <Button disabled={chosen.length === 0} onClick={() => setMarking(true)}>
              Already invoiced…
            </Button>
            <Button look="main" disabled={chosen.length === 0} onClick={() => setDialog(true)}>
              Make timesheet…
            </Button>
          </div>
        )}
      </div>

      <div className="flex min-h-0 flex-1 border-line border-t">
        <aside
          className="flex w-[320px] flex-none flex-col overflow-y-auto border-line border-r"
          aria-label="Clients"
        >
          {list.length > 0 && (
            <div className="px-5 pt-5 pb-4">
              <div className="figure text-[32px] leading-none">
                {all.length ? sum(all) : hm(list.reduce((n, d) => n + d.ms, 0))}
              </div>
              <p className="mt-1.5 text-soft">done, and on no timesheet yet</p>
              {lateMs > 0 && (
                <p className="mt-2 text-lamp">
                  {late.length ? sum(late) : duration(lateMs)} of it is from days you already billed.
                </p>
              )}
            </div>
          )}
          <ul className="border-line border-t">
            {list.map((d) => (
              <ClientRow key={d.clientId ?? 0} d={d} on={d === current} pick={() => setPicked(d.clientId)} />
            ))}
          </ul>
          {open.length > 0 && (
            <div className="border-line border-b px-5 py-3">
              <p>
                {duration(open.reduce((n, d) => n + d.openMs, 0))} on{" "}
                {open.length === 1 ? "one day" : `${open.length} days`} still{" "}
                {open.length === 1 ? "waits" : "wait"} for review, so{" "}
                {open.length === 1 ? "it is" : "they are"} not counted here.
              </p>
              <Button
                className="mt-2"
                onClick={() => set({ view: "review", date: open[0]?.date ?? today() })}
              >
                Review first
              </Button>
            </div>
          )}
          {sent.length > 0 && (
            <section className="pb-4" aria-label="Sent timesheets">
              <h2 className="px-5 pt-5 pb-1.5 font-medium">Sent</h2>
              <ul>
                {sent.map((s) => (
                  <SentRow key={s.id} s={s} />
                ))}
              </ul>
            </section>
          )}
        </aside>
        <div className="min-w-0 flex-1 overflow-y-auto bg-sheet">
          {current ? (
            desk && <Sheet desk={desk} />
          ) : (
            <Notice
              title={sent.length ? "Everything is on a timesheet" : "Nothing to bill yet"}
              text={
                sent.length
                  ? "When you review more work for a client, it appears here until you send it."
                  : "Review a day and assign its blocks to a client's project. The time collects here until you send it."
              }
            >
              <Button look="main" onClick={() => go("review")}>
                Review a day
              </Button>
            </Notice>
          )}
        </div>
      </div>

      <SheetDialog
        open={dialog}
        report={desk && { totalMs: desk.ms, lines: chosen }}
        client={clients.find((c) => c.id === id) ?? null}
        nobody="These projects belong to no client, so the sheet carries no client name."
        onClose={() => setDialog(false)}
        onSave={make}
      />
      <Confirm
        open={marking}
        title={`Mark ${hm(desk?.ms ?? 0)} as sent?`}
        text="No file is made. The chosen lines leave this list, and you can take that back under Sent."
        action="Mark as sent"
        onClose={() => setMarking(false)}
        onConfirm={() => void change(() => ipc.markSent(id, until), "Marked as sent", false)}
      />
    </div>
  );
}

const day = (iso: string) => parseDate(iso).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
const range = (from: string, to: string) => (from === to ? day(from) : `${day(from)} – ${day(to)}`);

function ClientRow({ d, on, pick }: { d: Due; on: boolean; pick: () => void }) {
  return (
    <li>
      <button
        type="button"
        aria-pressed={on}
        onClick={pick}
        className="row grid w-full grid-cols-[1fr_auto] gap-x-3 px-5 py-2.5 text-left outline-offset-[-2px]! aria-pressed:bg-picked"
      >
        <span className="truncate font-medium">{d.client || "Without a client"}</span>
        <span className="figure text-[17px] leading-tight">
          {d.amounts.length ? sum(d.amounts) : hm(d.ms)}
        </span>
        <span className="text-soft">{range(d.from, d.to)}</span>
        <span className="tnum text-right text-soft">{d.amounts.length ? hm(d.ms) : ""}</span>
        {d.lateMs > 0 && (
          <span className="col-span-2 text-lamp">
            {duration(d.lateMs)} missed on the sheet up to {day(d.lastSheet ?? d.to)}
          </span>
        )}
        {d.noRateMs > 0 && <span className="col-span-2 text-lamp">{hm(d.noRateMs)} without a rate</span>}
      </button>
    </li>
  );
}

function SentRow({ s }: { s: Sent }) {
  const again = async (format: "pdf" | "xlsx" | "csv") => {
    try {
      const file = await ipc.saveSheetAgain(s.id, format);
      if (file) toast(`Saved ${file}`, { file: true });
    } catch (e) {
      complain(e);
    }
  };
  return (
    <li className="row grid grid-cols-[1fr_auto_28px] items-center gap-x-3 py-2 pr-3 pl-5">
      <span className="min-w-0">
        <span className="block truncate">{s.client || "Without a client"}</span>
        <span className="block truncate text-soft">
          {range(s.from, s.to)}
          {s.reference && `, ${s.reference}`}
        </span>
        {s.changedMs > 0 && (
          <span className="block text-lamp">
            {duration(s.changedMs)} of it was given to something else since
          </span>
        )}
      </span>
      <span className="figure text-[15px]">{s.amounts.length ? sum(s.amounts) : hm(s.ms)}</span>
      <Menu
        trigger={
          <IconButton label={`Timesheet for ${s.client || "no client"}, ${range(s.from, s.to)}`}>
            <More />
          </IconButton>
        }
        items={[
          ...(s.outside
            ? []
            : [
                { label: "Save as PDF…", onSelect: () => void again("pdf") },
                { label: "Save as Excel…", onSelect: () => void again("xlsx") },
                { label: "Save as CSV…", onSelect: () => void again("csv") },
              ]),
          {
            label: "Take back, it was not sent",
            onSelect: () => void change(() => ipc.reopenSheet(s.id), "Its time is open again", false),
          },
        ]}
      />
    </li>
  );
}
