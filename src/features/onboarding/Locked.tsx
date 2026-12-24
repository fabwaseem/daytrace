// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useState } from "react";
import { Button, Field } from "../../components/ui/index.tsx";
import { type Boot, ipc } from "../../lib/ipc.ts";
import { complain } from "../../lib/store.ts";
import { TitleBar } from "../shell/TitleBar.tsx";

/** Shown when the data cannot be opened. */
export function Locked({ problem, retry }: { problem: NonNullable<Boot["problem"]>; retry: () => void }) {
  const [key, setKey] = useState("");
  const [wrong, setWrong] = useState<string | null>(null);
  return (
    <div className="flex h-full flex-col">
      <TitleBar bare />
      <main className="m-auto w-full max-w-[520px] px-8">
        <h1 className="font-figure text-[30px] leading-tight">Your data could not be opened</h1>
        <p className="mt-3 text-[14px]">{problem.message}</p>
        {problem.needsKey && (
          <form
            className="mt-6"
            onSubmit={(e) => {
              e.preventDefault();
              void ipc.unlock(key).then(retry, (e) => setWrong(e.message));
            }}
          >
            <Field
              label="Recovery key"
              value={key}
              onChange={(v) => {
                setKey(v);
                setWrong(null);
              }}
              error={wrong}
              autoFocus
            />
            <Button type="submit" look="main" className="mt-3" disabled={!key.trim()}>
              Open my data
            </Button>
          </form>
        )}
        <div className="mt-6 flex gap-2">
          <Button onClick={() => void ipc.openPlace("data").catch(complain)}>Open data folder</Button>
        </div>
        <p className="mt-4 text-soft">Nothing has been deleted, and nothing is being recorded.</p>
      </main>
    </div>
  );
}
