// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { getCurrentWindow } from "@tauri-apps/api/window";
import { type PointerEvent, useEffect, useRef, useState } from "react";
import { Down, Gear, Pause, Play, Search } from "../../components/ui/icons.tsx";
import { IconButton, Menu, type MenuEntry } from "../../components/ui/index.tsx";
import { clock } from "../../lib/format.ts";
import { useNow } from "../../lib/hooks.ts";
import { ipc, on } from "../../lib/ipc.ts";
import { complain, go, set, useApp, type View } from "../../lib/store.ts";
import { FocusButton } from "./Focus.tsx";

const TABS: [View, string][] = [
  ["day", "Day"],
  ["review", "Review"],
  ["week", "Week"],
  ["bill", "Timesheets"],
  ["reports", "Reports"],
  ["projects", "Projects"],
  ["rules", "Rules"],
];

/** Dragging anywhere on the bar that is not a control. */
function drag(e: PointerEvent) {
  if (e.button !== 0 || (e.target as Element).closest("button, a, input")) return;
  const w = getCurrentWindow();
  void (e.detail === 2 ? w.toggleMaximize() : w.startDragging());
}

export function Mark() {
  return (
    <svg width="20" height="20" viewBox="0 0 20 20" aria-hidden="true">
      <path d="M0 14c3 0 3.6-7 7-7s3.2 4.6 5.6 4.6S15.6 9 20 12v8H0Z" fill="var(--tide)" />
      <path d="M12.5 4v16" stroke="var(--sheet)" strokeWidth="1.6" />
      <circle cx="12.5" cy="3.2" r="2.2" fill="var(--lamp)" />
    </svg>
  );
}

export function TitleBar({ bare = false }: { bare?: boolean }) {
  const view = useApp((s) => s.view);
  return (
    <header
      onPointerDown={drag}
      className="relative z-10 flex h-10 flex-none items-stretch border-line border-b bg-paper pl-3"
    >
      <div className="flex items-center gap-2 pr-3">
        <Mark />
        {bare && <span className="font-medium">Daytrace</span>}
      </div>
      {!bare && (
        <>
          <nav aria-label="Screens" className="flex">
            {TABS.map(([v, label]) => (
              <button
                key={v}
                type="button"
                aria-current={v === view ? "page" : undefined}
                onClick={() => go(v)}
                className="relative px-3 text-soft outline-offset-[-3px]! after:absolute after:inset-x-3 after:-bottom-px after:h-0.5 hover:text-ink aria-[current]:font-medium aria-[current]:text-ink aria-[current]:after:bg-tide"
              >
                {label}
              </button>
            ))}
          </nav>
          <div className="ml-auto flex items-center gap-1 pr-2">
            <FocusButton />
            <Recording />
            <IconButton label="Search and commands (Ctrl K)" onClick={() => set({ palette: true })}>
              <Search />
            </IconButton>
            <IconButton
              label="Settings (Ctrl ,)"
              aria-current={view === "settings" ? "page" : undefined}
              className="aria-[current]:bg-picked aria-[current]:text-ink"
              onClick={() => go("settings")}
            >
              <Gear />
            </IconButton>
          </div>
        </>
      )}
      <WindowControls bare={bare} />
    </header>
  );
}

function Recording() {
  const status = useApp((s) => s.status);
  const now = useNow(30_000);
  if (!status) return null;
  const paused = status.mode === "paused";
  const live = status.mode === "recording";
  const act = (run: () => Promise<Awaited<ReturnType<typeof ipc.status>>>) =>
    run().then((s) => set({ status: s }), complain);
  const items: MenuEntry[] = paused
    ? [{ label: "Resume recording", onSelect: () => void act(ipc.resume), keys: "Ctrl Shift P" }]
    : [
        { label: "Pause for 15 minutes", onSelect: () => void act(() => ipc.pause(15)) },
        { label: "Pause for 1 hour", onSelect: () => void act(() => ipc.pause(60)) },
        {
          label: "Pause until I resume",
          onSelect: () => void act(() => ipc.pause(null)),
          keys: "Ctrl Shift P",
        },
      ];
  if (!status.focus) {
    items.push("line", {
      label: "Focus session…",
      onSelect: () => setTimeout(() => set({ focus: true }), 0),
    });
  }
  const text = paused
    ? status.pausedUntil && status.pausedUntil > now
      ? `Paused until ${clock(status.pausedUntil)}`
      : "Paused"
    : live
      ? "Recording"
      : "Not recording";
  if (!paused && !live) return <span className="px-2 text-soft">{text}</span>;
  return (
    <Menu
      items={items}
      trigger={
        <button
          type="button"
          className={`btn btn-plain h-7! px-2! font-normal! ${paused ? "bg-lamp-bg! text-lamp" : "text-soft"}`}
        >
          {paused ? <Pause /> : <Play className="text-tide" />}
          {text}
          <Down className="-mr-1 opacity-70" />
        </button>
      }
    />
  );
}

function WindowControls({ bare }: { bare: boolean }) {
  const [maximized, setMaximized] = useState(false);
  const [hover, setHover] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const w = getCurrentWindow();

  // biome-ignore lint/correctness/useExhaustiveDependencies: the bar moves when `bare` changes
  useEffect(() => {
    let alive = true;
    // Windows shows its snap layouts over a native area that we keep exactly on
    // top of this button.
    const measure = () => {
      const r = button.current?.getBoundingClientRect();
      if (r) void ipc.placeMaximize({ x: r.x, y: r.y, width: r.width, height: r.height }).catch(() => {});
      void w.isMaximized().then((m) => alive && setMaximized(m));
    };
    measure();
    window.addEventListener("resize", measure);
    const off = on.maximizeButton((what) => {
      if (what === "click") void w.toggleMaximize();
      else setHover(what === "enter");
    });
    return () => {
      alive = false;
      window.removeEventListener("resize", measure);
      void off.then((f) => f());
    };
  }, [bare]);

  const base = "flex w-[46px] items-center justify-center text-ink outline-offset-[-3px]!";
  const line = { stroke: "currentColor", fill: "none", strokeWidth: 1 };
  return (
    <div className={`flex ${bare ? "ml-auto" : ""}`}>
      <button
        type="button"
        aria-label="Minimise"
        className={`${base} hover:bg-hover`}
        onClick={() => w.minimize()}
      >
        <svg width="10" height="10" aria-hidden="true">
          <path d="M0 5.5h10" {...line} />
        </svg>
      </button>
      <button
        ref={button}
        type="button"
        aria-label={maximized ? "Restore" : "Maximise"}
        className={`${base} hover:bg-hover ${hover ? "bg-hover" : ""}`}
        onClick={() => w.toggleMaximize()}
      >
        <svg width="10" height="10" aria-hidden="true">
          {maximized ? (
            <path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" {...line} />
          ) : (
            <path d="M.5.5h9v9h-9z" {...line} />
          )}
        </svg>
      </button>
      <button
        type="button"
        aria-label="Close window, keep recording"
        title="Close window, keep recording"
        className={`${base} hover:bg-[#c42b1c] hover:text-white`}
        onClick={() => w.close()}
      >
        <svg width="10" height="10" aria-hidden="true">
          <path d="m0 0 10 10M10 0 0 10" {...line} />
        </svg>
      </button>
    </div>
  );
}
