// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Popover } from "@base-ui/react/popover";
import { useState } from "react";
import { Target } from "../../components/ui/icons.tsx";
import { Button, Select, Swatch } from "../../components/ui/index.tsx";
import { refresh, useProjects } from "../../lib/data.ts";
import { duration } from "../../lib/format.ts";
import { useNow } from "../../lib/hooks.ts";
import { ipc } from "../../lib/ipc.ts";
import { complain, set, toast, useApp } from "../../lib/store.ts";

const LENGTHS = [25, 50, 90];

export function FocusButton() {
  const focus = useApp((s) => s.status?.focus ?? null);
  const usual = useApp((s) => s.settings?.focusMinutes ?? 50);
  const open = useApp((s) => s.focus);
  const setOpen = (focus: boolean) => set({ focus });
  const [minutes, setMinutes] = useState<number | null>(null);
  const [project, setProject] = useState("");
  const { data: projects = [] } = useProjects();
  const now = useNow(focus ? 1_000 : 60_000);
  const length = minutes ?? usual;
  const lengths = [...new Set([...LENGTHS, usual])].sort((a, b) => a - b);

  const running = projects.find((p) => p.id === focus?.projectId);
  const left = focus ? Math.max(0, focus.endsAt - now) : 0;
  const text = focus
    ? `${Math.floor(left / 60_000)}:${String(Math.floor((left % 60_000) / 1000)).padStart(2, "0")}`
    : "Focus";

  // Only takes room in the title bar while it is of use.
  if (!focus && !open) return null;

  const start = () =>
    ipc.startFocus(length, project ? Number(project) : null).then((status) => {
      set({ status });
      setOpen(false);
    }, complain);
  const stop = () =>
    ipc.stopFocus().then(async (status) => {
      set({ status });
      setOpen(false);
      await refresh();
      toast(running ? `Session ended, time assigned to ${running.name}` : "Session ended", {
        undo: !!running,
      });
    }, complain);

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        className={`btn btn-plain tnum h-7! px-2! font-normal! ${focus ? "bg-picked! text-ink" : "text-soft"}`}
        aria-label={focus ? `Focus session, ${duration(left)} left` : "Focus session"}
      >
        <Target /> {text}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner sideOffset={5} align="end" className="z-50">
          <Popover.Popup className="popup w-72 p-4">
            <Popover.Title className="font-figure text-lg leading-tight">
              {focus ? `${duration(left)} left` : "Focus session"}
            </Popover.Title>
            {focus ? (
              <>
                <p className="mt-1 flex items-center gap-2 text-soft">
                  {running && <Swatch color={running.color} />}
                  {running ? `For ${running.name}` : "Not tied to a project"}
                </p>
                <Button className="mt-4 w-full" onClick={stop}>
                  End session now
                </Button>
              </>
            ) : (
              <>
                <p className="mt-1 text-soft">
                  Works on one thing until the time is up. Break reminders stay quiet.
                </p>
                <div className="mt-3 flex gap-1.5">
                  {lengths.map((m) => (
                    <button
                      key={m}
                      type="button"
                      aria-pressed={m === length}
                      onClick={() => setMinutes(m)}
                      className="btn flex-1 px-0! font-normal! aria-pressed:border-tide aria-pressed:bg-picked"
                    >
                      {m} min
                    </button>
                  ))}
                </div>
                <div className="mt-3">
                  <Select
                    label="Assign the time to"
                    value={project}
                    onChange={setProject}
                    options={[
                      { value: "", label: "Nothing yet" },
                      ...projects
                        .filter((p) => !p.archived)
                        .map((p) => ({ value: String(p.id), label: p.name, color: p.color })),
                    ]}
                  />
                </div>
                <Button look="main" className="mt-4 w-full" onClick={start}>
                  Start {length} minutes
                </Button>
              </>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
