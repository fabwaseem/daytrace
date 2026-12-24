// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The event engine: turns a stream of observations into segments of time.
//!
//! The engine is a pure state machine. It never reads a clock and never talks to
//! Windows, so every awkward situation (sleep, lock, idle, clock changes, stalls)
//! can be replayed exactly in a test.
//!
//! # Three clocks
//!
//! Each observation carries three readings:
//!
//! * `wall`: UTC milliseconds. What people see, but it can jump either way.
//! * `boot`: milliseconds since start-up, *including* sleep. Never goes back.
//! * `awake`: milliseconds since start-up, *excluding* sleep. Never goes back.
//!
//! Durations only ever come from `boot` and `awake`. The wall clock only decides
//! where on the timeline a segment sits.
//!
//! # How double counting is ruled out
//!
//! 1. One cursor (`last`) marks the time already accounted for. Each observation
//!    accounts for the stretch between the cursor and itself, once.
//! 2. `coverage` knows every stretch of wall time that already has a recording,
//!    across restarts. If the clock is set back, the overlapping stretch keeps its
//!    first recording and the second is skipped. Free time in between is still
//!    used, so one bad clock setting cannot block recording for years.
//! 3. The database refuses overlapping segments as well (see `db::segments`).

use super::coverage::Coverage;
use serde::{Deserialize, Serialize};

/// The wall clock and the steady clock may drift this far apart before we call it
/// a clock change. NTP slews well inside this.
const CLOCK_TOLERANCE_MS: i64 = 2_000;
/// `boot` running ahead of `awake` by more than this means the PC slept.
const SLEEP_TOLERANCE_MS: i64 = 2_000;
/// With no observation for this long we do not know what happened, so we do not
/// guess. (The tick is one second.)
const MAX_UNOBSERVED_MS: i64 = 15_000;
/// If the PC locks or sleeps by itself, time since the last input was not work
/// even when it is shorter than the idle limit.
const AUTO_LOCK_IDLE_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub wall: i64,
    pub boot: i64,
    pub awake: i64,
}

/// What is in front. `private` focus carries no identity at all: the source strips
/// it before the engine ever sees it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Focus {
    /// Executable name in lower case, such as `code.exe`. Empty when private.
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub domain: Option<String>,
    pub private: bool,
    /// Apps such as video calls that count as active without keyboard or mouse.
    pub keep_active: bool,
}

#[derive(Debug, Clone)]
pub struct Observation {
    pub at: Stamp,
    /// Milliseconds since the last key press or mouse move, sleep included.
    pub idle_ms: i64,
    pub locked: bool,
    pub focus: Option<Focus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Someone was using the PC.
    Active,
    /// Someone was using a private app. Only the duration is kept.
    Private,
    /// No input for longer than the idle limit.
    Idle,
    Locked,
    Asleep,
    /// Recording was paused by the user.
    Paused,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Active => "active",
            Kind::Private => "private",
            Kind::Idle => "idle",
            Kind::Locked => "locked",
            Kind::Asleep => "asleep",
            Kind::Paused => "paused",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "active" => Kind::Active,
            "private" => Kind::Private,
            "idle" => Kind::Idle,
            "locked" => Kind::Locked,
            "asleep" => Kind::Asleep,
            "paused" => Kind::Paused,
            _ => return None,
        })
    }

    pub fn counts(self) -> bool {
        matches!(self, Kind::Active | Kind::Private)
    }
}

pub type SegId = i64;

/// Instructions for the store, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Open {
        id: SegId,
        kind: Kind,
        start: i64,
        end: i64,
        focus: Option<Focus>,
    },
    SetEnd {
        id: SegId,
        end: i64,
    },
    Delete {
        id: SegId,
    },
    /// The wall clock moved by `delta_ms`; shown to the user on that day.
    ClockChanged {
        at: i64,
        delta_ms: i64,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub idle_after_ms: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            idle_after_ms: 5 * 60_000,
        }
    }
}

/// A segment still young enough to be trimmed when idleness is discovered.
#[derive(Debug, Clone)]
struct Recent {
    id: SegId,
    kind: Kind,
    focus: Option<Focus>,
    boot_start: i64,
    boot_end: i64,
    wall_start: i64,
    wall_end: i64,
}

pub struct Engine {
    cfg: Config,
    next_id: SegId,
    last: Option<Stamp>,
    /// Boot time at which the current run of continuous observation began.
    epoch_boot: i64,
    /// After waking, input is needed before time counts as active again: PCs
    /// wake by themselves for updates.
    need_input: bool,
    idle: bool,
    paused: bool,
    locked: bool,
    last_idle_ms: i64,
    last_keep_active: bool,
    coverage: Coverage,
    /// Oldest first; the last one may still be growing.
    recent: Vec<Recent>,
    open: bool,
}

impl Engine {
    /// `next_id` and `coverage` continue from what the database already holds.
    pub fn new(cfg: Config, next_id: SegId, coverage: Coverage) -> Self {
        Self {
            cfg,
            next_id,
            last: None,
            epoch_boot: 0,
            need_input: false,
            idle: false,
            paused: false,
            locked: false,
            last_idle_ms: 0,
            last_keep_active: false,
            coverage,
            recent: Vec::new(),
            open: false,
        }
    }

    pub fn set_config(&mut self, cfg: Config) {
        self.cfg = cfg;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_paused(&mut self, paused: bool) {
        if self.paused != paused {
            self.paused = paused;
            self.idle = false;
            self.close();
        }
    }

    /// The user deleted recorded activity. Forget anything that could bring it
    /// back; the next observation starts a new segment.
    pub fn forget(&mut self, start: i64, end: i64) {
        self.recent.clear();
        self.open = false;
        self.coverage.remove(start, end);
    }

    fn close(&mut self) {
        self.open = false;
    }

    /// Accounts for the time since the previous observation, then switches to the
    /// state this observation describes.
    pub fn observe(&mut self, obs: &Observation) -> Vec<Op> {
        let mut ops = Vec::new();
        let now = obs.at;

        let Some(last) = self.last else {
            self.last = Some(now);
            self.epoch_boot = now.boot;
            self.idle = false;
            self.remember(obs);
            if let Some(end) = self.coverage.end()
                && end - now.wall > CLOCK_TOLERANCE_MS
            {
                ops.push(Op::ClockChanged {
                    at: now.wall,
                    delta_ms: now.wall - end,
                });
            }
            return ops;
        };

        let d_boot = now.boot - last.boot;
        let d_awake = now.awake - last.awake;
        let d_wall = now.wall - last.wall;
        if d_boot <= 0 {
            // A repeated or out-of-order reading adds no time.
            return ops;
        }

        let slept = d_boot - d_awake > SLEEP_TOLERANCE_MS;
        let stalled = !slept && d_boot > MAX_UNOBSERVED_MS;
        let clock_delta = d_wall - d_boot;
        let jumped = clock_delta.abs() > CLOCK_TOLERANCE_MS;

        if jumped {
            ops.push(Op::ClockChanged {
                at: now.wall,
                delta_ms: clock_delta,
            });
        }

        if slept || stalled {
            // Nothing in this stretch was seen, so none of it is counted as work.
            if slept
                && self.last_idle_ms >= AUTO_LOCK_IDLE_MS
                && !self.last_keep_active
                && !self.idle
                && !self.locked
                && !self.paused
            {
                self.trim_to(&mut ops, last.boot - self.last_idle_ms, last);
            }
            self.close();
            if slept && !jumped && !self.paused {
                self.append(&mut ops, Kind::Asleep, None, last, now);
                self.close();
            }
            self.epoch_boot = now.boot;
            self.need_input = true;
            self.idle = false;
            self.last = Some(now);
            // Input that arrived right at the end of the gap is the wake-up itself.
            if obs.idle_ms < 1_000 {
                self.need_input = false;
            }
            self.remember(obs);
            return ops;
        }

        // From here the stretch was observed and `d_boot` is real elapsed time. If
        // the wall clock jumped, lay the stretch on the new side of the jump.
        let from = if jumped {
            self.close();
            Stamp {
                wall: now.wall - d_boot,
                ..last
            }
        } else {
            last
        };

        let input_boot = now.boot - obs.idle_ms.max(0);
        if self.need_input && input_boot > self.epoch_boot {
            self.need_input = false;
        }

        if self.paused {
            self.append(&mut ops, Kind::Paused, None, from, now);
        } else if obs.locked {
            if !self.locked
                && !self.idle
                && !self.need_input
                && obs.idle_ms >= AUTO_LOCK_IDLE_MS
                && !self.last_keep_active
            {
                self.trim_to(&mut ops, input_boot, from);
            }
            self.idle = false;
            self.append(&mut ops, Kind::Locked, None, from, now);
        } else {
            let keep_active = obs.focus.as_ref().is_some_and(|f| f.keep_active);
            let idle_now =
                self.need_input || (obs.idle_ms >= self.cfg.idle_after_ms && !keep_active);
            if idle_now {
                if !self.idle && !self.need_input {
                    self.trim_to(&mut ops, input_boot, from);
                }
                self.idle = true;
                self.append(&mut ops, Kind::Idle, None, from, now);
            } else {
                self.idle = false;
                match &obs.focus {
                    // The desktop itself, or a window that is just closing.
                    None => self.append(&mut ops, Kind::Active, None, from, now),
                    Some(f) if f.private => {
                        self.append(&mut ops, Kind::Private, None, from, now);
                    }
                    Some(f) => {
                        self.append(&mut ops, Kind::Active, Some(f.clone()), from, now);
                    }
                }
            }
        }

        self.last = Some(now);
        self.remember(obs);
        self.prune(now.boot);
        ops
    }

    fn remember(&mut self, obs: &Observation) {
        self.locked = obs.locked;
        self.last_idle_ms = obs.idle_ms.max(0);
        self.last_keep_active = obs.focus.as_ref().is_some_and(|f| f.keep_active);
    }

    /// Records the free parts of `[from, to]` as `kind`, growing the open segment
    /// when nothing changed. Wall time that already has a recording is skipped.
    fn append(
        &mut self,
        ops: &mut Vec<Op>,
        kind: Kind,
        focus: Option<Focus>,
        from: Stamp,
        to: Stamp,
    ) {
        let free = self.coverage.free_within(from.wall, to.wall);
        let mut reaches_now = false;
        for (start, end) in free {
            let boot_end = to.boot - (to.wall - end);
            self.coverage.add(start, end);
            reaches_now = end == to.wall;

            if self.open
                && let Some(cur) = self.recent.last_mut()
                && cur.kind == kind
                && cur.wall_end == start
                && same_place(cur.focus.as_ref(), focus.as_ref())
            {
                cur.wall_end = end;
                cur.boot_end = boot_end;
                ops.push(Op::SetEnd { id: cur.id, end });
                continue;
            }

            let id = self.next_id;
            self.next_id += 1;
            self.recent.push(Recent {
                id,
                kind,
                focus: focus.clone(),
                boot_start: to.boot - (to.wall - start),
                boot_end,
                wall_start: start,
                wall_end: end,
            });
            self.open = true;
            ops.push(Op::Open {
                id,
                kind,
                start,
                end,
                focus: focus.clone(),
            });
        }
        // Inside time that already has a recording nothing may keep growing.
        self.open = reaches_now;
    }

    /// Idleness is only known once the limit has passed, so the minutes since the
    /// last input were recorded as active. Take them back and mark them idle.
    fn trim_to(&mut self, ops: &mut Vec<Op>, input_boot: i64, from: Stamp) {
        // Never past the start of this run, and never into a call or presentation
        // that counts as active without input.
        let kept = self
            .recent
            .iter()
            .filter(|s| s.focus.as_ref().is_some_and(|f| f.keep_active))
            .map(|s| s.boot_end)
            .max()
            .unwrap_or(i64::MIN);
        let cut = input_boot.max(self.epoch_boot).max(kept);
        let mut idle_ranges: Vec<Recent> = Vec::new();
        for seg in &mut self.recent {
            if !seg.kind.counts() || seg.boot_end <= cut {
                continue;
            }
            let mut tail = seg.clone();
            if seg.boot_start >= cut {
                ops.push(Op::Delete { id: seg.id });
                seg.boot_end = seg.boot_start;
            } else {
                let wall_cut =
                    (seg.wall_start + (cut - seg.boot_start)).clamp(seg.wall_start, seg.wall_end);
                ops.push(Op::SetEnd {
                    id: seg.id,
                    end: wall_cut,
                });
                seg.wall_end = wall_cut;
                seg.boot_end = cut;
                tail.boot_start = cut;
                tail.wall_start = wall_cut;
            }
            idle_ranges.push(tail);
        }
        self.recent.retain(|s| s.boot_end > s.boot_start);
        self.open = false;

        // Rebuild as idle, joining stretches that touch on the wall clock.
        let mut joined: Vec<Recent> = Vec::new();
        for r in idle_ranges {
            match joined.last_mut() {
                Some(prev) if prev.wall_end == r.wall_start => {
                    prev.wall_end = r.wall_end;
                    prev.boot_end = r.boot_end;
                }
                _ => joined.push(r),
            }
        }
        for mut r in joined {
            r.id = self.next_id;
            r.kind = Kind::Idle;
            r.focus = None;
            self.next_id += 1;
            ops.push(Op::Open {
                id: r.id,
                kind: Kind::Idle,
                start: r.wall_start,
                end: r.wall_end,
                focus: None,
            });
            // Keep growing it if it reaches right up to the cursor.
            self.open = r.wall_end == from.wall;
            self.recent.push(r);
        }
    }

    /// Only segments younger than the idle limit can still be trimmed.
    fn prune(&mut self, now_boot: i64) {
        let horizon = now_boot - self.cfg.idle_after_ms - 60_000;
        let keep_from = self
            .recent
            .iter()
            .position(|s| s.boot_end >= horizon)
            .unwrap_or(self.recent.len().saturating_sub(1));
        if keep_from > 0 {
            self.recent.drain(..keep_from);
        }
    }
}

fn same_place(a: Option<&Focus>, b: Option<&Focus>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.app == b.app
                && a.title == b.title
                && a.domain == b.domain
                && a.keep_active == b.keep_active
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
