// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useVirtualizer } from "@tanstack/react-virtual";
import { type CSSProperties, useEffect, useRef } from "react";
import { ContextMenu, type MenuEntry, Swatch } from "../../components/ui/index.tsx";
import { hm, span, twelve } from "../../lib/format.ts";
import type { Project } from "../../lib/ipc.ts";
import type { Line } from "../../lib/ledger.ts";

const ROW = 40;
// biome-ignore format: one line per idea
const COLS = { "--ledger": `${twelve ? 136 : 96}px minmax(150px,5fr) minmax(0,7fr) 48px` } as CSSProperties;

interface Props {
  lines: Line[];
  projects: Project[];
  selected: string | null;
  onSelect: (key: string) => void;
  onOpen: (l: Line) => void;
  onAccept: (l: Line) => void;
  menu: (l: Line) => MenuEntry[];
}

export function Ledger(props: Props) {
  const box = useRef<HTMLDivElement>(null);
  const v = useVirtualizer({
    count: props.lines.length,
    getScrollElement: () => box.current,
    estimateSize: () => ROW,
    overscan: 8,
  });
  const at = props.lines.findIndex((l) => l.key === props.selected);
  useEffect(() => {
    if (at >= 0) v.scrollToIndex(at);
  }, [at, v]);

  return (
    <div
      ref={box}
      role="listbox"
      tabIndex={0}
      data-screen-keys=""
      aria-label="Blocks of the day"
      aria-description="Enter assigns the chosen block, A accepts its suggestion"
      aria-activedescendant={at >= 0 ? `line-${at}` : undefined}
      className="h-full overflow-y-auto bg-sheet outline-offset-[-2px]!"
    >
      <div className="relative" style={{ height: v.getTotalSize() }}>
        {v.getVirtualItems().map((i) => {
          const l = props.lines[i.index];
          if (!l) return null;
          return (
            <div
              key={l.key}
              className="absolute inset-x-0 top-0"
              style={{ height: ROW, translate: `0 ${i.start}px` }}
            >
              <ContextMenu items={props.menu(l)}>
                <div
                  id={`line-${i.index}`}
                  role="option"
                  tabIndex={-1}
                  aria-selected={l.key === props.selected}
                  className="row grid h-full grid-cols-(--ledger) items-center gap-3 pr-4 pl-4"
                  style={COLS}
                  onPointerDown={() => props.onSelect(l.key)}
                  onDoubleClick={() => props.onOpen(l)}
                >
                  <span className="tnum text-soft">{span(l.start, l.end)}</span>
                  <Owner line={l} {...props} />
                  <What line={l} />
                  <span
                    className={`figure text-right text-[15px] ${l.kind === "away" || l.kind === "paused" ? "text-soft" : ""}`}
                  >
                    {hm(l.ms)}
                  </span>
                </div>
              </ContextMenu>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function Owner({ line, projects, onAccept, onOpen }: Props & { line: Line }) {
  if (line.entry) {
    const p = projects.find((p) => p.id === line.entry?.projectId);
    const task = p?.tasks.find((t) => t.id === line.entry?.taskId);
    return (
      <span className="flex min-w-0 items-center gap-2">
        <Swatch color={p?.color} />
        <span className={`truncate ${p ? "font-medium" : "text-soft"}`}>{p?.name ?? "Not work"}</span>
        {task && <span className="truncate text-soft">{task.name}</span>}
      </span>
    );
  }
  const guess = projects.find((p) => p.id === line.block?.suggestedProject);
  if (guess) {
    return (
      <span>
        {/* biome-ignore lint/a11y/noStaticElementInteractions: for the mouse; the list has keys for it */}
        {/* biome-ignore lint/a11y/useKeyWithClickEvents: the A key does this for the chosen row */}
        <span
          title={`Accept ${guess.name} (A)`}
          className="inline-flex h-7 max-w-full cursor-default items-center gap-2 rounded-ctl border border-quiet border-dashed px-2 hover:border-tide hover:bg-picked"
          onClick={(e) => {
            e.stopPropagation();
            onAccept(line);
          }}
        >
          <Swatch color={guess.color} />
          <span className="truncate">{guess.name}?</span>
        </span>
      </span>
    );
  }
  if (line.kind === "work" || line.kind === "private") {
    return (
      <span>
        {/* biome-ignore lint/a11y/noStaticElementInteractions: for the mouse; the list has keys for it */}
        {/* biome-ignore lint/a11y/useKeyWithClickEvents: Enter does this for the chosen row */}
        <span
          className="inline-flex h-7 cursor-default items-center rounded-ctl px-2 text-tide hover:bg-picked"
          onClick={() => onOpen(line)}
        >
          Assign…
        </span>
      </span>
    );
  }
  return <span className="pl-2 text-soft">{line.block?.label}</span>;
}

function What({ line }: { line: Line }) {
  const { entry, block } = line;
  if (entry?.note) {
    return (
      <span className="truncate">
        {entry.note}
        {block?.label && block.kind === "work" && <span className="text-soft">, {block.label}</span>}
      </span>
    );
  }
  if (!block || block.kind === "away" || block.kind === "paused") {
    return <span className="truncate text-soft">{entry ? block?.label : ""}</span>;
  }
  if (block.kind === "private") return <span className="text-soft">Private</span>;
  return (
    <span className="truncate">
      {block.label}
      {block.title && <span className="text-soft">, {block.title}</span>}
    </span>
  );
}
