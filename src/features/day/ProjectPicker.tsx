// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useRef } from "react";
import { Kbd, Swatch } from "../../components/ui/index.tsx";
import { hm } from "../../lib/format.ts";
import type { Client, Project } from "../../lib/ipc.ts";

export interface Choice {
  projectId: number | null;
  taskId: number | null;
}
export interface Candidate extends Choice {
  label: string;
  sub: string;
  color: string | null;
  /** 1 to 9 for projects that can be picked with one key. */
  digit: number | null;
  indent: boolean;
  monthMs: number;
}

/** Projects in the order people need them: suggested, busiest this month, rest. */
export function candidates(
  projects: Project[],
  clients: Client[],
  suggested: number | null,
  query: string,
): Candidate[] {
  const clientOf = new Map(clients.map((c) => [c.id, c.name]));
  const active = projects
    .filter((p) => !p.archived)
    .sort(
      (a, b) =>
        Number(b.id === suggested) - Number(a.id === suggested) ||
        b.monthMs - a.monthMs ||
        a.name.localeCompare(b.name, undefined, { numeric: true }),
    );
  const q = query.trim().toLowerCase();
  const out: Candidate[] = [];
  let digit = 1;
  for (const p of active) {
    const client = p.clientId ? (clientOf.get(p.clientId) ?? "") : "";
    const own = `${p.name} ${client}`.toLowerCase().includes(q);
    const tasks = p.tasks.filter((t) => !t.archived && (own || t.name.toLowerCase().includes(q)));
    if (!own && tasks.length === 0) continue;
    out.push({
      projectId: p.id,
      taskId: null,
      label: p.name,
      sub: client,
      color: p.color,
      digit: q === "" && digit <= 9 ? digit++ : null,
      indent: false,
      monthMs: p.monthMs,
    });
    for (const t of tasks) {
      out.push({
        projectId: p.id,
        taskId: t.id,
        label: t.name,
        sub: "",
        color: null,
        digit: null,
        indent: true,
        monthMs: 0,
      });
    }
  }
  return out;
}

export function PickerList(props: {
  items: Candidate[];
  at: number;
  onHover: (i: number) => void;
  onPick: (c: Candidate) => void;
  id: string;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    box.current?.children[props.at]?.scrollIntoView({ block: "nearest" });
  }, [props.at]);
  return (
    <div
      ref={box}
      id={props.id}
      role="listbox"
      aria-label="Projects"
      className="min-h-0 flex-1 overflow-y-auto py-1"
    >
      {props.items.map((c, i) => (
        <div
          key={`${c.projectId}-${c.taskId}`}
          id={`${props.id}-${i}`}
          role="option"
          tabIndex={-1}
          aria-selected={i === props.at}
          className={`item ${c.indent ? "pl-8! text-soft" : ""}`}
          onPointerMove={() => i !== props.at && props.onHover(i)}
          onClick={() => props.onPick(c)}
          onKeyDown={undefined}
        >
          {!c.indent && <Swatch color={c.color} />}
          <span className="truncate">{c.label}</span>
          {c.sub && <span className="truncate text-soft text-xs">{c.sub}</span>}
          <span className="ml-auto flex items-center gap-2 pl-2">
            {c.monthMs > 0 && (
              <span className="tnum text-soft text-xs" title="This month">
                {hm(c.monthMs)}
              </span>
            )}
            {c.digit && <Kbd>{c.digit}</Kbd>}
          </span>
        </div>
      ))}
    </div>
  );
}
