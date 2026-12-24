// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Where observations come from. The rest of the app only knows this trait, so
//! macOS and Linux can follow, and tests never touch real windows.

pub mod synthetic;
#[cfg(windows)]
pub mod windows;

use crate::core::engine::Stamp;
use crate::core::privacy::RawFocus;

pub struct Sighting {
    pub at: Stamp,
    pub idle_ms: i64,
    pub locked: bool,
    pub focus: Option<RawFocus>,
}

/// What to find out about a browser window. Private windows have to be recognised
/// even when websites are not recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browsers {
    /// Recording is paused; do not look.
    Skip,
    CheckPrivate,
    ReadDomain,
}

pub trait ActivitySource: Send {
    /// Called once a second. Must not block.
    fn look(&mut self, browsers: Browsers) -> Sighting;
    fn name(&self) -> &'static str;
}

/// Chooses the source. `DAYTRACE_SOURCE` exists so that development and tests
/// never record the developer's own windows.
pub fn from_env() -> Option<Box<dyn ActivitySource>> {
    match std::env::var("DAYTRACE_SOURCE").as_deref() {
        Ok("none") => None,
        Ok("synthetic") => Some(Box::new(synthetic::Synthetic::new())),
        #[cfg(windows)]
        _ => Some(Box::new(windows::WindowsSource::new())),
        #[cfg(not(windows))]
        _ => None,
    }
}
