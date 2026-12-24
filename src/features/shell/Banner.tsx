// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Button } from "../../components/ui/index.tsx";
import { closeSample } from "../../lib/sample.ts";
import { openSettings, useApp } from "../../lib/store.ts";

/** One line under the title bar for things that change what the user sees. */
export function Banner() {
  const sample = useApp((s) => s.sample);
  const problem = useApp((s) => s.status?.problem);

  if (problem) {
    return (
      <Line bad text={`Recording is not being saved. ${problem}`}>
        <Button className="h-6!" onClick={() => openSettings("data")}>
          Open data settings
        </Button>
      </Line>
    );
  }
  if (sample) {
    return (
      <Line text="Sample data. Every name here is invented, and your own recording continues separately.">
        <Button className="h-6!" onClick={() => void closeSample()}>
          Close sample
        </Button>
      </Line>
    );
  }
  return null;
}

function Line({ text, bad, children }: { text: string; bad?: boolean; children: React.ReactNode }) {
  return (
    <div
      role={bad ? "alert" : undefined}
      className={`flex min-h-9 flex-none items-center gap-3 border-line border-b px-4 py-1 ${bad ? "bg-bad-bg text-bad" : "bg-lamp-bg"}`}
    >
      <span className="flex-1">{text}</span>
      {children}
    </div>
  );
}
