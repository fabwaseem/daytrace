// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::*;
use proptest::prelude::*;
use std::collections::BTreeMap;

const T0: i64 = 1_766_000_000_000;
const SEC: i64 = 1_000;
const MIN: i64 = 60 * SEC;
const HOUR: i64 = 60 * MIN;

/// What the database would hold after applying the engine's instructions.
#[derive(Default)]
struct Book {
    segs: BTreeMap<SegId, (Kind, i64, i64, String)>,
    clock_changes: Vec<i64>,
}

impl Book {
    fn apply(&mut self, ops: Vec<Op>) {
        for op in ops {
            match op {
                Op::Open {
                    id,
                    kind,
                    start,
                    end,
                    focus,
                } => {
                    assert!(end > start, "empty segment");
                    let app = focus.map(|f| f.app).unwrap_or_default();
                    assert!(self.segs.insert(id, (kind, start, end, app)).is_none());
                }
                Op::SetEnd { id, end } => {
                    let s = self.segs.get_mut(&id).expect("segment exists");
                    assert!(end > s.1, "segment would be empty");
                    s.2 = end;
                }
                Op::Delete { id } => {
                    assert!(self.segs.remove(&id).is_some());
                }
                Op::ClockChanged { delta_ms, .. } => self.clock_changes.push(delta_ms),
            }
            self.check_no_overlap();
        }
    }

    fn check_no_overlap(&self) {
        let mut v: Vec<_> = self.segs.values().map(|s| (s.1, s.2)).collect();
        v.sort_unstable();
        for w in v.windows(2) {
            assert!(w[0].1 <= w[1].0, "overlap: {:?} and {:?}", w[0], w[1]);
        }
    }

    fn total(&self, kind: Kind) -> i64 {
        self.segs
            .values()
            .filter(|s| s.0 == kind)
            .map(|s| s.2 - s.1)
            .sum()
    }

    fn counted(&self) -> i64 {
        self.total(Kind::Active) + self.total(Kind::Private)
    }

    fn app(&self, app: &str) -> i64 {
        self.segs
            .values()
            .filter(|s| s.3 == app)
            .map(|s| s.2 - s.1)
            .sum()
    }
}

/// A pretend PC. Time only moves when the test says so.
struct Pc {
    engine: Engine,
    book: Book,
    wall: i64,
    boot: i64,
    awake: i64,
    last_input: i64,
    typing: bool,
    locked: bool,
    focus: Option<Focus>,
}

fn app(name: &str) -> Option<Focus> {
    Some(Focus {
        app: name.into(),
        app_name: name.into(),
        title: format!("{name} window"),
        ..Focus::default()
    })
}

impl Pc {
    fn new() -> Self {
        Self::resume_from(Book::default(), T0)
    }

    /// Starts the app again on top of what was recorded before.
    fn resume_from(book: Book, wall: i64) -> Self {
        let next = book.segs.keys().max().map_or(1, |m| m + 1);
        let cov = Coverage::from_ranges(book.segs.values().map(|s| (s.1, s.2)));
        let mut pc = Pc {
            engine: Engine::new(Config::default(), next, cov),
            book,
            wall,
            boot: 50_000,
            awake: 50_000,
            last_input: 50_000,
            typing: true,
            locked: false,
            focus: app("code.exe"),
        };
        pc.tick();
        pc
    }

    fn tick(&mut self) {
        if self.typing {
            self.last_input = self.boot;
        }
        let ops = self.engine.observe(&Observation {
            at: Stamp {
                wall: self.wall,
                boot: self.boot,
                awake: self.awake,
            },
            idle_ms: self.boot - self.last_input,
            locked: self.locked,
            focus: self.focus.clone(),
        });
        self.book.apply(ops);
    }

    fn pass(&mut self, ms: i64) {
        self.wall += ms;
        self.boot += ms;
        self.awake += ms;
    }

    fn run(&mut self, ms: i64) {
        let mut left = ms;
        while left > 0 {
            let step = left.min(SEC);
            self.pass(step);
            left -= step;
            self.tick();
        }
    }

    fn sleep(&mut self, ms: i64) {
        self.wall += ms;
        self.boot += ms;
    }
}

#[test]
fn plain_work_is_counted_exactly() {
    let mut pc = Pc::new();
    pc.run(90 * MIN);
    assert_eq!(pc.book.total(Kind::Active), 90 * MIN);
    assert_eq!(pc.book.segs.len(), 1);
}

#[test]
fn switching_apps_splits_without_gap_or_overlap() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.focus = app("figma.exe");
    pc.run(5 * MIN);
    pc.focus = app("code.exe");
    pc.run(MIN);
    assert_eq!(pc.book.app("code.exe"), 11 * MIN);
    assert_eq!(pc.book.app("figma.exe"), 5 * MIN);
    assert_eq!(pc.book.counted(), 16 * MIN);
}

#[test]
fn idle_is_taken_back_to_the_last_input() {
    let mut pc = Pc::new();
    pc.run(20 * MIN);
    pc.typing = false;
    pc.run(12 * MIN);
    pc.typing = true;
    pc.run(3 * MIN);
    assert_eq!(pc.book.total(Kind::Active), 23 * MIN);
    assert_eq!(pc.book.total(Kind::Idle), 12 * MIN);
}

#[test]
fn a_pause_shorter_than_the_limit_stays_active() {
    let mut pc = Pc::new();
    pc.run(MIN);
    pc.typing = false;
    pc.run(5 * MIN - SEC);
    pc.typing = true;
    pc.run(MIN);
    assert_eq!(pc.book.total(Kind::Idle), 0);
    assert_eq!(pc.book.counted(), 7 * MIN - SEC);
}

#[test]
fn idle_trim_covers_windows_that_changed_by_themselves() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.typing = false;
    pc.run(2 * MIN);
    pc.focus = app("updater.exe");
    pc.run(2 * MIN);
    pc.focus = app("code.exe");
    pc.run(4 * MIN);
    assert_eq!(pc.book.counted(), 10 * MIN);
    assert_eq!(pc.book.app("updater.exe"), 0);
    assert_eq!(pc.book.total(Kind::Idle), 8 * MIN);
}

#[test]
fn a_call_counts_without_input_and_is_not_taken_back_later() {
    let mut pc = Pc::new();
    pc.run(5 * MIN);
    let mut call = app("zoom.exe");
    if let Some(f) = call.as_mut() {
        f.keep_active = true;
    }
    pc.focus = call;
    pc.typing = false;
    pc.run(40 * MIN);
    // The call ends and an ordinary window comes forward, still without input.
    pc.focus = app("code.exe");
    pc.run(10 * MIN);
    assert_eq!(pc.book.app("zoom.exe"), 40 * MIN);
    assert_eq!(pc.book.app("code.exe"), 5 * MIN);
    assert_eq!(pc.book.total(Kind::Idle), 10 * MIN);
}

#[test]
fn locking_stops_the_clock_at_once() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.locked = true;
    pc.typing = false;
    pc.run(30 * MIN);
    pc.locked = false;
    pc.typing = true;
    pc.run(10 * MIN);
    assert_eq!(pc.book.counted(), 20 * MIN);
    assert_eq!(pc.book.total(Kind::Locked), 30 * MIN);
}

#[test]
fn a_pc_that_locks_itself_does_not_count_the_wait() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.typing = false;
    pc.run(3 * MIN);
    pc.locked = true;
    pc.run(20 * MIN);
    assert_eq!(pc.book.counted(), 10 * MIN);
}

#[test]
fn unlocking_by_face_without_input_stays_idle_until_input() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.typing = false;
    pc.locked = true;
    pc.run(20 * MIN);
    pc.locked = false;
    pc.run(6 * MIN);
    assert_eq!(pc.book.counted(), 10 * MIN);
    pc.typing = true;
    pc.run(MIN);
    assert_eq!(pc.book.counted(), 11 * MIN);
}

#[test]
fn sleep_is_never_work() {
    let mut pc = Pc::new();
    pc.run(30 * MIN);
    pc.sleep(9 * HOUR);
    pc.run(30 * MIN);
    assert_eq!(pc.book.total(Kind::Asleep), 9 * HOUR + SEC);
    assert_eq!(pc.book.counted(), HOUR - SEC);
}

#[test]
fn going_to_sleep_by_itself_does_not_count_the_wait() {
    let mut pc = Pc::new();
    pc.run(30 * MIN);
    pc.typing = false;
    pc.run(4 * MIN);
    pc.sleep(HOUR);
    pc.run(SEC);
    assert_eq!(pc.book.counted(), 30 * MIN);
}

#[test]
fn waking_for_updates_at_night_is_not_work() {
    let mut pc = Pc::new();
    pc.run(30 * MIN);
    pc.typing = false;
    pc.run(10 * SEC);
    pc.sleep(3 * HOUR);
    // Awake for four minutes, nobody there: shorter than the idle limit.
    pc.run(4 * MIN);
    pc.sleep(3 * HOUR);
    pc.run(MIN);
    assert_eq!(pc.book.counted(), 30 * MIN + 10 * SEC);
    pc.typing = true;
    pc.run(5 * MIN);
    assert_eq!(pc.book.counted(), 35 * MIN + 10 * SEC);
}

#[test]
fn a_stall_is_left_blank_instead_of_guessed() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.pass(7 * MIN);
    pc.run(10 * MIN);
    assert_eq!(pc.book.counted(), 20 * MIN - SEC);
}

#[test]
fn clock_set_forward_adds_no_time() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.wall += HOUR;
    pc.run(10 * MIN);
    assert_eq!(pc.book.counted(), 20 * MIN);
    assert_eq!(pc.book.clock_changes, vec![HOUR]);
}

#[test]
fn clock_set_back_does_not_count_the_same_hour_twice() {
    let mut pc = Pc::new();
    pc.run(2 * HOUR);
    pc.wall -= HOUR;
    pc.run(90 * MIN);
    // One hour repeats and keeps its first recording. Thirty minutes are new.
    assert_eq!(pc.book.counted(), 2 * HOUR + 30 * MIN);
    assert_eq!(pc.book.clock_changes, vec![-HOUR]);
}

#[test]
fn small_clock_corrections_pass_silently() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.wall -= 800;
    pc.run(10 * MIN);
    pc.wall += 800;
    pc.run(10 * MIN);
    assert!(pc.book.clock_changes.is_empty());
    assert!((pc.book.counted() - 30 * MIN).abs() <= 2 * SEC);
}

#[test]
fn a_far_future_clock_does_not_block_recording_after_it_is_fixed() {
    let mut pc = Pc::new();
    let year = 365 * 24 * HOUR;
    pc.wall += 4 * year;
    pc.run(5 * MIN);
    pc.wall -= 4 * year;
    pc.run(30 * MIN);
    assert_eq!(pc.book.counted(), 35 * MIN);
    // The same after a restart, when only the database remembers.
    let (book, wall) = (std::mem::take(&mut pc.book), pc.wall);
    let mut pc = Pc::resume_from(book, wall);
    pc.run(10 * MIN);
    assert_eq!(pc.book.counted(), 45 * MIN);
}

#[test]
fn set_back_into_free_time_fills_only_the_free_part() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.sleep(0);
    pc.locked = true;
    pc.run(MIN);
    pc.locked = false;
    pc.wall += 20 * MIN;
    pc.run(10 * MIN);
    // Back to the middle of the free stretch between the two.
    pc.wall -= 25 * MIN;
    pc.run(20 * MIN);
    // Free: from T0+16 to T0+31 (15 min). Recorded: T0+31 to T0+41.
    assert_eq!(pc.book.counted(), 35 * MIN);
}

#[test]
fn clock_change_while_idle_trims_the_right_minutes() {
    let mut pc = Pc::new();
    pc.run(20 * MIN);
    pc.typing = false;
    pc.run(3 * MIN);
    pc.wall += 2 * HOUR;
    pc.run(6 * MIN);
    pc.typing = true;
    pc.run(MIN);
    assert_eq!(pc.book.total(Kind::Active), 21 * MIN);
    assert_eq!(pc.book.total(Kind::Idle), 9 * MIN);
}

#[test]
fn sleep_and_clock_change_together() {
    let mut pc = Pc::new();
    pc.run(20 * MIN);
    pc.sleep(HOUR);
    pc.wall -= 3 * HOUR;
    pc.run(10 * MIN);
    assert_eq!(pc.book.counted(), 30 * MIN - SEC);
    assert_eq!(pc.book.total(Kind::Asleep), 0);
}

#[test]
fn midnight_needs_no_special_case() {
    // Segments are stored in UTC and cut by day when read (see `core::day`).
    let mut pc = Pc::new();
    pc.run(26 * HOUR);
    assert_eq!(pc.book.counted(), 26 * HOUR);
}

#[test]
fn paused_time_is_not_work_and_keeps_no_identity() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.engine.set_paused(true);
    pc.run(15 * MIN);
    pc.engine.set_paused(false);
    pc.run(5 * MIN);
    assert_eq!(pc.book.counted(), 15 * MIN);
    assert_eq!(pc.book.total(Kind::Paused), 15 * MIN);
    assert!(
        pc.book
            .segs
            .values()
            .filter(|s| s.0 == Kind::Paused)
            .all(|s| s.3.is_empty())
    );
}

#[test]
fn private_apps_keep_only_their_duration() {
    let mut pc = Pc::new();
    pc.run(MIN);
    pc.focus = Some(Focus {
        private: true,
        app: "leaked.exe".into(),
        ..Focus::default()
    });
    pc.run(4 * MIN);
    assert_eq!(pc.book.total(Kind::Private), 4 * MIN);
    assert_eq!(pc.book.app("leaked.exe"), 0);
}

#[test]
fn restart_continues_without_counting_the_break() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    let (book, wall) = (std::mem::take(&mut pc.book), pc.wall);
    let mut pc = Pc::resume_from(book, wall + 30 * MIN);
    pc.run(10 * MIN);
    assert_eq!(pc.book.counted(), 20 * MIN);
}

#[test]
fn restart_with_an_earlier_clock_is_reported_and_not_doubled() {
    let mut pc = Pc::new();
    pc.run(HOUR);
    let (book, wall) = (std::mem::take(&mut pc.book), pc.wall);
    let mut pc = Pc::resume_from(book, wall - 30 * MIN);
    assert_eq!(pc.book.clock_changes, vec![-30 * MIN]);
    pc.run(40 * MIN);
    assert_eq!(pc.book.counted(), HOUR + 10 * MIN);
}

#[test]
fn repeated_and_reversed_readings_add_nothing() {
    let mut pc = Pc::new();
    pc.run(MIN);
    pc.tick();
    pc.tick();
    pc.boot -= 5 * SEC;
    pc.awake -= 5 * SEC;
    pc.tick();
    assert_eq!(pc.book.counted(), MIN);
}

#[test]
fn deleting_a_range_does_not_bring_it_back() {
    let mut pc = Pc::new();
    pc.run(10 * MIN);
    pc.book.segs.clear();
    pc.engine.forget(T0, pc.wall);
    pc.typing = false;
    pc.run(6 * MIN);
    let earliest = pc.book.segs.values().map(|s| s.1).min();
    assert!(earliest.is_some_and(|e| e >= T0 + 10 * MIN));
}

#[derive(Debug, Clone)]
enum Step {
    Run(i64),
    Typing(bool),
    Lock(bool),
    Pause(bool),
    Sleep(i64),
    Stall(i64),
    Clock(i64),
    App(u8),
    Restart,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => (1..900i64).prop_map(|s| Step::Run(s * SEC)),
        3 => any::<bool>().prop_map(Step::Typing),
        2 => any::<bool>().prop_map(Step::Lock),
        1 => any::<bool>().prop_map(Step::Pause),
        2 => (3..40_000i64).prop_map(|s| Step::Sleep(s * SEC)),
        1 => (16..4_000i64).prop_map(|s| Step::Stall(s * SEC)),
        2 => (-20_000..20_000i64).prop_map(|s| Step::Clock(s * SEC)),
        3 => (0..5u8).prop_map(Step::App),
        1 => Just(Step::Restart),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// Whatever happens, no wall time is recorded twice (checked after every
    /// instruction in `Book::apply`), and the time counted as work never exceeds
    /// the time the PC was awake, watched, unlocked and unpaused.
    #[test]
    fn never_counts_more_than_really_passed(steps in prop::collection::vec(step(), 1..40)) {
        let mut pc = Pc::new();
        let mut ceiling = 0i64;
        let mut jumps = 0i64;
        for s in steps {
            match s {
                Step::Run(ms) => {
                    pc.run(ms);
                    if !pc.locked && !pc.engine.is_paused() {
                        ceiling += ms;
                    }
                }
                Step::Typing(t) => pc.typing = t,
                Step::Lock(l) => pc.locked = l,
                Step::Pause(p) => pc.engine.set_paused(p),
                Step::Sleep(ms) => pc.sleep(ms),
                Step::Stall(ms) => pc.pass(ms),
                Step::Clock(ms) => { pc.wall += ms; jumps += 1; }
                Step::App(0) => pc.focus = None,
                Step::App(1) => {
                    pc.focus = app("zoom.exe").map(|f| Focus { keep_active: true, ..f });
                }
                Step::App(2) => pc.focus = Some(Focus { private: true, ..Focus::default() }),
                Step::App(n) => pc.focus = app(&format!("app{n}.exe")),
                Step::Restart => {
                    let (book, wall) = (std::mem::take(&mut pc.book), pc.wall);
                    pc = Pc::resume_from(book, wall);
                }
            }
        }
        // Clock steps under the tolerance are taken as drift.
        let slack = jumps * CLOCK_TOLERANCE_MS;
        prop_assert!(pc.book.counted() <= ceiling + slack,
            "counted {} of at most {}", pc.book.counted(), ceiling);
    }
}
