// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Updates stay off until the owner fills in both constants (see README). With
//! them empty the plugin is not even loaded and nothing contacts the network.

use tauri::AppHandle;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::error::{AppError, Result};

/// For example `https://updates.example.com/daytrace/{{target}}/{{current_version}}`.
const ENDPOINT: &str = "";
/// Printed by `pnpm tauri signer generate`.
const PUBLIC_KEY: &str = "";

pub fn enabled() -> bool {
    !ENDPOINT.is_empty() && !PUBLIC_KEY.is_empty()
}

fn fail(e: impl std::fmt::Display) -> AppError {
    AppError::invalid(format!(
        "The update could not be loaded. Check your internet connection and try again. ({e})"
    ))
}

async fn find(app: &AppHandle) -> Result<Option<Update>> {
    if !enabled() {
        return Ok(None);
    }
    let url = url::Url::parse(ENDPOINT).map_err(fail)?;
    app.updater_builder()
        .pubkey(PUBLIC_KEY)
        .endpoints(vec![url])
        .map_err(fail)?
        .build()
        .map_err(fail)?
        .check()
        .await
        .map_err(fail)
}

pub async fn check(app: &AppHandle) -> Result<Option<String>> {
    Ok(find(app).await?.map(|u| u.version))
}

pub async fn install(app: &AppHandle) -> Result<()> {
    if let Some(u) = find(app).await? {
        u.download_and_install(|_, _| {}, || {}).await.map_err(fail)?;
        app.restart();
    }
    Ok(())
}
