// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use jiff::tz::TimeZone;
use tauri::{AppHandle, State};

use super::{date, projects};
use crate::app::{AppState, now};
use crate::db::DraftLine;
use crate::error::Result;
use crate::export::SheetOptions;
use crate::sheets::{self, Content, Desk, Due, Sent};

#[tauri::command(async)]
pub fn due(state: State<'_, AppState>, until: String) -> Result<Vec<Due>> {
    sheets::due(&*state.view()?, date(&until)?, &TimeZone::system())
}

#[tauri::command(async)]
pub fn desk(state: State<'_, AppState>, client_id: Option<i64>, until: String) -> Result<Desk> {
    sheets::desk(&*state.view()?, client_id, date(&until)?, &TimeZone::system())
}

#[tauri::command(async)]
pub fn save_line(
    state: State<'_, AppState>,
    day: String,
    project_id: i64,
    task_id: Option<i64>,
    text: Option<String>,
    included: bool,
) -> Result<()> {
    let day = date(&day)?.to_string();
    let text = text.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "));
    state
        .view()?
        .save_draft_line(&(day, project_id, task_id.unwrap_or(0)), &DraftLine { text, included })
}

/// Saves the PDF and records its minutes as sent. `None` if the dialog was closed,
/// and then nothing is recorded.
#[tauri::command(async)]
pub fn make_sheet(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: Option<i64>,
    until: String,
    options: SheetOptions,
) -> Result<Option<String>> {
    let db = state.view()?;
    let r = sheets::ready(&db, client_id, date(&until)?, &TimeZone::system())?;
    let content = Content {
        heading: projects::heading(&state, client_id, date(&r.report.from)?, date(&r.report.to)?)?,
        report: r.report.clone(),
        options,
    };
    let saved = projects::save(&app, &content.report, &content.heading, &content.options, "pdf")?;
    if saved.is_some() {
        sheets::send(&db, &r, Some(&content), now())?;
    }
    Ok(saved)
}

/// For time that was invoiced before, or in another program.
#[tauri::command(async)]
pub fn mark_sent(state: State<'_, AppState>, client_id: Option<i64>, until: String) -> Result<()> {
    let db = state.view()?;
    let r = sheets::ready(&db, client_id, date(&until)?, &TimeZone::system())?;
    sheets::send(&db, &r, None, now()).map(|_| ())
}

#[tauri::command(async)]
pub fn sent_sheets(state: State<'_, AppState>) -> Result<Vec<Sent>> {
    sheets::sent(&*state.view()?)
}

#[tauri::command(async)]
pub fn save_sheet_again(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    format: String,
) -> Result<Option<String>> {
    let c = sheets::content(&*state.view()?, id)?;
    projects::save(&app, &c.report, &c.heading, &c.options, &format)
}

/// Its time counts as not sent again. The saved file is left alone.
#[tauri::command(async)]
pub fn reopen_sheet(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_sheet(id)
}
