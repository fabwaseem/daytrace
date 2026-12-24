// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The main window. It is destroyed when closed, not hidden, so that recording in
//! the background costs a few megabytes instead of a whole browser.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::app::AppState;
use crate::tray;

const RETRIES: u32 = 25;
const RETRY_AFTER: std::time::Duration = std::time::Duration::from_millis(300);
const MIN_W: f64 = 940.0;
const MIN_H: f64 = 620.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Place {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    maximized: bool,
}

pub fn open(app: &AppHandle, view: Option<&'static str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(v) = view {
            let _ = w.emit("go", v);
        }
        return;
    }
    let state = app.state::<AppState>();
    if let Ok(mut v) = state.next_view.write() {
        *v = view;
    }
    create_or_retry(app, 0);
}

/// Just after the window or the app was closed, WebView2 can still hold its folder
/// and refuses to start. That passes within a second or two.
fn create_or_retry(app: &AppHandle, tries: u32) {
    if app.get_webview_window("main").is_some() {
        return;
    }
    let Err(e) = create(app) else { return };
    if tries >= RETRIES {
        tracing::error!("window: {e}");
        tray::no_window(app);
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(RETRY_AFTER);
        let again = app.clone();
        if let Err(e) = app.run_on_main_thread(move || create_or_retry(&again, tries + 1)) {
            tracing::error!("window: {e}");
        }
    });
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let place: Option<Place> = state.real().ok().and_then(|db| db.setting("window").ok().flatten());

    let mut b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Daytrace")
        .decorations(false)
        .shadow(true)
        .visible(false)
        .inner_size(1240.0, 800.0)
        .min_inner_size(MIN_W, MIN_H)
        .center()
        .theme(match settings.theme.as_str() {
            "light" => Some(tauri::Theme::Light),
            "dark" => Some(tauri::Theme::Dark),
            _ => None,
        });
    if let Ok(dir) = std::env::var("DAYTRACE_DATA_DIR") {
        b = b.data_directory(std::path::PathBuf::from(dir).join("webview"));
    }
    // The page never leaves the app. Links open in the browser from Rust.
    b = b.on_navigation(|u| {
        u.scheme() == "tauri"
            || u.host_str() == Some("tauri.localhost")
            || (cfg!(debug_assertions) && u.host_str() == Some("localhost"))
    });
    let w = b.build()?;
    if let Some(p) = place {
        restore(&w, p);
    }
    let win = w.clone();
    w.on_window_event(move |e| {
        if matches!(e, WindowEvent::CloseRequested { .. }) {
            remember(&win);
            tray::first_close(win.app_handle());
        }
    });
    Ok(())
}

/// Only onto a monitor that is still there.
fn restore(w: &WebviewWindow, p: Place) {
    let visible = w.available_monitors().is_ok_and(|ms| {
        ms.iter().any(|m| {
            let (mp, ms) = (m.position(), m.size());
            let right = mp.x + i32::try_from(ms.width).unwrap_or(0);
            let bottom = mp.y + i32::try_from(ms.height).unwrap_or(0);
            p.x + 100 < right && p.x + 200 > mp.x && p.y >= mp.y - 10 && p.y + 60 < bottom
        })
    });
    if visible {
        let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
        let _ = w.set_size(PhysicalSize::new(p.w, p.h));
    }
    if p.maximized {
        let _ = w.maximize();
    }
}

pub fn remember(w: &WebviewWindow) {
    let state = w.state::<AppState>();
    let Ok(db) = state.real() else { return };
    if w.is_minimized().unwrap_or(false) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let old: Option<Place> = db.setting("window").ok().flatten();
    let place = match (maximized, old, w.outer_position(), w.inner_size()) {
        // Keep the normal size for when it is restored.
        (true, Some(o), ..) => Place { maximized, ..o },
        (_, _, Ok(p), Ok(s)) => Place {
            x: p.x,
            y: p.y,
            w: s.width,
            h: s.height,
            maximized,
        },
        _ => return,
    };
    if let Err(e) = db.set_setting("window", &place) {
        tracing::warn!("window place: {e}");
    }
}
