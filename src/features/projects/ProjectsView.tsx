// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useMemo, useState } from "react";
import { Plus } from "../../components/ui/icons.tsx";
import { Button, Failed, Notice, Swatch, Switch } from "../../components/ui/index.tsx";
import { useClients, useProjects } from "../../lib/data.ts";
import { hm, money } from "../../lib/format.ts";
import type { Project } from "../../lib/ipc.ts";
import { ClientForm } from "./ClientForm.tsx";
import { ProjectForm } from "./ProjectForm.tsx";

type Pick = { kind: "project" | "client"; id: number | null };

function opened(): Pick | null {
  const id = sessionStorage.getItem("daytrace-project");
  sessionStorage.removeItem("daytrace-project");
  return id ? { kind: "project", id: Number(id) } : null;
}

export function ProjectsView() {
  const { data: projects, error, refetch } = useProjects();
  const { data: clients = [] } = useClients();
  const [picked, setPicked] = useState<Pick | null>(opened);
  const [archived, setArchived] = useState(false);
  const [round, setRound] = useState(0);
  const reset = () => setRound(round + 1);

  const groups = useMemo(() => {
    const list = (projects ?? []).filter((p) => archived || !p.archived);
    const named = clients
      .filter((c) => archived || !c.archived || list.some((p) => p.clientId === c.id))
      .map((c) => ({ client: c, projects: list.filter((p) => p.clientId === c.id) }));
    const own = list.filter((p) => p.clientId === null);
    return { named, own };
  }, [projects, clients, archived]);

  if (error) return <Failed error={error} retry={() => void refetch()} />;
  if (!projects) return <div className="h-full bg-sheet" aria-busy="true" />;

  const hidden = projects.some((p) => p.archived) || clients.some((c) => c.archived);
  const row = (p: Project) => (
    <button
      key={p.id}
      type="button"
      aria-pressed={picked?.kind === "project" && picked.id === p.id}
      onClick={() => setPicked({ kind: "project", id: p.id })}
      className="row grid w-full grid-cols-[1fr_110px_56px] items-center gap-3 py-2 pr-5 pl-9 text-left outline-offset-[-2px]! aria-pressed:bg-picked"
    >
      <span className="flex min-w-0 items-center gap-2">
        <Swatch color={p.color} />
        <span className={`truncate ${p.archived ? "text-soft" : ""}`}>{p.name}</span>
        {p.archived && <span className="text-soft text-xs">Archived</span>}
      </span>
      <Budget p={p} />
      <span className="figure text-right text-[15px]" title="This month">
        {p.monthMs ? hm(p.monthMs) : <span className="text-soft">–</span>}
      </span>
    </button>
  );

  const nothing = projects.length === 0 && clients.length === 0;
  return (
    <div className="flex h-full">
      <div className="flex w-[46%] min-w-[400px] flex-none flex-col border-line border-r">
        <div className="flex h-[60px] flex-none items-center gap-2 px-5">
          <h1 className="font-figure text-[25px] leading-none">Projects</h1>
          <Button className="ml-auto" onClick={() => setPicked({ kind: "client", id: null })}>
            <Plus /> Client
          </Button>
          <Button look="main" onClick={() => setPicked({ kind: "project", id: null })}>
            <Plus /> Project
          </Button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto border-line border-t bg-sheet">
          {groups.named.map(({ client, projects }) => (
            <section key={client.id}>
              <button
                type="button"
                aria-pressed={picked?.kind === "client" && picked.id === client.id}
                onClick={() => setPicked({ kind: "client", id: client.id })}
                className="row flex w-full items-baseline gap-3 px-5 pt-3.5 pb-1.5 text-left outline-offset-[-2px]! aria-pressed:bg-picked"
              >
                <span className="font-medium">{client.name}</span>
                {client.rateMinor !== null && (
                  <span className="text-soft text-xs">
                    {money(client.rateMinor, client.currency)} per hour
                  </span>
                )}
                {client.archived && <span className="text-soft text-xs">Archived</span>}
              </button>
              {projects.map(row)}
            </section>
          ))}
          {groups.own.length > 0 && (
            <section>
              {groups.named.length > 0 && (
                <h2 className="row px-5 pt-3.5 pb-1.5 font-medium">Without a client</h2>
              )}
              {groups.own.map(row)}
            </section>
          )}
          {nothing && (
            <Notice
              title="Who do you work for?"
              text="Add a client with an hourly rate, then the projects you do for them. A project can also stand alone."
            >
              <Button look="main" onClick={() => setPicked({ kind: "client", id: null })}>
                Add a client
              </Button>
              <Button onClick={() => setPicked({ kind: "project", id: null })}>Add a project</Button>
            </Notice>
          )}
        </div>
        {hidden && (
          <div className="flex-none border-line border-t px-5 py-2">
            <Switch label="Show archived" checked={archived} onChange={setArchived} />
          </div>
        )}
      </div>
      <div className="min-w-0 flex-1 overflow-y-auto">
        {picked?.kind === "project" ? (
          <ProjectForm
            key={`p${picked.id}-${round}`}
            id={picked.id}
            onSaved={(id) => setPicked({ kind: "project", id })}
            onGone={() => setPicked(null)}
            onReset={reset}
          />
        ) : picked?.kind === "client" ? (
          <ClientForm
            key={`c${picked.id}-${round}`}
            id={picked.id}
            onSaved={(id) => setPicked({ kind: "client", id })}
            onGone={() => setPicked(null)}
            onReset={reset}
          />
        ) : (
          <p className="p-6 text-soft">{nothing ? "" : "Choose a project or client to see and change it."}</p>
        )}
      </div>
    </div>
  );
}

function Budget({ p }: { p: Project }) {
  if (p.budgetKind === "none" || p.budgetValue <= 0) return <span />;
  const share = p.budgetUsed / p.budgetValue;
  const text =
    p.budgetKind === "hours"
      ? `${hm(p.budgetUsed)} of ${hm(p.budgetValue)}`
      : `${money(p.budgetUsed, p.currency)} of ${money(p.budgetValue, p.currency)}`;
  return (
    <span className="block" title={`Budget: ${text}${p.budgetPeriod === "month" ? " this month" : ""}`}>
      <span className={`block text-xs ${share > 1 ? "text-bad" : share > 0.8 ? "text-lamp" : "text-soft"}`}>
        {Math.round(share * 100)}% of budget
      </span>
      <span className="mt-0.5 block h-1 overflow-hidden rounded-full bg-line">
        <span
          className={`block h-full ${share > 1 ? "bg-bad" : share > 0.8 ? "bg-lamp" : "bg-tide"}`}
          style={{ width: `${Math.min(100, share * 100)}%` }}
        />
      </span>
    </span>
  );
}
