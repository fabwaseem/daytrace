// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { Rounding, RoundMode } from "../../lib/ipc.ts";
import { Select } from "./index.tsx";

const STEPS = [5, 6, 10, 15, 30, 60];

export function RoundingFields({ value, onChange }: { value: Rounding; onChange: (r: Rounding) => void }) {
  const steps = STEPS.includes(value.minutes) ? STEPS : [...STEPS, value.minutes].sort((a, b) => a - b);
  return (
    <div className="grid grid-cols-3 gap-3">
      <Select
        label="Rounding"
        value={value.mode}
        onChange={(m) => onChange({ ...value, mode: m as RoundMode })}
        options={[
          { value: "none", label: "Exact time" },
          { value: "nearest", label: "To the nearest" },
          { value: "up", label: "Up" },
          { value: "down", label: "Down" },
        ]}
      />
      {value.mode !== "none" && (
        <>
          <Select
            label="Step"
            value={String(value.minutes)}
            onChange={(m) => onChange({ ...value, minutes: Number(m) })}
            options={steps.map((s) => ({ value: String(s), label: `${s} minutes` }))}
          />
          <Select
            label="Applied to"
            value={value.scope}
            onChange={(s) => onChange({ ...value, scope: s === "entry" ? "entry" : "day" })}
            options={[
              { value: "day", label: "Each day's total" },
              { value: "entry", label: "Every entry" },
            ]}
          />
        </>
      )}
    </div>
  );
}
