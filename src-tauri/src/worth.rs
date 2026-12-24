// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! What the time is worth: earned, still waiting, and found beyond what the user
//! would have written down. Also lets trusted rules assign by themselves.

use std::collections::{BTreeMap, btree_map::Entry as Slot};

use jiff::{ToSpan, civil::Date, tz::TimeZone};
use serde::Serialize;

use crate::core::blocks::{Activity, Block, BlockKind, Grouping, group};
use crate::core::coverage::Coverage;
use crate::core::day::{bounds, date_of};
use crate::core::reports::{Money, amount_minor, build};
use crate::db::{Db, Entry, RuleAssign};
use crate::error::{AppError, Result};

const MIN: i64 = 60_000;
/// The kind of piece people forget to write down.
const SMALL_MS: i64 = 15 * MIN;
/// The block somebody is still working in is left alone.
const SETTLE_AFTER_MS: i64 = 10 * MIN;
const SETTLE_DAYS: usize = 14;

type Sums = BTreeMap<String, i64>;

fn moneys(s: Sums) -> Vec<Money> {
    s.into_iter()
        .filter(|(_, minor)| *minor != 0)
        .map(|(currency, minor)| Money { currency, minor })
        .collect()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayWorth {
    pub date: String,
    pub active_ms: i64,
    pub open_ms: i64,
    /// Rounded as in the reports, so both show the same figures.
    pub billable_ms: i64,
    pub earned: Vec<Money>,
    /// Unassigned time with a suggested, billable project, at that project's rate.
    pub waiting: Vec<Money>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worth {
    pub days: Vec<DayWorth>,
    pub billable_ms: i64,
    pub earned: Vec<Money>,
    pub waiting: Vec<Money>,
    /// Billable pieces shorter than fifteen minutes.
    pub small_count: usize,
    pub small: Vec<Money>,
    pub entries: usize,
    pub by_rule: usize,
}

/// Measured against the user's own guesses. Never estimated.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proof {
    /// Days that were asked about, also when skipped.
    pub asked: Vec<String>,
    /// Fully reviewed days with a guess.
    pub days: usize,
    pub guess_ms: i64,
    pub billable_ms: i64,
    /// Worth of the difference. Negative when the guesses were too high.
    pub found: Vec<Money>,
    /// Everything assigned so far.
    pub total_ms: i64,
    pub total: Vec<Money>,
}

/// The parts of a block that no entry covers.
fn free(b: &Block, covered: &Coverage) -> Vec<(i64, i64)> {
    covered
        .free_within(b.start, b.end)
        .into_iter()
        .filter(|(s, e)| e - s >= MIN)
        .collect()
}

fn coverage(entries: &[Entry]) -> Coverage {
    Coverage::from_ranges(entries.iter().map(|e| (e.start, e.end)))
}

fn open_ms(acts: &[Activity], covered: &Coverage) -> i64 {
    acts.iter()
        .filter(|a| a.kind.counts())
        .flat_map(|a| covered.free_within(a.start, a.end))
        .map(|(s, e)| e - s)
        .sum()
}

pub fn settle(db: &Db, g: Grouping, now: i64, tz: &TimeZone) -> Result<usize> {
    let rules = db.rules()?;
    if !rules.iter().any(|r| r.auto && r.enabled) {
        return Ok(0);
    }
    let mut n = 0;
    let mut date = date_of(now, tz);
    for _ in 0..SETTLE_DAYS {
        let (lo, hi) = bounds(date, tz);
        let day = date.to_string();
        let covered = coverage(&db.entries(lo, hi)?);
        let done = db.settled(&day)?;
        let mut items = Vec::new();
        for b in group(&db.activities(lo, hi)?, &rules, g) {
            let (Some(rule), Some(project_id)) = (b.auto_rule, b.suggested_project) else {
                continue;
            };
            if b.end > now - SETTLE_AFTER_MS {
                continue;
            }
            let from = done.get(&rule).copied().unwrap_or(i64::MIN);
            for (start, end) in free(&b, &covered) {
                let start = start.max(from);
                if end - start >= MIN {
                    items.push(RuleAssign {
                        start,
                        end,
                        project_id,
                        task_id: b.suggested_task,
                        rule,
                    });
                }
            }
        }
        n += db.assign_by_rules(&day, &items)?;
        let Ok(before) = date.yesterday() else { break };
        date = before;
    }
    Ok(n)
}

/// Time and blocks still waiting on one day.
pub fn open_today(db: &Db, g: Grouping, date: Date, tz: &TimeZone) -> Result<(i64, usize)> {
    let (lo, hi) = bounds(date, tz);
    let acts = db.activities(lo, hi)?;
    let covered = coverage(&db.entries(lo, hi)?);
    let blocks = group(&acts, &db.rules()?, g)
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Work | BlockKind::Private) && !free(b, &covered).is_empty())
        .count();
    Ok((open_ms(&acts, &covered), blocks))
}

pub fn range(db: &Db, g: Grouping, from: Date, to: Date, tz: &TimeZone) -> Result<Worth> {
    if to < from || from.checked_add(62.days()).is_ok_and(|last| to > last) {
        return Err(AppError::invalid("Choose a range of at most two months."));
    }
    let (lo, hi) = (bounds(from, tz).0, bounds(to, tz).1);
    let rules = db.rules()?;
    let report = build(&db.report_rows(lo, hi)?, from, to, tz);
    let mut prices = BTreeMap::new();
    let mut all_waiting = Sums::new();
    let mut days = Vec::new();
    let mut date = from;
    while date <= to {
        let (lo, hi) = bounds(date, tz);
        let day = date.to_string();
        let acts = db.activities(lo, hi)?;
        let covered = coverage(&db.entries(lo, hi)?);
        let mut waiting = Sums::new();
        for b in group(&acts, &rules, g) {
            let Some(project) = b.suggested_project else { continue };
            let key = (project, b.suggested_task);
            let price = match prices.entry(key) {
                Slot::Occupied(o) => o.into_mut(),
                Slot::Vacant(v) => v.insert(db.price_of(project, b.suggested_task)?),
            };
            let (rate, currency, true) = price else { continue };
            for (s, e) in free(&b, &covered) {
                *waiting.entry(currency.clone()).or_default() += amount_minor(e - s, *rate);
            }
        }
        for (c, m) in &waiting {
            *all_waiting.entry(c.clone()).or_default() += m;
        }
        let mut earned = Sums::new();
        let mut billable_ms = 0;
        for l in report.lines.iter().filter(|l| l.billable && l.date == day) {
            billable_ms += l.ms;
            *earned.entry(l.currency.clone()).or_default() += l.amount_minor;
        }
        days.push(DayWorth {
            date: day,
            active_ms: acts.iter().filter(|a| a.kind.counts()).map(Activity::ms).sum(),
            open_ms: open_ms(&acts, &covered),
            billable_ms,
            earned: moneys(earned),
            waiting: moneys(waiting),
        });
        let Ok(next) = date.tomorrow() else { break };
        date = next;
    }

    let entries: Vec<Entry> = db
        .entries(lo, hi)?
        .into_iter()
        .filter(|e| e.project_id.is_some())
        .collect();
    let mut small = Sums::new();
    let mut small_count = 0;
    for (ms, e) in pieces(&entries) {
        if e.billable && ms < SMALL_MS {
            small_count += 1;
            *small.entry(e.currency.clone()).or_default() += amount_minor(ms, e.rate_minor);
        }
    }
    Ok(Worth {
        days,
        billable_ms: report.billable_ms,
        earned: report.amounts,
        waiting: moneys(all_waiting),
        small_count,
        small: moneys(small),
        by_rule: entries.iter().filter(|e| e.by_rule.is_some()).count(),
        entries: entries.len(),
    })
}

/// Entries for the same thing that touch are one piece of work.
fn pieces(entries: &[Entry]) -> Vec<(i64, &Entry)> {
    let mut out: Vec<(i64, &Entry)> = Vec::new();
    let mut end = i64::MIN;
    for e in entries {
        match out.last_mut() {
            Some((ms, last))
                if e.start - end < MIN
                    && (last.project_id, last.task_id) == (e.project_id, e.task_id) =>
            {
                *ms += e.end - e.start;
            }
            _ => out.push((e.end - e.start, e)),
        }
        end = e.end;
    }
    out
}

/// Over all days that were asked about, or only one of them.
pub fn proof(db: &Db, only: Option<Date>, tz: &TimeZone) -> Result<Proof> {
    let mut p = Proof::default();
    let mut found = Sums::new();
    for (day, guess) in db.guesses()? {
        p.asked.push(day.clone());
        let (Some(guess), Ok(date)) = (guess, day.parse::<Date>()) else {
            continue;
        };
        if only.is_some_and(|d| d != date) {
            continue;
        }
        let (lo, hi) = bounds(date, tz);
        let covered = coverage(&db.entries(lo, hi)?);
        // Half a review would make the guess look better than it was.
        if open_ms(&db.activities(lo, hi)?, &covered) >= MIN {
            continue;
        }
        let r = build(&db.report_rows(lo, hi)?, date, date, tz);
        let exact: i64 = r.lines.iter().filter(|l| l.billable).map(|l| l.exact_ms).sum();
        if exact == 0 {
            continue;
        }
        p.days += 1;
        p.guess_ms += guess;
        p.billable_ms += exact;
        for l in r.lines.iter().filter(|l| l.billable) {
            // The day's average rate, applied to the difference.
            let worth = i128::from(amount_minor(l.exact_ms, l.rate_minor));
            let share = worth * i128::from(exact - guess) / i128::from(exact);
            *found.entry(l.currency.clone()).or_default() += i64::try_from(share).unwrap_or(0);
        }
    }
    p.found = moneys(found);
    if only.is_some() {
        return Ok(p);
    }
    let rows = db.report_rows(0, i64::MAX)?;
    if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
        let r = build(&rows, date_of(first.start, tz), date_of(last.end, tz), tz);
        p.total_ms = r.billable_ms;
        p.total = r.amounts;
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::{Focus, Kind, Op};
    use crate::core::reports::Rounding;
    use crate::core::rules::Rule;
    use crate::db::{AssignInput, ProjectInput};
    use jiff::civil::date;

    const HOUR: i64 = 60 * MIN;

    fn tz() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    /// 9:00 to 11:00 in one program, 11:00 to 11:10 in another.
    fn setup() -> (Db, i64, i64) {
        let db = Db::in_memory().unwrap();
        let project = db
            .save_project(&ProjectInput {
                id: None,
                client_id: None,
                name: "Shop".into(),
                color: "ochre".into(),
                rate_minor: Some(6_000),
                currency: "EUR".into(),
                billable: true,
                budget_kind: "none".into(),
                budget_value: 0,
                budget_period: "total".into(),
                rounding: Rounding { minutes: 15, ..Rounding::default() },
                archived: false,
                reprice: false,
            })
            .unwrap();
        let nine = bounds(date(2026, 5, 4), &tz()).0 + 9 * HOUR;
        let open = |id, start, app: &str| Op::Open {
            id,
            kind: Kind::Active,
            start,
            end: start + MIN,
            focus: Some(Focus {
                app: app.into(),
                title: "Shop".into(),
                ..Focus::default()
            }),
        };
        db.apply_ops(&[
            open(1, nine, "code.exe"),
            Op::SetEnd { id: 1, end: nine + 2 * HOUR },
            open(2, nine + 2 * HOUR, "other.exe"),
            Op::SetEnd { id: 2, end: nine + 2 * HOUR + 10 * MIN },
        ])
        .unwrap();
        (db, project, nine)
    }

    fn rule(db: &Db, project_id: i64, auto: bool) -> i64 {
        db.save_rule(&Rule {
            project_id,
            app: Some("code.exe".into()),
            enabled: true,
            auto,
            ..Rule::default()
        })
        .unwrap();
        db.rules().unwrap().last().unwrap().id
    }

    #[test]
    fn rules_assign_only_when_allowed_and_what_is_undone_stays_undone() {
        let (db, project, nine) = setup();
        let g = Grouping::default();
        let id = rule(&db, project, false);
        assert_eq!(settle(&db, g, nine + 9 * HOUR, &tz()).unwrap(), 0);
        let mut r = db.rules().unwrap().remove(0);
        r.auto = true;
        db.save_rule(&r).unwrap();
        // Still working in it.
        assert_eq!(settle(&db, g, nine + 2 * HOUR + MIN, &tz()).unwrap(), 0);
        assert_eq!(settle(&db, g, nine + 9 * HOUR, &tz()).unwrap(), 1);
        let e = db.entries(0, i64::MAX).unwrap();
        assert_eq!((e.len(), e[0].start, e[0].end, e[0].by_rule), (1, nine, nine + 2 * HOUR, Some(id)));
        assert_eq!(db.rules().unwrap()[0].hits, 0);
        assert_eq!(settle(&db, g, nine + 9 * HOUR, &tz()).unwrap(), 0);
        db.undo().unwrap();
        assert!(db.entries(0, i64::MAX).unwrap().is_empty());
        assert_eq!(settle(&db, g, nine + 9 * HOUR, &tz()).unwrap(), 0);
    }

    #[test]
    fn a_correction_makes_the_rule_ask_again() {
        let (db, project, nine) = setup();
        rule(&db, project, true);
        settle(&db, Grouping::default(), nine + 9 * HOUR, &tz()).unwrap();
        let e = db.entries(0, i64::MAX).unwrap().remove(0);
        let other = ProjectInput {
            id: None,
            client_id: None,
            name: "Other".into(),
            color: "slate".into(),
            rate_minor: None,
            currency: "EUR".into(),
            billable: true,
            budget_kind: "none".into(),
            budget_value: 0,
            budget_period: "total".into(),
            rounding: Rounding { minutes: 15, ..Rounding::default() },
            archived: false,
            reprice: false,
        };
        let other = db.save_project(&other).unwrap();
        db.assign(&[AssignInput {
            start: e.start,
            end: e.end,
            project_id: Some(other),
            ..AssignInput::default()
        }])
        .unwrap();
        let r = db.rules().unwrap().remove(0);
        assert_eq!((r.auto, r.misses), (false, 1));
        assert_eq!(db.entries(0, i64::MAX).unwrap()[0].by_rule, None);
    }

    #[test]
    fn waiting_turns_into_earned_and_guesses_are_measured() {
        let (db, project, nine) = setup();
        rule(&db, project, false);
        let g = Grouping::default();
        let d = date(2026, 5, 4);
        let eur = |minor| vec![Money { currency: "EUR".into(), minor }];
        let w = range(&db, g, d, d, &tz()).unwrap();
        assert_eq!((w.earned.clone(), w.waiting), (vec![], eur(12_000)));
        assert_eq!(open_today(&db, g, d, &tz()).unwrap(), (130 * MIN, 2));

        db.save_guess("2026-05-04", Some(90 * MIN)).unwrap();
        // Not compared before the whole day is reviewed.
        let give = |start, end| AssignInput { start, end, project_id: Some(project), ..AssignInput::default() };
        db.assign(&[give(nine, nine + 2 * HOUR)]).unwrap();
        assert_eq!(proof(&db, None, &tz()).unwrap().days, 0);
        db.assign(&[AssignInput { project_id: None, ..give(nine + 2 * HOUR, nine + 130 * MIN) }]).unwrap();
        let p = proof(&db, None, &tz()).unwrap();
        assert_eq!((p.days, p.guess_ms, p.billable_ms, p.found), (1, 90 * MIN, 120 * MIN, eur(3_000)));
        assert_eq!(p.total, eur(12_000));
        let w = range(&db, g, d, d, &tz()).unwrap();
        assert_eq!((w.earned, w.waiting, w.small_count), (eur(12_000), vec![], 0));

        // A guess that was too high counts against, not as nothing.
        db.save_guess("2026-05-04", Some(150 * MIN)).unwrap();
        assert_eq!(proof(&db, None, &tz()).unwrap().found, eur(-3_000));
        assert!(db.save_guess("2026-05-04", Some(25 * HOUR)).is_err());
    }

    #[test]
    fn small_pieces_that_touch_are_one() {
        let (db, project, nine) = setup();
        let give = |from: i64, to: i64| AssignInput {
            start: nine + from * MIN,
            end: nine + to * MIN,
            project_id: Some(project),
            ..AssignInput::default()
        };
        db.assign(&[give(0, 10), give(10, 20), give(40, 46)]).unwrap();
        let d = date(2026, 5, 4);
        let w = range(&db, Grouping::default(), d, d, &tz()).unwrap();
        assert_eq!((w.small_count, w.small[0].minor), (1, 600));
    }
}
