// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Reads calendar files (RFC 5545) well enough to show meetings next to the
//! recorded day: time zones, repeats, moved and cancelled occurrences. All-day
//! events carry no working time and are left out.

use jiff::{
    Timestamp,
    civil::{DateTime, date, time},
    tz::TimeZone,
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub events: Vec<Event>,
    /// Entries that could not be understood. Reported, never dropped silently.
    pub skipped: usize,
    pub all_day: usize,
}

const MAX_REPEATS: usize = 20_000;

struct Prop {
    name: String,
    params: HashMap<String, String>,
    value: String,
}

fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = line.strip_prefix([' ', '\t'])
            && let Some(prev) = out.last_mut()
        {
            prev.push_str(rest);
        } else if !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn parse_prop(line: &str) -> Option<Prop> {
    let mut quoted = false;
    let colon = line.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quoted = !quoted;
        }
        (c == ':' && !quoted).then_some(i)
    })?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts = head.split(';');
    let name = parts.next()?.to_ascii_uppercase();
    let params = parts
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.trim_matches('"').to_string()))
        .collect();
    Some(Prop {
        name,
        params,
        value: value.to_string(),
    })
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n' | 'N') => out.push(' '),
            Some(o) => out.push(o),
            None => {}
        }
    }
    out
}

/// Outlook writes Windows zone names instead of IANA ones.
fn windows_zone(name: &str) -> Option<&'static str> {
    Some(match name {
        "W. Europe Standard Time" => "Europe/Berlin",
        "Romance Standard Time" => "Europe/Paris",
        "Central Europe Standard Time" => "Europe/Budapest",
        "Central European Standard Time" => "Europe/Warsaw",
        "GMT Standard Time" => "Europe/London",
        "Greenwich Standard Time" => "Atlantic/Reykjavik",
        "E. Europe Standard Time" => "Europe/Chisinau",
        "FLE Standard Time" => "Europe/Kyiv",
        "GTB Standard Time" => "Europe/Bucharest",
        "Turkey Standard Time" => "Europe/Istanbul",
        "Russian Standard Time" => "Europe/Moscow",
        "Israel Standard Time" => "Asia/Jerusalem",
        "Egypt Standard Time" => "Africa/Cairo",
        "South Africa Standard Time" => "Africa/Johannesburg",
        "Arabian Standard Time" => "Asia/Dubai",
        "Arab Standard Time" => "Asia/Riyadh",
        "Pakistan Standard Time" => "Asia/Karachi",
        "India Standard Time" => "Asia/Kolkata",
        "Bangladesh Standard Time" => "Asia/Dhaka",
        "SE Asia Standard Time" => "Asia/Bangkok",
        "Singapore Standard Time" => "Asia/Singapore",
        "China Standard Time" => "Asia/Shanghai",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "Korea Standard Time" => "Asia/Seoul",
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "E. Australia Standard Time" => "Australia/Brisbane",
        "W. Australia Standard Time" => "Australia/Perth",
        "New Zealand Standard Time" => "Pacific/Auckland",
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "US Mountain Standard Time" => "America/Phoenix",
        "Pacific Standard Time" => "America/Los_Angeles",
        "Alaskan Standard Time" => "America/Anchorage",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "Atlantic Standard Time" => "America/Halifax",
        "E. South America Standard Time" => "America/Sao_Paulo",
        "Argentina Standard Time" => "America/Buenos_Aires",
        "SA Pacific Standard Time" => "America/Bogota",
        "UTC" | "Coordinated Universal Time" => "UTC",
        _ => return None,
    })
}

fn zone(name: &str) -> Option<TimeZone> {
    TimeZone::get(name)
        .ok()
        .or_else(|| windows_zone(name).and_then(|n| TimeZone::get(n).ok()))
}

fn civil(v: &str) -> Option<DateTime> {
    let b = v.as_bytes();
    if b.len() < 15 || b[8] != b'T' || !v.is_ascii() {
        return None;
    }
    let n = |r: std::ops::Range<usize>| v[r].parse::<i16>().ok();
    let small = |r| n(r).and_then(|x| i8::try_from(x).ok());
    let d = jiff::civil::Date::new(n(0..4)?, small(4..6)?, small(6..8)?).ok()?;
    // A leap second is written as 60.
    let t = jiff::civil::Time::new(small(9..11)?, small(11..13)?, small(13..15)?.min(59), 0).ok()?;
    Some(d.to_datetime(t))
}

/// The instant, plus the zone it was written in (needed to repeat it correctly
/// across daylight saving changes).
fn instant(p: &Prop, local: &TimeZone) -> Option<(i64, DateTime, TimeZone)> {
    let dt = civil(&p.value)?;
    let tz = if p.value.ends_with('Z') {
        TimeZone::UTC
    } else if let Some(name) = p.params.get("TZID") {
        zone(name)?
    } else {
        local.clone()
    };
    let ms = tz.to_timestamp(dt).ok()?.as_millisecond();
    Some((ms, dt, tz))
}

fn duration_ms(v: &str) -> Option<i64> {
    let v = v.strip_prefix('+').unwrap_or(v).strip_prefix('P')?;
    let (mut total, mut num) = (0i64, 0i64);
    for c in v.chars() {
        match c {
            '0'..='9' => num = num * 10 + i64::from(c as u8 - b'0'),
            'T' => {}
            _ => {
                let unit = match c {
                    'W' => 604_800,
                    'D' => 86_400,
                    'H' => 3_600,
                    'M' => 60,
                    'S' => 1,
                    _ => return None,
                };
                total += num * unit * 1_000;
                num = 0;
            }
        }
    }
    Some(total)
}

fn stamp(dt: DateTime) -> String {
    dt.strftime("%Y%m%dT%H%M%S").to_string()
}

/// Every start of a repeating event within `[lo, hi)`.
fn repeats(rule: &str, dt: DateTime, tz: &TimeZone, lo: i64, hi: i64) -> Option<Vec<i64>> {
    // Walk the rule in the event's own civil time, then place each occurrence on
    // the timeline, so a 9:00 meeting stays at 9:00 in summer and winter.
    let rule = civil_until(rule, tz);
    let set: rrule::RRuleSet = format!("DTSTART:{}Z\nRRULE:{rule}", stamp(dt)).parse().ok()?;
    let mut out = Vec::new();
    for occ in (&set).into_iter().take(MAX_REPEATS) {
        let civil = TimeZone::UTC.to_datetime(Timestamp::from_second(occ.timestamp()).ok()?);
        let ms = tz.to_timestamp(civil).ok()?.as_millisecond();
        if ms >= hi {
            break;
        }
        if ms >= lo {
            out.push(ms);
        }
    }
    Some(out)
}

/// `UNTIL` is given in UTC; bring it into the event's civil time as well.
fn civil_until(rule: &str, tz: &TimeZone) -> String {
    rule.split(';')
        .map(|part| {
            let Some(v) = part.strip_prefix("UNTIL=") else {
                return part.to_string();
            };
            let dt = if v.len() == 8 {
                civil(&format!("{v}T235959"))
            } else if v.ends_with('Z') {
                civil(v)
                    .and_then(|d| TimeZone::UTC.to_timestamp(d).ok())
                    .map(|t| tz.to_datetime(t))
            } else {
                civil(v)
            };
            let dt = dt.unwrap_or_else(|| date(2100, 1, 1).to_datetime(time(0, 0, 0, 0)));
            format!("UNTIL={}Z", stamp(dt))
        })
        .collect::<Vec<_>>()
        .join(";")
}

/// Reads all events that start inside `[lo, hi)`. `local` is used for times
/// written without a zone.
pub fn parse(text: &str, local: &TimeZone, lo: i64, hi: i64) -> Option<Parsed> {
    let lines = unfold(text.strip_prefix('\u{feff}').unwrap_or(text));
    if !lines.iter().any(|l| l.eq_ignore_ascii_case("BEGIN:VCALENDAR")) {
        return None;
    }

    let mut out = Parsed::default();
    let mut moved: HashSet<(String, i64)> = HashSet::new();
    let mut repeated: Vec<Event> = Vec::new();
    let mut current: Option<Vec<Prop>> = None;
    let mut nested = 0;

    for line in &lines {
        let upper = line.to_ascii_uppercase();
        if upper == "BEGIN:VEVENT" {
            current = Some(Vec::new());
            nested = 0;
        } else if upper == "END:VEVENT" {
            if let Some(props) = current.take() {
                read_event(&props, local, lo, hi, &mut out, &mut repeated, &mut moved);
            }
        } else if let Some(props) = &mut current {
            // Alarms sit inside events and have their own properties.
            if upper.starts_with("BEGIN:") {
                nested += 1;
            } else if upper.starts_with("END:") {
                nested -= 1;
            } else if nested == 0
                && let Some(p) = parse_prop(line)
            {
                props.push(p);
            }
        }
    }

    out.events.extend(
        repeated
            .into_iter()
            .filter(|e| !moved.contains(&(e.uid.clone(), e.start))),
    );
    out.events
        .sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.uid.cmp(&b.uid)));
    Some(out)
}

fn read_event(
    props: &[Prop],
    local: &TimeZone,
    lo: i64,
    hi: i64,
    out: &mut Parsed,
    repeated: &mut Vec<Event>,
    moved: &mut HashSet<(String, i64)>,
) {
    let get = |n: &str| props.iter().find(|p| p.name == n);
    let uid = get("UID").map(|p| p.value.clone()).unwrap_or_default();
    if let Some((ms, ..)) = get("RECURRENCE-ID").and_then(|p| instant(p, local)) {
        moved.insert((uid.clone(), ms));
    }
    if get("STATUS").is_some_and(|p| p.value.eq_ignore_ascii_case("CANCELLED")) {
        return;
    }
    let Some(start_prop) = get("DTSTART") else {
        out.skipped += 1;
        return;
    };
    if start_prop.value.len() == 8 && start_prop.value.bytes().all(|b| b.is_ascii_digit()) {
        out.all_day += 1;
        return;
    }
    let Some((start, dt, tz)) = instant(start_prop, local) else {
        out.skipped += 1;
        return;
    };
    let length = match (get("DTEND"), get("DURATION")) {
        (Some(e), _) => instant(e, local).map(|(end, ..)| end - start),
        (None, Some(d)) => duration_ms(&d.value),
        (None, None) => Some(0),
    };
    let Some(length) = length else {
        out.skipped += 1;
        return;
    };
    if length <= 0 {
        return;
    }
    let title = get("SUMMARY").map(|p| unescape(&p.value)).unwrap_or_default();
    let event = |s: i64| Event {
        uid: uid.clone(),
        title: title.trim().to_string(),
        start: s,
        end: s + length,
    };

    let Some(rule) = get("RRULE") else {
        if start >= lo && start < hi {
            out.events.push(event(start));
        }
        return;
    };
    let Some(starts) = repeats(&rule.value, dt, &tz, lo, hi) else {
        out.skipped += 1;
        return;
    };
    let excluded: HashSet<i64> = props
        .iter()
        .filter(|p| p.name == "EXDATE")
        .flat_map(|p| {
            p.value.split(',').filter_map(|v| {
                let one = Prop {
                    name: String::new(),
                    params: p.params.clone(),
                    value: v.to_string(),
                };
                instant(&one, local).map(|(ms, ..)| ms)
            })
        })
        .collect();
    repeated.extend(
        starts
            .into_iter()
            .filter(|s| !excluded.contains(s))
            .map(event),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(body: &str) -> Parsed {
        let text = format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}\r\nEND:VCALENDAR\r\n");
        let tz = TimeZone::get("Europe/Berlin").unwrap();
        parse(&text.replace("\r\n", "\n").replace('\n', "\r\n"), &tz, 0, i64::MAX).unwrap()
    }

    fn utc(e: &Event) -> String {
        Timestamp::from_millisecond(e.start).unwrap().to_string()
    }

    #[test]
    fn plain_event_with_folding_escapes_and_an_alarm() {
        let p = run("BEGIN:VEVENT\nUID:1\nDTSTART:20260504T090000Z\nDTEND:20260504T100000Z\nSUMMARY:Kick-off\\, Harb\n our\nBEGIN:VALARM\nSUMMARY:no\nEND:VALARM\nEND:VEVENT");
        assert_eq!(p.events.len(), 1);
        assert_eq!(p.events[0].title, "Kick-off, Harbour");
        assert_eq!(p.events[0].end - p.events[0].start, 3_600_000);
    }

    #[test]
    fn weekly_meeting_keeps_its_local_hour_across_dst() {
        let p = run("BEGIN:VEVENT\nUID:2\nDTSTART;TZID=W. Europe Standard Time:20260316T090000\nDURATION:PT45M\nRRULE:FREQ=WEEKLY;COUNT=4\nEXDATE;TZID=Europe/Berlin:20260323T090000\nSUMMARY:Stand-up\nEND:VEVENT");
        let t: Vec<String> = p.events.iter().map(utc).collect();
        assert_eq!(
            t,
            ["2026-03-16T08:00:00Z", "2026-03-30T07:00:00Z", "2026-04-06T07:00:00Z"]
        );
    }

    #[test]
    fn a_moved_occurrence_replaces_the_original() {
        let p = run("BEGIN:VEVENT\nUID:3\nDTSTART:20260504T090000Z\nDTEND:20260504T093000Z\nRRULE:FREQ=DAILY;UNTIL=20260506T090000Z\nSUMMARY:Daily\nEND:VEVENT\nBEGIN:VEVENT\nUID:3\nRECURRENCE-ID:20260505T090000Z\nDTSTART:20260505T140000Z\nDTEND:20260505T143000Z\nSUMMARY:Daily, moved\nEND:VEVENT");
        let t: Vec<String> = p.events.iter().map(utc).collect();
        assert_eq!(
            t,
            ["2026-05-04T09:00:00Z", "2026-05-05T14:00:00Z", "2026-05-06T09:00:00Z"]
        );
    }

    #[test]
    fn all_day_cancelled_and_broken_events() {
        let p = run("BEGIN:VEVENT\nUID:4\nDTSTART;VALUE=DATE:20260504\nEND:VEVENT\nBEGIN:VEVENT\nUID:5\nSTATUS:CANCELLED\nDTSTART:20260504T090000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:6\nDTSTART:nonsense\nEND:VEVENT");
        assert_eq!((p.events.len(), p.all_day, p.skipped), (0, 1, 1));
    }

    #[test]
    fn something_else_is_not_a_calendar() {
        assert!(parse("hello", &TimeZone::UTC, 0, 1).is_none());
    }
}
