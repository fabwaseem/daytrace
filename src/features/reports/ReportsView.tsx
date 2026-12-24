// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useMemo, useRef, useState } from "react";
import { Down } from "../../components/ui/icons.tsx";
import { Button, Failed, Menu, Notice, Segmented, Select, Swatch } from "../../components/ui/index.tsx";
import { useClients, useProjects } from "../../lib/data.ts";
import { hm, longDate, money, shortDate, today } from "../../lib/format.ts";
import { useSize } from "../../lib/hooks.ts";
import { ipc, type Money, type ReportQuery, type SheetOptions } from "../../lib/ipc.ts";
import { type Group, type Preset, presetRange, type Row, rows } from "../../lib/report.ts";
import { complain, go, set, toast, useApp } from "../../lib/store.ts";
import { Chart } from "./Chart.tsx";
import { SheetDialog } from "./SheetDialog.tsx";

const KEY = "daytrace-report";
interface Choice {
  preset: Preset;
  from: string;
  to: string;
  client: string;
  project: string;
  billable: string;
  by: Group;
}
function remembered(): Partial<Choice> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}");
  } catch {
    return {};
  }
}

export function ReportsView() {
  const weekStart = useApp((s) => s.settings?.weekStart ?? 1);
  const { data: projects = [] } = useProjects();
  const { data: clients = [] } = useClients();
  const [choice, setChoice] = useState<Choice>(() => ({
    preset: "month",
    from: today(),
    to: today(),
    by: "day",
    ...remembered(),
    client: "",
    project: "",
    billable: "",
  }));
  const update = (c: Partial<Choice>) => {
    const next = { ...choice, ...c };
    setChoice(next);
    localStorage.setItem(
      KEY,
      JSON.stringify({ preset: next.preset, from: next.from, to: next.to, by: next.by }),
    );
  };
  const [from, to] = presetRange(choice.preset, today(), weekStart) ?? [choice.from, choice.to];
  const query: ReportQuery = {
    from,
    to,
    clientId: choice.client ? Number(choice.client) : null,
    projectId: choice.project ? Number(choice.project) : null,
    billableOnly: choice.billable === "yes",
  };
  const valid = from !== "" && to !== "" && from <= to;
  const { data, error, refetch } = useQuery({
    queryKey: ["report", query],
    queryFn: () => ipc.report(query),
    enabled: valid,
    placeholderData: (old) => old,
  });
  const list = useMemo(() => (data ? rows(data, choice.by) : []), [data, choice.by]);

  const [root, , tall] = useSize<HTMLDivElement>();
  const unpriced = (data?.lines ?? []).reduce((n, l) => n + (l.billable && !l.rateMinor ? l.ms : 0), 0);
  const [sheet, setSheet] = useState(false);
  const [busy, setBusy] = useState(false);
  const save = async (format: "csv" | "xlsx" | "pdf", options?: SheetOptions) => {
    setBusy(true);
    try {
      const path = await ipc.exportReport(query, format, options);
      if (path) toast(`Saved ${path}`, { file: true });
      return path !== null;
    } catch (e) {
      complain(e);
      return false;
    } finally {
      setBusy(false);
    }
  };
  // The sheet is addressed when every line belongs to the same client.
  const ids = new Set(data?.lines.map((l) => l.clientId));
  const client = ids.size === 1 ? (clients.find((c) => ids.has(c.id)) ?? null) : null;

  return (
    <div ref={root} className="flex h-full flex-col">
      <div className="flex flex-none flex-wrap items-center gap-2 px-5 py-3">
        <Select
          label="Period"
          hideLabel
          className="w-36"
          value={choice.preset}
          onChange={(v) => update({ preset: v as Preset, from, to })}
          options={[
            { value: "week", label: "This week" },
            { value: "lastWeek", label: "Last week" },
            { value: "month", label: "This month" },
            { value: "lastMonth", label: "Last month" },
            { value: "year", label: "This year" },
            { value: "custom", label: "Custom dates" },
          ]}
        />
        {choice.preset === "custom" ? (
          <span className="flex items-center gap-1.5">
            <input
              type="date"
              aria-label="From"
              className="field w-34!"
              value={choice.from}
              max={choice.to}
              onChange={(e) => update({ from: e.target.value })}
            />
            <span className="text-soft">to</span>
            <input
              type="date"
              aria-label="To"
              className="field w-34!"
              value={choice.to}
              min={choice.from}
              onChange={(e) => update({ to: e.target.value })}
            />
          </span>
        ) : (
          <span className="mr-2 text-soft">
            {shortDate(from)} – {shortDate(to)}
          </span>
        )}
        <Select
          label="Client"
          hideLabel
          className="w-40"
          value={choice.client}
          onChange={(client) => update({ client, project: "" })}
          options={[
            { value: "", label: "All clients" },
            ...clients.map((c) => ({ value: String(c.id), label: c.name })),
          ]}
        />
        <Select
          label="Project"
          hideLabel
          className="w-40"
          value={choice.project}
          onChange={(project) => update({ project })}
          options={[
            { value: "", label: "All projects" },
            ...projects
              .filter((p) => !choice.client || String(p.clientId) === choice.client)
              .map((p) => ({ value: String(p.id), label: p.name, color: p.color })),
          ]}
        />
        <Select
          label="Billing"
          hideLabel
          className="w-36"
          value={choice.billable}
          onChange={(billable) => update({ billable })}
          options={[
            { value: "", label: "All time" },
            { value: "yes", label: "Billable only" },
          ]}
        />
        <div className="ml-auto">
          <Menu
            trigger={
              <Button look="main" disabled={!data?.lines.length || busy}>
                {busy ? "Saving…" : "Export"} <Down />
              </Button>
            }
            items={[
              { label: "PDF timesheet…", onSelect: () => setSheet(true) },
              { label: "Excel workbook…", onSelect: () => void save("xlsx") },
              { label: "CSV file…", onSelect: () => void save("csv") },
            ]}
          />
        </div>
        <SheetDialog
          open={sheet}
          report={data}
          client={client}
          onClose={() => setSheet(false)}
          onSave={(o) => save("pdf", o)}
        />
      </div>

      {error && valid ? (
        <Failed error={error} retry={() => void refetch()} />
      ) : !valid ? (
        <Notice title="Check the dates" text="Choose a start date that is not after the end date." />
      ) : data && data.lines.length === 0 ? (
        <Notice
          title="No assigned time here"
          text="Reports count time that belongs to a project. Assign some on the day screen, or choose other dates and filters."
        >
          <Button onClick={() => go("day")}>Go to the day</Button>
        </Notice>
      ) : (
        data && (
          <div className="flex min-h-0 flex-1 flex-col border-line border-t bg-sheet">
            <div className="flex flex-none items-baseline gap-8 px-5 pt-4">
              <Total value={hm(data.totalMs)} label="hours" />
              <Total value={hm(data.billableMs)} label="billable" />
              {data.amounts.map((a) => (
                <Total key={a.currency} value={money(a.minor, a.currency)} label="worth" />
              ))}
              <span className="ml-auto flex gap-5">
                {unpriced > 0 && (
                  <button type="button" className="text-lamp hover:underline" onClick={() => go("projects")}>
                    {hm(unpriced)} billable without a rate
                  </button>
                )}
                {data.exactMs !== data.totalMs && (
                  <span className="text-soft">{hm(data.exactMs)} before rounding</span>
                )}
              </span>
            </div>
            <Chart
              report={data}
              weekStart={weekStart}
              height={Math.round(Math.min(300, Math.max(150, tall * 0.21)))}
            />
            <div className="flex flex-none items-center justify-between border-line border-y bg-paper px-5 py-1.5">
              <Segmented
                label="Group by"
                value={choice.by}
                onChange={(by) => update({ by })}
                options={[
                  ["day", "By day"],
                  ["project", "By project"],
                  ["client", "By client"],
                ]}
              />
            </div>
            <Table list={list} by={choice.by} />
          </div>
        )
      )}
    </div>
  );
}

function Total({ value, label }: { value: string; label: string }) {
  return (
    <div>
      <span className="figure text-[27px] leading-none">{value}</span>{" "}
      <span className="ml-1 text-soft">{label}</span>
    </div>
  );
}

const COLS =
  "grid grid-cols-[minmax(180px,2fr)_minmax(120px,1.3fr)_minmax(0,3fr)_64px_90px_110px] items-center gap-4 px-5";
const amounts = (list: Money[]) => list.map((m) => money(m.minor, m.currency)).join(" + ");

function Table({ list, by }: { list: Row[]; by: Group }) {
  const box = useRef<HTMLDivElement>(null);
  const v = useVirtualizer({
    count: list.length,
    getScrollElement: () => box.current,
    estimateSize: (i) => (list[i]?.kind === "head" ? 38 : 30),
    getItemKey: (i) => list[i]?.key ?? i,
    overscan: 10,
  });
  return (
    // biome-ignore lint/a11y/useSemanticElements: rows are virtualised
    <div
      ref={box}
      role="table"
      aria-label="Report lines"
      aria-rowcount={list.length}
      // biome-ignore lint/a11y/noNoninteractiveTabindex: scrolls with the keyboard
      tabIndex={0}
      className="min-h-0 flex-1 overflow-y-auto outline-offset-[-2px]!"
    >
      {/* biome-ignore lint/a11y/useSemanticElements: see above */}
      {/* biome-ignore lint/a11y/useFocusableInteractive: a header row */}
      <div
        role="row"
        className={`${COLS} sticky top-0 z-10 h-7 border-line border-b bg-sheet text-soft text-xs`}
      >
        {[by === "day" ? "Project" : "Date", by === "client" ? "Project" : "Task", "Notes"].map((h) => (
          // biome-ignore lint/a11y/useSemanticElements: see above
          // biome-ignore lint/a11y/useFocusableInteractive: not sortable
          <span key={h} role="columnheader">
            {h}
          </span>
        ))}
        {["Time", "Rate", "Amount"].map((h) => (
          // biome-ignore lint/a11y/useSemanticElements: see above
          // biome-ignore lint/a11y/useFocusableInteractive: not sortable
          <span key={h} role="columnheader" className="text-right">
            {h}
          </span>
        ))}
      </div>
      <div className="relative" style={{ height: v.getTotalSize() }}>
        {v.getVirtualItems().map((i) => {
          const r = list[i.index];
          if (!r) return null;
          const head = r.kind === "head";
          const cells = head
            ? [
                <span key="n" className="flex items-center gap-2 font-medium">
                  {r.color && <Swatch color={r.color} />}
                  {by === "day" ? (
                    <button
                      type="button"
                      className="hover:text-tide hover:underline"
                      onClick={() => set({ view: "day", date: r.label })}
                    >
                      {longDate(r.label)}
                    </button>
                  ) : (
                    <span className="truncate">{r.label}</span>
                  )}
                </span>,
                "",
                "",
                <span key="t" className="figure text-[15px]">
                  {hm(r.ms)}
                </span>,
                "",
                <span key="a" className="font-medium">
                  {amounts(r.amounts)}
                </span>,
              ]
            : [
                by === "day" ? (
                  <span key="n" className="flex items-center gap-2">
                    <Swatch color={r.line.color} />
                    <span className="truncate">{r.line.project}</span>
                  </span>
                ) : (
                  shortDate(r.line.date)
                ),
                by === "client" ? [r.line.project, r.line.task].filter(Boolean).join(", ") : r.line.task,
                r.line.notes,
                hm(r.line.ms),
                r.line.billable
                  ? r.line.rateMinor
                    ? money(r.line.rateMinor, r.line.currency)
                    : "No rate"
                  : "Not billable",
                r.line.billable && r.line.rateMinor ? money(r.line.amountMinor, r.line.currency) : "",
              ];
          return (
            // biome-ignore lint/a11y/useSemanticElements: see above
            // biome-ignore lint/a11y/useFocusableInteractive: plain rows
            <div
              key={r.key}
              role="row"
              className={`${COLS} absolute inset-x-0 top-0 ${head ? "content-end items-baseline! border-line border-b pb-1.5" : "text-soft"}`}
              style={{ height: i.size, translate: `0 ${i.start}px` }}
            >
              {cells.map((c, n) => (
                // biome-ignore lint/a11y/useSemanticElements: see above
                // biome-ignore lint/suspicious/noArrayIndexKey: columns are fixed
                <span key={n} role="cell" className={n > 2 ? "tnum text-right text-ink" : "truncate"}>
                  {c}
                </span>
              ))}
            </div>
          );
        })}
      </div>
    </div>
  );
}
