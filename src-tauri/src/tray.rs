// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_notification::NotificationExt;

use crate::app::AppState;
use crate::recorder::{Notice, Status};
use crate::window;

pub struct TrayParts {
    icon: TrayIcon,
    total: MenuItem<Wry>,
    pause_short: MenuItem<Wry>,
    pause_hour: MenuItem<Wry>,
    pause: MenuItem<Wry>,
    /// Last text and mode shown, so the menu is only touched when it changes.
    shown: Mutex<(String, bool)>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str, on: bool| MenuItem::with_id(app, id, text, on, None::<&str>);
    let total = item("total", "Nothing recorded yet today", false)?;
    let open = item("open", "Open Daytrace", true)?;
    let review = item("review", "Review today", true)?;
    let pause_short = item("pause15", "Pause for 15 minutes", true)?;
    let pause_hour = item("pause60", "Pause for 1 hour", true)?;
    let pause = item("pause", "Pause until I resume", true)?;
    let quit = item("quit", "Quit and stop recording", true)?;
    let menu = Menu::with_items(
        app,
        &[
            &total,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &review,
            &PredefinedMenuItem::separator(app)?,
            &pause_short,
            &pause_hour,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let mut builder = TrayIconBuilder::with_id("daytrace")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("Daytrace")
        .on_menu_event(|app, e| on_menu(app, e.id.as_ref()))
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                window::open(tray.app_handle(), None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    app.manage(TrayParts {
        icon,
        total,
        pause_short,
        pause_hour,
        pause,
        shown: Mutex::new((String::new(), false)),
    });
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    let recorder = app.state::<AppState>().recorder();
    let pause = |minutes| {
        if let Ok(r) = &recorder
            && let Err(e) = r.pause(minutes)
        {
            tracing::error!("pause: {e}");
        }
    };
    match id {
        "open" => window::open(app, None),
        "review" => window::open(app, Some("review")),
        "pause15" => pause(Some(15)),
        "pause60" => pause(Some(60)),
        "pause" => {
            if let Ok(r) = &recorder {
                let done = if r.status().mode == "paused" {
                    r.resume()
                } else {
                    r.pause(None)
                };
                if let Err(e) = done {
                    tracing::error!("pause: {e}");
                }
            }
        }
        "quit" => app.exit(0),
        _ => {}
    }
    if let (Ok(r), Some(w)) = (&recorder, app.get_webview_window("main")) {
        let _ = w.emit("status", r.status());
    }
}

pub fn words(ms: i64) -> String {
    let min = ms / 60_000;
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

pub fn on_tick(app: &AppHandle, s: &Status, notices: Vec<Notice>) {
    for n in notices {
        notify(app, &n);
    }
    let Some(parts) = app.try_state::<TrayParts>() else {
        return;
    };
    let paused = s.mode == "paused";
    let text = match s.mode {
        "paused" => format!("Paused, {} today", words(s.today_ms)),
        "off" => "Not recording".to_string(),
        _ => format!("{} today", words(s.today_ms)),
    };
    let Ok(mut shown) = parts.shown.lock() else {
        return;
    };
    if shown.0 == text && shown.1 == paused {
        return;
    }
    let _ = parts.icon.set_tooltip(Some(format!("Daytrace: {text}")));
    let _ = parts.total.set_text(&text);
    let _ = parts.pause_short.set_enabled(!paused);
    let _ = parts.pause_hour.set_enabled(!paused);
    let _ = parts
        .pause
        .set_text(if paused { "Resume recording" } else { "Pause until I resume" });
    *shown = (text, paused);
}

/// Says once that closing the window does not stop the recording.
pub fn first_close(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut s = state.settings();
    if s.tray_hint_shown || !s.onboarded {
        return;
    }
    s.tray_hint_shown = true;
    if let Err(e) = state.save_settings(s) {
        tracing::warn!("settings: {e}");
    }
    let shown = app
        .notification()
        .builder()
        .title("Daytrace is still recording")
        .body("Find it in the tray, next to the clock. Quit from its menu to stop.")
        .show();
    if let Err(e) = shown {
        tracing::warn!("notification: {e}");
    }
}

/// The window could not be opened at all. Recording is not affected.
pub fn no_window(app: &AppHandle) {
    let shown = app
        .notification()
        .builder()
        .title("The Daytrace window could not open")
        .body("Try again from the tray in a moment. If it keeps happening, repair Microsoft Edge WebView2 in Windows Settings.")
        .show();
    if let Err(e) = shown {
        tracing::warn!("notification: {e}");
    }
}

fn notify(app: &AppHandle, n: &Notice) {
    let (title, body) = match n {
        Notice::TakeABreak { worked_ms } => (
            "Time for a short break".to_string(),
            format!("You have worked for {} without one.", words(*worked_ms)),
        ),
        Notice::FocusDone { minutes } => (
            "Focus session finished".to_string(),
            format!("{minutes} minutes done."),
        ),
        // No amounts here: a notification can pop up while the screen is shared.
        Notice::ReviewDay { open_ms, blocks } => (
            format!("{} not assigned yet", words(*open_ms)),
            match blocks {
                1 => "One block is left to review today.".to_string(),
                n => format!("{n} blocks are left to review today."),
            },
        ),
        Notice::PauseEnded => (
            "Recording again".to_string(),
            "The pause has ended.".to_string(),
        ),
    };
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        tracing::warn!("notification: {e}");
    }
}
