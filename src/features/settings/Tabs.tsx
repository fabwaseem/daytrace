// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Trash } from "../../components/ui/icons.tsx";
import { Button, Confirm, IconButton, Switch } from "../../components/ui/index.tsx";
import { change, client } from "../../lib/data.ts";
import { ipc } from "../../lib/ipc.ts";
import { closeSample, openSample } from "../../lib/sample.ts";
import { complain, set, toast, useApp } from "../../lib/store.ts";
import { Group, Line } from "./SettingsView.tsx";

export function AutoStart() {
  const { data } = useQuery({ queryKey: ["autostart"], queryFn: ipc.autostart });
  return (
    <Switch
      label="Start with Windows"
      hint="Daytrace opens quietly in the tray, so no day is missed."
      checked={data ?? false}
      onChange={(on) =>
        void ipc.setAutostart(on).then(() => client.invalidateQueries({ queryKey: ["autostart"] }), complain)
      }
    />
  );
}

export function CalendarTab() {
  const { data = [] } = useQuery({ queryKey: ["calendars"], queryFn: ipc.calendars });
  const [busy, setBusy] = useState(false);
  const add = async () => {
    setBusy(true);
    await change(async () => {
      const r = await ipc.importCalendar();
      if (!r) return;
      const left = [r.allDay && `${r.allDay} all-day`, r.skipped && `${r.skipped} unreadable`].filter(
        Boolean,
      );
      toast(
        `${r.events} events imported from ${r.name}${left.length ? `. Left out: ${left.join(", ")}` : ""}`,
      );
    });
    setBusy(false);
  };
  return (
    <Group
      title="Calendar"
      text="Import an .ics file from Outlook, Google Calendar or another program. Meetings then appear above your day, and the review asks about those you attended away from the PC. Nothing is sent to your calendar."
    >
      {data.map((c) => (
        <div key={c.id} className="flex items-center gap-3 border-line border-b pb-3">
          <div className="min-w-0 flex-1">
            <div className="truncate">{c.name}</div>
            <div className="text-soft text-xs">
              {c.events} events, imported{" "}
              {new Date(c.importedAt).toLocaleDateString("en-GB", { day: "numeric", month: "long" })}
            </div>
          </div>
          <IconButton
            label={`Remove ${c.name}`}
            onClick={() => void change(() => ipc.deleteCalendar(c.id), "Calendar removed", false)}
          >
            <Trash />
          </IconButton>
        </div>
      ))}
      <div>
        <Button look={data.length ? "plain" : "main"} disabled={busy} onClick={() => void add()}>
          Import a calendar file…
        </Button>
      </div>
      <p className="text-soft text-xs">
        To update a calendar, import its file again. It replaces the old one of the same name.
      </p>
    </Group>
  );
}

export function DataTab() {
  const folder = useApp((s) => s.dataFolder);
  const sample = useApp((s) => s.sample);
  const [key, setKey] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const exportAll = async () => {
    setBusy(true);
    try {
      const path = await ipc.exportAll();
      if (path) toast(`Saved ${path}`, { file: true });
    } catch (e) {
      complain(e);
    }
    setBusy(false);
  };
  const move = async () => {
    setBusy(true);
    try {
      const path = await ipc.moveData();
      if (path) {
        set({ dataFolder: path });
        toast(`Data moved to ${path}`);
      }
    } catch (e) {
      complain(e);
    }
    setBusy(false);
  };
  return (
    <>
      <Group
        title="Where it lives"
        text="One encrypted database file. Its key is kept in Windows Credential Manager."
      >
        <p className="selectable break-all rounded-ctl border border-line bg-paper px-3 py-2">{folder}</p>
        <div className="flex gap-2">
          <Button onClick={() => void ipc.openPlace("data").catch(complain)}>Open folder</Button>
          <Button disabled={busy} onClick={() => void move()}>
            Move to another folder…
          </Button>
        </div>
      </Group>
      <Group
        title="Recovery key"
        text="You need it to open your data on another PC, or if Windows loses its saved credentials. Anyone with this key and the file can read your data, so keep it somewhere safe."
      >
        {key ? (
          <>
            <p className="selectable tnum break-words rounded-ctl border border-line bg-paper px-3 py-2 leading-6">
              {key}
            </p>
            <div className="flex gap-2">
              <Button
                onClick={() =>
                  void navigator.clipboard.writeText(key).then(
                    () => toast("Recovery key copied"),
                    () => toast("Copying was refused. Select the key and press Ctrl C.", { tone: "bad" }),
                  )
                }
              >
                Copy
              </Button>
              <Button onClick={() => setKey(null)}>Hide</Button>
            </div>
          </>
        ) : (
          <div>
            <Button onClick={() => void ipc.recoveryKey().then(setKey, complain)}>Show recovery key</Button>
          </div>
        )}
      </Group>
      <Group title="Export everything" text="All your data in one readable JSON file, not encrypted.">
        <div>
          <Button disabled={busy} onClick={() => void exportAll()}>
            Export all data…
          </Button>
        </div>
      </Group>
      <Group
        title="Sample data"
        text="Ten invented days to look around in. Your own data stays separate and untouched."
      >
        <div>
          {sample ? (
            <Button onClick={() => void closeSample()}>Close sample</Button>
          ) : (
            <Button onClick={() => void openSample()}>Look at sample data</Button>
          )}
        </div>
      </Group>
    </>
  );
}

export function AboutTab() {
  const version = useApp((s) => s.version);
  const updates = useApp((s) => s.updates);
  const [found, setFound] = useState<string | null>(null);
  const [ask, setAsk] = useState(false);
  const check = () =>
    ipc.checkUpdate().then((v) => {
      setFound(v);
      if (v) setAsk(true);
      else toast("This is the newest version");
    }, complain);
  return (
    <>
      <Group title="About">
        <Line label={`Daytrace ${version}`}>
          {updates && <Button onClick={() => void check()}>Check for updates</Button>}
        </Line>
        {!updates && <p className="text-soft">Automatic updates are not set up in this build.</p>}
        <p className="text-soft">
          Made by Waseem Anjum,{" "}
          <button
            type="button"
            className="text-tide underline underline-offset-2"
            onClick={() => void ipc.openPlace("author").catch(complain)}
          >
            fabwaseem.com
          </button>
          . Copyright © 2026 Waseem Anjum.
        </p>
        <p className="text-soft">
          Free software under the GNU Affero General Public License, version 3, with no warranty. You may
          share and change it under that licence. The{" "}
          <button
            type="button"
            className="text-tide underline underline-offset-2"
            onClick={() => void ipc.openPlace("source").catch(complain)}
          >
            source code
          </button>{" "}
          is on GitHub.
        </p>
        <p className="text-soft">
          Set in Instrument Sans and Spectral, both under the SIL Open Font License. Other people's work in
          Daytrace is listed in the{" "}
          <button
            type="button"
            className="text-tide underline underline-offset-2"
            onClick={() => void ipc.openPlace("notices").catch(complain)}
          >
            third-party notices
          </button>
          .
        </p>
      </Group>
      <Confirm
        open={ask}
        title={`Install ${found ?? "the update"}?`}
        text="Daytrace saves your day, installs the update and starts again."
        action="Install and restart"
        onClose={() => setAsk(false)}
        onConfirm={() => void ipc.installUpdate().catch(complain)}
      />
    </>
  );
}
