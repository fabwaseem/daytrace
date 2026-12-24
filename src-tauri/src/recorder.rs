// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Runs the engine once a second and writes what it says to the database.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::tz::TimeZone;
use serde::Serialize;

use crate::core::breaks::BreakWatch;
use crate::core::day;
use crate::core::engine::{Config, Engine, Kind, Observation, Op};
use crate::core::privacy::{Policy, filter};
use crate::db::{AssignInput, Db};
use crate::error::{AppError, Result};
use crate::settings::Settings;
use crate::source::{ActivitySource, Browsers};
use crate::worth;

const FLUSH_EVERY_MS: i64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `recording`, `paused` or `off`.
    pub mode: &'static str,
    /// What the last second counted as.
    pub kind: Option<Kind>,
    pub app_name: String,
    pub today_ms: i64,
    /// UTC milliseconds when a timed pause ends.
    pub paused_until: Option<i64>,
    pub focus: Option<FocusStatus>,
    pub source: &'static str,
    /// Set when recording cannot be saved, in words for the user.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusStatus {
    pub id: i64,
    pub start: i64,
    pub ends_at: i64,
    pub project_id: Option<i64>,
}

/// Something worth telling the user about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    TakeABreak { worked_ms: i64 },
    FocusDone { minutes: i64 },
    ReviewDay { open_ms: i64, blocks: usize },
    PauseEnded,
}

struct FocusRun {
    status: FocusStatus,
    boot_end: i64,
}

struct Inner {
    db: Arc<Db>,
    source: Option<Box<dyn ActivitySource>>,
    engine: Engine,
    policy: Policy,
    settings: Settings,
    tz: TimeZone,
    pending: Vec<Op>,
    last_flush_boot: i64,
    last_boot: i64,
    last_wall: i64,
    today: Option<(jiff::civil::Date, i64)>,
    kind: Option<Kind>,
    app_name: String,
    pause_ends_boot: Option<i64>,
    paused_until: Option<i64>,
    focus: Option<FocusRun>,
    breaks: BreakWatch,
    reminded_on: Option<jiff::civil::Date>,
    problem: Option<String>,
}

#[derive(Clone)]
pub struct Recorder(Arc<Mutex<Inner>>);

impl Recorder {
    pub fn new(
        db: Arc<Db>,
        source: Option<Box<dyn ActivitySource>>,
        settings: Settings,
            tz: TimeZone,
    ) -> Result<Self> {
        let (next, coverage) = db.engine_start()?;
        let mut inner = Inner {
            engine: Engine::new(config(&settings), next, coverage),
            db,
            source,
            policy: Policy::default(),
            settings,
            tz,
            pending: Vec::new(),
            last_flush_boot: 0,
            last_boot: 0,
            last_wall: 0,
            today: None,
            kind: None,
            app_name: String::new(),
            pause_ends_boot: None,
            paused_until: None,
            focus: None,
            breaks: BreakWatch::default(),
            reminded_on: None,
            problem: None,
        };
        inner.load_policy()?;
        Ok(Self(Arc::new(Mutex::new(inner))))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts the once-a-second loop. `on_tick` runs after each round.
    pub fn spawn(&self, on_tick: impl Fn(&Status, Vec<Notice>, bool) + Send + 'static) {
        let me = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let (status, notices, saved) = me.tick();
                on_tick(&status, notices, saved);
            }
        });
    }

    pub fn tick(&self) -> (Status, Vec<Notice>, bool) {
        let mut g = self.lock();
        let mut notices = Vec::new();
        let saved = g.tick(&mut notices);
        (g.status(), notices, saved)
    }

    pub fn status(&self) -> Status {
        self.lock().status()
    }

    /// Makes everything up to this second visible in the database.
    pub fn flush(&self) -> Result<()> {
        self.lock().flush()
    }

    pub fn pause(&self, minutes: Option<i64>) -> Result<()> {
        let mut g = self.lock();
        g.engine.set_paused(true);
        g.kind = Some(Kind::Paused);
        g.app_name.clear();
        g.pause_ends_boot = minutes.map(|m| g.last_boot + m * 60_000);
        g.paused_until = minutes.map(|m| jiff::Timestamp::now().as_millisecond() + m * 60_000);
        g.flush()
    }

    pub fn resume(&self) -> Result<()> {
        let mut g = self.lock();
        g.unpause();
        g.flush()
    }

    pub fn apply_settings(&self, s: Settings) -> Result<()> {
        let mut g = self.lock();
        g.engine.set_config(config(&s));
        g.settings = s;
        g.load_policy()
    }

    pub fn reload_policy(&self) -> Result<()> {
        // Anything still in memory was seen under the old policy: save it first so
        // that the clean-up of past activity reaches it too.
        let mut g = self.lock();
        g.flush()?;
        let (lo, hi) = (g.last_wall, g.last_wall);
        g.engine.forget(lo, hi);
        g.load_policy()
    }

    pub fn delete_activity(&self, lo: i64, hi: i64) -> Result<()> {
        let mut g = self.lock();
        g.flush()?;
        g.db.delete_activity(lo, hi)?;
        g.engine.forget(lo, hi);
        g.today = None;
        Ok(())
    }

    pub fn start_focus(&self, minutes: i64, project: Option<i64>) -> Result<()> {
        let mut g = self.lock();
        g.stop_focus(false)?;
        let start = jiff::Timestamp::now().as_millisecond();
        let planned = minutes * 60_000;
        let id = g.db.start_focus(start, planned, project)?;
        g.focus = Some(FocusRun {
            status: FocusStatus {
                id,
                start,
                ends_at: start + planned,
                project_id: project,
            },
            boot_end: g.last_boot + planned,
        });
        Ok(())
    }

    /// Ends the running session. With a project, the time goes to it.
    pub fn stop_focus(&self) -> Result<()> {
        self.lock().stop_focus(true)
    }

    /// Swaps in a moved database.
    pub fn replace_db(&self, db: Arc<Db>) {
        self.lock().db = db;
    }

    /// Runs `f` while nothing can be written.
    pub fn while_quiet<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let mut g = self.lock();
        g.flush()?;
        f()
    }
}

fn config(s: &Settings) -> Config {
    Config {
        idle_after_ms: s.idle_minutes * 60_000,
    }
}

impl Inner {
    fn load_policy(&mut self) -> Result<()> {
        let apps = self.db.apps()?;
        let pick = |f: fn(&crate::db::AppPref) -> bool| {
            apps.iter().filter(|a| f(a)).map(|a| a.app.clone()).collect()
        };
        self.policy = Policy {
            record_titles: self.settings.record_titles,
            record_domains: self.settings.record_domains,
            private_apps: pick(|a| a.private),
            keep_active_apps: pick(|a| a.keep_active),
            excluded_titles: self
                .db
                .excluded()?
                .into_iter()
                .map(|e| e.pattern.to_lowercase())
                .collect(),
        };
        Ok(())
    }

    fn unpause(&mut self) {
        self.engine.set_paused(false);
        self.pause_ends_boot = None;
        self.paused_until = None;
    }

    fn tick(&mut self, notices: &mut Vec<Notice>) -> bool {
        // Nothing is looked at before the user has agreed on the welcome screen.
        if !self.settings.onboarded {
            self.kind = None;
            return false;
        }
        let Some(source) = &mut self.source else {
            return false;
        };
        let browsers = if self.engine.is_paused() {
            Browsers::Skip
        } else if self.policy.record_domains {
            Browsers::ReadDomain
        } else {
            Browsers::CheckPrivate
        };
        let seen = source.look(browsers);
        let elapsed = (seen.at.boot - self.last_boot).clamp(0, 5_000);
        self.last_boot = seen.at.boot;
        self.last_wall = seen.at.wall;

        if self.pause_ends_boot.is_some_and(|t| seen.at.boot >= t) {
            self.unpause();
            notices.push(Notice::PauseEnded);
        }

        let paused = self.engine.is_paused();
        // While paused, what is in front is dropped before anything looks at it.
        let focus = seen
            .focus
            .filter(|_| !paused)
            .map(|raw| filter(raw, &self.policy));
        self.app_name = focus.as_ref().map(|f| f.app_name.clone()).unwrap_or_default();
        let obs = Observation {
            at: seen.at,
            idle_ms: seen.idle_ms,
            locked: seen.locked,
            focus,
        };
        for op in self.engine.observe(&obs) {
            match &op {
                Op::Open { kind, .. } => self.kind = Some(*kind),
                Op::ClockChanged { .. } => self.today = None,
                _ => {}
            }
            queue(&mut self.pending, op);
        }

        let active = self.kind.is_some_and(Kind::counts) && !paused;
        let every = (self.settings.break_minutes > 0 && self.focus.is_none())
            .then_some(self.settings.break_minutes * 60_000);
        if self.breaks.step(elapsed, active, every) {
            notices.push(Notice::TakeABreak {
                worked_ms: self.breaks.worked_ms(),
            });
        }

        if self.focus.as_ref().is_some_and(|f| seen.at.boot >= f.boot_end) {
            let minutes = self
                .focus
                .as_ref()
                .map_or(0, |f| (f.status.ends_at - f.status.start) / 60_000);
            match self.stop_focus(true) {
                Ok(()) => notices.push(Notice::FocusDone { minutes }),
                Err(e) => self.problem = Some(e.to_string()),
            }
        }

        let due = seen.at.boot - self.last_flush_boot >= FLUSH_EVERY_MS;
        if due {
            self.last_flush_boot = seen.at.boot;
            if let Err(e) = self.flush() {
                tracing::error!("saving failed: {e}");
            }
            self.remind(seen.at.wall, notices);
        }
        due
    }

    fn remind(&mut self, wall: i64, notices: &mut Vec<Notice>) {
        let Some(at) = self.settings.review_at else {
            return;
        };
        let today = day::date_of(wall, &self.tz);
        let minute = (wall - day::bounds(today, &self.tz).0) / 60_000;
        // Only within the hour after the chosen time, so that opening the PC late
        // in the evening does not nag.
        if (at..at + 60).contains(&minute) && self.reminded_on != Some(today) {
            self.reminded_on = Some(today);
            let g = self.settings.grouping();
            let open = worth::settle(&self.db, g, wall, &self.tz)
                .and_then(|_| worth::open_today(&self.db, g, today, &self.tz));
            match open {
                // Nothing left to do is no reason to interrupt.
                Ok((open_ms, blocks)) if open_ms >= 5 * 60_000 => {
                    notices.push(Notice::ReviewDay { open_ms, blocks });
                }
                Ok(_) => {}
                Err(e) => tracing::error!("reminder: {e}"),
            }
        }
    }

    fn flush(&mut self) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        match self.db.apply_ops(&self.pending) {
            Ok(()) => {
                self.pending.clear();
                self.today = None;
                self.problem = None;
                Ok(())
            }
            Err(AppError::Db(e))
                if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) =>
            {
                // The database refused an overlap. Save the rest one by one, so a
                // single bad row can never block recording.
                for op in std::mem::take(&mut self.pending) {
                    if let Err(e) = self.db.apply_ops(std::slice::from_ref(&op)) {
                        tracing::error!("row refused: {e}");
                    }
                }
                self.today = None;
                Ok(())
            }
            Err(e) => {
                // Keep everything and try again in ten seconds.
                self.problem = Some(e.to_string());
                Err(e)
            }
        }
    }

    fn stop_focus(&mut self, assign: bool) -> Result<()> {
        let Some(run) = self.focus.take() else {
            return Ok(());
        };
        let now = jiff::Timestamp::now().as_millisecond();
        let end = now.min(run.status.ends_at);
        self.db.end_focus(run.status.id, end)?;
        if assign && run.status.project_id.is_some() && end - run.status.start >= 60_000 {
            self.flush()?;
            self.db.assign(&[AssignInput {
                start: run.status.start,
                end,
                project_id: run.status.project_id,
                note: "Focus session".into(),
                ..AssignInput::default()
            }])?;
        }
        Ok(())
    }

    fn today_ms(&mut self) -> i64 {
        let today = day::date_of(jiff::Timestamp::now().as_millisecond(), &self.tz);
        if let Some((d, ms)) = self.today
            && d == today
        {
            return ms;
        }
        let (lo, hi) = day::bounds(today, &self.tz);
        let ms = self.db.active_ms(lo, hi).unwrap_or(0);
        self.today = Some((today, ms));
        ms
    }

    fn status(&mut self) -> Status {
        let mode = if self.source.is_none() || !self.settings.onboarded {
            "off"
        } else if self.engine.is_paused() {
            "paused"
        } else {
            "recording"
        };
        Status {
            mode,
            kind: self.kind,
            app_name: self.app_name.clone(),
            today_ms: self.today_ms(),
            paused_until: self.paused_until,
            focus: self.focus.as_ref().map(|f| f.status.clone()),
            source: self.source.as_ref().map_or("none", |s| s.name()),
            problem: self.problem.clone(),
        }
    }
}

/// Most instructions only move the end of the newest segment. Keep the last one
/// instead of writing ten.
fn queue(pending: &mut Vec<Op>, op: Op) {
    if let Op::SetEnd { id, end } = op {
        match pending.last_mut() {
            Some(Op::SetEnd { id: i, end: e }) if *i == id => {
                *e = end;
                return;
            }
            Some(Op::Open { id: i, end: e, .. }) if *i == id => {
                *e = end;
                return;
            }
            _ => {}
        }
    }
    pending.push(op);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::Stamp;
    use crate::core::privacy::RawFocus;
    use crate::source::Sighting;
    use std::sync::atomic::{AtomicI64, Ordering};

    /// A source driven by the test through a shared clock.
    struct Script {
        clock: Arc<AtomicI64>,
        title: Arc<Mutex<String>>,
        base: i64,
    }

    impl ActivitySource for Script {
        fn look(&mut self, _: Browsers) -> Sighting {
            let t = self.clock.fetch_add(1_000, Ordering::SeqCst);
            Sighting {
                at: Stamp {
                    wall: self.base + t,
                    boot: t,
                    awake: t,
                },
                idle_ms: 0,
                locked: false,
                focus: Some(RawFocus {
                    app: "editor.exe".into(),
                    app_name: "Editor".into(),
                    title: self.title.lock().unwrap().clone(),
                    ..RawFocus::default()
                }),
            }
        }
        fn name(&self) -> &'static str {
            "script"
        }
    }

    fn setup() -> (Recorder, Arc<Db>, Arc<Mutex<String>>, i64) {
        let db = Arc::new(Db::in_memory().unwrap());
        let title = Arc::new(Mutex::new("Plan".to_string()));
        let base = jiff::Timestamp::now().as_millisecond() - 3_600_000;
        let source = Script {
            clock: Arc::new(AtomicI64::new(1_000)),
            title: title.clone(),
            base,
        };
        let r = Recorder::new(
            db.clone(),
            Some(Box::new(source)),
            Settings { onboarded: true, ..Settings::default() },
            TimeZone::UTC,
        )
        .unwrap();
        (r, db, title, base)
    }

    fn run(r: &Recorder, n: usize) {
        for _ in 0..n {
            r.tick();
        }
    }

    #[test]
    fn records_and_merges_into_few_writes() {
        let (r, db, title, _) = setup();
        run(&r, 31);
        *title.lock().unwrap() = "Other".into();
        run(&r, 30);
        r.flush().unwrap();
        let a = db.activities(0, i64::MAX).unwrap();
        assert_eq!(a.len(), 2);
        assert_eq!(a.iter().map(|a| a.ms()).sum::<i64>(), 60_000);
    }

    #[test]
    fn nothing_is_recorded_before_the_user_agrees() {
        let (r, db, ..) = setup();
        r.apply_settings(Settings::default()).unwrap();
        run(&r, 20);
        r.flush().unwrap();
        assert_eq!(r.status().mode, "off");
        assert!(db.activities(0, i64::MAX).unwrap().is_empty());
        r.apply_settings(Settings { onboarded: true, ..Settings::default() }).unwrap();
        run(&r, 11);
        r.flush().unwrap();
        assert_eq!(db.active_ms(0, i64::MAX).unwrap(), 10_000);
    }

    #[test]
    fn nothing_seen_during_a_pause_is_kept() {
        let (r, db, title, _) = setup();
        run(&r, 10);
        r.pause(None).unwrap();
        *title.lock().unwrap() = "Doctor".into();
        run(&r, 20);
        r.resume().unwrap();
        *title.lock().unwrap() = "Plan".into();
        run(&r, 10);
        r.flush().unwrap();
        assert!(!db.export_all().unwrap().to_string().contains("Doctor"));
        assert_eq!(db.active_ms(0, i64::MAX).unwrap(), 19_000);
    }

    #[test]
    fn a_timed_pause_ends_by_itself() {
        let (r, ..) = setup();
        run(&r, 2);
        r.pause(Some(1)).unwrap();
        run(&r, 30);
        assert_eq!(r.status().mode, "paused");
        run(&r, 31);
        assert_eq!(r.status().mode, "recording");
    }

    #[test]
    fn a_newly_private_app_is_cleaned_even_before_it_was_saved() {
        let (r, db, ..) = setup();
        run(&r, 5);
        r.flush().unwrap();
        run(&r, 3);
        r.while_quiet(|| db.set_app_pref("editor.exe", "Editor", true, false)).unwrap();
        r.reload_policy().unwrap();
        run(&r, 10);
        r.flush().unwrap();
        let dump = db.export_all().unwrap()["segments"].to_string();
        assert!(!dump.contains("Plan") && !dump.contains("editor"), "{dump}");
        assert_eq!(db.active_ms(0, i64::MAX).unwrap(), 17_000);
    }

    #[test]
    fn deleted_activity_stays_deleted() {
        let (r, db, _, base) = setup();
        run(&r, 20);
        r.delete_activity(0, base + 15_000).unwrap();
        run(&r, 20);
        r.flush().unwrap();
        let first = db.activities(0, i64::MAX).unwrap()[0].start;
        assert!(first >= base + 15_000);
    }
}
