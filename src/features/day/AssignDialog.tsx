// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useId, useState } from "react";
import { Button, Dialog, Field, Switch } from "../../components/ui/index.tsx";
import { assign, change, useClients, useDay, useProjects } from "../../lib/data.ts";
import { clock, duration, isoDate, parseTime } from "../../lib/format.ts";
import { ipc, type ProjectInput, type Rounding } from "../../lib/ipc.ts";
import { type AssignTarget, set, useApp } from "../../lib/store.ts";
import { type Candidate, type Choice, candidates, PickerList } from "./ProjectPicker.tsx";

export function AssignDialog() {
  const target = useApp((s) => s.assign);
  const close = () => set({ assign: null });
  return (
    <Dialog
      open={target !== null}
      onClose={close}
      title={target?.entryId ? "Change entry" : "Assign time"}
      width={460}
    >
      {target && <Body key={`${target.start}-${target.entryId}`} target={target} close={close} />}
    </Dialog>
  );
}

/** Puts a typed time on the day where `near` lies. */
function onDay(near: number, minutes: number): number {
  const d = new Date(near);
  d.setHours(Math.floor(minutes / 60), minutes % 60, 0, 0);
  return d.getTime();
}

function Body({ target, close }: { target: AssignTarget; close: () => void }) {
  const { data: projects = [] } = useProjects();
  const { data: clients = [] } = useClients();
  const { data: day } = useDay(isoDate(new Date(target.start)));
  const [query, setQuery] = useState("");
  const [note, setNote] = useState(target.note ?? "");
  const [billable, setBillable] = useState<boolean | null>(target.billable ?? null);
  const [from, setFrom] = useState(clock(target.start));
  const [to, setTo] = useState(clock(target.end));
  const listId = useId();

  const items = candidates(projects, clients, target.projectId ?? null, query);
  const initial = Math.max(
    0,
    items.findIndex((c) => c.projectId === target.projectId && c.taskId === (target.taskId ?? null)),
  );
  const [at, setAt] = useState<number | null>(null);
  const pick = Math.min(at ?? (query ? 0 : initial), items.length - 1);
  const chosen = items[pick];
  const project = projects.find((p) => p.id === chosen?.projectId);

  // Untouched times keep their seconds; typed ones are whole minutes.
  const time = (text: string, original: number) => {
    if (text === clock(original)) return original;
    const m = parseTime(text);
    return m === null ? null : onDay(original, m);
  };
  const start = time(from, target.start);
  let end = time(to, target.end);
  // 00:00 as an end means the midnight that follows.
  if (start !== null && end !== null && end <= start && parseTime(to) === 0) {
    const d = new Date(end);
    d.setDate(d.getDate() + 1);
    end = d.getTime();
  }
  const wrong =
    start === null || end === null
      ? "Use times like 9:05."
      : end <= start
        ? "The end must be after the start."
        : null;

  const replaced = (day?.entries ?? []).filter(
    (e) => e.id !== target.entryId && start !== null && end !== null && e.start < end && e.end > start,
  );

  const save = async (c: Choice) => {
    if (wrong || start === null || end === null) return;
    const base = { start, end, projectId: c.projectId, taskId: c.taskId, note };
    const bill = billable ?? projects.find((p) => p.id === c.projectId)?.billable ?? false;
    const ok = target.entryId
      ? await change(
          () => ipc.updateEntry(target.entryId as number, { ...base, billable: bill }),
          "Entry changed",
        )
      : await assign([{ ...base, billable: billable ?? undefined }]);
    if (ok) close();
  };
  const choose = (c: Candidate | undefined) => c && void save(c);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-start gap-2 px-5 pt-3">
        <Field label="From" value={from} onChange={setFrom} className="w-24" />
        <Field label="To" value={to} onChange={setTo} className="w-24" />
        <div className={`mt-6 ml-1 ${wrong ? "text-bad" : "text-soft"}`}>
          {wrong ?? (start !== null && end !== null ? duration(end - start) : "")}
        </div>
      </div>
      <div className="mx-5 mt-3 flex h-64 flex-col overflow-hidden rounded-ctl border border-line bg-sheet">
        <input
          className="h-9 flex-none border-line border-b bg-transparent px-3 outline-none"
          placeholder={projects.length ? "Find a project, or press its number" : "No projects yet"}
          aria-label="Find a project"
          role="combobox"
          aria-expanded="true"
          aria-controls={listId}
          aria-activedescendant={chosen ? `${listId}-${pick}` : undefined}
          // biome-ignore lint/a11y/noAutofocus: the first thing to do in this dialog
          autoFocus
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setAt(null);
          }}
          onKeyDown={(e) => {
            const digit = query === "" && /^[1-9]$/.test(e.key) ? Number(e.key) : null;
            if (e.key === "ArrowDown") setAt(Math.min(items.length - 1, pick + 1));
            else if (e.key === "ArrowUp") setAt(Math.max(0, pick - 1));
            else if (e.key === "Enter") choose(chosen);
            else if (digit) choose(items.find((c) => c.digit === digit));
            else if (query === "" && e.key === "0") void save({ projectId: null, taskId: null });
            else return;
            e.preventDefault();
          }}
        />
        <PickerList
          id={listId}
          items={items}
          at={pick}
          onHover={() => {}}
          onPick={(c) => setAt(items.indexOf(c))}
        />
        {items.length === 0 && (
          <div className="px-3 pb-3 text-soft">
            {projects.length ? "No project matches." : "Add your first project to assign time to it."}
          </div>
        )}
        <NewProject
          name={query.trim()}
          onAdded={(id) => {
            setQuery("");
            void save({ projectId: id, taskId: null });
          }}
        />
      </div>
      <div className="px-5 pt-3">
        <Field label="Note" value={note} onChange={setNote} placeholder="What was it about?" />
        <div className="mt-3">
          <Switch
            label="Billable"
            checked={billable ?? project?.billable ?? true}
            onChange={(v) => setBillable(v)}
          />
        </div>
        {replaced.length > 0 && (
          <p className="mt-3 text-lamp">
            {replaced.length === 1 ? "Another entry is" : `${replaced.length} other entries are`} in this
            stretch and will be replaced there. You can undo this.
          </p>
        )}
      </div>
      <div className="flex gap-2 px-5 py-4">
        <Button onClick={() => void save({ projectId: null, taskId: null })} disabled={!!wrong}>
          Not work
        </Button>
        <Button look="main" className="ml-auto" disabled={!chosen || !!wrong} onClick={() => choose(chosen)}>
          {target.entryId ? "Save" : project ? `Assign to ${project.name}` : "Assign"}
        </Button>
      </div>
    </div>
  );
}

/** Adds a project by name without leaving the dialog. */
export function NewProject({ name, onAdded }: { name: string; onAdded: (id: number) => void }) {
  const { data: projects = [] } = useProjects();
  const settings = useApp((s) => s.settings);
  if (!name || !settings || projects.some((p) => p.name.toLowerCase() === name.toLowerCase())) return null;
  const add = async () => {
    let id = 0;
    const blank = blankProject(name, projects.length, settings.currency, settings.rounding);
    const ok = await change(async () => {
      id = await ipc.saveProject(blank);
    });
    if (ok) onAdded(id);
  };
  return (
    <button
      type="button"
      className="flex h-8 flex-none items-center border-line border-t px-3 text-tide hover:bg-hover"
      onClick={add}
    >
      <span className="truncate">Add “{name}” as a new project</span>
    </button>
  );
}

// In this order neighbours stay apart for colour-blind eyes too.
export const COLORS = [
  "azurite",
  "olivine",
  "amethyst",
  "malachite",
  "lapis",
  "ochre",
  "slate",
  "carnelian",
  "turquoise",
  "rhodonite",
];

export function blankProject(
  name: string,
  count: number,
  currency: string,
  rounding: Rounding,
): ProjectInput {
  return {
    id: null,
    clientId: null,
    name,
    color: COLORS[count % COLORS.length] ?? "azurite",
    rateMinor: null,
    currency,
    billable: true,
    budgetKind: "none",
    budgetValue: 0,
    budgetPeriod: "total",
    rounding,
    archived: false,
    reprice: false,
  };
}
