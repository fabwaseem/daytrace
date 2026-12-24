// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use rusqlite::{OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::Db;
use crate::core::ics;
use crate::error::{AppError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPref {
    pub app: String,
    pub name: String,
    pub private: bool,
    pub keep_active: bool,
    /// Time recorded in this program so far. Zero for private ones.
    pub ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Excluded {
    pub id: i64,
    pub pattern: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Calendar {
    pub id: i64,
    pub name: String,
    pub imported_at: i64,
    pub events: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalendarEvent {
    pub id: i64,
    pub title: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockChange {
    pub at: i64,
    pub delta_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusSession {
    pub id: i64,
    pub start: i64,
    pub end: Option<i64>,
    pub planned_ms: i64,
    pub project_id: Option<i64>,
}

impl Db {
    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let v: Option<String> = self
            .lock()
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0))
            .optional()?;
        Ok(match v {
            Some(v) => serde_json::from_str(&v).ok(),
            None => None,
        })
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.lock().execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    /// Programs seen so far plus those with a preference.
    pub fn apps(&self) -> Result<Vec<AppPref>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(
            "WITH seen AS (SELECT app, MAX(app_name) AS name, SUM(end-start) AS ms FROM segments WHERE app <> '' GROUP BY app)
             SELECT COALESCE(p.app, s.app), COALESCE(NULLIF(p.name,''), s.name, p.app), COALESCE(p.private,0), COALESCE(p.keep_active,0), COALESCE(s.ms,0)
             FROM seen s FULL OUTER JOIN app_prefs p ON p.app = s.app
             ORDER BY COALESCE(p.private,0) DESC, COALESCE(s.ms,0) DESC, 2 COLLATE NOCASE",
        )?;
        Ok(st
            .query_map([], |r| {
                Ok(AppPref {
                    app: r.get(0)?,
                    name: r.get(1)?,
                    private: r.get(2)?,
                    keep_active: r.get(3)?,
                    ms: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Making a program private also strips what was recorded about it.
    pub fn set_app_pref(&self, app: &str, name: &str, private: bool, keep_active: bool) -> Result<()> {
        let app = app.trim().to_lowercase();
        if app.is_empty() || app.contains(['\\', '/']) {
            return Err(AppError::invalid("Enter the program's file name, such as signal.exe."));
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        if private || keep_active {
            tx.execute(
                "INSERT INTO app_prefs(app,name,private,keep_active) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(app) DO UPDATE SET private=excluded.private, keep_active=excluded.keep_active",
                params![app, name.trim(), private, keep_active],
            )?;
        } else {
            tx.execute("DELETE FROM app_prefs WHERE app=?1", [&app])?;
        }
        if private {
            tx.execute(
                "UPDATE segments SET kind='private', app='', app_name='', title='', domain=NULL WHERE app=?1",
                [&app],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn excluded(&self) -> Result<Vec<Excluded>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached("SELECT id, pattern FROM excluded_titles ORDER BY pattern")?;
        Ok(st
            .query_map([], |r| {
                Ok(Excluded {
                    id: r.get(0)?,
                    pattern: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Titles containing `pattern` are never stored, and existing ones are blanked.
    pub fn add_excluded(&self, pattern: &str) -> Result<()> {
        let p = pattern.trim();
        if p.chars().count() < 2 {
            return Err(AppError::invalid("Enter at least two characters to look for in titles."));
        }
        let titles: Vec<String> = {
            let conn = self.lock();
            conn.execute("INSERT OR IGNORE INTO excluded_titles(pattern) VALUES(?1)", [p])?;
            conn.prepare("SELECT DISTINCT title FROM segments WHERE title <> ''")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        let needle = p.to_lowercase();
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        for t in titles.iter().filter(|t| t.to_lowercase().contains(&needle)) {
            tx.execute("UPDATE segments SET title='', domain=NULL WHERE title=?1", [t])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_excluded(&self, id: i64) -> Result<()> {
        self.lock()
            .execute("DELETE FROM excluded_titles WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn clock_changes(&self, lo: i64, hi: i64) -> Result<Vec<ClockChange>> {
        let conn = self.lock();
        let mut st = conn
            .prepare_cached("SELECT at, delta_ms FROM clock_changes WHERE at >= ?1 AND at < ?2 ORDER BY at")?;
        Ok(st
            .query_map([lo, hi], |r| {
                Ok(ClockChange {
                    at: r.get(0)?,
                    delta_ms: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn import_calendar(&self, name: &str, now: i64, events: &[ics::Event]) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        // Importing the same calendar again refreshes it.
        tx.execute("DELETE FROM calendars WHERE name=?1", [name])?;
        tx.execute(
            "INSERT INTO calendars(name,imported_at) VALUES(?1,?2)",
            params![name, now],
        )?;
        let id = tx.last_insert_rowid();
        {
            let mut st = tx.prepare(
                "INSERT INTO calendar_events(calendar_id,title,start,end) VALUES(?1,?2,?3,?4)",
            )?;
            for e in events {
                st.execute(params![id, e.title, e.start, e.end])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn calendars(&self) -> Result<Vec<Calendar>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(
            "SELECT id,name,imported_at,(SELECT COUNT(*) FROM calendar_events WHERE calendar_id=c.id) FROM calendars c ORDER BY name",
        )?;
        Ok(st
            .query_map([], |r| {
                Ok(Calendar {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    imported_at: r.get(2)?,
                    events: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_calendar(&self, id: i64) -> Result<()> {
        self.lock().execute("DELETE FROM calendars WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn calendar_events(&self, lo: i64, hi: i64) -> Result<Vec<CalendarEvent>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(
            "SELECT id,title,start,end FROM calendar_events WHERE start < ?2 AND end > ?1 ORDER BY start, end",
        )?;
        Ok(st
            .query_map([lo, hi], |r| {
                Ok(CalendarEvent {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn start_focus(&self, start: i64, planned_ms: i64, project: Option<i64>) -> Result<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO focus_sessions(start,planned_ms,project_id) VALUES(?1,?2,?3)",
            params![start, planned_ms, project],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn end_focus(&self, id: i64, end: i64) -> Result<()> {
        self.lock().execute(
            "UPDATE focus_sessions SET end=MAX(?2, start) WHERE id=?1 AND end IS NULL",
            [id, end],
        )?;
        Ok(())
    }

    /// Sessions left open by a crash or shutdown end where they were planned to,
    /// or now if that is earlier.
    pub fn close_stale_focus(&self, now: i64) -> Result<()> {
        self.lock().execute(
            "UPDATE focus_sessions SET end=MAX(start, MIN(start+planned_ms, ?1)) WHERE end IS NULL",
            [now],
        )?;
        Ok(())
    }

    pub fn focus_sessions(&self, lo: i64, hi: i64) -> Result<Vec<FocusSession>> {
        let conn = self.lock();
        let mut st = conn.prepare_cached(
            "SELECT id,start,end,planned_ms,project_id FROM focus_sessions
             WHERE start < ?2 AND COALESCE(end, start+planned_ms) > ?1 ORDER BY start",
        )?;
        Ok(st
            .query_map([lo, hi], |r| {
                Ok(FocusSession {
                    id: r.get(0)?,
                    start: r.get(1)?,
                    end: r.get(2)?,
                    planned_ms: r.get(3)?,
                    project_id: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Everything the user owns, as plain JSON.
    pub fn export_all(&self) -> Result<Value> {
        let conn = self.lock();
        let mut out = Map::new();
        for table in [
            "clients", "projects", "tasks", "entries", "rules", "guesses", "sheets",
            "sheet_ranges", "draft_lines", "segments", "clock_changes",
            "app_prefs", "excluded_titles", "calendars", "calendar_events", "focus_sessions",
        ] {
            let mut st = conn.prepare(&format!("SELECT * FROM {table}"))?;
            let names: Vec<String> = st.column_names().map(str::to_string).collect();
            let mut rows = st.query([])?;
            let mut list = Vec::new();
            while let Some(r) = rows.next()? {
                let mut obj = Map::new();
                for (i, n) in names.iter().enumerate() {
                    use rusqlite::types::ValueRef;
                    let v = match r.get_ref(i)? {
                        ValueRef::Integer(i) => json!(i),
                        ValueRef::Real(f) => json!(f),
                        ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                        _ => Value::Null,
                    };
                    obj.insert(n.clone(), v);
                }
                list.push(Value::Object(obj));
            }
            out.insert(table.into(), Value::Array(list));
        }
        Ok(Value::Object(out))
    }

    pub fn apply_retention(&self, before: i64) -> Result<()> {
        self.delete_activity(i64::MIN / 4, before)
    }
}
