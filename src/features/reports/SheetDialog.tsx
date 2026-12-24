// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useState } from "react";
import { Area, Button, Dialog, Field, Switch } from "../../components/ui/index.tsx";
import { change } from "../../lib/data.ts";
import { duration } from "../../lib/format.ts";
import { type Client, ipc, type Report, type SheetOptions } from "../../lib/ipc.ts";
import { useApp } from "../../lib/store.ts";
import { saveSettings } from "../settings/SettingsView.tsx";

const KEY = "daytrace-sheet";
type Shown = Pick<SheetOptions, "rates" | "notes" | "days">;
function remembered(): Shown {
  const all = { rates: true, notes: true, days: true };
  try {
    return { ...all, ...JSON.parse(localStorage.getItem(KEY) ?? "{}") };
  } catch {
    return all;
  }
}

/** Everything the client will see on the PDF, asked once and remembered. */
export function SheetDialog(props: {
  open: boolean;
  report: Pick<Report, "totalMs" | "lines"> | undefined;
  client: Client | null;
  /** Said in place of the address when the sheet has no single client. */
  nobody?: string;
  onClose: () => void;
  onSave: (o: SheetOptions) => Promise<boolean>;
}) {
  return (
    <Dialog
      open={props.open}
      onClose={props.onClose}
      width={560}
      title={props.client ? `Timesheet for ${props.client.name}` : "Timesheet"}
      description={
        props.report &&
        `${duration(props.report.totalMs)} on ${new Set(props.report.lines.map((l) => l.date)).size} days`
      }
    >
      <Form {...props} />
    </Dialog>
  );
}

function Form({ client, nobody, onClose, onSave }: Parameters<typeof SheetDialog>[0]) {
  const settings = useApp((s) => s.settings);
  const [name, setName] = useState(settings?.businessName ?? "");
  const [details, setDetails] = useState(settings?.businessDetails ?? "");
  const [address, setAddress] = useState(client?.details ?? "");
  const [reference, setReference] = useState("");
  const [message, setMessage] = useState("");
  const [shown, setShown] = useState(remembered);
  const [busy, setBusy] = useState(false);
  const show = (s: Partial<Shown>) => setShown({ ...shown, ...s });

  const save = async () => {
    setBusy(true);
    localStorage.setItem(KEY, JSON.stringify(shown));
    let ok = true;
    if (name.trim() !== settings?.businessName || details.trim() !== settings?.businessDetails)
      ok = await saveSettings({ businessName: name.trim(), businessDetails: details.trim() });
    if (ok && client && address.trim() !== client.details)
      ok = await change(() => ipc.saveClient({ ...client, details: address.trim() }));
    if (ok && (await onSave({ reference: reference.trim(), message: message.trim(), ...shown }))) onClose();
    setBusy(false);
  };
  return (
    <form
      className="flex min-h-0 flex-1 flex-col"
      onSubmit={(e) => {
        e.preventDefault();
        if (!busy) void save();
      }}
    >
      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5 pt-4 pb-1">
        <div className="grid grid-cols-2 gap-4">
          <div className="flex flex-col gap-3">
            <Field
              label="From"
              value={name}
              onChange={setName}
              placeholder="Your name or business"
              autoFocus
            />
            <Area label="Your address and tax number" value={details} onChange={setDetails} rows={3} />
          </div>
          <div className="flex flex-col gap-3">
            <Field
              label="Reference"
              value={reference}
              onChange={setReference}
              placeholder="Order or invoice number"
            />
            {client ? (
              <Area label={`Address of ${client.name}`} value={address} onChange={setAddress} rows={3} />
            ) : (
              <p className="pt-5 text-soft text-xs">
                {nobody ??
                  "This covers more than one client. Choose a client above the report to put their name and address on the sheet."}
              </p>
            )}
          </div>
        </div>
        <Area
          label="Message"
          value={message}
          onChange={setMessage}
          rows={2}
          placeholder="A line for your client, if you like"
        />
        <div className="flex flex-col gap-3 border-line border-t pt-4">
          <Switch label="Rates and amounts" checked={shown.rates} onChange={(rates) => show({ rates })} />
          <Switch
            label="Every day, not only the totals"
            checked={shown.days}
            onChange={(days) => show({ days })}
          />
          <Switch
            label="Descriptions"
            hint={shown.days ? "Read them once before you send this." : "Only shown with every day."}
            checked={shown.notes && shown.days}
            disabled={!shown.days}
            onChange={(notes) => show({ notes })}
          />
        </div>
      </div>
      <div className="flex justify-end gap-2 px-5 py-4">
        <Button onClick={onClose}>Cancel</Button>
        <Button type="submit" look="main" disabled={busy}>
          {busy ? "Saving…" : "Save PDF…"}
        </Button>
      </div>
    </form>
  );
}
