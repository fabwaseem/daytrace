// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { QueryClient, useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { duration } from "./format.ts";
import { type AssignInput, ipc, type Project } from "./ipc.ts";
import { complain, toast, useApp } from "./store.ts";

export const client = new QueryClient({
  defaultOptions: { queries: { staleTime: 5_000, retry: false, refetchOnWindowFocus: true } },
});

export const refresh = (): Promise<void> => client.invalidateQueries();

/** Runs a change, then reloads what is on screen. Returns whether it worked. */
export async function change(run: () => Promise<unknown>, done?: string, undo = true): Promise<boolean> {
  try {
    await run();
  } catch (e) {
    complain(e);
    return false;
  }
  await refresh();
  if (done) toast(done, { undo });
  return true;
}

export async function undoLast(): Promise<void> {
  try {
    const label = await ipc.undo();
    await refresh();
    toast(label ? `Undone: ${lower(label)}` : "Nothing to undo");
  } catch (e) {
    complain(e);
  }
}
export async function redoLast(): Promise<void> {
  try {
    const label = await ipc.redo();
    await refresh();
    toast(label ? `Done again: ${lower(label)}` : "Nothing to redo");
  } catch (e) {
    complain(e);
  }
}
const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);

export const useDay = (date: string) => {
  const live = useApp((s) => s.status?.mode === "recording" && !s.sample);
  return useQuery({
    queryKey: ["day", date],
    queryFn: () => ipc.day(date),
    placeholderData: (old) => old,
    refetchInterval: live ? 30_000 : false,
  });
};
// "Client 4" comes before "Client 36", and archived ones go last.
const byName = <T extends { name: string; archived: boolean }>(list: T[]): T[] =>
  [...list].sort(
    (a, b) =>
      Number(a.archived) - Number(b.archived) || a.name.localeCompare(b.name, undefined, { numeric: true }),
  );
export const useProjects = () => useQuery({ queryKey: ["projects"], queryFn: ipc.projects, select: byName });
export const useClients = () => useQuery({ queryKey: ["clients"], queryFn: ipc.clients, select: byName });

export function assign(items: AssignInput[]): Promise<boolean> {
  const projects = client.getQueryData<Project[]>(["projects"]) ?? [];
  const ms = items.reduce((n, i) => n + i.end - i.start, 0);
  const first = items[0];
  const name = projects.find((p) => p.id === first?.projectId)?.name;
  const same = items.every((i) => i.projectId === first?.projectId);
  const text = !same
    ? `${items.length} blocks assigned`
    : name
      ? `${duration(ms)} assigned to ${name}`
      : `${duration(ms)} marked as not work`;
  return change(() => ipc.assign(items), text);
}

/** Lets trusted rules assign what they may, once when a screen opens. */
export function useSettled(): boolean {
  const [done, setDone] = useState(false);
  useEffect(() => {
    ipc
      .settle()
      .then(async (n) => {
        if (n === 0) return;
        await refresh();
        toast(`${n} ${n === 1 ? "block" : "blocks"} assigned by your rules`, { undo: true });
      }, complain)
      .finally(() => setDone(true));
  }, []);
  return done;
}
