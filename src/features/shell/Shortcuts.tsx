// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Dialog, Kbd } from "../../components/ui/index.tsx";
import { set, useApp } from "../../lib/store.ts";

const GROUPS: [string, [string, string][]][] = [
  [
    "Everywhere",
    [
      ["Ctrl K", "Search and commands"],
      ["Ctrl 1", "Day, and 2 to 7 for the other screens"],
      ["Ctrl ,", "Settings"],
      ["Ctrl Z", "Undo"],
      ["Ctrl Y", "Redo"],
      ["Ctrl Shift P", "Pause or resume recording"],
      ["?", "This list"],
    ],
  ],
  [
    "Day",
    [
      ["← →", "Previous or next day"],
      ["T", "Today"],
      ["↑ ↓", "Move through the lines"],
      ["Enter", "Assign or change the line"],
      ["A", "Accept the suggestion"],
      ["X", "Mark as not work"],
      ["Delete", "Remove the assignment"],
    ],
  ],
  [
    "Day strip",
    [
      ["Drag", "Choose a stretch to assign"],
      ["← →", "Move the chosen stretch by 5 minutes"],
      ["Shift ← →", "Make it longer or shorter"],
      ["Enter", "Assign it"],
    ],
  ],
  [
    "Review",
    [
      ["Enter", "Accept the suggestion or the marked project"],
      ["1 – 9", "Assign to that project"],
      ["Letters", "Find a project"],
      ["Tab", "Write a note"],
      ["0", "Not work"],
      ["→ ←", "Skip, or go back"],
    ],
  ],
];

export function Shortcuts() {
  const open = useApp((s) => s.shortcuts);
  return (
    <Dialog open={open} onClose={() => set({ shortcuts: false })} title="Keyboard shortcuts" width={640}>
      <div className="grid grid-cols-2 gap-x-10 gap-y-5 overflow-y-auto px-5 pt-3 pb-6">
        {GROUPS.map(([name, keys]) => (
          <section key={name}>
            <h3 className="mb-1.5 font-medium">{name}</h3>
            <dl>
              {keys.map(([k, what]) => (
                <div
                  key={k}
                  className="flex items-baseline justify-between gap-4 border-line border-t py-1.5"
                >
                  <dt className="text-soft">{what}</dt>
                  <dd className="flex flex-none gap-1">
                    {(k === "1 – 9" ? [k] : k.split(" ")).map((x) => (
                      <Kbd key={x}>{x}</Kbd>
                    ))}
                  </dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
      </div>
    </Dialog>
  );
}
