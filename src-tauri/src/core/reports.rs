// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Turns assigned time into billable lines. All arithmetic is on integers:
//! milliseconds for time and minor units (cents) for money.

use jiff::{civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::day;

const MIN: i64 = 60_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoundMode {
    #[default]
    None,
    Up,
    Nearest,
    Down,
}

/// What gets rounded: every entry by itself, or the day's total per project and
/// task (fairer to the client, and the default).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoundScope {
    Entry,
    #[default]
    Day,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rounding {
    pub mode: RoundMode,
    pub minutes: i64,
    pub scope: RoundScope,
}

impl Rounding {
    pub fn apply(&self, ms: i64) -> i64 {
        let step = self.minutes * MIN;
        if step <= 0 || ms <= 0 {
            return ms;
        }
        match self.mode {
            RoundMode::None => ms,
            // A few stray seconds must not cost the client a whole step.
            RoundMode::Up => ((ms - MIN / 2).max(1) + step - 1) / step * step,
            RoundMode::Nearest => (ms + step / 2) / step * step,
            RoundMode::Down => ms / step * step,
        }
    }
}

/// Half-up rounding to the nearest minor unit.
pub fn amount_minor(ms: i64, rate_minor: i64) -> i64 {
    let hour = i128::from(60 * MIN);
    let exact = i128::from(ms) * i128::from(rate_minor);
    i64::try_from((exact + hour / 2).div_euclid(hour)).unwrap_or(i64::MAX)
}

#[derive(Debug, Clone)]
pub struct EntryRow {
    pub start: i64,
    pub end: i64,
    pub project_id: i64,
    pub project: String,
    pub color: String,
    pub client_id: Option<i64>,
    pub client: String,
    pub task_id: Option<i64>,
    pub task: String,
    pub note: String,
    pub billable: bool,
    pub rate_minor: i64,
    pub currency: String,
    pub rounding: Rounding,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub date: String,
    pub project_id: i64,
    pub project: String,
    pub color: String,
    pub client_id: Option<i64>,
    pub client: String,
    pub task_id: Option<i64>,
    pub task: String,
    pub notes: String,
    pub billable: bool,
    /// Measured time before rounding.
    pub exact_ms: i64,
    pub ms: i64,
    pub rate_minor: i64,
    pub amount_minor: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    pub currency: String,
    pub minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub from: String,
    pub to: String,
    pub lines: Vec<Line>,
    pub total_ms: i64,
    pub billable_ms: i64,
    pub exact_ms: i64,
    /// One total per currency. Currencies are never added together.
    pub amounts: Vec<Money>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    date: Date,
    client: String,
    project: String,
    project_id: i64,
    task: String,
    task_id: Option<i64>,
    not_billable: bool,
    currency: String,
    rate: i64,
}

struct Acc {
    exact: i64,
    entry_rounded: i64,
    rounding: Rounding,
    color: String,
    client_id: Option<i64>,
    notes: Vec<String>,
}

/// Builds the report for the inclusive date range `[from, to]`.
pub fn build(entries: &[EntryRow], from: Date, to: Date, tz: &TimeZone) -> Report {
    let mut acc: BTreeMap<Key, Acc> = BTreeMap::new();
    for e in entries {
        // Rounding belongs to the whole entry. When it crosses midnight the
        // difference goes to its first day, so it is charged once.
        let mut extra = match e.rounding.scope {
            RoundScope::Entry => e.rounding.apply(e.end - e.start) - (e.end - e.start),
            RoundScope::Day => 0,
        };
        for (date, s, t) in day::split(e.start, e.end, tz) {
            let ms = t - s;
            let carried = (ms + extra).max(0);
            extra = ms + extra - carried;
            if date < from || date > to {
                continue;
            }
            let a = acc
                .entry(Key {
                    date,
                    client: e.client.clone(),
                    project: e.project.clone(),
                    project_id: e.project_id,
                    task: e.task.clone(),
                    task_id: e.task_id,
                    not_billable: !e.billable,
                    currency: e.currency.clone(),
                    rate: e.rate_minor,
                })
                .or_insert(Acc {
                    exact: 0,
                    entry_rounded: 0,
                    rounding: e.rounding,
                    color: e.color.clone(),
                    client_id: e.client_id,
                    notes: Vec::new(),
                });
            a.exact += ms;
            a.entry_rounded += carried;
            let note = e.note.trim();
            if !note.is_empty() && !a.notes.iter().any(|n| n == note) {
                a.notes.push(note.to_string());
            }
        }
    }

    let mut report = Report {
        from: from.to_string(),
        to: to.to_string(),
        lines: Vec::with_capacity(acc.len()),
        total_ms: 0,
        billable_ms: 0,
        exact_ms: 0,
        amounts: Vec::new(),
    };
    let mut money: BTreeMap<String, i64> = BTreeMap::new();
    for (k, a) in acc {
        let ms = match a.rounding.scope {
            RoundScope::Entry => a.entry_rounded,
            RoundScope::Day => a.rounding.apply(a.exact),
        };
        let amount = if k.not_billable {
            0
        } else {
            amount_minor(ms, k.rate)
        };
        report.total_ms += ms;
        report.exact_ms += a.exact;
        if !k.not_billable {
            report.billable_ms += ms;
            if k.rate > 0 {
                *money.entry(k.currency.clone()).or_default() += amount;
            }
        }
        report.lines.push(Line {
            date: k.date.to_string(),
            project_id: k.project_id,
            project: k.project,
            color: a.color,
            client_id: a.client_id,
            client: k.client,
            task_id: k.task_id,
            task: k.task,
            notes: a.notes.join("; "),
            billable: !k.not_billable,
            exact_ms: a.exact,
            ms,
            rate_minor: k.rate,
            amount_minor: amount,
            currency: k.currency,
        });
    }
    report.amounts = money
        .into_iter()
        .map(|(currency, minor)| Money { currency, minor })
        .collect();
    report
}

/// Decimal places of a currency, for writing amounts.
pub fn decimals(currency: &str) -> u32 {
    match currency {
        "JPY" | "KRW" | "ISK" | "CLP" | "VND" | "XAF" | "XOF" | "UGX" | "PYG" => 0,
        "KWD" | "BHD" | "OMR" | "JOD" | "TND" => 3,
        _ => 2,
    }
}

/// `12345` in EUR becomes `123.45`.
pub fn format_minor(minor: i64, currency: &str) -> String {
    let d = decimals(currency);
    if d == 0 {
        return minor.to_string();
    }
    let unit = 10_i64.pow(d);
    let sign = if minor < 0 { "-" } else { "" };
    let m = minor.unsigned_abs();
    let unit = unit.unsigned_abs();
    format!("{sign}{}.{:0w$}", m / unit, m % unit, w = d as usize)
}

/// `5_400_000` becomes `1:30`.
pub fn format_hm(ms: i64) -> String {
    let min = (ms + MIN / 2) / MIN;
    format!("{}:{:02}", min / 60, min % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const HOUR: i64 = 60 * MIN;

    fn round(mode: RoundMode, minutes: i64, scope: RoundScope) -> Rounding {
        Rounding {
            mode,
            minutes,
            scope,
        }
    }

    fn entry(start: i64, end: i64, rounding: Rounding) -> EntryRow {
        EntryRow {
            start,
            end,
            project_id: 1,
            project: "Harbour".into(),
            color: "azurite".into(),
            client_id: None,
            client: String::new(),
            task_id: None,
            task: String::new(),
            note: String::new(),
            billable: true,
            rate_minor: 9_000,
            currency: "EUR".into(),
            rounding,
        }
    }

    fn at(d: Date, h: i64) -> i64 {
        day::bounds(d, &TimeZone::UTC).0 + h * HOUR
    }

    #[test]
    fn rounding_modes() {
        let r = |m| round(m, 15, RoundScope::Day);
        assert_eq!(r(RoundMode::Up).apply(16 * MIN), 30 * MIN);
        assert_eq!(r(RoundMode::Up).apply(15 * MIN), 15 * MIN);
        assert_eq!(r(RoundMode::Up).apply(15 * MIN + 20_000), 15 * MIN);
        assert_eq!(r(RoundMode::Up).apply(5_000), 15 * MIN);
        assert_eq!(r(RoundMode::Nearest).apply(22 * MIN), 15 * MIN);
        assert_eq!(r(RoundMode::Nearest).apply(23 * MIN), 30 * MIN);
        assert_eq!(r(RoundMode::Down).apply(29 * MIN), 15 * MIN);
        assert_eq!(r(RoundMode::None).apply(29 * MIN), 29 * MIN);
        assert_eq!(r(RoundMode::Up).apply(0), 0);
    }

    #[test]
    fn money_rounds_half_up_without_floats() {
        assert_eq!(amount_minor(HOUR, 9_000), 9_000);
        assert_eq!(amount_minor(10 * MIN, 10_000), 1_667);
        assert_eq!(amount_minor(MIN, 30), 1);
        assert_eq!(format_minor(-1_205, "EUR"), "-12.05");
        assert_eq!(format_minor(1_205, "JPY"), "1205");
    }

    #[test]
    fn day_scope_rounds_once_and_entry_scope_rounds_each() {
        let d = date(2026, 5, 4);
        let two = |r| [entry(at(d, 9), at(d, 9) + 10 * MIN, r), entry(at(d, 14), at(d, 14) + 10 * MIN, r)];
        let rep = |r| build(&two(r), d, d, &TimeZone::UTC).total_ms;
        assert_eq!(rep(round(RoundMode::Up, 15, RoundScope::Day)), 30 * MIN);
        assert_eq!(rep(round(RoundMode::Up, 30, RoundScope::Day)), 30 * MIN);
        assert_eq!(rep(round(RoundMode::Up, 30, RoundScope::Entry)), 60 * MIN);
    }

    #[test]
    fn an_entry_across_midnight_is_rounded_once_and_split_by_day() {
        let d = date(2026, 5, 4);
        let next = date(2026, 5, 5);
        let e = [entry(
            at(d, 23),
            at(next, 1) + 5 * MIN,
            round(RoundMode::Up, 30, RoundScope::Entry),
        )];
        let both = build(&e, d, next, &TimeZone::UTC);
        let first = build(&e, d, d, &TimeZone::UTC);
        let second = build(&e, next, next, &TimeZone::UTC);
        assert_eq!(both.total_ms, 150 * MIN);
        assert_eq!(first.total_ms + second.total_ms, both.total_ms);
        assert_eq!(both.exact_ms, 125 * MIN);
    }

    #[test]
    fn rounding_down_never_goes_negative_across_midnight() {
        let d = date(2026, 5, 4);
        let next = date(2026, 5, 5);
        let e = [entry(
            at(next, 0) - 2 * MIN,
            at(next, 0) + 20 * MIN,
            round(RoundMode::Down, 15, RoundScope::Entry),
        )];
        let r = build(&e, d, next, &TimeZone::UTC);
        assert_eq!(r.total_ms, 15 * MIN);
        assert!(r.lines.iter().all(|l| l.ms >= 0));
    }

    #[test]
    fn totals_equal_the_sum_of_the_lines_and_currencies_stay_apart() {
        let d = date(2026, 5, 4);
        let mut a = entry(at(d, 9), at(d, 10), Rounding::default());
        let mut b = entry(at(d, 11), at(d, 12), Rounding::default());
        let mut c = entry(at(d, 13), at(d, 14), Rounding::default());
        a.currency = "USD".into();
        b.project_id = 2;
        c.billable = false;
        let r = build(&[a, b, c], d, d, &TimeZone::UTC);
        assert_eq!(r.lines.len(), 3);
        assert_eq!(r.total_ms, 3 * HOUR);
        assert_eq!(r.billable_ms, 2 * HOUR);
        assert_eq!(r.amounts.len(), 2);
        assert!(r.amounts.iter().all(|m| m.minor == 9_000));
    }
}
