// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::app::{AppState, now};
use crate::core::ics;
use crate::db::{AppPref, Calendar, Excluded, UndoState};
use crate::error::{AppError, Result};
use crate::sample;

/// The page may ask to open the file it just saved, and no other.
static LAST_SAVED: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

pub fn last_saved() -> Option<PathBuf> {
    LAST_SAVED.lock().ok()?.clone()
}

/// Tests cannot click through a Windows dialog, so they name a folder instead.
fn test_folder() -> Option<PathBuf> {
    std::env::var("DAYTRACE_FILES_DIR").ok().map(PathBuf::from)
}

pub fn pick_save(app: &AppHandle, name: &str, label: &str, ext: &str) -> Option<PathBuf> {
    if let Some(d) = test_folder() {
        return Some(d.join(name));
    }
    app.dialog()
        .file()
        .set_file_name(name)
        .add_filter(label, &[ext])
        .blocking_save_file()?
        .into_path()
        .ok()
}

/// Writes next to the target first, so a failure never leaves half a file.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| AppError::invalid("Choose a file name."))?;
    let part = path.with_file_name(format!("{name}.part"));
    std::fs::write(&part, bytes)?;
    if let Err(e) = std::fs::rename(&part, path) {
        let _ = std::fs::remove_file(&part);
        return Err(e.into());
    }
    if let Ok(mut last) = LAST_SAVED.lock() {
        *last = Some(path.to_path_buf());
    }
    Ok(name)
}

#[tauri::command(async)]
pub fn export_all(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>> {
    let recorder = state.recorder()?;
    recorder.flush()?;
    let mut all = state.real()?.export_all()?;
    if let Some(o) = all.as_object_mut() {
        o.insert("format".into(), "daytrace-export-1".into());
        o.insert("exported_at".into(), now().into());
        o.insert("settings".into(), serde_json::to_value(state.settings())?);
    }
    let bytes = serde_json::to_vec_pretty(&all)?;
    let Some(path) = pick_save(&app, "Daytrace export.json", "JSON file", "json") else {
        return Ok(None);
    };
    write_file(&path, &bytes).map(Some)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    name: String,
    events: usize,
    all_day: usize,
    skipped: usize,
}

const YEAR_MS: i64 = 366 * 86_400_000;
const MAX_ICS_BYTES: u64 = 50_000_000;

#[tauri::command(async)]
pub fn import_calendar(app: AppHandle, state: State<'_, AppState>) -> Result<Option<Imported>> {
    let path = match test_folder() {
        Some(d) => Some(d.join("import.ics")),
        None => app
            .dialog()
            .file()
            .add_filter("Calendar file", &["ics"])
            .blocking_pick_file()
            .and_then(|p| p.into_path().ok()),
    };
    let Some(path) = path else { return Ok(None) };
    let cannot = |e: std::io::Error| {
        AppError::invalid(format!("The calendar file could not be opened. Check that it still exists. ({e})"))
    };
    if std::fs::metadata(&path).map_err(cannot)?.len() > MAX_ICS_BYTES {
        return Err(AppError::invalid("This calendar file is over 50 MB. Export a shorter period."));
    }
    let bytes = std::fs::read(&path).map_err(cannot)?;
    let t = now();
    let parsed = ics::parse(
        &String::from_utf8_lossy(&bytes),
        &jiff::tz::TimeZone::system(),
        t - YEAR_MS,
        t + YEAR_MS,
    )
    .ok_or_else(|| {
        AppError::invalid("This is not a calendar file. Export your calendar as .ics and choose that file.")
    })?;
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Calendar".into());
    state.view()?.import_calendar(&name, t, &parsed.events)?;
    Ok(Some(Imported {
        name,
        events: parsed.events.len(),
        all_day: parsed.all_day,
        skipped: parsed.skipped,
    }))
}

#[tauri::command(async)]
pub fn calendars(state: State<'_, AppState>) -> Result<Vec<Calendar>> {
    state.view()?.calendars()
}

#[tauri::command(async)]
pub fn delete_calendar(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_calendar(id)
}

#[tauri::command(async)]
pub fn apps(state: State<'_, AppState>) -> Result<Vec<AppPref>> {
    state.view()?.apps()
}

/// Privacy choices always apply to the real recording, sample open or not.
#[tauri::command(async)]
pub fn set_app_pref(
    state: State<'_, AppState>,
    app: String,
    name: String,
    private: bool,
    keep_active: bool,
) -> Result<()> {
    let recorder = state.recorder()?;
    recorder.reload_policy()?;
    if state.is_sample() {
        state.view()?.set_app_pref(&app, &name, private, keep_active)?;
    }
    state.real()?.set_app_pref(&app, &name, private, keep_active)?;
    recorder.reload_policy()
}

#[tauri::command(async)]
pub fn excluded(state: State<'_, AppState>) -> Result<Vec<Excluded>> {
    state.real()?.excluded()
}

#[tauri::command(async)]
pub fn add_excluded(state: State<'_, AppState>, pattern: String) -> Result<()> {
    let recorder = state.recorder()?;
    recorder.reload_policy()?;
    state.real()?.add_excluded(&pattern)?;
    recorder.reload_policy()
}

#[tauri::command(async)]
pub fn remove_excluded(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.real()?.remove_excluded(id)?;
    state.recorder()?.reload_policy()
}

#[tauri::command(async)]
pub fn undo(state: State<'_, AppState>) -> Result<Option<String>> {
    state.view()?.undo()
}

#[tauri::command(async)]
pub fn redo(state: State<'_, AppState>) -> Result<Option<String>> {
    state.view()?.redo()
}

#[tauri::command(async)]
pub fn undo_state(state: State<'_, AppState>) -> Result<UndoState> {
    state.view()?.undo_state()
}

#[tauri::command(async)]
pub fn open_sample(state: State<'_, AppState>) -> Result<()> {
    let tz = jiff::tz::TimeZone::system();
    let today = crate::core::day::date_of(now(), &tz);
    let db = sample::build(today, &tz, &state.settings().currency)?;
    state.set_sample(Some(db));
    Ok(())
}

#[tauri::command(async)]
pub fn close_sample(state: State<'_, AppState>) {
    state.set_sample(None);
}

#[tauri::command(async)]
pub fn move_data(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>> {
    let folder = match test_folder() {
        Some(d) => Some(d.join("moved")),
        None => app
            .dialog()
            .file()
            .blocking_pick_folder()
            .and_then(|p| p.into_path().ok()),
    };
    let Some(folder) = folder else {
        return Ok(None);
    };
    state.move_data(&folder)?;
    Ok(Some(folder.display().to_string()))
}
