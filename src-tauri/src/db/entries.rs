// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::Db;
use super::projects::{parse_mode, parse_scope};
use super::segments::activities_in;
use crate::core::engine::Kind;
use crate::core::reports::{EntryRow, Rounding};
use crate::core::rules::{Rule, best_match, learn};
use crate::error::{AppError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub start: i64,
    pub end: i64,
    /// `None` means reviewed and not work.
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    pub note: String,
    pub billable: bool,
    pub rate_minor: i64,
    pub currency: String,
    /// The rule that made this entry by itself.
    pub by_rule: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignInput {
    pub start: i64,
    pub end: i64,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    #[serde(default)]
    pub note: String,
    pub billable: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPatch {
    pub start: i64,
    pub end: i64,
    pub project_id: Option<i64>,
    pub task_id: Option<i64>,
    pub note: String,
    pub billable: bool,
}

/// A stretch that a rule assigns by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleAssign {
    pub start: i64,
    pub end: i64,
    pub project_id: i64,
    pub task_id: Option<i64>,
    pub rule: i64,
}

const COLS: &str = "id,start,end,project_id,task_id,note,billable,rate_minor,currency,by_rule";
const LONGEST_MS: i64 = 48 * 3_600_000;

fn read(r: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        start: r.get(1)?,
        end: r.get(2)?,
        project_id: r.get(3)?,
        task_id: r.get(4)?,
        note: r.get(5)?,
        billable: r.get(6)?,
        rate_minor: r.get(7)?,
        currency: r.get(8)?,
        by_rule: r.get(9)?,
    })
}

struct Price {
    rate_minor: i64,
    currency: String,
    billable: bool,
}

fn price(conn: &Connection, project: Option<i64>, task: Option<i64>) -> Result<Price> {
    let Some(p) = project else {
        return Ok(Price {
            rate_minor: 0,
            currency: String::new(),
            billable: false,
        });
    };
    if let Some(t) = task {
        let belongs = conn
            .query_row("SELECT 1 FROM tasks WHERE id=?1 AND project_id=?2", [t, p], |_| Ok(()))
            .optional()?;
        if belongs.is_none() {
            return Err(AppError::invalid("That task belongs to another project. Choose a task from this one."));
        }
    }
    conn.query_row(
        "SELECT COALESCE((SELECT rate_minor FROM tasks WHERE id=?2), p.rate_minor, c.rate_minor, 0), p.currency, p.billable
         FROM projects p LEFT JOIN clients c ON c.id=p.client_id WHERE p.id=?1",
        params![p, task],
        |r| {
            Ok(Price {
                rate_minor: r.get(0)?,
                currency: r.get(1)?,
                billable: r.get(2)?,
            })
        },
    )
    .optional()?
    .ok_or(AppError::NotFound)
}

fn check_range(start: i64, end: i64) -> Result<()> {
    if end <= start {
        return Err(AppError::invalid("The end must be after the start."));
    }
    if end - start > LONGEST_MS {
        return Err(AppError::invalid("One entry can be at most 48 hours long. Split it into several."));
    }
    Ok(())
}

/// Frees `[lo, hi)` by shortening, splitting or removing what is there.
fn make_room(conn: &Connection, lo: i64, hi: i64, except: i64) -> rusqlite::Result<()> {
    let around: Option<Entry> = conn
        .query_row(
            &format!("SELECT {COLS} FROM entries WHERE start < ?1 AND end > ?2 AND id <> ?3"),
            [lo, hi, except],
            read,
        )
        .optional()?;
    conn.execute(
        "DELETE FROM entries WHERE start >= ?1 AND end <= ?2 AND id <> ?3",
        [lo, hi, except],
    )?;
    conn.execute(
        "UPDATE entries SET end=?1 WHERE start < ?1 AND end > ?1 AND id <> ?2",
        [lo, except],
    )?;
    conn.execute(
        "UPDATE entries SET start=?1 WHERE start < ?1 AND start >= ?2 AND end > ?1 AND id <> ?3",
        [hi, lo, except],
    )?;
    if let Some(e) = around {
        conn.execute(
            "INSERT INTO entries(start,end,project_id,task_id,note,billable,rate_minor,currency,by_rule) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![hi, e.end, e.project_id, e.task_id, e.note, e.billable, e.rate_minor, e.currency, e.by_rule],
        )?;
    }
    Ok(())
}

impl Db {
    pub fn entries(&self, lo: i64, hi: i64) -> Result<Vec<Entry>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(&format!(
            "SELECT {COLS} FROM entries WHERE start < ?2 AND end > ?1 ORDER BY start"
        ))?;
        Ok(st
            .query_map([lo, hi], read)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Gives stretches of time to projects as one undoable step. Whatever was
    /// assigned there before is replaced, so time is never booked twice.
    pub fn assign(&self, items: &[AssignInput]) -> Result<usize> {
        for i in items {
            check_range(i.start, i.end)?;
        }
        let label = if items.len() == 1 { "Assign time" } else { "Assign several blocks" };
        self.change(label, |conn| {
            for i in items {
                let p = price(conn, i.project_id, i.task_id)?;
                make_room(conn, i.start, i.end, 0)?;
                conn.execute(
                    "INSERT INTO entries(start,end,project_id,task_id,note,billable,rate_minor,currency) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![
                        i.start,
                        i.end,
                        i.project_id,
                        i.task_id,
                        i.note.trim(),
                        i.billable.unwrap_or(p.billable) && i.project_id.is_some(),
                        p.rate_minor,
                        p.currency
                    ],
                )?;
                if let Some(project) = i.project_id {
                    learn_from(conn, i.start, i.end, project, i.task_id)?;
                }
            }
            Ok(items.len())
        })
    }

    /// What rules may assign without asking, as one undoable step. Only free time
    /// is taken. Rules do not grow surer by agreeing with themselves.
    pub fn assign_by_rules(&self, day: &str, items: &[RuleAssign]) -> Result<usize> {
        if items.is_empty() {
            return Ok(0);
        }
        self.change("Assign by rules", |conn| {
            for i in items {
                let p = price(conn, Some(i.project_id), i.task_id)?;
                conn.execute(
                    "INSERT INTO entries(start,end,project_id,task_id,note,billable,rate_minor,currency,by_rule) VALUES(?1,?2,?3,?4,'',?5,?6,?7,?8)",
                    params![i.start, i.end, i.project_id, i.task_id, p.billable, p.rate_minor, p.currency, i.rule],
                )?;
                conn.execute(
                    "INSERT INTO settled(day,rule,until) VALUES(?1,?2,?3)
                     ON CONFLICT(day,rule) DO UPDATE SET until=max(until, excluded.until)",
                    params![day, i.rule, i.end],
                )?;
            }
            Ok(items.len())
        })
    }

    /// Until when each rule has already assigned this day.
    pub fn settled(&self, day: &str) -> Result<std::collections::HashMap<i64, i64>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached("SELECT rule, until FROM settled WHERE day=?1")?;
        Ok(st
            .query_map([day], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Rate, currency and whether time there is billable.
    pub fn price_of(&self, project: i64, task: Option<i64>) -> Result<(i64, String, bool)> {
        let p = price(&self.lock(), Some(project), task)?;
        Ok((p.rate_minor, p.currency, p.billable))
    }

    pub fn save_guess(&self, day: &str, ms: Option<i64>) -> Result<()> {
        if ms.is_some_and(|m| !(0..=24 * 3_600_000).contains(&m)) {
            return Err(AppError::invalid("Give a number of hours between 0 and 24."));
        }
        self.lock().execute(
            "INSERT INTO guesses(day,ms) VALUES(?1,?2) ON CONFLICT(day) DO UPDATE SET ms=excluded.ms",
            params![day, ms],
        )?;
        Ok(())
    }

    pub fn guesses(&self) -> Result<Vec<(String, Option<i64>)>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached("SELECT day, ms FROM guesses ORDER BY day")?;
        Ok(st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn update_entry(&self, id: i64, p: &EntryPatch) -> Result<()> {
        check_range(p.start, p.end)?;
        self.change("Edit entry", |conn| {
            let old = conn
                .query_row(&format!("SELECT {COLS} FROM entries WHERE id=?1"), [id], read)
                .optional()?
                .ok_or(AppError::NotFound)?;
            let same_price = old.project_id == p.project_id && old.task_id == p.task_id;
            let new = price(conn, p.project_id, p.task_id)?;
            let (rate, currency) = if same_price {
                (old.rate_minor, old.currency)
            } else {
                (new.rate_minor, new.currency)
            };
            make_room(conn, p.start, p.end, id)?;
            conn.execute(
                "UPDATE entries SET start=?2,end=?3,project_id=?4,task_id=?5,note=?6,billable=?7,rate_minor=?8,currency=?9,by_rule=NULL WHERE id=?1",
                params![id, p.start, p.end, p.project_id, p.task_id, p.note.trim(), p.billable && p.project_id.is_some(), rate, currency],
            )?;
            if let Some(project) = p.project_id
                && !same_price
            {
                learn_from(conn, p.start, p.end, project, p.task_id)?;
            }
            Ok(())
        })
    }

    pub fn delete_entry(&self, id: i64) -> Result<()> {
        self.change("Remove entry", |conn| {
            match conn.execute("DELETE FROM entries WHERE id=?1", [id])? {
                0 => Err(AppError::NotFound),
                _ => Ok(()),
            }
        })
    }

    /// Everything needed to bill `[lo, hi)`. Entries reaching over the edges come
    /// whole; the report cuts them by day.
    pub fn report_rows(&self, lo: i64, hi: i64) -> Result<Vec<EntryRow>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(
            "SELECT e.start, e.end, p.id, p.name, p.color, c.id, COALESCE(c.name,''), t.id, COALESCE(t.name,''),
                    e.note, e.billable, e.rate_minor, e.currency, p.round_mode, p.round_minutes, p.round_scope
             FROM entries e JOIN projects p ON p.id=e.project_id
             LEFT JOIN clients c ON c.id=p.client_id LEFT JOIN tasks t ON t.id=e.task_id
             WHERE e.start < ?2 AND e.end > ?1 ORDER BY e.start",
        )?;
        Ok(st
            .query_map([lo, hi], |r| {
                Ok(EntryRow {
                    start: r.get(0)?,
                    end: r.get(1)?,
                    project_id: r.get(2)?,
                    project: r.get(3)?,
                    color: r.get(4)?,
                    client_id: r.get(5)?,
                    client: r.get(6)?,
                    task_id: r.get(7)?,
                    task: r.get(8)?,
                    note: r.get(9)?,
                    billable: r.get(10)?,
                    rate_minor: r.get(11)?,
                    currency: r.get(12)?,
                    rounding: Rounding {
                        mode: parse_mode(&r.get::<_, String>(13)?),
                        minutes: r.get(14)?,
                        scope: parse_scope(&r.get::<_, String>(15)?),
                    },
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn rules(&self) -> Result<Vec<Rule>> {
        rules_in(&self.lock())
    }

    pub fn save_rule(&self, r: &Rule) -> Result<()> {
        let clean = |s: &Option<String>| {
            s.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let (app, title) = (clean(&r.app).map(|a| a.to_lowercase()), clean(&r.title_contains));
        let domain = clean(&r.domain).map(|d| {
            d.trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_start_matches("www.")
                .split('/')
                .next()
                .unwrap_or_default()
                .to_lowercase()
        });
        if app.is_none() && title.is_none() && domain.is_none() {
            return Err(AppError::invalid("Give the rule at least one thing to match: a program, a website or words in the title."));
        }
        self.change(if r.id == 0 { "Add rule" } else { "Edit rule" }, |conn| {
            price(conn, Some(r.project_id), r.task_id)?;
            // A rule edited by hand is the user's own from then on.
            if r.id == 0 {
                conn.execute(
                    "INSERT INTO rules(project_id,task_id,app,domain,title_contains,learned,enabled,hits,misses,auto) VALUES(?1,?2,?3,?4,?5,0,?6,0,0,?7)",
                    params![r.project_id, r.task_id, app, domain, title, r.enabled, r.auto],
                )?;
            } else {
                let n = conn.execute(
                    "UPDATE rules SET project_id=?2,task_id=?3,app=?4,domain=?5,title_contains=?6,enabled=?7,auto=?8,
                       learned = CASE WHEN project_id=?2 AND task_id IS ?3 AND app IS ?4 AND domain IS ?5 AND title_contains IS ?6 THEN learned ELSE 0 END
                     WHERE id=?1",
                    params![r.id, r.project_id, r.task_id, app, domain, title, r.enabled, r.auto],
                )?;
                if n == 0 {
                    return Err(AppError::NotFound);
                }
            }
            Ok(())
        })
    }

    pub fn delete_rule(&self, id: i64) -> Result<()> {
        self.change("Delete rule", |conn| {
            conn.execute("DELETE FROM rules WHERE id=?1", [id])?;
            Ok(())
        })
    }
}

fn rules_in(conn: &Connection) -> Result<Vec<Rule>> {
    let mut st = conn.prepare_cached(
        "SELECT r.id,r.project_id,r.task_id,r.app,r.domain,r.title_contains,r.learned,r.enabled AND NOT p.archived,r.hits,r.misses,r.auto
         FROM rules r JOIN projects p ON p.id=r.project_id ORDER BY r.id",
    )?;
    Ok(st
        .query_map([], |r| {
            Ok(Rule {
                id: r.get(0)?,
                project_id: r.get(1)?,
                task_id: r.get(2)?,
                app: r.get(3)?,
                domain: r.get(4)?,
                title_contains: r.get(5)?,
                learned: r.get(6)?,
                enabled: r.get(7)?,
                hits: r.get(8)?,
                misses: r.get(9)?,
                auto: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// Strengthens rules that agree with the user, weakens those that do not, and
/// adds one when the activity has something distinctive.
fn learn_from(conn: &Connection, lo: i64, hi: i64, project: i64, task: Option<i64>) -> Result<()> {
    let acts: Vec<_> = activities_in(conn, lo, hi)?
        .into_iter()
        .filter(|a| a.kind == Kind::Active)
        .collect();
    let rules = rules_in(conn)?;

    // Judge the one rule that decided most of this stretch.
    let mut votes = std::collections::HashMap::new();
    for a in &acts {
        if let Some(r) = best_match(&rules, a) {
            *votes.entry(r.id).or_insert(0i64) += a.ms();
        }
    }
    let judged = votes
        .into_iter()
        .max_by_key(|(id, ms)| (*ms, -id))
        .and_then(|(id, _)| rules.iter().find(|r| r.id == id));
    if let Some(r) = judged {
        let right = r.project_id == project;
        // One correction, and a rule that assigned by itself asks again.
        let set = if right { "hits=hits+1" } else { "misses=misses+1, auto=0" };
        conn.execute(&format!("UPDATE rules SET {set} WHERE id=?1"), [r.id])?;
        if right {
            return Ok(());
        }
    }

    let Some(sig) = learn(&acts) else {
        return Ok(());
    };
    let known: Option<i64> = conn
        .query_row(
            "SELECT id FROM rules WHERE project_id=?1 AND app IS ?2 AND domain IS ?3 AND title_contains IS ?4",
            params![project, sig.app, sig.domain, sig.title_contains],
            |r| r.get(0),
        )
        .optional()?;
    match known {
        Some(id) => {
            conn.execute("UPDATE rules SET hits=hits+1 WHERE id=?1", [id])?;
        }
        None => {
            conn.execute(
                "INSERT INTO rules(project_id,task_id,app,domain,title_contains,learned,enabled,hits,misses) VALUES(?1,?2,?3,?4,?5,1,1,1,0)",
                params![project, task, sig.app, sig.domain, sig.title_contains],
            )?;
        }
    }
    Ok(())
}
