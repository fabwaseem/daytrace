// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use serde::{Deserialize, Serialize};

use crate::core::blocks::Grouping;
use crate::core::reports::Rounding;
use crate::error::{AppError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub onboarded: bool,
    /// `system`, `light` or `dark`.
    pub theme: String,
    pub idle_minutes: i64,
    /// `calm`, `balanced` or `fine`: how much the day is condensed.
    pub detail: String,
    pub record_titles: bool,
    pub record_domains: bool,
    /// Days to keep recorded activity. Zero keeps it. Entries always stay.
    pub retention_days: i64,
    /// Suggest a break after this many minutes of work. Zero is off.
    pub break_minutes: i64,
    /// Minutes after midnight for the daily review reminder.
    pub review_at: Option<i64>,
    pub focus_minutes: i64,
    pub currency: String,
    pub rounding: Rounding,
    /// 1 is Monday, 7 is Sunday.
    pub week_start: i64,
    /// Printed at the top of timesheets.
    pub business_name: String,
    /// Address, tax number and the like. Printed under the name.
    pub business_details: String,
    pub tray_hint_shown: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            onboarded: false,
            theme: "system".into(),
            idle_minutes: 5,
            detail: "balanced".into(),
            record_titles: true,
            record_domains: false,
            retention_days: 0,
            break_minutes: 0,
            review_at: None,
            focus_minutes: 50,
            currency: "EUR".into(),
            rounding: Rounding {
                minutes: 15,
                ..Rounding::default()
            },
            week_start: 1,
            business_name: String::new(),
            business_details: String::new(),
            tray_hint_shown: false,
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        let bad = |m: &str| Err(AppError::invalid(m));
        if !["system", "light", "dark"].contains(&self.theme.as_str())
            || !["calm", "balanced", "fine"].contains(&self.detail.as_str())
            || !(1..=7).contains(&self.week_start)
        {
            return bad("That setting has an unknown value. Choose one from the list.");
        }
        if !(1..=60).contains(&self.idle_minutes) {
            return bad("The idle limit can be 1 to 60 minutes.");
        }
        if !(0..=3650).contains(&self.retention_days) {
            return bad("Keep activity for between 1 and 3650 days, or forever.");
        }
        if !(0..=480).contains(&self.break_minutes) || !(5..=240).contains(&self.focus_minutes) {
            return bad("Choose a shorter time for breaks and focus sessions.");
        }
        if self.review_at.is_some_and(|m| !(0..1440).contains(&m)) {
            return bad("The reminder needs a time of day, such as 17:30.");
        }
        if self.business_name.chars().count() > 120 || self.business_details.chars().count() > 600 {
            return bad("Shorten your name to 120 characters and your details to 600.");
        }
        if !(1..=240).contains(&self.rounding.minutes) {
            return bad("Rounding steps can be 1 to 240 minutes.");
        }
        if self.currency.len() != 3 || !self.currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return bad("Use a three-letter currency code, such as EUR or USD.");
        }
        Ok(())
    }

    pub fn grouping(&self) -> Grouping {
        let min = match self.detail.as_str() {
            "calm" => 12,
            "fine" => 2,
            _ => 5,
        };
        Grouping {
            min_block_ms: min * 60_000,
            ..Grouping::default()
        }
    }
}
