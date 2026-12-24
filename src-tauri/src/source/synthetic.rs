// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Invented activity for development, tests and screenshots. Every name here is
//! made up.

use std::time::Instant;

use super::{ActivitySource, Browsers, Sighting};
use crate::core::engine::Stamp;
use crate::core::privacy::RawFocus;

const SCENES: &[(&str, &str, &str, Option<&str>)] = &[
    ("code.exe", "Visual Studio Code", "booking.ts - harbour-booking - Visual Studio Code", None),
    ("chrome.exe", "Google Chrome", "Date picker patterns - Google Chrome", Some("design.example")),
    ("code.exe", "Visual Studio Code", "calendar.ts - harbour-booking - Visual Studio Code", None),
    ("figma.exe", "Figma", "Lindqvist brand sheet - Figma", None),
];
const SCENE_SECONDS: u64 = 20;

pub struct Synthetic {
    started: Instant,
}

impl Synthetic {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
        }
    }
}

impl Default for Synthetic {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivitySource for Synthetic {
    fn look(&mut self, _browsers: Browsers) -> Sighting {
        let up = i64::try_from(self.started.elapsed().as_millis()).unwrap_or(i64::MAX);
        let n = usize::try_from(self.started.elapsed().as_secs() / SCENE_SECONDS).unwrap_or(0);
        let (app, name, title, domain) = SCENES[n % SCENES.len()];
        Sighting {
            at: Stamp {
                wall: jiff::Timestamp::now().as_millisecond(),
                boot: up,
                awake: up,
            },
            idle_ms: 0,
            locked: false,
            focus: Some(RawFocus {
                app: app.into(),
                app_name: name.into(),
                title: title.into(),
                domain: domain.map(Into::into),
                private_window: false,
            }),
        }
    }

    fn name(&self) -> &'static str {
        "synthetic"
    }
}
