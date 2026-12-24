// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;
use tauri::{AppHandle, State};

use super::data::{pick_save, write_file};
use super::date;
use crate::app::{AppState, now};
use crate::core::day::{bounds, date_of};
use crate::core::reports::{self, Report};
use crate::core::rules::Rule;
use crate::db::{Client, ClientInput, Project, ProjectInput, TaskInput};
use crate::error::{AppError, Result};
use crate::export;

#[tauri::command(async)]
pub fn clients(state: State<'_, AppState>) -> Result<Vec<Client>> {
    state.view()?.clients()
}

#[tauri::command(async)]
pub fn projects(state: State<'_, AppState>) -> Result<Vec<Project>> {
    let tz = TimeZone::system();
    let today = date_of(now(), &tz);
    let (lo, _) = bounds(today.first_of_month(), &tz);
    let (_, hi) = bounds(today.last_of_month(), &tz);
    state.view()?.projects(lo, hi)
}

#[tauri::command(async)]
pub fn save_client(state: State<'_, AppState>, client: ClientInput) -> Result<i64> {
    state.view()?.save_client(&client)
}

#[tauri::command(async)]
pub fn delete_client(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_client(id)
}

#[tauri::command(async)]
pub fn save_project(state: State<'_, AppState>, project: ProjectInput) -> Result<i64> {
    state.view()?.save_project(&project)
}

#[tauri::command(async)]
pub fn delete_project(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_project(id)
}

#[tauri::command(async)]
pub fn save_task(state: State<'_, AppState>, task: TaskInput) -> Result<i64> {
    state.view()?.save_task(&task)
}

#[tauri::command(async)]
pub fn delete_task(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_task(id)
}

#[tauri::command(async)]
pub fn rules(state: State<'_, AppState>) -> Result<Vec<Rule>> {
    state.view()?.rules()
}

#[tauri::command(async)]
pub fn save_rule(state: State<'_, AppState>, rule: Rule) -> Result<()> {
    state.view()?.save_rule(&rule)
}

#[tauri::command(async)]
pub fn delete_rule(state: State<'_, AppState>, id: i64) -> Result<()> {
    state.view()?.delete_rule(id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportQuery {
    from: String,
    to: String,
    client_id: Option<i64>,
    project_id: Option<i64>,
    billable_only: bool,
}

fn build(state: &AppState, q: &ReportQuery) -> Result<Report> {
    let (from, to) = (date(&q.from)?, date(&q.to)?);
    if to < from {
        return Err(AppError::invalid("The end date must be on or after the start date."));
    }
    let tz = TimeZone::system();
    let mut rows = state
        .view()?
        .report_rows(bounds(from, &tz).0, bounds(to, &tz).1)?;
    rows.retain(|r| {
        q.client_id.is_none_or(|c| r.client_id == Some(c))
            && q.project_id.is_none_or(|p| r.project_id == p)
            && (r.billable || !q.billable_only)
    });
    Ok(reports::build(&rows, from, to, &tz))
}

#[tauri::command(async)]
pub fn report(state: State<'_, AppState>, query: ReportQuery) -> Result<Report> {
    build(&state, &query)
}

/// Returns the saved file's name, or `None` if the dialog was closed.
#[tauri::command(async)]
pub fn export_report(
    app: AppHandle,
    state: State<'_, AppState>,
    query: ReportQuery,
    format: String,
    options: Option<export::SheetOptions>,
) -> Result<Option<String>> {
    let r = build(&state, &query)?;
    let (from, to) = (date(&query.from)?, date(&query.to)?);
    // A sheet for one client carries that client's name and address.
    let one = r
        .lines
        .first()
        .and_then(|l| l.client_id)
        .filter(|id| r.lines.iter().all(|l| l.client_id == Some(*id)));
    let heading = heading(&state, one, from, to)?;
    let options = options.unwrap_or_default();
    save(&app, &r, &heading, &options, &format)
}

/// Who the sheet is from and for, and the time it covers.
pub(super) fn heading(state: &AppState, client: Option<i64>, from: Date, to: Date) -> Result<export::Heading> {
    let period = if from == to {
        from.strftime("%-d %B %Y").to_string()
    } else if from == from.first_of_month() && to == from.last_of_month() {
        from.strftime("%B %Y").to_string()
    } else if from.first_of_month() == to.first_of_month() {
        format!("{} to {}", from.day(), to.strftime("%-d %B %Y"))
    } else {
        format!("{} to {}", from.strftime(if from.year() == to.year() { "%-d %B" } else { "%-d %B %Y" }), to.strftime("%-d %B %Y"))
    };
    let client = match client {
        Some(id) => state.view()?.clients()?.into_iter().find(|c| c.id == id),
        None => None,
    };
    let settings = state.settings();
    Ok(export::Heading {
        business: settings.business_name,
        details: settings.business_details,
        client: client.as_ref().map(|c| c.name.clone()).unwrap_or_default(),
        client_details: client.map(|c| c.details).unwrap_or_default(),
        period,
    })
}

/// Asks where, and writes the file. `None` if the dialog was closed.
pub(super) fn save(
    app: &AppHandle,
    r: &Report,
    heading: &export::Heading,
    options: &export::SheetOptions,
    format: &str,
) -> Result<Option<String>> {
    let (bytes, label) = match format {
        "csv" => (export::to_csv(r)?, "CSV file"),
        "xlsx" => (export::to_xlsx(r, heading)?, "Excel workbook"),
        "pdf" => (export::to_pdf(r, heading, options)?, "PDF document"),
        _ => return Err(AppError::invalid("Choose CSV, Excel or PDF.")),
    };
    let who: String = heading
        .client
        .chars()
        .map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c })
        .take(60)
        .collect();
    let who = if who.trim().is_empty() { String::new() } else { format!(" {}", who.trim()) };
    let name = format!("Timesheet{who} {} to {}.{format}", r.from, r.to);
    let Some(path) = pick_save(app, &name, label, format) else {
        return Ok(None);
    };
    write_file(&path, &bytes).map(Some)
}
