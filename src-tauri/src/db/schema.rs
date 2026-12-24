// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Versioned migrations. Add new ones at the end; never edit a released one.

use rusqlite::Connection;

const V1: &str = r"
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;

-- What was recorded. UTC milliseconds.
CREATE TABLE segments (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  start INTEGER NOT NULL,
  end INTEGER NOT NULL CHECK (end > start),
  app TEXT NOT NULL DEFAULT '',
  app_name TEXT NOT NULL DEFAULT '',
  title TEXT NOT NULL DEFAULT '',
  domain TEXT
);
CREATE INDEX segments_start ON segments(start);

CREATE TRIGGER segments_no_overlap_insert BEFORE INSERT ON segments
WHEN (SELECT end FROM segments WHERE start < NEW.end ORDER BY start DESC LIMIT 1) > NEW.start
BEGIN SELECT RAISE(ABORT, 'segments would overlap'); END;

CREATE TRIGGER segments_no_overlap_update BEFORE UPDATE OF start, end ON segments
WHEN (SELECT end FROM segments WHERE start < NEW.end AND id <> NEW.id ORDER BY start DESC LIMIT 1) > NEW.start
BEGIN SELECT RAISE(ABORT, 'segments would overlap'); END;

CREATE TABLE clock_changes (id INTEGER PRIMARY KEY, at INTEGER NOT NULL, delta_ms INTEGER NOT NULL);

CREATE TABLE clients (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  rate_minor INTEGER,
  currency TEXT NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE projects (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  client_id INTEGER REFERENCES clients(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  color TEXT NOT NULL,
  rate_minor INTEGER,
  currency TEXT NOT NULL,
  billable INTEGER NOT NULL DEFAULT 1,
  budget_kind TEXT NOT NULL DEFAULT 'none',
  budget_value INTEGER NOT NULL DEFAULT 0,
  budget_period TEXT NOT NULL DEFAULT 'total',
  round_mode TEXT NOT NULL DEFAULT 'none',
  round_minutes INTEGER NOT NULL DEFAULT 15,
  round_scope TEXT NOT NULL DEFAULT 'day',
  archived INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE tasks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  rate_minor INTEGER,
  archived INTEGER NOT NULL DEFAULT 0
);

-- Time given to a project. A NULL project means reviewed and not work.
CREATE TABLE entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  start INTEGER NOT NULL,
  end INTEGER NOT NULL CHECK (end > start),
  project_id INTEGER REFERENCES projects(id) ON DELETE CASCADE,
  task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
  note TEXT NOT NULL DEFAULT '',
  billable INTEGER NOT NULL DEFAULT 1,
  rate_minor INTEGER NOT NULL DEFAULT 0,
  currency TEXT NOT NULL DEFAULT ''
);
CREATE INDEX entries_start ON entries(start);
CREATE INDEX entries_project ON entries(project_id);

CREATE TRIGGER entries_no_overlap_insert BEFORE INSERT ON entries
WHEN (SELECT end FROM entries WHERE start < NEW.end ORDER BY start DESC LIMIT 1) > NEW.start
BEGIN SELECT RAISE(ABORT, 'entries would overlap'); END;

CREATE TRIGGER entries_no_overlap_update BEFORE UPDATE OF start, end ON entries
WHEN (SELECT end FROM entries WHERE start < NEW.end AND id <> NEW.id ORDER BY start DESC LIMIT 1) > NEW.start
BEGIN SELECT RAISE(ABORT, 'entries would overlap'); END;

CREATE TABLE rules (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
  app TEXT,
  domain TEXT,
  title_contains TEXT,
  learned INTEGER NOT NULL DEFAULT 0,
  enabled INTEGER NOT NULL DEFAULT 1,
  hits INTEGER NOT NULL DEFAULT 0,
  misses INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE app_prefs (
  app TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  private INTEGER NOT NULL DEFAULT 0,
  keep_active INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;

CREATE TABLE excluded_titles (id INTEGER PRIMARY KEY AUTOINCREMENT, pattern TEXT NOT NULL UNIQUE);

CREATE TABLE calendars (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  imported_at INTEGER NOT NULL
);
CREATE TABLE calendar_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  calendar_id INTEGER NOT NULL REFERENCES calendars(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  start INTEGER NOT NULL,
  end INTEGER NOT NULL
);
CREATE INDEX calendar_events_start ON calendar_events(start);

CREATE TABLE focus_sessions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  start INTEGER NOT NULL,
  end INTEGER,
  planned_ms INTEGER NOT NULL,
  project_id INTEGER REFERENCES projects(id) ON DELETE SET NULL
);

-- Undo. Triggers write the statement that reverses each change.
CREATE TABLE undo_state (id INTEGER PRIMARY KEY CHECK (id = 1), stack TEXT NOT NULL, grp INTEGER NOT NULL);
INSERT INTO undo_state VALUES (1, 'off', 0);
CREATE TABLE undo_log (seq INTEGER PRIMARY KEY AUTOINCREMENT, stack TEXT NOT NULL, grp INTEGER NOT NULL, sql TEXT NOT NULL);
CREATE TABLE undo_groups (grp INTEGER NOT NULL, stack TEXT NOT NULL, label TEXT NOT NULL);
";

const V3: &str = r"
-- A rule the user lets assign time without asking.
ALTER TABLE rules ADD COLUMN auto INTEGER NOT NULL DEFAULT 0;
-- The rule that made an entry, until the user touches it.
ALTER TABLE entries ADD COLUMN by_rule INTEGER;
-- How far a rule has assigned each day, so nothing the user took back returns.
CREATE TABLE settled (day TEXT NOT NULL, rule INTEGER NOT NULL, until INTEGER NOT NULL, PRIMARY KEY (day, rule)) WITHOUT ROWID;
-- What the user would have written down from memory. NULL means they skipped it.
CREATE TABLE guesses (day TEXT PRIMARY KEY, ms INTEGER) WITHOUT ROWID;
";

const V4: &str = r"
-- Timesheets that went out. The client is matched by id, so undoing the removal
-- of a client brings its sheets back too.
CREATE TABLE sheets (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  client_id INTEGER,
  client TEXT NOT NULL,
  from_day TEXT NOT NULL,
  to_day TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  content TEXT
);
-- The exact minutes on each sheet.
CREATE TABLE sheet_ranges (
  sheet_id INTEGER NOT NULL REFERENCES sheets(id) ON DELETE CASCADE,
  start INTEGER NOT NULL,
  end INTEGER NOT NULL CHECK (end > start)
);
CREATE INDEX sheet_ranges_sheet ON sheet_ranges(sheet_id);
-- What the user changed on a sheet that is not sent yet. Task 0 means none.
CREATE TABLE draft_lines (
  day TEXT NOT NULL,
  project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  task_id INTEGER NOT NULL,
  text TEXT,
  included INTEGER NOT NULL,
  PRIMARY KEY (day, project_id, task_id)
) WITHOUT ROWID;
";

const UNDOABLE: &[(&str, &[&str])] = &[
    (
        "entries",
        &[
            "id", "start", "end", "project_id", "task_id", "note", "billable", "rate_minor",
            "currency", "by_rule",
        ],
    ),
    ("clients", &["id", "name", "rate_minor", "currency", "archived", "details"]),
    (
        "projects",
        &[
            "id", "client_id", "name", "color", "rate_minor", "currency", "billable",
            "budget_kind", "budget_value", "budget_period", "round_mode", "round_minutes",
            "round_scope", "archived",
        ],
    ),
    ("tasks", &["id", "project_id", "name", "rate_minor", "archived"]),
    (
        "rules",
        &[
            "id", "project_id", "task_id", "app", "domain", "title_contains", "learned",
            "enabled", "hits", "misses", "auto",
        ],
    ),
];

fn undo_triggers() -> String {
    let mut sql = String::new();
    for (table, cols) in UNDOABLE {
        let log = "INSERT INTO undo_log(stack, grp, sql) SELECT stack, grp,";
        let on = "WHEN (SELECT stack FROM undo_state) <> 'off'";
        let set = cols
            .iter()
            .map(|c| format!("{c}='||quote(OLD.{c})||'"))
            .collect::<Vec<_>>()
            .join(",");
        let values = cols
            .iter()
            .map(|c| format!("'||quote(OLD.{c})||'"))
            .collect::<Vec<_>>()
            .join(",");
        let names = cols.join(",");
        sql.push_str(&format!(
            "CREATE TRIGGER undo_{table}_i AFTER INSERT ON {table} {on} BEGIN {log} 'DELETE FROM {table} WHERE id='||NEW.id FROM undo_state; END;
             CREATE TRIGGER undo_{table}_u AFTER UPDATE ON {table} {on} BEGIN {log} 'UPDATE {table} SET {set} WHERE id='||OLD.id FROM undo_state; END;
             CREATE TRIGGER undo_{table}_d AFTER DELETE ON {table} {on} BEGIN {log} 'INSERT INTO {table}({names}) VALUES({values})' FROM undo_state; END;\n"
        ));
    }
    sql
}

pub fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        let tx = conn.transaction()?;
        tx.execute_batch(V1)?;
        tx.pragma_update(None, "user_version", 1)?;
        tx.commit()?;
    }
    if version < 3 {
        let tx = conn.transaction()?;
        // The undo triggers name every column, so they are made anew.
        for (table, _) in UNDOABLE {
            for what in ["i", "u", "d"] {
                tx.execute_batch(&format!("DROP TRIGGER IF EXISTS undo_{table}_{what}"))?;
            }
        }
        if version < 2 {
            tx.execute_batch("ALTER TABLE clients ADD COLUMN details TEXT NOT NULL DEFAULT ''")?;
        }
        tx.execute_batch(V3)?;
        tx.execute_batch(&undo_triggers())?;
        tx.pragma_update(None, "user_version", 3)?;
        tx.commit()?;
    }
    if version < 4 {
        let tx = conn.transaction()?;
        tx.execute_batch(V4)?;
        tx.pragma_update(None, "user_version", 4)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_version_file_is_upgraded_and_keeps_its_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(V1).unwrap();
        // The first version logged clients without their details.
        conn.execute_batch(
            "CREATE TRIGGER undo_clients_d AFTER DELETE ON clients BEGIN SELECT 1; END;
             INSERT INTO clients(name, currency) VALUES('Tern Pottery', 'EUR');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        let (name, details): (String, String) = conn
            .query_row("SELECT name, details FROM clients", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!((name.as_str(), details.as_str()), ("Tern Pottery", ""));
        let sql: String = conn
            .query_row("SELECT sql FROM sqlite_master WHERE name='undo_clients_d'", [], |r| r.get(0))
            .unwrap();
        assert!(sql.contains("details"));
    }
}
