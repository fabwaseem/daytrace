// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Encrypted storage. One connection behind a mutex: the recorder writes a few
//! rows every ten seconds and the interface reads one day at a time.

mod entries;
mod misc;
mod projects;
mod schema;
mod segments;
mod sheets;
mod undo;

pub use entries::{AssignInput, Entry, EntryPatch, RuleAssign};
pub use misc::{AppPref, Calendar, CalendarEvent, ClockChange, Excluded, FocusSession};
pub use projects::{Client, ClientInput, Project, ProjectInput, Task, TaskInput};
pub use sheets::{DraftLine, LineKey, NewSheet, SheetRow};
pub use undo::UndoState;

use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use zeroize::Zeroizing;

use crate::error::{AppError, Result};

pub const KEY_LEN: usize = 32;
pub type Key = Zeroizing<[u8; KEY_LEN]>;

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path, key: &Key) -> Result<Self> {
        let conn = Connection::open(path)?;
        apply_key(&conn, key)?;
        // The first real read is where a wrong key shows.
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))
            .map_err(|e| match e.sqlite_error_code() {
                Some(rusqlite::ErrorCode::NotADatabase) => AppError::WrongKey,
                _ => AppError::Db(e),
            })?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::prepare(conn)
    }

    /// Used for sample data and tests. Lives in memory only.
    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        // Deleted activity is overwritten, not just unlinked.
        conn.pragma_update(None, "secure_delete", true)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&mut conn)?;
        undo::reset(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic elsewhere cannot leave a transaction open: rusqlite rolls back
        // on drop. The connection is still good.
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes everything into the main file so it can be copied.
    pub fn checkpoint(&self) -> Result<()> {
        self.lock()
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Checks that a file opens with this key and is intact, without changing it.
    pub fn verify_file(path: &Path, key: &Key) -> Result<()> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        apply_key(&conn, key)?;
        let ok: String = conn
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .map_err(|_| AppError::WrongKey)?;
        if ok == "ok" {
            Ok(())
        } else {
            Err(AppError::invalid(
                "The copied database did not pass its integrity check. Your original data was left where it is.",
            ))
        }
    }
}

fn apply_key(conn: &Connection, key: &Key) -> Result<()> {
    let hex: Zeroizing<String> =
        Zeroizing::new(key.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let sql = Zeroizing::new(format!("PRAGMA key = \"x'{}'\"", hex.as_str()));
    conn.execute_batch(&sql)?;
    Ok(())
}

#[cfg(test)]
mod tests;
