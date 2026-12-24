// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import type { ReactNode } from "react";
import { Area, Field, Segmented, Select, Switch } from "../../components/ui/index.tsx";
import { RoundingFields } from "../../components/ui/RoundingFields.tsx";
import { refresh } from "../../lib/data.ts";
import { timeText } from "../../lib/format.ts";
import { ipc, type Settings } from "../../lib/ipc.ts";
import { complain, set, useApp } from "../../lib/store.ts";
import { CURRENCIES } from "../projects/currencies.ts";
import { PrivacyTab } from "./Privacy.tsx";
import { AboutTab, AutoStart, CalendarTab, DataTab } from "./Tabs.tsx";
import { useDraft } from "./useDraft.ts";

const TABS: [string, string][] = [
  ["general", "General"],
  ["privacy", "Privacy"],
  ["breaks", "Breaks and reminders"],
  ["calendar", "Calendar"],
  ["data", "Data"],
  ["about", "About"],
];

export async function saveSettings(patch: Partial<Settings>): Promise<boolean> {
  const old = useApp.getState().settings;
  if (!old) return false;
  const next = { ...old, ...patch };
  set({ settings: next });
  try {
    await ipc.saveSettings(next);
    await refresh();
    return true;
  } catch (e) {
    set({ settings: old });
    complain(e);
    return false;
  }
}

export function SettingsView() {
  const tab = useApp((s) => s.settingsTab);
  const settings = useApp((s) => s.settings);
  if (!settings) return null;
  return (
    <div className="flex h-full">
      <nav aria-label="Settings" className="w-[212px] flex-none px-3 pt-5">
        <h1 className="mb-3 px-2.5 font-figure text-[25px] leading-none">Settings</h1>
        {TABS.map(([id, label]) => (
          <button
            key={id}
            type="button"
            aria-current={id === tab ? "page" : undefined}
            onClick={() => set({ settingsTab: id })}
            className="flex h-8 w-full items-center rounded-ctl px-2.5 text-left hover:bg-hover aria-[current]:bg-picked aria-[current]:font-medium"
          >
            {label}
          </button>
        ))}
      </nav>
      <div className="min-w-0 flex-1 overflow-y-auto border-line border-l bg-sheet px-9 py-6" key={tab}>
        <div className="flex max-w-[640px] flex-col">
          {tab === "general" && <General s={settings} />}
          {tab === "privacy" && <PrivacyTab s={settings} />}
          {tab === "breaks" && <Breaks s={settings} />}
          {tab === "calendar" && <CalendarTab />}
          {tab === "data" && <DataTab />}
          {tab === "about" && <AboutTab />}
        </div>
      </div>
    </div>
  );
}

export function Group({ title, text, children }: { title: string; text?: ReactNode; children: ReactNode }) {
  return (
    <section className="mb-9">
      <h2 className="font-figure text-[19px]">{title}</h2>
      {text && <p className="mt-1 max-w-[62ch] text-soft">{text}</p>}
      <div className="mt-3 flex flex-col gap-4 border-line border-t pt-4">{children}</div>
    </section>
  );
}

function General({ s }: { s: Settings }) {
  const [currency, setCurrency] = useDraft(
    s.currency,
    (c) => void saveSettings({ currency: c.toUpperCase() }),
  );
  const [name, setName] = useDraft(s.businessName, (n) => void saveSettings({ businessName: n.trim() }));
  const [details, setDetails] = useDraft(
    s.businessDetails,
    (d) => void saveSettings({ businessDetails: d.trim() }),
  );
  return (
    <>
      <Group title="Appearance">
        <Line label="Theme">
          <Segmented
            label="Theme"
            value={s.theme}
            onChange={(theme) => void saveSettings({ theme })}
            options={[
              ["system", "Like Windows"],
              ["light", "Light"],
              ["dark", "Dark"],
            ]}
          />
        </Line>
        <Line
          label="Detail of the day"
          hint="Calm joins short visits into larger blocks. Fine keeps them apart."
        >
          <Segmented
            label="Detail of the day"
            value={s.detail}
            onChange={(detail) => void saveSettings({ detail })}
            options={[
              ["calm", "Calm"],
              ["balanced", "Balanced"],
              ["fine", "Fine"],
            ]}
          />
        </Line>
        <Line label="Week starts on">
          <Select
            label="Week starts on"
            hideLabel
            className="w-44"
            value={String(s.weekStart)}
            onChange={(v) => void saveSettings({ weekStart: Number(v) })}
            options={[
              { value: "1", label: "Monday" },
              { value: "6", label: "Saturday" },
              { value: "7", label: "Sunday" },
            ]}
          />
        </Line>
      </Group>
      <Group title="Recording">
        <AutoStart />
        <Line
          label="Count as away after"
          hint="Without mouse or keyboard for this long. The time since the last input is not counted as use."
        >
          <Select
            label="Count as away after"
            hideLabel
            className="w-44"
            value={String(s.idleMinutes)}
            onChange={(v) => void saveSettings({ idleMinutes: Number(v) })}
            options={[...new Set([1, 2, 3, 5, 10, 15, 30, s.idleMinutes])]
              .sort((a, b) => a - b)
              .map((m) => ({ value: String(m), label: m === 1 ? "1 minute" : `${m} minutes` }))}
          />
        </Line>
      </Group>
      <Group title="Billing" text="Starting points for new projects. Each project can have its own.">
        <div className="grid grid-cols-2 gap-3">
          <Field label="Currency" value={currency} onChange={setCurrency} list={CURRENCIES} />
          <Field
            label="Your name or business"
            value={name}
            onChange={setName}
            hint="This and your address go on PDF timesheets."
          />
        </div>
        <Area label="Your address and tax number" value={details} onChange={setDetails} rows={3} />
        <RoundingFields value={s.rounding} onChange={(rounding) => void saveSettings({ rounding })} />
      </Group>
    </>
  );
}

function Breaks({ s }: { s: Settings }) {
  return (
    <>
      <Group
        title="Breaks"
        text="A Windows notification after a long stretch without a pause. It stays quiet during focus sessions."
      >
        <Line label="Suggest a break">
          <Select
            label="Suggest a break"
            hideLabel
            className="w-44"
            value={String(s.breakMinutes)}
            onChange={(v) => void saveSettings({ breakMinutes: Number(v) })}
            options={[...new Set([0, 45, 60, 90, 120, s.breakMinutes])]
              .sort((a, b) => a - b)
              .map((m) => ({ value: String(m), label: m ? `After ${m} minutes` : "Never" }))}
          />
        </Line>
      </Group>
      <Group title="Review reminder" text="One notification a day, if there is time left to assign.">
        <Switch
          label="Remind me to review the day"
          checked={s.reviewAt !== null}
          onChange={(on) => void saveSettings({ reviewAt: on ? 17 * 60 + 30 : null })}
        />
        {s.reviewAt !== null && (
          <Line label="At">
            <input
              type="time"
              aria-label="Reminder time"
              className="field w-28!"
              value={timeText(s.reviewAt)}
              onChange={(e) => {
                const [h, m] = e.target.value.split(":").map(Number);
                if (h !== undefined && m !== undefined && !Number.isNaN(h + m))
                  void saveSettings({ reviewAt: h * 60 + m });
              }}
            />
          </Line>
        )}
      </Group>
      <Group title="Focus sessions">
        <Line label="Usual length">
          <Select
            label="Usual length"
            hideLabel
            className="w-44"
            value={String(s.focusMinutes)}
            onChange={(v) => void saveSettings({ focusMinutes: Number(v) })}
            options={[...new Set([25, 45, 50, 60, 90, 120, s.focusMinutes])]
              .sort((a, b) => a - b)
              .map((m) => ({ value: String(m), label: `${m} minutes` }))}
          />
        </Line>
      </Group>
    </>
  );
}

export function Line({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-6">
      <div className="pt-1">
        <div>{label}</div>
        {hint && <div className="mt-0.5 max-w-[46ch] text-soft text-xs">{hint}</div>}
      </div>
      <div className="flex-none">{children}</div>
    </div>
  );
}
