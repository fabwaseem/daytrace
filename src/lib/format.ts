// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

const MIN = 60_000;

/** `5_400_000` becomes `1:30`. */
export function hm(ms: number): string {
  const m = Math.round(ms / MIN);
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}`;
}

/** For sentences: `1 h 30 min`. */
export function duration(ms: number): string {
  const m = Math.round(ms / MIN);
  const h = Math.floor(m / 60);
  if (h === 0) return `${m} min`;
  return m % 60 === 0 ? `${h} h` : `${h} h ${m % 60} min`;
}

/** Follows the clock style of the system: `09:05` or `9:05 AM`. */
export const twelve =
  new Intl.DateTimeFormat(undefined, { hour: "numeric" }).resolvedOptions().hour12 ?? false;
const clockFormat = new Intl.DateTimeFormat(undefined, {
  hour: twelve ? "numeric" : "2-digit",
  minute: "2-digit",
});
const hourFormat = new Intl.DateTimeFormat(undefined, { hour: "numeric" });
export const clock = (ms: number): string => clockFormat.format(ms);
/** From and to. With a 12-hour clock, AM or PM is not said twice. */
export function span(start: number, end: number): string {
  const [a, b] = [clock(start), clock(end)];
  const half = twelve && a.slice(-2) === b.slice(-2) && end - start < 43_200_000;
  return `${half ? a.slice(0, -2).trimEnd() : a} – ${b}`;
}
/** A full hour on the axis: `09:00` or `9 AM`. */
export const hourLabel = (ms: number): string => (twelve ? hourFormat.format(ms) : clock(ms));

const pad = (n: number) => String(n).padStart(2, "0");
export const isoDate = (d: Date): string => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
/** Noon avoids every daylight saving edge. */
export function parseDate(iso: string): Date {
  const [y = 1970, m = 1, d = 1] = iso.split("-").map(Number);
  return new Date(y, m - 1, d, 12);
}
export function addDays(iso: string, n: number): string {
  const d = parseDate(iso);
  d.setDate(d.getDate() + n);
  return isoDate(d);
}
export const today = (): string => isoDate(new Date());

/** `weekStart` is 1 for Monday to 7 for Sunday. */
export function startOfWeek(iso: string, weekStart: number): string {
  const day = parseDate(iso).getDay() || 7;
  return addDays(iso, -((day - weekStart + 7) % 7));
}

export const longDate = (iso: string): string =>
  parseDate(iso).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });
export const shortDate = (iso: string): string =>
  parseDate(iso).toLocaleDateString("en-GB", { weekday: "short", day: "numeric", month: "short" });

export function decimals(currency: string): number {
  if (["JPY", "KRW", "ISK", "CLP", "VND", "XAF", "XOF", "UGX", "PYG"].includes(currency)) return 0;
  if (["KWD", "BHD", "OMR", "JOD", "TND"].includes(currency)) return 3;
  return 2;
}

export function money(minor: number, currency: string): string {
  const d = decimals(currency);
  const value = minor / 10 ** d;
  try {
    return new Intl.NumberFormat("en-GB", {
      style: "currency",
      currency,
      minimumFractionDigits: d,
      maximumFractionDigits: d,
    }).format(value);
  } catch {
    return `${value.toFixed(d)} ${currency}`;
  }
}

export const sum = (list: { minor: number; currency: string }[]): string =>
  list.map((m) => money(m.minor, m.currency)).join(" + ");

/** For sentences that say "about": no cents. */
export const rough = (list: { minor: number; currency: string }[]): string =>
  list
    .map((m) =>
      new Intl.NumberFormat("en-GB", {
        style: "currency",
        currency: m.currency,
        maximumFractionDigits: 0,
      }).format(m.minor / 10 ** decimals(m.currency)),
    )
    .join(" + ");

/** Reads what people type for an amount: `95`, `95.5` or `95,50`. */
export function parseAmount(text: string, currency: string): number | null {
  const t = text.trim().replace(/\s/g, "").replace(",", ".");
  if (!/^\d{1,9}(\.\d{0,3})?$/.test(t)) return null;
  return Math.round(Number(t) * 10 ** decimals(currency));
}
export function plainAmount(minor: number, currency: string): string {
  const d = decimals(currency);
  const text = (minor / 10 ** d).toFixed(d);
  return text.replace(/\.0+$/, "");
}

/** Reads a number of hours such as `6`, `6.5`, `6,5` or `6:30`. Milliseconds. */
export function parseHours(text: string): number | null {
  const t = text.trim().replace(",", ".");
  const m = /^(\d{1,2}):([0-5]\d)$/.exec(t);
  const h = m ? Number(m[1]) + Number(m[2]) / 60 : /^\d{1,2}(\.\d{1,2})?$/.test(t) ? Number(t) : null;
  return h === null || h > 24 ? null : Math.round(h * 60) * MIN;
}

/** Reads a time of day such as `9:05`, `905`, `17` or `5:30 pm`. Minutes after midnight. */
export function parseTime(text: string): number | null {
  const m = /^(\d{1,2})[:.h]?(\d{2})?\s*(?:([ap])\.?m?\.?)?$/i.exec(text.trim());
  if (!m) return null;
  let h = Number(m[1]);
  const min = Number(m[2] ?? 0);
  if (m[3]) {
    if (h < 1 || h > 12) return null;
    h = (h % 12) + (m[3].toLowerCase() === "p" ? 12 : 0);
  }
  return h < 24 && min < 60 ? h * 60 + min : null;
}
export const timeText = (minutes: number): string => `${pad(Math.floor(minutes / 60))}:${pad(minutes % 60)}`;
