// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Calendar days. Segments are stored in UTC; a day is a pair of UTC bounds, so
//! 23 and 25 hour days and segments across midnight need no special handling.

use jiff::{Timestamp, civil::Date, tz::TimeZone};

/// UTC bounds `[start, end)` of a local calendar day.
pub fn bounds(date: Date, tz: &TimeZone) -> (i64, i64) {
    let next = date.tomorrow().unwrap_or(date);
    (start_of(date, tz), start_of(next, tz))
}

fn start_of(date: Date, tz: &TimeZone) -> i64 {
    tz.to_timestamp(date.at(0, 0, 0, 0))
        .map(Timestamp::as_millisecond)
        .unwrap_or(0)
}

pub fn date_of(ms: i64, tz: &TimeZone) -> Date {
    let ts = Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH);
    tz.to_datetime(ts).date()
}

/// The part of `[start, end)` inside `[lo, hi)`, if any.
pub fn clip(start: i64, end: i64, lo: i64, hi: i64) -> Option<(i64, i64)> {
    let (s, e) = (start.max(lo), end.min(hi));
    (e > s).then_some((s, e))
}

/// Cuts a stretch of time at every local midnight it crosses.
pub fn split(start: i64, end: i64, tz: &TimeZone) -> Vec<(Date, i64, i64)> {
    let mut out = Vec::new();
    let mut date = date_of(start, tz);
    let mut at = start;
    while at < end {
        let (_, day_end) = bounds(date, tz);
        if day_end <= at {
            // Only at the very end of the supported calendar.
            out.push((date, at, end));
            break;
        }
        let stop = day_end.min(end);
        out.push((date, at, stop));
        at = stop;
        let Ok(next) = date.tomorrow() else { break };
        date = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const HOUR: i64 = 3_600_000;

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    #[test]
    fn days_with_clock_changes_have_23_and_25_hours() {
        let len = |d| {
            let (s, e) = bounds(d, &berlin());
            (e - s) / HOUR
        };
        assert_eq!(len(date(2026, 3, 29)), 23);
        assert_eq!(len(date(2026, 10, 25)), 25);
        assert_eq!(len(date(2026, 12, 24)), 24);
    }

    #[test]
    fn midnight_split_loses_and_repeats_nothing() {
        let tz = berlin();
        for d in [date(2026, 3, 28), date(2026, 10, 24), date(2026, 12, 31)] {
            let (s, _) = bounds(d, &tz);
            let (from, to) = (s + 22 * HOUR, s + 51 * HOUR);
            let parts = split(from, to, &tz);
            assert_eq!(parts.len(), 3);
            assert_eq!(parts.iter().map(|p| p.2 - p.1).sum::<i64>(), to - from);
            for w in parts.windows(2) {
                assert_eq!(w[0].2, w[1].1);
                assert_eq!(w[0].0.tomorrow().unwrap(), w[1].0);
            }
        }
    }

    #[test]
    fn a_segment_ending_at_midnight_stays_in_one_day() {
        let tz = berlin();
        let (s, e) = bounds(date(2026, 5, 4), &tz);
        assert_eq!(split(s, e, &tz), vec![(date(2026, 5, 4), s, e)]);
        assert_eq!(date_of(e, &tz), date(2026, 5, 5));
    }

    #[test]
    fn a_day_that_starts_at_one_in_the_morning() {
        // Midnight does not exist on this day in this zone.
        let tz = TimeZone::get("America/Asuncion").unwrap();
        let d = date(2023, 10, 1);
        let (s, e) = bounds(d, &tz);
        assert_eq!((e - s) / HOUR, 23);
        assert_eq!(date_of(s, &tz), d);
    }
}
