// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use jiff::tz::TimeZone;
use serde::Serialize;
use tauri::State;

use super::date;
use crate::app::{AppState, now};
use crate::core::blocks::{Activity, Block, group};
use crate::core::coverage::Coverage;
use crate::core::day::{bounds, clip};
use crate::db::{AssignInput, CalendarEvent, ClockChange, Entry, EntryPatch, FocusSession};
use crate::error::{AppError, Result};
use crate::worth::{self, Proof, Worth};

const BUCKET_MS: i64 = 5 * 60_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    date: String,
    /// UTC bounds of the local day; 23 or 25 hours when clocks change.
    start: i64,
    end: i64,
    active_ms: i64,
    assigned_ms: i64,
    /// Time in use that has not been reviewed yet.
    open_ms: i64,
    blocks: Vec<Block>,
    entries: Vec<Entry>,
    events: Vec<CalendarEvent>,
    clock_changes: Vec<ClockChange>,
    focus_sessions: Vec<FocusSession>,
    /// Share of each five minutes in use, 0 to 100.
    tide: Vec<u8>,
}

/// Time in use that no entry covers.
pub fn open_ms(acts: &[Activity], entries: &[Entry]) -> i64 {
    let covered = Coverage::from_ranges(entries.iter().map(|e| (e.start, e.end)));
    acts.iter()
        .filter(|a| a.kind.counts())
        .flat_map(|a| covered.free_within(a.start, a.end))
        .map(|(s, e)| e - s)
        .sum()
}

fn assigned_ms(entries: &[Entry], lo: i64, hi: i64) -> i64 {
    entries
        .iter()
        .filter(|e| e.project_id.is_some())
        .filter_map(|e| clip(e.start, e.end, lo, hi))
        .map(|(s, e)| e - s)
        .sum()
}

fn tide(acts: &[Activity], lo: i64, hi: i64) -> Vec<u8> {
    let n = usize::try_from((hi - lo + BUCKET_MS - 1) / BUCKET_MS).unwrap_or(0);
    let mut sums = vec![0i64; n];
    for a in acts.iter().filter(|a| a.kind.counts()) {
        let mut at = a.start;
        while at < a.end {
            let i = (at - lo) / BUCKET_MS;
            let stop = (lo + (i + 1) * BUCKET_MS).min(a.end);
            if let Some(s) = usize::try_from(i).ok().and_then(|i| sums.get_mut(i)) {
                *s += stop - at;
            }
            at = stop;
        }
    }
    sums.into_iter()
        .map(|ms| u8::try_from((ms * 100 / BUCKET_MS).clamp(0, 100)).unwrap_or(100))
        .collect()
}

#[tauri::command(async)]
pub fn day(state: State<'_, AppState>, day: String) -> Result<Day> {
    let d = date(&day)?;
    let (lo, hi) = bounds(d, &TimeZone::system());
    let db = state.view()?;
    let acts = db.activities(lo, hi)?;
    let entries = db.entries(lo, hi)?;
    Ok(Day {
        date: d.to_string(),
        start: lo,
        end: hi,
        active_ms: acts.iter().filter(|a| a.kind.counts()).map(Activity::ms).sum(),
        assigned_ms: assigned_ms(&entries, lo, hi),
        open_ms: open_ms(&acts, &entries),
        blocks: group(&acts, &db.rules()?, state.settings().grouping()),
        events: db.calendar_events(lo, hi)?,
        clock_changes: db.clock_changes(lo, hi)?,
        focus_sessions: db.focus_sessions(lo, hi)?,
        tide: tide(&acts, lo, hi),
        entries,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayTotal {
    date: String,
    active_ms: i64,
    assigned_ms: i64,
    open_ms: i64,
}

#[tauri::command(async)]
pub fn day_totals(state: State<'_, AppState>, from: String, to: String) -> Result<Vec<DayTotal>> {
    let (from, to) = (date(&from)?, date(&to)?);
    let tz = TimeZone::system();
    let db = state.view()?;
    let mut out = Vec::new();
    let mut d = from;
    while d <= to && out.len() < 62 {
        let (lo, hi) = bounds(d, &tz);
        let acts = db.activities(lo, hi)?;
        let entries = db.entries(lo, hi)?;
        out.push(DayTotal {
            date: d.to_string(),
            active_ms: acts.iter().filter(|a| a.kind.counts()).map(Activity::ms).sum(),
            assigned_ms: assigned_ms(&entries, lo, hi),
            open_ms: open_ms(&acts, &entries),
        });
        let Ok(next) = d.tomorrow() else { break };
        d = next;
    }
    Ok(out)
}

/// Lets the rules that may do so assign the last two weeks. Returns how many
/// stretches they took.
#[tauri::command(async)]
pub fn settle(state: State<'_, AppState>) -> Result<usize> {
    let tz = TimeZone::system();
    let mut t = now();
    if state.is_sample() {
        // The sample's day is always over, whatever the time is now.
        t = bounds(crate::core::day::date_of(t, &tz), &tz).1 - 1;
    }
    worth::settle(&*state.view()?, state.settings().grouping(), t, &tz)
}

#[tauri::command(async)]
pub fn worth(state: State<'_, AppState>, from: String, to: String) -> Result<Worth> {
    let (from, to) = (date(&from)?, date(&to)?);
    worth::range(&*state.view()?, state.settings().grouping(), from, to, &TimeZone::system())
}

#[tauri::command(async)]
pub fn proof(state: State<'_, AppState>, day: Option<String>) -> Result<Proof> {
    let only = day.as_deref().map(date).transpose()?;
    worth::proof(&*state.view()?, only, &TimeZone::system())
}

#[tauri::command(async)]
pub fn save_guess(state: State<'_, AppState>, day: String, ms: Option<i64>) -> Result<()> {
    state.view()?.save_guess(&date(&day)?.to_string(), ms)
}

/// The raw list behind a block.
#[tauri::command(async)]
pub fn activities(state: State<'_, AppState>, start: i64, end: i64) -> Result<Vec<Activity>> {
    if end - start > 50 * 3_600_000 {
        return Err(AppError::invalid("Choose a range of at most two days."));
    }
    state.view()?.activities(start, end)
}

#[tauri::command(async)]
pub fn assign(state: State<'_, AppState>, items: Vec<AssignInput>) -> Result<usize> {
    state.view()?.assign(&items)
}

#[tauri::command(async)]
pub fn update_entry(state: State<'_, AppState>, id: i64, patch: EntryPatch) -> Result<()> {
    state.view()?.update_entry(id, &patch)
}

#[tauri::command(async)]
pub fn delete_entry(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_entry(id)
}

/// Removes recorded activity for good.
#[tauri::command(async)]
pub fn delete_activity(state: State<'_, AppState>, start: i64, end: i64) -> Result<()> {
    if end <= start {
        return Err(AppError::invalid("The end must be after the start."));
    }
    if state.is_sample() {
        return state.view()?.delete_activity(start, end);
    }
    state.recorder()?.delete_activity(start, end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::Kind;

    fn act(start: i64, end: i64) -> Activity {
        Activity {
            kind: Kind::Active,
            start,
            end,
            app: String::new(),
            app_name: String::new(),
            title: String::new(),
            domain: None,
        }
    }

    #[test]
    fn the_tide_adds_up() {
        let a = [act(60_000, 660_000), act(660_000, 700_000)];
        assert_eq!(tide(&a, 0, 4 * BUCKET_MS), [80, 100, 33, 0]);
    }

    #[test]
    fn open_time_is_what_entries_leave() {
        let e = Entry {
            id: 1,
            start: 50,
            end: 150,
            project_id: None,
            task_id: None,
            note: String::new(),
            billable: false,
            rate_minor: 0,
            currency: String::new(),
            by_rule: None,
        };
        assert_eq!(open_ms(&[act(0, 100), act(100, 200)], &[e]), 100);
    }
}
