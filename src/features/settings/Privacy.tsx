// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Close } from "../../components/ui/icons.tsx";
import { Button, Confirm, Field, IconButton, Select, Switch } from "../../components/ui/index.tsx";
import { change } from "../../lib/data.ts";
import { duration, longDate, parseDate, today } from "../../lib/format.ts";
import { type AppPref, ipc, type Settings } from "../../lib/ipc.ts";
import { toast, useApp } from "../../lib/store.ts";
import { Group, Line, saveSettings } from "./SettingsView.tsx";

export function PrivacyTab({ s }: { s: Settings }) {
  const [keep, setKeep] = useState<number | null>(null);
  return (
    <>
      <p className="mb-6 max-w-[62ch]">
        Everything stays on this PC in an encrypted file. Daytrace never records keystrokes, screenshots or
        what a page says, and it sends nothing anywhere.
      </p>
      <Group title="What is recorded">
        <Switch
          label="Window titles"
          hint="They tell projects apart. Without them, only program names are kept."
          checked={s.recordTitles}
          onChange={(recordTitles) => void saveSettings({ recordTitles })}
        />
        <Switch
          label="Website names in browsers"
          hint="Only the name, such as figma.com. Never the full address or the page. Private windows are left out."
          checked={s.recordDomains}
          onChange={(recordDomains) => void saveSettings({ recordDomains })}
        />
      </Group>
      <Apps />
      <Excluded />
      <Group title="How long to keep it">
        <Line
          label="Keep recorded activity"
          hint="Time you assigned to projects always stays. Older activity is erased for good."
        >
          <Select
            label="Keep recorded activity"
            hideLabel
            className="w-44"
            value={String(s.retentionDays)}
            onChange={(v) => {
              const days = Number(v);
              const shorter = days > 0 && (s.retentionDays === 0 || days < s.retentionDays);
              if (shorter) setKeep(days);
              else void saveSettings({ retentionDays: days });
            }}
            options={[
              { value: "0", label: "Forever" },
              ...[...new Set([30, 90, 180, 365, 730, s.retentionDays])]
                .filter(Boolean)
                .sort((a, b) => a - b)
                .map((d) => ({
                  value: String(d),
                  label: d % 365 === 0 ? `${d / 365} ${d === 365 ? "year" : "years"}` : `${d} days`,
                })),
            ]}
          />
        </Line>
      </Group>
      <DeleteRange />
      <Confirm
        open={keep !== null}
        title={`Keep only ${keep} days?`}
        text="Recorded activity older than that is erased now, and then every day. This cannot be undone. Time you assigned stays."
        action="Erase older activity"
        onClose={() => setKeep(null)}
        onConfirm={() => keep && void saveSettings({ retentionDays: keep })}
      />
    </>
  );
}

function Apps() {
  const { data: apps = [] } = useQuery({ queryKey: ["apps"], queryFn: ipc.apps });
  const [find, setFind] = useState("");
  const [ask, setAsk] = useState<AppPref | null>(null);
  const q = find.trim().toLowerCase();
  const found = apps.filter((a) => a.name.toLowerCase().includes(q) || a.app.includes(q));
  const shown = q ? found : found.slice(0, 8);
  const exe = q.endsWith(".exe") && !apps.some((a) => a.app === q) ? q : null;
  const save = (a: AppPref) =>
    change(
      () => ipc.setAppPref({ app: a.app, name: a.name, private: a.private, keepActive: a.keepActive }),
      `${a.name} updated`,
      false,
    );
  return (
    <Group
      title="Programs"
      text="A private program is recorded as private time only, without its name or titles. Count as active keeps calls and films from being taken for a break."
    >
      <Field
        label="Find or add a program"
        value={find}
        onChange={setFind}
        placeholder="Name, or a file name such as signal.exe"
      />
      <table className="w-full table-fixed">
        <thead>
          <tr className="text-left text-soft text-xs">
            <th className="pb-1 font-normal">Program</th>
            <th className="w-24 pb-1 font-normal">Private</th>
            <th className="w-28 pb-1 font-normal">Count as active</th>
          </tr>
        </thead>
        <tbody>
          {[
            ...(exe ? [{ app: exe, name: exe, private: false, keepActive: false, ms: 0 }] : []),
            ...shown,
          ].map((a) => (
            <tr key={a.app} className="border-line border-t">
              <td className="truncate py-1.5 pr-3">
                {a.name} <span className="text-soft text-xs">{a.ms ? duration(a.ms) : a.app}</span>
              </td>
              <td>
                <Switch
                  label={`${a.name} is private`}
                  hideLabel
                  checked={a.private}
                  onChange={(on) => (on && a.ms > 0 ? setAsk(a) : void save({ ...a, private: on }))}
                />
              </td>
              <td>
                <Switch
                  label={`${a.name} counts as active`}
                  hideLabel
                  checked={a.keepActive}
                  onChange={(on) => void save({ ...a, keepActive: on })}
                />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {apps.length === 0 && !exe && (
        <p className="text-soft">Programs appear here once they have been used.</p>
      )}
      {q && !exe && found.length === 0 && (
        <p className="text-soft">No program matches. Type its full file name, ending in .exe, to add it.</p>
      )}
      {!q && found.length > shown.length && (
        <p className="text-soft text-xs">{found.length - shown.length} more. Search to find them.</p>
      )}
      <Confirm
        open={ask !== null}
        title={`Make ${ask?.name ?? ""} private?`}
        text="Its name, titles and websites are also erased from everything recorded so far. That part cannot be undone."
        action="Make private"
        onClose={() => setAsk(null)}
        onConfirm={() => ask && void save({ ...ask, private: true })}
      />
    </Group>
  );
}

function Excluded() {
  const { data = [] } = useQuery({ queryKey: ["excluded"], queryFn: ipc.excluded });
  const [text, setText] = useState("");
  return (
    <Group
      title="Hidden words"
      text="When a window title contains one of these, the title is not kept, only the program and the time. Adding one also cleans past titles for good."
    >
      <form
        className="flex items-end gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (text.trim().length > 1)
            void change(() => ipc.addExcluded(text), "Titles with this are now hidden", false).then(
              (ok) => ok && setText(""),
            );
        }}
      >
        <Field
          label="Word or phrase"
          value={text}
          onChange={setText}
          placeholder="payroll"
          className="flex-1"
        />
        <Button type="submit" disabled={text.trim().length < 2}>
          Hide titles
        </Button>
      </form>
      {data.length > 0 && (
        <ul className="flex flex-wrap gap-2">
          {data.map((x) => (
            <li
              key={x.id}
              className="flex items-center gap-0.5 rounded-ctl border border-line bg-raised pl-2.5"
            >
              {x.pattern}
              <IconButton
                label={`Stop hiding ${x.pattern}`}
                onClick={() => void change(() => ipc.removeExcluded(x.id), "Removed", false)}
              >
                <Close />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
    </Group>
  );
}

function DeleteRange() {
  const date = useApp((s) => s.date);
  const [from, setFrom] = useState(date);
  const [to, setTo] = useState(date);
  const [ask, setAsk] = useState(false);
  const midnight = (iso: string, plus: number) => {
    const d = parseDate(iso);
    return new Date(d.getFullYear(), d.getMonth(), d.getDate() + plus).getTime();
  };
  const valid = from !== "" && to !== "" && from <= to;
  return (
    <Group
      title="Delete activity"
      text="Erases what was recorded on these days. Time you assigned to projects stays."
    >
      <div className="flex items-end gap-2">
        <label className="text-soft text-xs">
          From
          <input
            type="date"
            className="field mt-1 text-[13px]"
            value={from}
            max={today()}
            onChange={(e) => setFrom(e.target.value)}
          />
        </label>
        <label className="text-soft text-xs">
          To
          <input
            type="date"
            className="field mt-1 text-[13px]"
            value={to}
            max={today()}
            onChange={(e) => setTo(e.target.value)}
          />
        </label>
        <Button className="text-bad" disabled={!valid} onClick={() => setAsk(true)}>
          Delete activity…
        </Button>
      </div>
      <Confirm
        open={ask}
        title="Delete recorded activity?"
        text={
          valid
            ? `Everything recorded ${from === to ? `on ${longDate(from)}` : `from ${longDate(from)} to ${longDate(to)}`} will be erased. This cannot be undone.`
            : ""
        }
        action="Delete activity"
        onClose={() => setAsk(false)}
        onConfirm={() =>
          void change(() => ipc.deleteActivity(midnight(from, 0), midnight(to, 1))).then(
            (ok) => ok && toast("Activity deleted"),
          )
        }
      />
    </Group>
  );
}
