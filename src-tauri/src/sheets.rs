// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! From finished work to a timesheet: what was never invoiced, how it reads for
//! the client, and what has already been sent.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::{civil::Date, tz::TimeZone};
use serde::{Deserialize, Serialize};

use crate::core::coverage::Coverage;
use crate::core::day::{bounds, date_of};
use crate::core::describe::{Guard, LeftOut, concerns, draft};
use crate::core::reports::{EntryRow, Line, Money, Report, build};
use crate::db::{Db, DraftLine, LineKey, NewSheet, SheetRow};
use crate::error::{AppError, Result};
use crate::export::{Heading, SheetOptions};

const MIN: i64 = 60_000;
type ClientId = Option<i64>;

/// Printed again later exactly as it went out.
#[derive(Serialize, Deserialize)]
pub struct Content {
    pub report: Report,
    pub heading: Heading,
    pub options: SheetOptions,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Due {
    pub client_id: ClientId,
    pub client: String,
    pub from: String,
    pub to: String,
    pub ms: i64,
    pub amounts: Vec<Money>,
    /// Days with billable time but no rate.
    pub no_rate_ms: i64,
    /// Last day of the newest sheet for this client.
    pub last_sheet: Option<String>,
    /// Work from days that sheet had already covered.
    pub late_ms: i64,
    pub late: Vec<Money>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskLine {
    #[serde(flatten)]
    pub line: Line,
    pub text: String,
    /// The text is Daytrace's suggestion, not the user's.
    pub suggested: bool,
    pub included: bool,
    pub late: bool,
    pub left_out: Vec<LeftOut>,
    /// Found in a text the user wrote. Shown, never changed.
    pub concerns: Vec<LeftOut>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Desk {
    pub client_id: ClientId,
    pub client: String,
    pub last_sheet: Option<String>,
    pub lines: Vec<DeskLine>,
    pub ms: i64,
    pub amounts: Vec<Money>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub id: i64,
    pub client: String,
    pub from: String,
    pub to: String,
    pub created_at: i64,
    pub reference: String,
    pub ms: i64,
    pub amounts: Vec<Money>,
    /// Made outside Daytrace, so there is nothing to print.
    pub outside: bool,
    /// Time on the sheet that has since been given to something else.
    pub changed_ms: i64,
}

fn sent_by_client(sheets: &[SheetRow]) -> HashMap<ClientId, Coverage> {
    let mut all: HashMap<ClientId, Vec<(i64, i64)>> = HashMap::new();
    for s in sheets {
        all.entry(s.client_id).or_default().extend(&s.ranges);
    }
    all.into_iter()
        .map(|(c, r)| (c, Coverage::from_ranges(r)))
        .collect()
}

/// Billable time up to `until` that is on no sheet for its client.
fn open_rows(db: &Db, sheets: &[SheetRow], until: i64) -> Result<Vec<EntryRow>> {
    let sent = sent_by_client(sheets);
    let none = Coverage::default();
    let mut out = Vec::new();
    for e in db.report_rows(0, until)? {
        if !e.billable {
            continue;
        }
        let covered = sent.get(&e.client_id).unwrap_or(&none);
        for (start, end) in covered.free_within(e.start, e.end.min(until)) {
            if end - start >= MIN {
                out.push(EntryRow { start, end, ..e.clone() });
            }
        }
    }
    Ok(out)
}

fn last_day(sheets: &[SheetRow], client: ClientId) -> Option<String> {
    sheets.iter().filter(|s| s.client_id == client).map(|s| s.to.clone()).max()
}

fn whole(rows: &[EntryRow], tz: &TimeZone) -> Option<Report> {
    let first = rows.iter().map(|r| r.start).min()?;
    let last = rows.iter().map(|r| r.end).max()?;
    Some(build(rows, date_of(first, tz), date_of(last - 1, tz), tz))
}

fn sum<'a>(lines: impl Iterator<Item = &'a Line>) -> (i64, Vec<Money>) {
    let mut ms = 0;
    let mut by: BTreeMap<String, i64> = BTreeMap::new();
    for l in lines {
        ms += l.ms;
        if l.rate_minor > 0 {
            *by.entry(l.currency.clone()).or_default() += l.amount_minor;
        }
    }
    (ms, by.into_iter().map(|(currency, minor)| Money { currency, minor }).collect())
}

/// Every client with finished work that never reached a timesheet.
pub fn due(db: &Db, until: Date, tz: &TimeZone) -> Result<Vec<Due>> {
    let sheets = db.sheets()?;
    let mut by: BTreeMap<(bool, String, ClientId), Vec<EntryRow>> = BTreeMap::new();
    for r in open_rows(db, &sheets, bounds(until, tz).1)? {
        by.entry((r.client_id.is_none(), r.client.clone(), r.client_id)).or_default().push(r);
    }
    let mut out = Vec::new();
    for ((_, client, client_id), rows) in by {
        let Some(r) = whole(&rows, tz) else { continue };
        let lines: Vec<&Line> = r.lines.iter().filter(|l| l.ms > 0).collect();
        let (Some(first), Some(last)) = (lines.first(), lines.last()) else { continue };
        let last_sheet = last_day(&sheets, client_id);
        let (late_ms, late) = sum(lines.iter().copied().filter(|l| last_sheet.as_ref().is_some_and(|d| l.date <= *d)));
        out.push(Due {
            client_id,
            client,
            from: first.date.clone(),
            to: last.date.clone(),
            ms: r.total_ms,
            amounts: r.amounts.clone(),
            no_rate_ms: lines.iter().filter(|l| l.rate_minor == 0).map(|l| l.ms).sum(),
            last_sheet,
            late_ms,
            late,
        });
    }
    Ok(out)
}

fn key(l: &Line) -> LineKey {
    (l.date.clone(), l.project_id, l.task_id.unwrap_or(0))
}

fn guard(db: &Db, client: ClientId) -> Result<Guard> {
    let projects = db.projects(0, 0)?;
    let own: HashSet<i64> = projects.iter().filter(|p| p.client_id == client).map(|p| p.id).collect();
    let mut others: Vec<String> = db
        .clients()?
        .into_iter()
        .filter(|c| Some(c.id) != client)
        .map(|c| c.name)
        .collect();
    let mine: Vec<String> = projects.iter().filter(|p| own.contains(&p.id)).map(|p| p.name.to_lowercase()).collect();
    others.extend(
        projects
            .into_iter()
            .filter(|p| p.client_id != client && p.client_id.is_some())
            .map(|p| p.name)
            // "Website" for two clients says nothing about either.
            .filter(|n| !mine.contains(&n.to_lowercase())),
    );
    Ok(Guard {
        others,
        hidden: db.excluded()?.into_iter().map(|e| e.pattern).collect(),
        projects: own,
    })
}

struct Prepared {
    desk: Desk,
    rows: Vec<EntryRow>,
    report: Option<Report>,
}

fn prepare(db: &Db, client: ClientId, until: Date, tz: &TimeZone) -> Result<Prepared> {
    let sheets = db.sheets()?;
    let mut rows = open_rows(db, &sheets, bounds(until, tz).1)?;
    rows.retain(|r| r.client_id == client);
    let last_sheet = last_day(&sheets, client);
    let mut desk = Desk {
        client_id: client,
        client: rows.first().map(|r| r.client.clone()).unwrap_or_default(),
        last_sheet,
        lines: Vec::new(),
        ms: 0,
        amounts: Vec::new(),
    };
    let Some(mut report) = whole(&rows, tz) else {
        return Ok(Prepared { desk, rows, report: None });
    };
    report.lines.retain(|l| l.ms > 0);
    let (g, rules, saved) = (guard(db, client)?, db.rules()?, db.draft_lines()?);
    let mut day = (String::new(), Vec::new(), 0, 0);
    for l in &report.lines {
        if day.0 != l.date {
            let (lo, hi) = bounds(l.date.parse().map_err(|_| AppError::NotFound)?, tz);
            day = (l.date.clone(), db.activities(lo, hi)?, lo, hi);
        }
        let k = key(l);
        let mine: Vec<(i64, i64)> = rows
            .iter()
            .filter(|r| (r.project_id, r.task_id) == (l.project_id, l.task_id) && r.start < day.3 && r.end > day.2)
            // A note speaks for its own entry. The rest of the day still needs words.
            .filter(|r| r.note.trim().is_empty())
            .map(|r| (r.start, r.end))
            .collect();
        let acts: Vec<_> = day
            .1
            .iter()
            .flat_map(|a| {
                mine.iter().filter_map(move |(s, e)| {
                    let (start, end) = (a.start.max(*s), a.end.min(*e));
                    (end > start).then(|| crate::core::blocks::Activity { start, end, ..a.clone() })
                })
            })
            .collect();
        let d = draft(&acts, &rules, &g);
        let line = saved.get(&k);
        let written = line.and_then(|s| s.text.clone());
        let noted = [l.notes.as_str(), d.text.as_str()]
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("; ");
        desk.lines.push(DeskLine {
            concerns: concerns(written.as_deref().unwrap_or(&noted), &g),
            suggested: written.is_none(),
            text: written.unwrap_or(noted),
            left_out: d.left_out,
            included: line.is_none_or(|s| s.included),
            late: desk.last_sheet.as_ref().is_some_and(|x| l.date <= *x),
            line: l.clone(),
        });
    }
    (desk.ms, desk.amounts) = sum(desk.lines.iter().filter(|l| l.included).map(|l| &l.line));
    Ok(Prepared { desk, rows, report: Some(report) })
}

pub fn desk(db: &Db, client: ClientId, until: Date, tz: &TimeZone) -> Result<Desk> {
    Ok(prepare(db, client, until, tz)?.desk)
}

/// A sheet ready to print, with the minutes that will be on it.
pub struct Ready {
    pub client_id: ClientId,
    pub client: String,
    pub report: Report,
    pub ranges: Vec<(i64, i64)>,
}

pub fn ready(db: &Db, client: ClientId, until: Date, tz: &TimeZone) -> Result<Ready> {
    let nothing = || AppError::invalid("Nothing is chosen for this timesheet. Tick at least one line.");
    let p = prepare(db, client, until, tz)?;
    let mut report = p.report.ok_or_else(nothing)?;
    let chosen: HashMap<LineKey, String> = p
        .desk
        .lines
        .iter()
        .filter(|l| l.included)
        .map(|l| (key(&l.line), l.text.trim().to_string()))
        .collect();
    report.lines.retain_mut(|l| match chosen.get(&key(l)) {
        Some(text) => {
            l.notes.clone_from(text);
            true
        }
        None => false,
    });
    let (Some(first), Some(last)) = (report.lines.first(), report.lines.last()) else {
        return Err(nothing());
    };
    (report.from, report.to) = (first.date.clone(), last.date.clone());
    (report.total_ms, report.amounts) = sum(report.lines.iter());
    report.billable_ms = report.total_ms;
    report.exact_ms = report.lines.iter().map(|l| l.exact_ms).sum();
    let mut ranges = Vec::new();
    for r in &p.rows {
        for (date, s, e) in crate::core::day::split(r.start, r.end, tz) {
            if chosen.contains_key(&(date.to_string(), r.project_id, r.task_id.unwrap_or(0))) {
                ranges.push((s, e));
            }
        }
    }
    Ok(Ready {
        client_id: client,
        client: p.desk.client,
        report,
        ranges,
    })
}

/// Records the sheet as sent. Its minutes are never offered again.
pub fn send(db: &Db, r: &Ready, content: Option<&Content>, now: i64) -> Result<i64> {
    let id = db.add_sheet(&NewSheet {
        client_id: r.client_id,
        client: &r.client,
        from: r.report.from.clone(),
        to: r.report.to.clone(),
        created_at: now,
        content: content.map(serde_json::to_string).transpose()?,
        ranges: &r.ranges,
    })?;
    for l in &r.report.lines {
        db.save_draft_line(&key(l), &DraftLine { text: None, included: true })?;
    }
    Ok(id)
}

pub fn sent(db: &Db) -> Result<Vec<Sent>> {
    let sheets = db.sheets()?;
    let hi = sheets.iter().flat_map(|s| s.ranges.last()).map(|r| r.1).max().unwrap_or(0);
    let mut now: HashMap<ClientId, Vec<(i64, i64)>> = HashMap::new();
    for e in db.report_rows(0, hi)?.into_iter().filter(|e| e.billable) {
        now.entry(e.client_id).or_default().push((e.start, e.end));
    }
    let now: HashMap<ClientId, Coverage> =
        now.into_iter().map(|(c, r)| (c, Coverage::from_ranges(r))).collect();
    let none = Coverage::default();
    let mut out = Vec::new();
    for s in sheets {
        let held = now.get(&s.client_id).unwrap_or(&none);
        let gone: i64 = s.ranges.iter().flat_map(|(a, b)| held.free_within(*a, *b)).map(|(a, b)| b - a).sum();
        let content: Option<Content> = s.content.as_deref().map(serde_json::from_str).transpose()?;
        out.push(Sent {
            id: s.id,
            client: s.client,
            from: s.from,
            to: s.to,
            created_at: s.created_at,
            outside: content.is_none(),
            ms: content
                .as_ref()
                .map_or_else(|| s.ranges.iter().map(|(a, b)| b - a).sum(), |c| c.report.total_ms),
            amounts: content.as_ref().map(|c| c.report.amounts.clone()).unwrap_or_default(),
            reference: content.map(|c| c.options.reference).unwrap_or_default(),
            changed_ms: if gone >= MIN { gone } else { 0 },
        });
    }
    Ok(out)
}

pub fn content(db: &Db, id: i64) -> Result<Content> {
    let text = db
        .sheet_content(id)?
        .ok_or_else(|| AppError::invalid("This timesheet was made outside Daytrace, so there is nothing to show."))?;
    Ok(serde_json::from_str(&text)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::{Focus, Kind, Op};
    use crate::core::reports::Rounding;
    use crate::db::{AssignInput, ClientInput, ProjectInput};
    use jiff::civil::date;

    const HOUR: i64 = 60 * MIN;

    fn tz() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }
    fn at(day: i8, hour: i64) -> i64 {
        bounds(date(2026, 5, day), &tz()).0 + hour * HOUR
    }

    fn setup() -> (Db, ClientId, i64, i64) {
        let db = Db::in_memory().unwrap();
        let client = |name: &str| {
            db.save_client(&ClientInput {
                id: None,
                name: name.into(),
                rate_minor: Some(6_000),
                currency: "EUR".into(),
                archived: false,
                details: String::new(),
            })
            .unwrap()
        };
        let project = |name: &str, client| {
            db.save_project(&ProjectInput {
                id: None,
                client_id: Some(client),
                name: name.into(),
                color: "ochre".into(),
                rate_minor: None,
                currency: "EUR".into(),
                billable: true,
                budget_kind: "none".into(),
                budget_value: 0,
                budget_period: "total".into(),
                rounding: Rounding { minutes: 15, ..Rounding::default() },
                archived: false,
                reprice: false,
            })
            .unwrap()
        };
        let (a, b) = (client("Tern"), client("Heron"));
        let (pa, pb) = (project("Shop", a), project("Portal", b));
        (db, Some(a), pa, pb)
    }

    fn give(db: &Db, project: i64, start: i64, end: i64) {
        db.assign(&[AssignInput {
            start,
            end,
            project_id: Some(project),
            ..AssignInput::default()
        }])
        .unwrap();
    }

    fn send_all(db: &Db, client: ClientId, until: Date) -> i64 {
        let r = ready(db, client, until, &tz()).unwrap();
        let c = Content {
            report: r.report.clone(),
            heading: Heading::default(),
            options: SheetOptions::default(),
        };
        send(db, &r, Some(&c), 1).unwrap()
    }

    #[test]
    fn sent_time_is_never_offered_again_and_late_time_is_found() {
        let (db, tern, shop, _) = setup();
        let end = date(2026, 5, 31);
        give(&db, shop, at(4, 9), at(4, 11));
        give(&db, shop, at(6, 9), at(6, 10));
        let d = due(&db, end, &tz()).unwrap();
        assert_eq!((d.len(), d[0].ms, d[0].amounts[0].minor, d[0].late_ms), (1, 3 * HOUR, 18_000, 0));
        send_all(&db, tern, end);
        assert!(due(&db, end, &tz()).unwrap().is_empty());

        // Found on the fourth, after the sheet up to the sixth went out.
        give(&db, shop, at(4, 14), at(4, 15));
        // Assigning over sent time again does not offer it again.
        give(&db, shop, at(4, 9), at(4, 12));
        give(&db, shop, at(7, 9), at(7, 10));
        let d = due(&db, end, &tz()).unwrap();
        assert_eq!((d[0].ms, d[0].late_ms, d[0].last_sheet.as_deref()), (3 * HOUR, 2 * HOUR, Some("2026-05-06")));
        let desk = desk(&db, tern, end, &tz()).unwrap();
        assert_eq!(desk.lines.iter().map(|l| l.late).collect::<Vec<_>>(), [true, false]);
        let r = ready(&db, tern, end, &tz()).unwrap();
        assert_eq!(r.ranges, [(at(4, 11), at(4, 12)), (at(4, 14), at(4, 15)), (at(7, 9), at(7, 10))]);
    }

    #[test]
    fn a_note_speaks_for_its_own_entry_only() {
        let (db, tern, shop, _) = setup();
        let word = |id, start, end, title: &str| Op::Open {
            id,
            kind: Kind::Active,
            start,
            end,
            focus: Some(Focus {
                app: "winword.exe".into(),
                app_name: "Word".into(),
                title: title.into(),
                ..Focus::default()
            }),
        };
        db.apply_ops(&[
            word(1, at(4, 9), at(4, 10), "Call notes.docx - Word"),
            word(2, at(4, 10), at(4, 13), "Price list.docx - Word"),
        ])
        .unwrap();
        db.assign(&[AssignInput {
            start: at(4, 9),
            end: at(4, 10),
            project_id: Some(shop),
            note: "Weekly call".into(),
            ..AssignInput::default()
        }])
        .unwrap();
        give(&db, shop, at(4, 10), at(4, 13));
        let d = desk(&db, tern, date(2026, 5, 31), &tz()).unwrap();
        assert_eq!((d.lines.len(), d.lines[0].text.as_str()), (1, "Weekly call; Price list"));
    }

    #[test]
    fn the_database_refuses_minutes_that_were_sent() {
        let (db, tern, shop, _) = setup();
        give(&db, shop, at(4, 9), at(4, 11));
        let r = ready(&db, tern, date(2026, 5, 31), &tz()).unwrap();
        send(&db, &r, None, 1).unwrap();
        assert!(matches!(send(&db, &r, None, 2), Err(AppError::Invalid(_))));
        assert_eq!(db.sheets().unwrap().len(), 1);
    }

    #[test]
    fn a_line_left_out_stays_open_and_reopening_brings_all_back() {
        let (db, tern, shop, _) = setup();
        let end = date(2026, 5, 31);
        give(&db, shop, at(4, 9), at(4, 11));
        give(&db, shop, at(5, 9), at(5, 10));
        db.save_draft_line(&("2026-05-05".into(), shop, 0), &DraftLine { text: None, included: false }).unwrap();
        db.save_draft_line(
            &("2026-05-04".into(), shop, 0),
            &DraftLine { text: Some("Checkout, for bob@example.org".into()), included: true },
        )
        .unwrap();
        let d = desk(&db, tern, end, &tz()).unwrap();
        assert_eq!((d.ms, d.lines[0].concerns.len(), d.lines[0].suggested), (2 * HOUR, 1, false));
        let id = send_all(&db, tern, end);
        assert_eq!(content(&db, id).unwrap().report.lines[0].notes, "Checkout, for bob@example.org");
        assert_eq!(due(&db, end, &tz()).unwrap()[0].ms, HOUR);
        db.delete_sheet(id).unwrap();
        assert_eq!(due(&db, end, &tz()).unwrap()[0].ms, 3 * HOUR);
        assert!(db.lock().query_row("SELECT count(*) FROM sheet_ranges", [], |r| r.get::<_, i64>(0)).unwrap() == 0);
    }

    #[test]
    fn a_sheet_notices_when_its_time_went_elsewhere() {
        let (db, tern, shop, portal) = setup();
        let end = date(2026, 5, 31);
        give(&db, shop, at(4, 9), at(4, 11));
        send_all(&db, tern, end);
        assert_eq!(sent(&db).unwrap()[0].changed_ms, 0);
        give(&db, portal, at(4, 10), at(4, 11));
        let s = sent(&db).unwrap();
        assert_eq!((s[0].changed_ms, s[0].ms), (HOUR, 2 * HOUR));
        // The other client has not been billed for it yet.
        let d = due(&db, end, &tz()).unwrap();
        assert_eq!((d.len(), d[0].client.as_str(), d[0].ms), (1, "Heron", HOUR));
    }

    #[test]
    fn a_sheet_can_end_in_the_middle_of_a_night_shift() {
        let (db, tern, shop, _) = setup();
        give(&db, shop, at(4, 22), at(5, 2));
        send_all(&db, tern, date(2026, 5, 4));
        let d = due(&db, date(2026, 5, 31), &tz()).unwrap();
        assert_eq!((d[0].ms, d[0].from.as_str(), d[0].late_ms), (2 * HOUR, "2026-05-05", 0));
    }
}
