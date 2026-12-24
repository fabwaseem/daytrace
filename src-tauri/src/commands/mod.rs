// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Thin layer between the interface and the rest. Every command checks its
//! arguments here or in the function it calls. The page never handles paths:
//! file dialogs open from Rust.

pub mod data;
pub mod day;
pub mod projects;
pub mod sheets;
pub mod system;

use jiff::civil::Date;

use crate::error::{AppError, Result};

fn date(s: &str) -> Result<Date> {
    s.parse()
        .map_err(|_| AppError::invalid("That is not a valid date."))
}
