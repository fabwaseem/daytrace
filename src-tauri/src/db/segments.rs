// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use rusqlite::{Connection, Row, params};

use super::Db;
use crate::core::blocks::Activity;
use crate::core::coverage::Coverage;
use crate::core::day::clip;
use crate::core::engine::{Kind, Op, SegId};
use crate::error::Result;

fn read(r: &Row<'_>) -> rusqlite::Result<Activity> {
    let kind: String = r.get(0)?;
    Ok(Activity {
        kind: Kind::parse(&kind).unwrap_or(Kind::Idle),
        start: r.get(1)?,
        end: r.get(2)?,
        app: r.get(3)?,
        app_name: r.get(4)?,
        title: r.get(5)?,
        domain: r.get(6)?,
    })
}

/// Segments touching `[lo, hi)`. Because segments never overlap, only the last
/// one starting before `lo` can reach into the range.
const TOUCHING: &str = "start < ?2 AND start >= COALESCE((SELECT start FROM segments WHERE start <= ?1 ORDER BY start DESC LIMIT 1), ?1) AND end > ?1";

impl Db {
    /// Applies the engine's instructions in one transaction.
    pub fn apply_ops(&self, ops: &[Op]) -> Result<()> {
        if ops.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        for op in ops {
            match op {
                Op::Open {
                    id,
                    kind,
                    start,
                    end,
                    focus,
                } => {
                    let f = focus.clone().unwrap_or_default();
                    tx.prepare_cached(
                        "INSERT INTO segments(id,kind,start,end,app,app_name,title,domain) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    )?
                    .execute(params![
                        id,
                        kind.as_str(),
                        start,
                        end,
                        f.app,
                        f.app_name,
                        f.title,
                        f.domain
                    ])?;
                }
                Op::SetEnd { id, end } => {
                    tx.prepare_cached("UPDATE segments SET end=?2 WHERE id=?1")?
                        .execute(params![id, end])?;
                }
                Op::Delete { id } => {
                    tx.prepare_cached("DELETE FROM segments WHERE id=?1")?
                        .execute([id])?;
                }
                Op::ClockChanged { at, delta_ms } => {
                    tx.execute(
                        "INSERT INTO clock_changes(at, delta_ms) VALUES(?1, ?2)",
                        [at, delta_ms],
                    )?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn engine_start(&self) -> Result<(SegId, Coverage)> {
        let conn = self.lock();
        let next: i64 =
            conn.query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM segments", [], |r| r.get(0))?;
        let mut st = conn.prepare("SELECT start, end FROM segments ORDER BY start")?;
        let mut cov = Coverage::default();
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            cov.add(r.get(0)?, r.get(1)?);
        }
        Ok((next, cov))
    }

    /// Activity inside `[lo, hi)`, cut to that range.
    pub fn activities(&self, lo: i64, hi: i64) -> Result<Vec<Activity>> {
        activities_in(&self.lock(), lo, hi)
    }

    /// Time in use inside `[lo, hi)`.
    pub fn active_ms(&self, lo: i64, hi: i64) -> Result<i64> {
        let conn = self.lock();
        let ms = conn
            .prepare_cached(&format!(
                "SELECT COALESCE(SUM(MIN(end, ?2) - MAX(start, ?1)), 0) FROM segments
                 WHERE kind IN ('active','private') AND {TOUCHING}"
            ))?
            .query_row([lo, hi], |r| r.get(0))?;
        Ok(ms)
    }

    /// Removes recorded activity in `[lo, hi)`. Not undoable: it exists so that
    /// people can make something disappear.
    pub fn delete_activity(&self, lo: i64, hi: i64) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        delete_range(&tx, lo, hi)?;
        tx.execute("DELETE FROM clock_changes WHERE at >= ?1 AND at < ?2", [lo, hi])?;
        tx.commit()?;
        // Push the overwrite out of the write-ahead log as well.
        let _ = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        Ok(())
    }
}

fn delete_range(conn: &Connection, lo: i64, hi: i64) -> rusqlite::Result<()> {
    // One segment may contain the whole range: keep both of its ends.
    conn.execute(
        "INSERT INTO segments(kind,start,end,app,app_name,title,domain)
         SELECT kind, -?2, -?1, app, app_name, title, domain FROM segments WHERE start < ?1 AND end > ?2",
        [lo, hi],
    )?;
    let split = conn.changes() > 0;
    let new_id = conn.last_insert_rowid();
    if split {
        let old_end: i64 = conn.query_row(
            "SELECT end FROM segments WHERE start < ?1 AND end > ?2",
            [lo, hi],
            |r| r.get(0),
        )?;
        conn.execute(
            "UPDATE segments SET end=?1 WHERE start < ?1 AND end > ?1",
            [lo],
        )?;
        conn.execute(
            "UPDATE segments SET start=?2, end=?3 WHERE id=?1",
            [new_id, hi, old_end],
        )?;
        return Ok(());
    }
    conn.execute("DELETE FROM segments WHERE start >= ?1 AND end <= ?2", [lo, hi])?;
    conn.execute(
        "UPDATE segments SET end=?1 WHERE start < ?1 AND end > ?1",
        [lo],
    )?;
    conn.execute(
        "UPDATE segments SET start=?1 WHERE start < ?1 AND end > ?1",
        [hi],
    )?;
    Ok(())
}

pub fn activities_in(conn: &Connection, lo: i64, hi: i64) -> Result<Vec<Activity>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT kind,start,end,app,app_name,title,domain FROM segments WHERE {TOUCHING} ORDER BY start"
    ))?;
    let rows = st
        .query_map([lo, hi], read)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|mut a| {
            let (s, e) = clip(a.start, a.end, lo, hi)?;
            a.start = s;
            a.end = e;
            Some(a)
        })
        .collect())
}
