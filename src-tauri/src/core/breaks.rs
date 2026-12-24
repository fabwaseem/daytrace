// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Decides when to suggest a break. One gentle prompt per stretch of work.

const REAL_BREAK_MS: i64 = 5 * 60_000;

#[derive(Debug, Default)]
pub struct BreakWatch {
    worked_ms: i64,
    away_ms: i64,
    prompted_at_ms: i64,
}

impl BreakWatch {
    /// Feed the time since the last call. Returns true when a prompt is due.
    pub fn step(&mut self, elapsed_ms: i64, active: bool, every_ms: Option<i64>) -> bool {
        if active {
            self.away_ms = 0;
            self.worked_ms += elapsed_ms;
        } else {
            self.away_ms += elapsed_ms;
            if self.away_ms >= REAL_BREAK_MS {
                self.worked_ms = 0;
                self.prompted_at_ms = 0;
            }
        }
        let Some(every) = every_ms.filter(|e| *e > 0) else {
            return false;
        };
        if active && self.worked_ms - self.prompted_at_ms >= every {
            self.prompted_at_ms = self.worked_ms;
            return true;
        }
        false
    }

    pub fn worked_ms(&self) -> i64 {
        self.worked_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIN: i64 = 60_000;

    fn run(w: &mut BreakWatch, min: i64, active: bool) -> usize {
        (0..min).filter(|_| w.step(MIN, active, Some(50 * MIN))).count()
    }

    #[test]
    fn prompts_once_per_interval_and_resets_after_a_real_break() {
        let mut w = BreakWatch::default();
        assert_eq!(run(&mut w, 49, true), 0);
        assert_eq!(run(&mut w, 1, true), 1);
        assert_eq!(run(&mut w, 40, true), 0);
        assert_eq!(run(&mut w, 5, false), 0);
        assert_eq!(run(&mut w, 49, true), 0);
        assert_eq!(run(&mut w, 1, true), 1);
    }

    #[test]
    fn a_short_pause_is_not_a_break_and_off_means_off() {
        let mut w = BreakWatch::default();
        run(&mut w, 30, true);
        run(&mut w, 2, false);
        assert_eq!(run(&mut w, 20, true), 1);
        assert!(!w.step(500 * MIN, true, None));
    }
}
