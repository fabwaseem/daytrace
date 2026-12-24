// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useState } from "react";
import { Check, Trash } from "../../components/ui/icons.tsx";
import { Button, Confirm, Field, IconButton, Select, Switch } from "../../components/ui/index.tsx";
import { RoundingFields } from "../../components/ui/RoundingFields.tsx";
import { change, useClients, useProjects } from "../../lib/data.ts";
import { duration, money, parseAmount, plainAmount } from "../../lib/format.ts";
import { forget, useKept } from "../../lib/hooks.ts";
import { ipc, type Project, type ProjectInput, type Task } from "../../lib/ipc.ts";
import { useApp } from "../../lib/store.ts";
import { blankProject, COLORS } from "../day/AssignDialog.tsx";
import { CURRENCIES } from "./currencies.ts";
import { FormBar } from "./FormBar.tsx";

const HOUR = 3_600_000;
interface Props {
  id: number | null;
  onSaved: (id: number) => void;
  onGone: () => void;
  /** Start again from what is stored. */
  onReset: () => void;
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
function leave(key: string, then: () => void): void {
  forget(key);
  then();
}

function inputOf(p: Project): ProjectInput {
  const { budgetUsed: _u, totalMs: _t, monthMs: _m, tasks: _k, ...rest } = p;
  return { ...rest, reprice: false };
}

export function ProjectForm({ id, onSaved, onGone, onReset }: Props) {
  const { data: projects = [] } = useProjects();
  const { data: clients = [] } = useClients();
  const settings = useApp((s) => s.settings);
  const saved = projects.find((p) => p.id === id);
  const key = `project-${id}-`;
  const [form, setForm] = useKept<ProjectInput>(`${key}form`, () =>
    saved
      ? inputOf(saved)
      : blankProject(
          "",
          projects.length,
          settings?.currency ?? "EUR",
          settings?.rounding ?? { mode: "none", minutes: 15, scope: "day" },
        ),
  );
  const [rate, setRate] = useKept(`${key}rate`, () =>
    form.rateMinor === null ? "" : plainAmount(form.rateMinor, form.currency),
  );
  const [budget, setBudget] = useKept(`${key}budget`, () =>
    form.budgetKind === "none"
      ? ""
      : form.budgetKind === "hours"
        ? String(Math.round((form.budgetValue / HOUR) * 100) / 100)
        : plainAmount(form.budgetValue, form.currency),
  );
  const [ask, setAsk] = useState(false);
  if (id !== null && !saved) return null;
  const patch = (p: Partial<ProjectInput>) => setForm({ ...form, ...p });

  const client = clients.find((c) => c.id === form.clientId);
  const minor = rate.trim() === "" ? null : parseAmount(rate, form.currency);
  const wrongRate = rate.trim() !== "" && minor === null;
  const amount =
    form.budgetKind === "hours"
      ? /^\d{1,6}([.,]\d{0,2})?$/.test(budget.trim())
        ? Math.round(Number(budget.trim().replace(",", ".")) * HOUR)
        : null
      : parseAmount(budget, form.currency);
  const wrongBudget = form.budgetKind !== "none" && !amount;
  const repriceable =
    !!saved?.totalMs &&
    (minor !== saved.rateMinor || form.currency !== saved.currency || form.clientId !== saved.clientId);

  const save = async () => {
    let next = 0;
    const ok = await change(
      async () => {
        next = await ipc.saveProject({
          ...form,
          rateMinor: minor,
          budgetValue: form.budgetKind === "none" ? 0 : (amount ?? 0),
          reprice: repriceable && form.reprice,
        });
      },
      id ? "Project saved" : "Project added",
    );
    if (ok) {
      patch({ reprice: false });
      forget(key);
      onSaved(next);
    }
  };

  const now = { ...form, rateMinor: minor, budgetValue: form.budgetKind === "none" ? 0 : (amount ?? 0) };
  const was = saved && {
    ...inputOf(saved),
    budgetValue: saved.budgetKind === "none" ? 0 : saved.budgetValue,
  };
  const dirty =
    !!was && (wrongRate || Object.entries(was).some(([k, v]) => !same(v, now[k as keyof ProjectInput])));

  return (
    <div className="max-w-[560px] px-6 pt-6">
      <form
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (form.name.trim() && !wrongRate && !wrongBudget) void save();
        }}
      >
        <div>
          <h2 className="font-figure text-[22px] leading-tight">{saved?.name ?? "New project"}</h2>
          {saved && (
            <p className="mt-0.5 text-soft">
              {saved.totalMs
                ? `${duration(saved.totalMs)} in all, ${duration(saved.monthMs)} this month`
                : "No time yet"}
            </p>
          )}
        </div>
        <Field label="Name" value={form.name} onChange={(name) => patch({ name })} autoFocus={id === null} />
        <Select
          label="Client"
          value={form.clientId === null ? "" : String(form.clientId)}
          onChange={(v) => {
            const c = clients.find((c) => String(c.id) === v);
            patch({ clientId: c?.id ?? null, currency: c?.currency ?? form.currency });
          }}
          options={[
            { value: "", label: "No client" },
            ...clients
              .filter((c) => !c.archived || c.id === form.clientId)
              .map((c) => ({ value: String(c.id), label: c.name })),
          ]}
        />
        <fieldset>
          <legend className="mb-1.5 text-soft text-xs">Colour</legend>
          <div className="flex gap-1.5">
            {COLORS.map((c) => (
              <button
                key={c}
                type="button"
                aria-label={c}
                title={c}
                aria-pressed={form.color === c}
                onClick={() => patch({ color: c })}
                className="flex size-7 items-center justify-center rounded-ctl text-sheet outline-offset-2!"
                style={{ background: `var(--${c})` }}
              >
                {form.color === c && <Check />}
              </button>
            ))}
          </div>
        </fieldset>
        <Switch
          label="Billable"
          hint="Used for new time in this project. Single entries can differ."
          checked={form.billable}
          onChange={(billable) => patch({ billable })}
        />
        {form.billable && (
          <div className="grid grid-cols-2 gap-3">
            <Field
              label="Hourly rate"
              value={rate}
              onChange={setRate}
              placeholder={
                client?.rateMinor ? `${money(client.rateMinor, client.currency)} from the client` : "None"
              }
              error={wrongRate ? "Use a number such as 95 or 95.50." : null}
            />
            <Field
              label="Currency"
              value={form.currency}
              onChange={(c) => patch({ currency: c.toUpperCase() })}
              list={CURRENCIES}
            />
          </div>
        )}
        {repriceable && (
          <Switch
            label="Use the new rate for past time too"
            hint="Otherwise time already assigned keeps the rate it had."
            checked={form.reprice}
            onChange={(reprice) => patch({ reprice })}
          />
        )}
        <div className="grid grid-cols-3 gap-3">
          <Select
            label="Budget"
            value={form.budgetKind}
            onChange={(k) => patch({ budgetKind: k as ProjectInput["budgetKind"] })}
            options={[
              { value: "none", label: "None" },
              { value: "hours", label: "Hours" },
              { value: "money", label: "Money" },
            ]}
          />
          {form.budgetKind !== "none" && (
            <>
              <Field
                label={form.budgetKind === "hours" ? "Hours" : form.currency}
                value={budget}
                onChange={setBudget}
                error={wrongBudget && budget ? "Use a number above 0." : null}
              />
              <Select
                label="For"
                value={form.budgetPeriod}
                onChange={(p) => patch({ budgetPeriod: p === "month" ? "month" : "total" })}
                options={[
                  { value: "total", label: "The whole project" },
                  { value: "month", label: "Each month" },
                ]}
              />
            </>
          )}
        </div>
        <RoundingFields value={form.rounding} onChange={(rounding) => patch({ rounding })} />
        {id !== null && (
          <Switch
            label="Archived"
            hint="Hidden from lists and suggestions. Its time and reports stay."
            checked={form.archived}
            onChange={(archived) => patch({ archived })}
          />
        )}
        <FormBar dirty={dirty} onDiscard={() => leave(key, onReset)}>
          <Button
            type="submit"
            look="main"
            disabled={!form.name.trim() || wrongRate || wrongBudget || (id !== null && !dirty)}
          >
            {id ? "Save project" : "Add project"}
          </Button>
          {id === null ? (
            <Button onClick={() => leave(key, onGone)}>Cancel</Button>
          ) : (
            <Button look="ghost" className="ml-auto text-bad" onClick={() => setAsk(true)}>
              Delete project…
            </Button>
          )}
        </FormBar>
      </form>
      {saved && <Tasks project={saved} />}
      <Confirm
        open={ask}
        title={`Delete ${saved?.name ?? "project"}?`}
        text={`This removes the project, its tasks and rules${saved?.totalMs ? `, and ${duration(saved.totalMs)} assigned to it` : ""}. To keep its time in reports, archive it instead. You can undo this.`}
        action="Delete project"
        onClose={() => setAsk(false)}
        onConfirm={() => {
          if (id !== null)
            void change(() => ipc.deleteProject(id), "Project deleted").then((ok) => ok && onGone());
        }}
      />
    </div>
  );
}

function Tasks({ project }: { project: Project }) {
  const [name, setName] = useState("");
  const add = async () => {
    const task = { id: null, projectId: project.id, name, rateMinor: null, archived: false };
    if (await change(() => ipc.saveTask(task), "Task added")) setName("");
  };
  return (
    <section className="mt-5 pb-8">
      <h3 className="mb-2 font-figure text-[18px]">Tasks</h3>
      {project.tasks.map((t) => (
        <TaskRow key={`${t.id}-${t.name}-${t.rateMinor}`} task={t} currency={project.currency} />
      ))}
      <form
        className="mt-2 flex items-end gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) void add();
        }}
      >
        <Field
          label="New task"
          value={name}
          onChange={setName}
          placeholder="Design, meetings, support"
          className="flex-1"
        />
        <Button type="submit" disabled={!name.trim()}>
          Add task
        </Button>
      </form>
    </section>
  );
}

function TaskRow({ task, currency }: { task: Task; currency: string }) {
  const [name, setName] = useState(task.name);
  const [rate, setRate] = useState(task.rateMinor === null ? "" : plainAmount(task.rateMinor, currency));
  const minor = rate.trim() === "" ? null : parseAmount(rate, currency);
  const wrong = rate.trim() !== "" && minor === null;
  const save = () => {
    if (wrong || !name.trim() || (name.trim() === task.name && minor === task.rateMinor)) return;
    void change(() => ipc.saveTask({ ...task, name, rateMinor: minor }), "Task saved");
  };
  return (
    <div className="flex items-center gap-2 border-line border-t py-1.5">
      <input
        className="field flex-1"
        aria-label="Task name"
        value={name}
        onChange={(e) => setName(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      />
      <input
        className="field w-32!"
        aria-label={`Rate for ${task.name}`}
        aria-invalid={wrong || undefined}
        placeholder="Project rate"
        value={rate}
        onChange={(e) => setRate(e.target.value)}
        onBlur={save}
        onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      />
      <Button
        look="ghost"
        className="w-20 text-soft"
        onClick={() =>
          void change(
            () => ipc.saveTask({ ...task, archived: !task.archived }),
            task.archived ? "Task restored" : "Task archived",
          )
        }
      >
        {task.archived ? "Restore" : "Archive"}
      </Button>
      <IconButton
        label={`Delete task ${task.name}`}
        onClick={() => void change(() => ipc.deleteTask(task.id), "Task deleted")}
      >
        <Trash />
      </IconButton>
    </div>
  );
}
