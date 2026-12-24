// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Timesheets that went out, and which minutes were on them.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use super::Db;
use crate::core::coverage::Coverage;
use crate::error::{AppError, Result};

pub struct SheetRow {
    pub id: i64,
    pub client_id: Option<i64>,
    pub client: String,
    pub from: String,
    pub to: String,
    pub created_at: i64,
    /// Everything needed to print it again. `None` when it was made elsewhere.
    pub content: Option<String>,
    pub ranges: Vec<(i64, i64)>,
}

pub struct NewSheet<'a> {
    pub client_id: Option<i64>,
    pub client: &'a str,
    pub from: String,
    pub to: String,
    pub created_at: i64,
    pub content: Option<String>,
    pub ranges: &'a [(i64, i64)],
}

/// Day, project and task; the task is 0 when there is none.
pub type LineKey = (String, i64, i64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftLine {
    /// `None` keeps the suggested text.
    pub text: Option<String>,
    pub included: bool,
}

impl Db {
    pub fn sheets(&self) -> Result<Vec<SheetRow>> {
        let conn = self.lock();
        let mut ranges: HashMap<i64, Vec<(i64, i64)>> = HashMap::new();
        let mut st = conn.prepare_cached("SELECT sheet_id,start,end FROM sheet_ranges ORDER BY start")?;
        for r in st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))? {
            let (id, range) = r?;
            ranges.entry(id).or_default().push(range);
        }
        let mut st = conn.prepare_cached(
            "SELECT s.id,c.id,s.client,s.from_day,s.to_day,s.created_at,s.content
             FROM sheets s LEFT JOIN clients c ON c.id=s.client_id ORDER BY s.created_at DESC, s.id DESC",
        )?;
        Ok(st
            .query_map([], |r| {
                let id = r.get(0)?;
                Ok(SheetRow {
                    id,
                    client_id: r.get(1)?,
                    client: r.get(2)?,
                    from: r.get(3)?,
                    to: r.get(4)?,
                    created_at: r.get(5)?,
                    content: r.get(6)?,
                    ranges: ranges.remove(&id).unwrap_or_default(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn sheet_content(&self, id: i64) -> Result<Option<String>> {
        self.lock()
            .query_row("SELECT content FROM sheets WHERE id=?1", [id], |r| r.get(0))
            .optional()?
            .ok_or(AppError::NotFound)
    }

    /// Records a sheet as sent. Refuses minutes that are already on one for the
    /// same client, so nothing can be billed twice.
    pub fn add_sheet(&self, s: &NewSheet<'_>) -> Result<i64> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let sent: Vec<(i64, i64)> = tx
            .prepare_cached(
                "SELECT r.start, r.end FROM sheet_ranges r JOIN sheets s ON s.id=r.sheet_id
                 LEFT JOIN clients c ON c.id=s.client_id WHERE c.id IS ?1",
            )?
            .query_map([s.client_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let sent = Coverage::from_ranges(sent);
        if s.ranges.iter().any(|&(a, b)| sent.free_within(a, b) != [(a, b)]) {
            return Err(AppError::invalid(
                "Part of this time is already on another timesheet. Open the screen again to see what is left.",
            ));
        }
        tx.execute(
            "INSERT INTO sheets(client_id,client,from_day,to_day,created_at,content) VALUES(?1,?2,?3,?4,?5,?6)",
            params![s.client_id, s.client, s.from, s.to, s.created_at, s.content],
        )?;
        let id = tx.last_insert_rowid();
        for (a, b) in s.ranges {
            tx.execute("INSERT INTO sheet_ranges(sheet_id,start,end) VALUES(?1,?2,?3)", [id, *a, *b])?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn delete_sheet(&self, id: i64) -> Result<()> {
        match self.lock().execute("DELETE FROM sheets WHERE id=?1", [id])? {
            0 => Err(AppError::NotFound),
            _ => Ok(()),
        }
    }

    pub fn draft_lines(&self) -> Result<HashMap<LineKey, DraftLine>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached("SELECT day,project_id,task_id,text,included FROM draft_lines")?;
        Ok(st
            .query_map([], |r| {
                Ok((
                    (r.get(0)?, r.get(1)?, r.get(2)?),
                    DraftLine {
                        text: r.get(3)?,
                        included: r.get(4)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_draft_line(&self, k: &LineKey, d: &DraftLine) -> Result<()> {
        if d.text.as_ref().is_some_and(|t| t.chars().count() > 500) {
            return Err(AppError::invalid("Shorten the description to 500 characters."));
        }
        let conn = self.lock();
        if d.text.is_none() && d.included {
            conn.execute(
                "DELETE FROM draft_lines WHERE day=?1 AND project_id=?2 AND task_id=?3",
                params![k.0, k.1, k.2],
            )?;
        } else {
            conn.execute(
                "INSERT INTO draft_lines(day,project_id,task_id,text,included) VALUES(?1,?2,?3,?4,?5)
                 ON CONFLICT(day,project_id,task_id) DO UPDATE SET text=excluded.text, included=excluded.included",
                params![k.0, k.1, k.2, d.text, d.included],
            )?;
        }
        Ok(())
    }
}
