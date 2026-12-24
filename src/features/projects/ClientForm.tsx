// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useState } from "react";
import { Area, Button, Confirm, Field, Switch } from "../../components/ui/index.tsx";
import { change, useClients, useProjects } from "../../lib/data.ts";
import { parseAmount, plainAmount } from "../../lib/format.ts";
import { forget, useKept } from "../../lib/hooks.ts";
import { type ClientInput, ipc } from "../../lib/ipc.ts";
import { useApp } from "../../lib/store.ts";
import { CURRENCIES } from "./currencies.ts";
import { FormBar } from "./FormBar.tsx";

interface Props {
  id: number | null;
  onSaved: (id: number) => void;
  onGone: () => void;
  onReset: () => void;
}

export function ClientForm({ id, onSaved, onGone, onReset }: Props) {
  const { data: clients } = useClients();
  const { data: projects = [] } = useProjects();
  const currency = useApp((s) => s.settings?.currency ?? "EUR");
  const saved = clients?.find((c) => c.id === id);
  const start: ClientInput = saved ?? {
    id: null,
    name: "",
    rateMinor: null,
    currency,
    archived: false,
    details: "",
  };
  const key = `client-${id}-`;
  const [form, setForm] = useKept(`${key}form`, () => start);
  const [rate, setRate] = useKept(`${key}rate`, () =>
    start.rateMinor === null ? "" : plainAmount(start.rateMinor, start.currency),
  );
  const [ask, setAsk] = useState(false);
  if (id !== null && !saved) return null;

  const minor = rate.trim() === "" ? null : parseAmount(rate, form.currency);
  const wrong = rate.trim() !== "" && minor === null;
  const count = projects.filter((p) => p.clientId === id).length;
  const save = async () => {
    let next = 0;
    const ok = await change(
      async () => {
        next = await ipc.saveClient({ ...form, rateMinor: minor });
      },
      id ? "Client saved" : "Client added",
    );
    if (ok) {
      forget(key);
      onSaved(next);
    }
  };
  const dirty =
    !!saved &&
    (wrong ||
      minor !== saved.rateMinor ||
      form.name !== saved.name ||
      form.currency !== saved.currency ||
      form.archived !== saved.archived ||
      form.details !== saved.details);
  const leave = (then: () => void) => {
    forget(key);
    then();
  };
  return (
    <form
      className="flex max-w-[560px] flex-col gap-4 px-6 pt-6"
      onSubmit={(e) => {
        e.preventDefault();
        if (form.name.trim() && !wrong) void save();
      }}
    >
      <h2 className="font-figure text-[22px] leading-tight">{saved?.name ?? "New client"}</h2>
      <Field
        label="Name"
        value={form.name}
        onChange={(name) => setForm({ ...form, name })}
        autoFocus={id === null}
      />
      <div className="grid grid-cols-2 gap-3">
        <Field
          label="Hourly rate"
          value={rate}
          onChange={setRate}
          placeholder="None"
          error={wrong ? "Use a number such as 95 or 95.50." : null}
        />
        <Field
          label="Currency"
          value={form.currency}
          onChange={(c) => setForm({ ...form, currency: c.toUpperCase() })}
          list={CURRENCIES}
        />
      </div>
      <Area
        label="Address and other details for timesheets"
        rows={3}
        value={form.details}
        onChange={(details) => setForm({ ...form, details })}
      />
      <p className="text-soft text-xs">
        Projects of this client use this rate unless they have their own. Time already assigned keeps the rate
        it had.
      </p>
      {id !== null && (
        <Switch
          label="Archived"
          hint="Hidden from lists. Its time and reports stay."
          checked={form.archived}
          onChange={(archived) => setForm({ ...form, archived })}
        />
      )}
      <FormBar dirty={dirty} onDiscard={() => leave(onReset)}>
        <Button type="submit" look="main" disabled={!form.name.trim() || wrong || (id !== null && !dirty)}>
          {id ? "Save client" : "Add client"}
        </Button>
        {id === null ? (
          <Button onClick={() => leave(onGone)}>Cancel</Button>
        ) : (
          <Button look="ghost" className="ml-auto text-bad" onClick={() => setAsk(true)}>
            Delete client…
          </Button>
        )}
      </FormBar>
      <Confirm
        open={ask}
        title={`Delete ${saved?.name ?? "client"}?`}
        text={
          count
            ? `Its ${count === 1 ? "project stays" : `${count} projects stay`}, without a client. You can undo this.`
            : "You can undo this."
        }
        action="Delete client"
        onClose={() => setAsk(false)}
        onConfirm={() => {
          if (id !== null)
            void change(() => ipc.deleteClient(id), "Client deleted").then((ok) => ok && onGone());
        }}
      />
    </form>
  );
}
