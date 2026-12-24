// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { duration, rough } from "../../lib/format.ts";
import type { Proof } from "../../lib/ipc.ts";

/** Compares fully reviewed days with what the user would have written down. */
export function Found({ p }: { p: Proof }) {
  const more = p.billableMs - p.guessMs;
  if (p.days === 0) return null;
  const days = p.days === 1 ? "one day" : `${p.days} days`;
  if (more < 60_000) return <>On {days} you compared, your own memory did not miss any client time.</>;
  return (
    <>
      On {days} you compared, it found {duration(more)} more client time than you would have written down
      {p.found.some((m) => m.minor > 0) && <>, about {rough(p.found.filter((m) => m.minor > 0))}</>}.
    </>
  );
}
