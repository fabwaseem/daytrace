// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Pencil, Plus, Trash } from "../../components/ui/icons.tsx";
import {
  Button,
  Dialog,
  Failed,
  Field,
  IconButton,
  Notice,
  Select,
  Swatch,
  Switch,
} from "../../components/ui/index.tsx";
import { change, useProjects } from "../../lib/data.ts";
import { ipc, type Rule } from "../../lib/ipc.ts";
import { go } from "../../lib/store.ts";

export function RulesView() {
  const { data: rules, error, refetch } = useQuery({ queryKey: ["rules"], queryFn: ipc.rules });
  const { data: projects = [] } = useProjects();
  const { data: apps = [] } = useQuery({ queryKey: ["apps"], queryFn: ipc.apps });
  const [edit, setEdit] = useState<Rule | null>(null);
  if (error) return <Failed error={error} retry={() => void refetch()} />;
  if (!rules) return <div className="h-full bg-sheet" aria-busy="true" />;

  const appName = (exe: string) => apps.find((a) => a.app === exe)?.name ?? exe;
  const blank: Rule = {
    id: 0,
    projectId: projects.find((p) => !p.archived)?.id ?? 0,
    taskId: null,
    app: null,
    domain: null,
    titleContains: null,
    learned: false,
    enabled: true,
    hits: 0,
    misses: 0,
    auto: false,
  };
  return (
    <div className="flex h-full flex-col">
      <div className="flex h-[68px] flex-none items-center gap-4 px-5">
        <div>
          <h1 className="font-figure text-[25px] leading-tight">Rules</h1>
          <p className="text-soft">
            Learned when you assign time. A rule you trust can assign by itself, until you correct it once.
          </p>
        </div>
        <Button
          look="main"
          className="ml-auto"
          disabled={projects.length === 0}
          onClick={() => setEdit(blank)}
        >
          <Plus /> Rule
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto border-line border-t bg-sheet">
        {rules.length === 0 ? (
          <Notice
            title="No rules yet"
            text={
              projects.length
                ? "Assign time on the day screen and Daytrace learns from it, or write a rule yourself."
                : "Rules point to projects. Add your first project, then assign some time to it."
            }
          >
            <Button onClick={() => go(projects.length ? "day" : "projects")}>
              {projects.length ? "Go to the day" : "Add a project"}
            </Button>
          </Notice>
        ) : (
          <table className="w-full table-fixed text-left">
            <thead>
              <tr className="h-7 border-line border-b text-soft text-xs">
                <th className="w-[38%] pl-5 font-normal">When</th>
                <th className="w-[22%] font-normal">Suggest</th>
                <th className="font-normal">Record</th>
                <th className="w-28 font-normal">By itself</th>
                <th className="w-16 font-normal">On</th>
                <th className="w-24 pr-4">
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {rules.map((r) => {
                const p = projects.find((p) => p.id === r.projectId);
                const task = p?.tasks.find((t) => t.id === r.taskId);
                const quiet = r.learned && r.misses > r.hits;
                return (
                  <tr
                    key={r.id}
                    className={`row h-10 ${r.enabled ? "" : "text-soft"}`}
                    onDoubleClick={() => setEdit(r)}
                  >
                    <td className="truncate pr-4 pl-5">
                      <When r={r} appName={appName} />
                    </td>
                    <td className="truncate pr-4">
                      <span className="inline-flex max-w-full items-center gap-2">
                        <Swatch color={p?.color} />
                        <span className="truncate">{[p?.name, task?.name].filter(Boolean).join(", ")}</span>
                      </span>
                    </td>
                    <td className="truncate pr-4 text-soft">
                      {r.learned ? "Learned" : "Yours"}
                      {r.hits + r.misses > 0 &&
                        `, right ${r.hits} of ${r.hits + r.misses}${quiet ? ", staying quiet" : ""}`}
                    </td>
                    <td>
                      <Switch
                        label="Let this rule assign by itself"
                        hideLabel
                        disabled={!r.enabled}
                        checked={r.auto}
                        onChange={(auto) =>
                          void change(
                            () => ipc.saveRule({ ...r, auto }),
                            auto ? "This rule now assigns by itself" : "This rule asks again",
                          )
                        }
                      />
                    </td>
                    <td>
                      <Switch
                        label="Use this rule"
                        hideLabel
                        checked={r.enabled}
                        onChange={(enabled) =>
                          void change(() => ipc.saveRule({ ...r, enabled }), enabled ? "Rule on" : "Rule off")
                        }
                      />
                    </td>
                    <td className="pr-4 text-right">
                      <IconButton label="Edit rule" onClick={() => setEdit(r)}>
                        <Pencil />
                      </IconButton>
                      <IconButton
                        label="Delete rule"
                        onClick={() => void change(() => ipc.deleteRule(r.id), "Rule deleted")}
                      >
                        <Trash />
                      </IconButton>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
      <Dialog open={edit !== null} onClose={() => setEdit(null)} title={edit?.id ? "Edit rule" : "New rule"}>
        {edit && <Form rule={edit} apps={apps.map((a) => a.app)} close={() => setEdit(null)} />}
      </Dialog>
    </div>
  );
}

export function When({ r, appName }: { r: Rule; appName: (exe: string) => string }) {
  const parts = [
    r.app && (
      <span key="a">
        in <b className="font-medium">{appName(r.app)}</b>
      </span>
    ),
    r.domain && (
      <span key="d">
        on <b className="font-medium">{r.domain}</b>
      </span>
    ),
    r.titleContains && (
      <span key="t">
        title has <b className="font-medium">“{r.titleContains}”</b>
      </span>
    ),
  ].filter(Boolean);
  return (
    <>
      {parts.map((p, i) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: at most three fixed parts
        <span key={i}>
          {i > 0 && " and "}
          {p}
        </span>
      ))}
    </>
  );
}

function Form({ rule, apps, close }: { rule: Rule; apps: string[]; close: () => void }) {
  const { data: projects = [] } = useProjects();
  const [r, setR] = useState(rule);
  const project = projects.find((p) => p.id === r.projectId);
  const text = (v: string) => (v.trim() === "" ? null : v);
  const empty = !r.app && !r.domain && !r.titleContains;
  return (
    <form
      className="flex flex-col gap-3 px-5 pt-3 pb-5"
      onSubmit={(e) => {
        e.preventDefault();
        if (!empty) void change(() => ipc.saveRule(r), "Rule saved").then((ok) => ok && close());
      }}
    >
      <p className="text-soft">Everything you fill in has to match.</p>
      <Field
        label="Title contains"
        value={r.titleContains ?? ""}
        onChange={(v) => setR({ ...r, titleContains: text(v) })}
        placeholder="booking-site"
        autoFocus
      />
      <Field
        label="Program"
        value={r.app ?? ""}
        onChange={(v) => setR({ ...r, app: text(v) })}
        placeholder="code.exe"
        list={apps}
      />
      <Field
        label="Website"
        value={r.domain ?? ""}
        onChange={(v) => setR({ ...r, domain: text(v) })}
        placeholder="figma.com"
        hint="Only used when website recording is on."
      />
      <div className="grid grid-cols-2 gap-3">
        <Select
          label="Suggest project"
          value={String(r.projectId)}
          onChange={(v) => setR({ ...r, projectId: Number(v), taskId: null })}
          options={projects
            .filter((p) => !p.archived || p.id === r.projectId)
            .map((p) => ({ value: String(p.id), label: p.name, color: p.color }))}
        />
        <Select
          label="Task"
          value={r.taskId === null ? "" : String(r.taskId)}
          onChange={(v) => setR({ ...r, taskId: v ? Number(v) : null })}
          options={[
            { value: "", label: "None" },
            ...(project?.tasks ?? []).map((t) => ({ value: String(t.id), label: t.name })),
          ]}
        />
      </div>
      <div className="mt-3 flex justify-end gap-2">
        <Button onClick={close}>Cancel</Button>
        <Button type="submit" look="main" disabled={empty}>
          Save rule
        </Button>
      </div>
    </form>
  );
}
