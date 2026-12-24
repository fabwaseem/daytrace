// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

// Links the cryptography that SQLCipher calls.
use aws_lc_sqlcipher as _;

mod app;
mod commands;
pub mod core;
pub mod db;
pub mod error;
pub mod export;
pub mod recorder;
pub mod sample;
pub mod settings;
pub mod sheets;
#[cfg(windows)]
mod snap;
pub mod source;
mod tray;
mod updates;
pub mod vault;
mod window;
pub mod worth;

use tauri::{Manager, RunEvent};

use app::AppState;
use commands::{data, day, projects, sheets as bill, system};

/// Passed by the start-up entry, so signing in does not open a window.
const QUIET: &str = "--quiet";

pub fn run() {
    // Errors only, and never window titles or names.
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::WARN)
        .init();

    let mut builder = tauri::Builder::default();
    // Must be the first plugin.
    builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        window::open(app, None);
    }));
    if updates::enabled() {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let built = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![QUIET]),
        ))
        .invoke_handler(tauri::generate_handler![
            system::boot,
            system::show_window,
            system::place_maximize,
            system::unlock,
            system::recovery_key,
            system::save_settings,
            system::status,
            system::pause,
            system::resume,
            system::start_focus,
            system::stop_focus,
            system::open_place,
            system::autostart,
            system::set_autostart,
            system::check_update,
            system::install_update,
            day::day,
            day::day_totals,
            day::settle,
            day::worth,
            day::proof,
            day::save_guess,
            day::activities,
            day::assign,
            day::update_entry,
            day::delete_entry,
            day::delete_activity,
            projects::clients,
            projects::projects,
            projects::save_client,
            projects::delete_client,
            projects::save_project,
            projects::delete_project,
            projects::save_task,
            projects::delete_task,
            projects::rules,
            projects::save_rule,
            projects::delete_rule,
            projects::report,
            projects::export_report,
            bill::due,
            bill::desk,
            bill::save_line,
            bill::make_sheet,
            bill::mark_sent,
            bill::sent_sheets,
            bill::save_sheet_again,
            bill::reopen_sheet,
            data::export_all,
            data::import_calendar,
            data::calendars,
            data::delete_calendar,
            data::apps,
            data::set_app_pref,
            data::excluded,
            data::add_excluded,
            data::remove_excluded,
            data::undo,
            data::redo,
            data::undo_state,
            data::open_sample,
            data::close_sample,
            data::move_data,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let state = AppState::new(app.path().app_local_data_dir()?);
            app.manage(state);
            tray::build(&handle)?;
            app.state::<AppState>().start(&handle);
            // A quiet start still shows up when it needs the user.
            let state = app.state::<AppState>();
            let needed = state.problem().is_some() || !state.settings().onboarded;
            if needed || !std::env::args().any(|a| a == QUIET) {
                window::open(&handle, None);
            }
            Ok(())
        })
        .build(tauri::generate_context!());

    let app = match built {
        Ok(a) => a,
        Err(e) => {
            tracing::error!("start failed: {e}");
            std::process::exit(1);
        }
    };
    app.run(|app, event| match event {
        // Closing the window keeps recording; quitting is in the tray menu.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
        RunEvent::Exit => {
            if let Some(w) = app.get_webview_window("main") {
                window::remember(&w);
            }
            app.state::<AppState>().shut_down();
        }
        _ => {}
    });
}
