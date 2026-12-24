// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::Db;
use crate::error::Result;

const KEEP_GROUPS: i64 = 100;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoState {
    pub undo: Option<String>,
    pub redo: Option<String>,
}

pub fn reset(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "DELETE FROM undo_log; DELETE FROM undo_groups; UPDATE undo_state SET stack='off', grp=0;",
    )
}

impl Db {
    /// Runs `f` as one step the user can undo. Fails as a whole or not at all.
    pub fn change<T>(
        &self,
        label: &str,
        f: impl FnOnce(&Connection) -> Result<T>,
    ) -> Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM undo_log WHERE stack='redo';
             DELETE FROM undo_groups WHERE stack='redo';
             UPDATE undo_state SET stack='undo', grp=grp+1;",
        )?;
        let out = f(&tx)?;
        tx.execute(
            "INSERT INTO undo_groups SELECT grp, 'undo', ?1 FROM undo_state
             WHERE EXISTS (SELECT 1 FROM undo_log WHERE stack='undo' AND grp=undo_state.grp)",
            [label],
        )?;
        tx.execute_batch(&format!(
            "DELETE FROM undo_log WHERE grp <= (SELECT grp FROM undo_state) - {KEEP_GROUPS};
             DELETE FROM undo_groups WHERE grp <= (SELECT grp FROM undo_state) - {KEEP_GROUPS};
             UPDATE undo_state SET stack='off';"
        ))?;
        tx.commit()?;
        Ok(out)
    }

    pub fn undo(&self) -> Result<Option<String>> {
        self.replay("undo", "redo")
    }

    pub fn redo(&self) -> Result<Option<String>> {
        self.replay("redo", "undo")
    }

    fn replay(&self, from: &str, to: &str) -> Result<Option<String>> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        // Redo groups were pushed in undo order, so the newest row comes first.
        let top: Option<(i64, String)> = tx
            .query_row(
                "SELECT grp, label FROM undo_groups WHERE stack=?1 ORDER BY rowid DESC LIMIT 1",
                [from],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((grp, label)) = top else {
            return Ok(None);
        };
        tx.execute_batch("PRAGMA defer_foreign_keys=ON")?;
        let steps: Vec<String> = tx
            .prepare("SELECT sql FROM undo_log WHERE stack=?1 AND grp=?2 ORDER BY seq DESC")?
            .query_map(params![from, grp], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let next: i64 = tx.query_row("SELECT grp FROM undo_state", [], |r| r.get(0))?;
        tx.execute("UPDATE undo_state SET stack=?1, grp=?2", params![to, grp])?;
        for sql in steps {
            tx.execute(&sql, [])?;
        }
        tx.execute("DELETE FROM undo_log WHERE stack=?1 AND grp=?2", params![from, grp])?;
        tx.execute("DELETE FROM undo_groups WHERE stack=?1 AND grp=?2", params![from, grp])?;
        tx.execute("INSERT INTO undo_groups VALUES(?1, ?2, ?3)", params![grp, to, label])?;
        tx.execute("UPDATE undo_state SET stack='off', grp=?1", [next])?;
        tx.commit()?;
        Ok(Some(label))
    }

    pub fn undo_state(&self) -> Result<UndoState> {
        let conn = self.lock();
        let top = |stack: &str| {
            conn.query_row(
                "SELECT label FROM undo_groups WHERE stack=?1 ORDER BY rowid DESC LIMIT 1",
                [stack],
                |r| r.get(0),
            )
            .optional()
        };
        Ok(UndoState {
            undo: top("undo")?,
            redo: top("redo")?,
        })
    }
}

impl Db {
    pub fn clear_undo(&self) -> Result<()> {
        reset(&self.lock())?;
        Ok(())
    }
}
