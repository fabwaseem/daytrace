// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useEffect, useMemo, useRef, useState } from "react";
import { Dialog, Kbd, Swatch } from "../../components/ui/index.tsx";
import { redoLast, undoLast, useProjects } from "../../lib/data.ts";
import { addDays, longDate, parseDate, today } from "../../lib/format.ts";
import { ipc } from "../../lib/ipc.ts";
import { closeSample, openSample } from "../../lib/sample.ts";
import { complain, go, openSettings, set, useApp } from "../../lib/store.ts";

interface Command {
  label: string;
  keys?: string;
  color?: string;
  run: () => void;
}

/** Every word typed must start a word of the label. */
function matches(label: string, query: string): boolean {
  const words = label.toLowerCase().split(/[\s,()]+/);
  return query
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((q) => words.some((w) => w.startsWith(q)));
}

function useCommands(query: string): Command[] {
  const { data: projects = [] } = useProjects();
  const status = useApp((s) => s.status);
  const sample = useApp((s) => s.sample);
  return useMemo(() => {
    const day = (date: string) => () => set({ view: "day", date });
    const paused = status?.mode === "paused";
    const list: Command[] = [
      { label: "Go to today", keys: "T", run: day(today()) },
      { label: "Go to yesterday", run: day(addDays(today(), -1)) },
      { label: "Review the day", keys: "Ctrl 2", run: () => go("review") },
      { label: "Look at the week", keys: "Ctrl 3", run: () => go("week") },
      { label: "Timesheets and unsent time", keys: "Ctrl 4", run: () => go("bill") },
      { label: "Open reports", keys: "Ctrl 5", run: () => go("reports") },
      { label: "Open projects and clients", keys: "Ctrl 6", run: () => go("projects") },
      { label: "Open rules", keys: "Ctrl 7", run: () => go("rules") },
      {
        label: paused ? "Resume recording" : "Pause recording",
        keys: "Ctrl Shift P",
        run: () => void (paused ? ipc.resume() : ipc.pause(null)).then((s) => set({ status: s }), complain),
      },
      { label: "Focus session", run: () => set({ focus: true }) },
      { label: "Undo", keys: "Ctrl Z", run: () => void undoLast() },
      { label: "Redo", keys: "Ctrl Y", run: () => void redoLast() },
      { label: "Settings", keys: "Ctrl ,", run: () => go("settings") },
      { label: "Privacy settings", run: () => openSettings("privacy") },
      { label: "Import a calendar", run: () => openSettings("calendar") },
      { label: "Export all data", run: () => openSettings("data") },
      { label: "About Daytrace", run: () => openSettings("about") },
      { label: "Keyboard shortcuts", keys: "?", run: () => set({ shortcuts: true }) },
      sample
        ? { label: "Close sample data", run: () => void closeSample() }
        : { label: "Look at sample data", run: () => void openSample() },
      ...projects
        .filter((p) => !p.archived)
        .map((p) => ({
          label: `Project ${p.name}`,
          color: p.color,
          run: () => {
            sessionStorage.setItem("daytrace-project", String(p.id));
            go("projects");
          },
        })),
    ];
    const found = list.filter((c) => matches(c.label, query));
    const typed = /^(\d{4})-(\d{2})-(\d{2})$/.test(query.trim()) ? query.trim() : null;
    if (typed && !Number.isNaN(parseDate(typed).getTime())) {
      found.unshift({ label: `Go to ${longDate(typed)}`, run: day(typed) });
    }
    return found;
  }, [query, projects, status?.mode, sample]);
}

export function Palette() {
  const open = useApp((s) => s.palette);
  const close = () => set({ palette: false });
  return (
    <Dialog open={open} onClose={close} title="Search and commands" hideTitle width={520}>
      <Body close={close} />
    </Dialog>
  );
}

function Body({ close }: { close: () => void }) {
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const found = useCommands(query);
  const pick = Math.min(at, found.length - 1);

  useEffect(() => {
    list.current?.children[pick]?.scrollIntoView({ block: "nearest" });
  }, [pick]);

  const run = (c: Command | undefined) => {
    if (!c) return;
    close();
    // Let the dialog hand the focus back first.
    setTimeout(c.run, 0);
  };
  return (
    <>
      <input
        className="h-12 flex-none border-line border-b bg-transparent px-4 text-[15px] outline-none"
        placeholder="Type a command, a project or a date like 2026-05-04"
        aria-label="Search commands"
        role="combobox"
        aria-expanded="true"
        aria-controls="palette-list"
        aria-activedescendant={found[pick] ? `palette-${pick}` : undefined}
        // biome-ignore lint/a11y/noAutofocus: opened to type into
        autoFocus
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setAt(0);
        }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") setAt(Math.min(found.length - 1, pick + 1));
          else if (e.key === "ArrowUp") setAt(Math.max(0, pick - 1));
          else if (e.key === "Enter") run(found[pick]);
          else return;
          e.preventDefault();
        }}
      />
      <div
        ref={list}
        id="palette-list"
        role="listbox"
        aria-label="Commands"
        className="max-h-[50vh] overflow-y-auto py-1.5"
      >
        {found.map((c, i) => (
          <div
            key={c.label}
            id={`palette-${i}`}
            role="option"
            tabIndex={-1}
            aria-selected={i === pick}
            className="item"
            onPointerMove={() => setAt(i)}
            onClick={() => run(c)}
            onKeyDown={undefined}
          >
            {c.color && <Swatch color={c.color} />}
            <span className="flex-1">{c.label}</span>
            {c.keys?.split(" ").map((k) => (
              <Kbd key={k}>{k}</Kbd>
            ))}
          </div>
        ))}
      </div>
      {found.length === 0 && <p className="px-4 pb-4 text-soft">Nothing matches. Try fewer letters.</p>}
    </>
  );
}
