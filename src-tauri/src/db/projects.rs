// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use rusqlite::{Row, params};
use serde::{Deserialize, Serialize};

use super::Db;
use crate::core::reports::{RoundMode, RoundScope, Rounding, amount_minor};
use crate::error::{AppError, Result};

/// Mineral names; the interface tunes the actual colour per theme.
pub const COLORS: &[&str] = &[
    "azurite", "malachite", "ochre", "rhodonite", "lapis", "carnelian", "olivine", "amethyst",
    "slate", "turquoise",
];

pub fn parse_mode(s: &str) -> RoundMode {
    match s {
        "up" => RoundMode::Up,
        "nearest" => RoundMode::Nearest,
        "down" => RoundMode::Down,
        _ => RoundMode::None,
    }
}

pub fn parse_scope(s: &str) -> RoundScope {
    if s == "entry" { RoundScope::Entry } else { RoundScope::Day }
}

fn mode_str(m: RoundMode) -> &'static str {
    match m {
        RoundMode::None => "none",
        RoundMode::Up => "up",
        RoundMode::Nearest => "nearest",
        RoundMode::Down => "down",
    }
}

fn scope_str(s: RoundScope) -> &'static str {
    match s {
        RoundScope::Entry => "entry",
        RoundScope::Day => "day",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub rate_minor: Option<i64>,
    pub currency: String,
    pub archived: bool,
    /// Address and the like, printed on timesheets.
    pub details: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInput {
    pub id: Option<i64>,
    pub name: String,
    pub rate_minor: Option<i64>,
    pub currency: String,
    pub archived: bool,
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub rate_minor: Option<i64>,
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskInput {
    pub id: Option<i64>,
    pub project_id: i64,
    pub name: String,
    pub rate_minor: Option<i64>,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: i64,
    pub client_id: Option<i64>,
    pub name: String,
    pub color: String,
    pub rate_minor: Option<i64>,
    pub currency: String,
    pub billable: bool,
    pub budget_kind: String,
    /// Milliseconds for `hours`, minor units for `money`.
    pub budget_value: i64,
    pub budget_period: String,
    pub budget_used: i64,
    pub rounding: Rounding,
    pub archived: bool,
    pub total_ms: i64,
    pub month_ms: i64,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInput {
    pub id: Option<i64>,
    pub client_id: Option<i64>,
    pub name: String,
    pub color: String,
    pub rate_minor: Option<i64>,
    pub currency: String,
    pub billable: bool,
    pub budget_kind: String,
    pub budget_value: i64,
    pub budget_period: String,
    pub rounding: Rounding,
    pub archived: bool,
    /// Apply the new rate to time already assigned.
    #[serde(default)]
    pub reprice: bool,
}

fn name_ok(name: &str, what: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(AppError::invalid(format!("Give the {what} a name.")));
    }
    if n.chars().count() > 120 {
        return Err(AppError::invalid("Names can be at most 120 characters long."));
    }
    Ok(n.to_string())
}

fn currency_ok(c: &str) -> Result<String> {
    let c = c.trim().to_ascii_uppercase();
    if c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()) {
        Ok(c)
    } else {
        Err(AppError::invalid("Use a three-letter currency code, such as EUR or USD."))
    }
}

fn rate_ok(r: Option<i64>) -> Result<()> {
    if r.is_some_and(|r| !(0..=100_000_000).contains(&r)) {
        return Err(AppError::invalid("The hourly rate must be between 0 and 1,000,000."));
    }
    Ok(())
}

fn read_client(r: &Row<'_>) -> rusqlite::Result<Client> {
    Ok(Client {
        id: r.get(0)?,
        name: r.get(1)?,
        rate_minor: r.get(2)?,
        currency: r.get(3)?,
        archived: r.get(4)?,
        details: r.get(5)?,
    })
}

impl Db {
    pub fn clients(&self) -> Result<Vec<Client>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(
            "SELECT id,name,rate_minor,currency,archived,details FROM clients ORDER BY archived, name COLLATE NOCASE",
        )?;
        Ok(st
            .query_map([], read_client)?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_client(&self, c: &ClientInput) -> Result<i64> {
        let name = name_ok(&c.name, "client")?;
        let currency = currency_ok(&c.currency)?;
        rate_ok(c.rate_minor)?;
        let details = c.details.trim();
        if details.chars().count() > 600 {
            return Err(AppError::invalid("Shorten the client's details to 600 characters."));
        }
        self.change(if c.id.is_some() { "Edit client" } else { "Add client" }, |conn| {
            if let Some(id) = c.id {
                let n = conn.execute(
                    "UPDATE clients SET name=?2,rate_minor=?3,currency=?4,archived=?5,details=?6 WHERE id=?1",
                    params![id, name, c.rate_minor, currency, c.archived, details],
                )?;
                return if n == 0 { Err(AppError::NotFound) } else { Ok(id) };
            }
            conn.execute(
                "INSERT INTO clients(name,rate_minor,currency,archived,details) VALUES(?1,?2,?3,?4,?5)",
                params![name, c.rate_minor, currency, c.archived, details],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn delete_client(&self, id: i64) -> Result<()> {
        self.change("Delete client", |conn| {
            conn.execute("DELETE FROM clients WHERE id=?1", [id])?;
            Ok(())
        })
    }

    /// `[month_lo, month_hi)` is the current month, for monthly budgets.
    pub fn projects(&self, month_lo: i64, month_hi: i64) -> Result<Vec<Project>> {
        let conn = self.lock();
        let tasks: Vec<Task> = conn
            .prepare_cached(
                "SELECT id,project_id,name,rate_minor,archived FROM tasks ORDER BY archived, name COLLATE NOCASE",
            )?
            .query_map([], |r| {
                Ok(Task {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    name: r.get(2)?,
                    rate_minor: r.get(3)?,
                    archived: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut st = conn.prepare_cached(
            "SELECT id,client_id,name,color,rate_minor,currency,billable,budget_kind,budget_value,budget_period,
                    round_mode,round_minutes,round_scope,archived
             FROM projects ORDER BY archived, name COLLATE NOCASE",
        )?;
        let mut list: Vec<Project> = st
            .query_map([], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    client_id: r.get(1)?,
                    name: r.get(2)?,
                    color: r.get(3)?,
                    rate_minor: r.get(4)?,
                    currency: r.get(5)?,
                    billable: r.get(6)?,
                    budget_kind: r.get(7)?,
                    budget_value: r.get(8)?,
                    budget_period: r.get(9)?,
                    budget_used: 0,
                    rounding: Rounding {
                        mode: parse_mode(&r.get::<_, String>(10)?),
                        minutes: r.get(11)?,
                        scope: parse_scope(&r.get::<_, String>(12)?),
                    },
                    archived: r.get(13)?,
                    total_ms: 0,
                    month_ms: 0,
                    tasks: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;

        let mut sums = conn.prepare_cached(
            "SELECT project_id, rate_minor, billable, SUM(end-start),
                    SUM(MAX(0, MIN(end,?2)-MAX(start,?1)))
             FROM entries WHERE project_id IS NOT NULL GROUP BY project_id, rate_minor, billable",
        )?;
        let mut rows = sums.query([month_lo, month_hi])?;
        while let Some(r) = rows.next()? {
            let id: i64 = r.get(0)?;
            let (rate, billable): (i64, bool) = (r.get(1)?, r.get(2)?);
            let (total, month): (i64, i64) = (r.get(3)?, r.get(4)?);
            let Some(p) = list.iter_mut().find(|p| p.id == id) else {
                continue;
            };
            p.total_ms += total;
            p.month_ms += month;
            let used = if p.budget_period == "month" { month } else { total };
            p.budget_used += match p.budget_kind.as_str() {
                "hours" => used,
                "money" if billable => amount_minor(used, rate),
                _ => 0,
            };
        }
        for p in &mut list {
            p.tasks = tasks.iter().filter(|t| t.project_id == p.id).cloned().collect();
        }
        Ok(list)
    }

    pub fn save_project(&self, p: &ProjectInput) -> Result<i64> {
        let name = name_ok(&p.name, "project")?;
        let currency = currency_ok(&p.currency)?;
        rate_ok(p.rate_minor)?;
        if !COLORS.contains(&p.color.as_str()) {
            return Err(AppError::invalid("Choose one of the listed colours."));
        }
        if !["none", "hours", "money"].contains(&p.budget_kind.as_str())
            || !["total", "month"].contains(&p.budget_period.as_str())
            || p.budget_value < 0
        {
            return Err(AppError::invalid("The budget must be a positive number of hours or an amount."));
        }
        if !(1..=240).contains(&p.rounding.minutes) {
            return Err(AppError::invalid("Rounding steps can be 1 to 240 minutes."));
        }
        self.change(if p.id.is_some() { "Edit project" } else { "Add project" }, |conn| {
            let values = params![
                p.id,
                p.client_id,
                name,
                p.color,
                p.rate_minor,
                currency,
                p.billable,
                p.budget_kind,
                p.budget_value,
                p.budget_period,
                mode_str(p.rounding.mode),
                p.rounding.minutes,
                scope_str(p.rounding.scope),
                p.archived
            ];
            let Some(id) = p.id else {
                conn.execute(
                    "INSERT INTO projects(id,client_id,name,color,rate_minor,currency,billable,budget_kind,budget_value,budget_period,round_mode,round_minutes,round_scope,archived)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                    values,
                )?;
                return Ok(conn.last_insert_rowid());
            };
            let n = conn.execute(
                "UPDATE projects SET client_id=?2,name=?3,color=?4,rate_minor=?5,currency=?6,billable=?7,budget_kind=?8,budget_value=?9,
                   budget_period=?10,round_mode=?11,round_minutes=?12,round_scope=?13,archived=?14 WHERE id=?1",
                values,
            )?;
            if n == 0 {
                return Err(AppError::NotFound);
            }
            if p.reprice {
                conn.execute(
                    "UPDATE entries SET currency=?2, rate_minor=COALESCE(
                       (SELECT rate_minor FROM tasks WHERE id=entries.task_id), ?3,
                       (SELECT rate_minor FROM clients WHERE id=?4), 0)
                     WHERE project_id=?1",
                    params![id, currency, p.rate_minor, p.client_id],
                )?;
            }
            Ok(id)
        })
    }

    /// Deletes the project with its entries, tasks and rules. Undo brings all back.
    pub fn delete_project(&self, id: i64) -> Result<()> {
        self.change("Delete project", |conn| {
            conn.execute("DELETE FROM projects WHERE id=?1", [id])?;
            Ok(())
        })
    }

    pub fn save_task(&self, t: &TaskInput) -> Result<i64> {
        let name = name_ok(&t.name, "task")?;
        rate_ok(t.rate_minor)?;
        self.change(if t.id.is_some() { "Edit task" } else { "Add task" }, |conn| {
            if let Some(id) = t.id {
                let n = conn.execute(
                    "UPDATE tasks SET name=?2,rate_minor=?3,archived=?4 WHERE id=?1",
                    params![id, name, t.rate_minor, t.archived],
                )?;
                return if n == 0 { Err(AppError::NotFound) } else { Ok(id) };
            }
            conn.execute(
                "INSERT INTO tasks(project_id,name,rate_minor,archived) VALUES(?1,?2,?3,?4)",
                params![t.project_id, name, t.rate_minor, t.archived],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    pub fn delete_task(&self, id: i64) -> Result<()> {
        self.change("Delete task", |conn| {
            conn.execute("DELETE FROM tasks WHERE id=?1", [id])?;
            Ok(())
        })
    }
}
