// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use serde::Serialize;
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use crate::app::AppState;
use crate::error::{AppError, Result};
use crate::recorder::Status;
use crate::settings::Settings;
use crate::updates;

const AUTHOR_URL: &str = "https://fabwaseem.com/";
const SOURCE_URL: &str = "https://github.com/fabwaseem/daytrace";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Boot {
    version: String,
    settings: Settings,
    status: Option<Status>,
    sample: bool,
    /// The screen asked for from the tray, if any.
    view: Option<&'static str>,
    /// Set when the data could not be opened.
    problem: Option<Problem>,
    updates: bool,
    data_folder: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    message: String,
    /// A recovery key would help.
    needs_key: bool,
}

#[tauri::command(async)]
pub fn boot(app: AppHandle, state: State<'_, AppState>) -> Boot {
    Boot {
        version: app.package_info().version.to_string(),
        settings: state.settings(),
        status: state.recorder().ok().map(|r| r.status()),
        sample: state.is_sample(),
        view: state.next_view.write().ok().and_then(|mut v| v.take()),
        problem: state
            .problem()
            .map(|(needs_key, message)| Problem { message, needs_key }),
        updates: updates::enabled(),
        data_folder: state.data_folder().display().to_string(),
    }
}

/// The page has drawn itself; showing it earlier would flash white.
#[tauri::command]
pub fn show_window(window: WebviewWindow) -> Result<()> {
    window.show()?;
    window.set_focus()?;
    Ok(())
}

#[tauri::command]
pub fn place_maximize(window: WebviewWindow, x: f64, y: f64, width: f64, height: f64) -> Result<()> {
    #[cfg(windows)]
    {
        let scale = window.scale_factor()?;
        #[allow(clippy::cast_possible_truncation)] // Clamped to a sane window size.
        let px = |v: f64| (v * scale).round().clamp(0.0, 32_000.0) as i32;
        let (x, y, w, h) = (px(x), px(y), px(width), px(height));
        let win = window.clone();
        window.run_on_main_thread(move || crate::snap::place(&win, x, y, w, h))?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn unlock(app: AppHandle, state: State<'_, AppState>, key: String) -> Result<()> {
    state.unlock(&app, &key)
}

#[tauri::command(async)]
pub fn recovery_key(state: State<'_, AppState>) -> Result<String> {
    state.recovery_key()
}

#[tauri::command(async)]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<()> {
    let theme = match settings.theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    state.save_settings(settings)?;
    if let Some(w) = app.get_webview_window("main") {
        w.set_theme(theme)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn status(state: State<'_, AppState>) -> Result<Status> {
    Ok(state.recorder()?.status())
}

#[tauri::command(async)]
pub fn pause(state: State<'_, AppState>, minutes: Option<i64>) -> Result<Status> {
    if minutes.is_some_and(|m| !(1..=1440).contains(&m)) {
        return Err(AppError::invalid("A pause can last from one minute to a day."));
    }
    let r = state.recorder()?;
    r.pause(minutes)?;
    Ok(r.status())
}

#[tauri::command(async)]
pub fn resume(state: State<'_, AppState>) -> Result<Status> {
    let r = state.recorder()?;
    r.resume()?;
    Ok(r.status())
}

#[tauri::command(async)]
pub fn start_focus(
    state: State<'_, AppState>,
    minutes: i64,
    project_id: Option<i64>,
) -> Result<Status> {
    if state.is_sample() {
        return Err(AppError::invalid("Close the sample data to start a focus session of your own."));
    }
    if !(5..=240).contains(&minutes) {
        return Err(AppError::invalid("A focus session can last from 5 minutes to 4 hours."));
    }
    let r = state.recorder()?;
    r.start_focus(minutes, project_id)?;
    Ok(r.status())
}

#[tauri::command(async)]
pub fn stop_focus(state: State<'_, AppState>) -> Result<Status> {
    let r = state.recorder()?;
    r.stop_focus()?;
    Ok(r.status())
}

/// Only these fixed places can be opened, never an address from the page.
#[tauri::command(async)]
pub fn open_place(app: AppHandle, state: State<'_, AppState>, place: String) -> Result<()> {
    let opened = match place.as_str() {
        "author" => app.opener().open_url(AUTHOR_URL, None::<&str>),
        "source" => app.opener().open_url(SOURCE_URL, None::<&str>),
        "notices" => {
            let file = app
                .path()
                .resolve("THIRD-PARTY.txt", BaseDirectory::Resource)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            app.opener().open_path(file.display().to_string(), None::<&str>)
        }
        "data" => app
            .opener()
            .open_path(state.data_folder().display().to_string(), None::<&str>),
        "saved" | "savedFolder" => {
            let path = super::data::last_saved()
                .filter(|p| p.exists())
                .ok_or_else(|| AppError::invalid("The file is no longer where it was saved."))?;
            if place == "saved" {
                app.opener().open_path(path.display().to_string(), None::<&str>)
            } else {
                app.opener().reveal_item_in_dir(path)
            }
        }
        _ => return Err(AppError::invalid("Unknown place.")),
    };
    opened.map_err(|e| AppError::Internal(e.to_string()))
}

fn auto(e: impl std::fmt::Display) -> AppError {
    AppError::invalid(format!(
        "Windows refused to change the start-up setting. Check Startup apps in Windows Settings. ({e})"
    ))
}

#[tauri::command(async)]
pub fn autostart(app: AppHandle) -> Result<bool> {
    app.autolaunch().is_enabled().map_err(auto)
}

#[tauri::command(async)]
pub fn set_autostart(app: AppHandle, on: bool) -> Result<()> {
    let a = app.autolaunch();
    if on { a.enable() } else { a.disable() }.map_err(auto)
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>> {
    updates::check(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<()> {
    app.state::<AppState>().shut_down();
    updates::install(&app).await
}
