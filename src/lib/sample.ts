// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { refresh } from "./data.ts";
import { today } from "./format.ts";
import { forget } from "./hooks.ts";
import { ipc } from "./ipc.ts";
import { complain, set } from "./store.ts";

export async function openSample(): Promise<void> {
  try {
    await ipc.openSample();
    forget();
    set({ sample: true, view: "day", date: today() });
    await refresh();
  } catch (e) {
    complain(e);
  }
}

export async function closeSample(): Promise<void> {
  try {
    await ipc.closeSample();
    forget();
    set({ sample: false, view: "day", date: today() });
    await refresh();
  } catch (e) {
    complain(e);
  }
}
