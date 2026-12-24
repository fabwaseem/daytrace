// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useState } from "react";
import { Button, Field, Switch } from "../../components/ui/index.tsx";
import { ipc } from "../../lib/ipc.ts";
import { openSample } from "../../lib/sample.ts";
import { complain, set, useApp } from "../../lib/store.ts";
import { CURRENCIES } from "../projects/currencies.ts";
import { saveSettings } from "../settings/SettingsView.tsx";
import { TitleBar } from "../shell/TitleBar.tsx";

/** One screen, sensible answers already given. */
export function Welcome() {
  const settings = useApp((s) => s.settings);
  const [titles, setTitles] = useState(true);
  const [sites, setSites] = useState(false);
  const [auto, setAuto] = useState(true);
  const [remind, setRemind] = useState(true);
  const [currency, setCurrency] = useState(settings?.currency ?? "EUR");
  const [busy, setBusy] = useState(false);
  const wrong = !/^[A-Za-z]{3}$/.test(currency.trim());

  const start = async (sample: boolean) => {
    setBusy(true);
    const ok = await saveSettings({
      onboarded: true,
      recordTitles: titles,
      recordDomains: sites,
      reviewAt: remind ? 17 * 60 + 30 : null,
      currency: currency.trim().toUpperCase(),
    });
    if (ok) {
      if (auto) await ipc.setAutostart(true).catch(complain);
      set({ view: "day", status: await ipc.status().catch(() => null) });
      if (sample) await openSample();
    }
    setBusy(false);
  };
  return (
    <div className="flex h-full flex-col">
      <TitleBar bare />
      <main className="flex min-h-0 flex-1">
        <Tide />
        <div className="flex min-w-0 flex-1 overflow-y-auto bg-sheet">
          <div className="m-auto w-full max-w-[500px] px-8 py-8">
            <h1 className="font-figure text-[34px] leading-[1.15]">Your day, written down for you</h1>
            <p className="mt-3 text-[14px] text-soft">
              Daytrace notes which program is in front and for how long. In the evening you say what it was
              for. No timers to start.
            </p>
            <p className="mt-3 text-[14px] text-soft">
              It all stays on this PC, encrypted. No keystrokes, no screenshots, no account.
            </p>
            <div className="mt-7 flex flex-col gap-4 border-line border-t pt-5">
              <Switch
                label="Record window titles"
                hint="Needed to tell projects apart. Titles can contain names of files, mails and chats."
                checked={titles}
                onChange={setTitles}
              />
              <Switch
                label="Record website names"
                hint="Only the name, such as figma.com. Private browser windows are left out."
                checked={sites}
                onChange={setSites}
              />
              <Switch
                label="Start with Windows"
                hint="Runs quietly in the tray, so no day is missed."
                checked={auto}
                onChange={setAuto}
              />
              <Switch
                label="Remind me at 17:30"
                hint="Only on days with time left to assign."
                checked={remind}
                onChange={setRemind}
              />
              <Field
                label="Currency for your rates"
                value={currency}
                onChange={setCurrency}
                list={CURRENCIES}
                error={wrong ? "Use a three-letter code, such as EUR or USD." : null}
                className="w-48"
              />
            </div>
            <div className="mt-7 flex gap-2">
              <Button look="main" className="h-8!" disabled={busy || wrong} onClick={() => void start(false)}>
                Start recording
              </Button>
              <Button className="h-8!" disabled={busy || wrong} onClick={() => void start(true)}>
                Start, and look at sample data
              </Button>
            </div>
            <p className="mt-4 text-soft text-xs">
              Nothing is recorded until you press start. You can change all of this in Settings.
            </p>
          </div>
        </div>
      </main>
    </div>
  );
}

/** The day strip, stood on its end. */
function Tide() {
  return (
    <svg
      viewBox="0 0 300 700"
      preserveAspectRatio="xMidYMid slice"
      className="h-full w-[34%] flex-none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="welcome-sky" x2="0" y2="1">
          <stop offset="0" stopColor="#1d3550" />
          <stop offset=".22" stopColor="#6d86a0" />
          <stop offset=".36" stopColor="#f0cfa6" />
          <stop offset=".55" stopColor="#cfe3ea" />
          <stop offset=".78" stopColor="#e3b48f" />
          <stop offset="1" stopColor="#2b3c5a" />
        </linearGradient>
        <clipPath id="welcome-water">
          <path d="M0 0H28C30 90 34 150 60 185S190 235 205 285 120 335 96 372 168 420 222 468 210 560 120 590 34 640 30 700H0Z" />
        </clipPath>
      </defs>
      <rect width="300" height="700" fill="url(#welcome-sky)" />
      <g clipPath="url(#welcome-water)">
        <rect width="300" height="700" fill="#0e657b" />
        <rect y="285" width="300" height="72" fill="#b17a0d" />
        <rect y="430" width="300" height="110" fill="#8353b6" />
      </g>
      <path d="M0 540H300" stroke="#fff" strokeWidth="1.5" />
      <circle cx="270" cy="540" r="7" fill="#f0b061" />
    </svg>
  );
}
