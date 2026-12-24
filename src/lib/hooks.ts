// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { type RefObject, useEffect, useRef, useState } from "react";

export function useSize<T extends HTMLElement>(): [RefObject<T | null>, number, number] {
  const ref = useRef<T>(null);
  const [size, setSize] = useState<[number, number]>([0, 0]);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const o = new ResizeObserver(([e]) => {
      if (e) setSize([e.contentRect.width, e.contentRect.height]);
    });
    o.observe(el);
    return () => o.disconnect();
  }, []);
  return [ref, size[0], size[1]];
}

const kept = new Map<string, unknown>();
/** Like `useState`, but what was typed is still there after leaving and coming back. */
export function useKept<T>(key: string, first: () => T): [T, (v: T) => void] {
  const [value, setValue] = useState<T>(() => (kept.has(key) ? (kept.get(key) as T) : first()));
  return [
    value,
    (v) => {
      kept.set(key, v);
      setValue(v);
    },
  ];
}
export function forget(prefix = ""): void {
  for (const k of kept.keys()) if (k.startsWith(prefix)) kept.delete(k);
}

/** The current time, refreshed every `ms`. */
export function useNow(ms: number): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), ms);
    return () => clearInterval(t);
  }, [ms]);
  return now;
}

/** True while typing, or while a dialog or menu has the keyboard. */
export function busyElsewhere(e: KeyboardEvent): boolean {
  const el = e.target instanceof Element ? e.target : null;
  return (
    e.defaultPrevented ||
    !!el?.closest(
      "input, textarea, [contenteditable], [role=dialog], [role=menu], [role=listbox]:not([data-screen-keys]), [role=combobox]",
    ) ||
    !!document.querySelector("[role=dialog][data-open], [role=menu][data-open]")
  );
}

export function useKeys(handler: (e: KeyboardEvent) => void, active = true): void {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    if (!active) return;
    const f = (e: KeyboardEvent) => {
      if (!busyElsewhere(e)) latest.current(e);
    };
    window.addEventListener("keydown", f);
    return () => window.removeEventListener("keydown", f);
  }, [active]);
}
