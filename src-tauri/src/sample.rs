// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Sample data for a first look. It is played through the real engine into a
//! separate database in memory, so it can never mix with recorded time. Every
//! person, company and file name is invented.

use jiff::{civil::Date, tz::TimeZone};

use crate::core::coverage::Coverage;
use crate::core::day;
use crate::core::engine::{Config, Engine, Focus, Observation, Op, Stamp};
use crate::core::reports::{RoundMode, RoundScope, Rounding};
use crate::core::rules::Rule;
use crate::db::{AssignInput, ClientInput, Db, DraftLine, ProjectInput, TaskInput};
use crate::error::Result;
use crate::export::{Heading, SheetOptions};

const MIN: i64 = 60_000;
/// Fast enough to build ten days at once, short enough for the engine.
const TICK: i64 = 10_000;

/// Program, name, titles and domain of one kind of activity.
struct Scene {
    app: &'static str,
    name: &'static str,
    titles: &'static [&'static str],
    domain: Option<&'static str>,
}

const CODE: Scene = Scene {
    app: "code.exe",
    name: "Visual Studio Code",
    titles: &[
        "booking.ts - harbour-booking - Visual Studio Code",
        "calendar.tsx - harbour-booking - Visual Studio Code",
        "availability.test.ts - harbour-booking - Visual Studio Code",
        "rates.ts - harbour-booking - Visual Studio Code",
    ],
    domain: None,
};
const STAGING: Scene = Scene {
    app: "chrome.exe",
    name: "Google Chrome",
    titles: &["Harbour & Finch: choose a berth - Google Chrome", "Harbour & Finch: checkout - Google Chrome"],
    domain: Some("staging.harbourfinch.example"),
};
const BRAND: Scene = Scene {
    app: "figma.exe",
    name: "Figma",
    titles: &["Lindqvist brand sheet - Figma", "Lindqvist packaging v3 - Figma"],
    domain: None,
};
const PORTAL: Scene = Scene {
    app: "code.exe",
    name: "Visual Studio Code",
    titles: &[
        "appointments.rs - orchard-portal - Visual Studio Code",
        "letters.rs - orchard-portal - Visual Studio Code",
    ],
    domain: None,
};
const MAIL: Scene = Scene {
    app: "outlook.exe",
    name: "Outlook",
    titles: &["Inbox - Outlook", "Re: Berth prices for spring - Outlook"],
    domain: None,
};
const CALL: Scene = Scene {
    app: "zoom.exe",
    name: "Zoom",
    titles: &["Zoom Meeting"],
    domain: None,
};
const DOCS: Scene = Scene {
    app: "chrome.exe",
    name: "Google Chrome",
    titles: &["Date picker patterns - Google Chrome", "Accessible tables - Google Chrome"],
    domain: Some("handbook.example"),
};
const NEWS: Scene = Scene {
    app: "chrome.exe",
    name: "Google Chrome",
    titles: &["Morning headlines - Google Chrome"],
    domain: Some("dailypaper.example"),
};

#[derive(Clone, Copy)]
enum Step {
    /// Mostly one scene, with short looks at others.
    Work(&'static Scene, i64),
    Idle(i64),
    Lock(i64),
    Private(i64),
}

use Step::{Idle, Lock, Private, Work};

const DAYS: &[(i64, &[Step])] = &[
    (
        8 * 60 + 52,
        &[
            Work(&MAIL, 14), Work(&CODE, 74), Idle(9), Work(&CODE, 41), Work(&CALL, 32),
            Work(&BRAND, 26), Lock(48), Work(&BRAND, 83), Idle(12), Work(&STAGING, 22),
            Work(&CODE, 57), Work(&NEWS, 9),
        ],
    ),
    (
        9 * 60 + 8,
        &[
            Work(&NEWS, 8), Work(&PORTAL, 96), Idle(11), Work(&PORTAL, 38), Private(7),
            Lock(55), Work(&CALL, 45), Work(&PORTAL, 64), Idle(8), Work(&MAIL, 18),
            Work(&CODE, 49),
        ],
    ),
    (
        8 * 60 + 41,
        &[
            Work(&CODE, 108), Idle(14), Work(&DOCS, 21), Work(&CODE, 36), Lock(41),
            Work(&BRAND, 72), Work(&MAIL, 12), Idle(7), Work(&BRAND, 58), Work(&STAGING, 31),
        ],
    ),
    (
        9 * 60 + 27,
        &[
            Work(&MAIL, 22), Work(&CALL, 28), Work(&PORTAL, 81), Lock(62), Work(&PORTAL, 77),
            Idle(10), Work(&CODE, 66), Work(&NEWS, 11), Work(&CODE, 24),
        ],
    ),
];

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % n).unwrap_or(0)
    }
}

fn focus(s: &Scene, title: usize) -> Focus {
    Focus {
        app: s.app.into(),
        app_name: s.name.into(),
        title: s.titles[title % s.titles.len()].into(),
        domain: s.domain.map(Into::into),
        private: false,
        keep_active: s.app == "zoom.exe",
    }
}

struct Player {
    engine: Engine,
    boot: i64,
    awake: i64,
    last_input: i64,
    ops: Vec<Op>,
}

impl Player {
    fn play(&mut self, wall: &mut i64, minutes: i64, locked: bool, typing: bool, f: Option<Focus>) {
        for _ in 0..(minutes * MIN / TICK) {
            *wall += TICK;
            self.boot += TICK;
            self.awake += TICK;
            if typing {
                self.last_input = self.boot;
            }
            self.ops.extend(self.engine.observe(&Observation {
                at: Stamp {
                    wall: *wall,
                    boot: self.boot,
                    awake: self.awake,
                },
                idle_ms: self.boot - self.last_input,
                locked,
                focus: f.clone(),
            }));
        }
    }
}

pub fn build(today: Date, tz: &TimeZone, currency: &str) -> Result<Db> {
    let db = Db::in_memory()?;
    let mut dice = Dice(20_260_504);

    let client = |name: &str, rate, details: &str| {
        db.save_client(&ClientInput {
            id: None,
            name: name.into(),
            rate_minor: Some(rate),
            currency: currency.into(),
            archived: false,
            details: details.into(),
        })
    };
    let harbour = client("Harbour & Finch", 9_500, "Accounts department\n12 Dock Street, Example Town")?;
    let lindqvist = client("Lindqvist Studio", 8_800, "Studio 3, Example Yard")?;
    let orchard = client("Orchard Clinic", 10_500, "")?;
    let project = |name: &str, client, color: &str, billable, budget: (&str, i64, &str), step| {
        db.save_project(&ProjectInput {
            id: None,
            client_id: client,
            name: name.into(),
            color: color.into(),
            rate_minor: None,
            currency: currency.into(),
            billable,
            budget_kind: budget.0.into(),
            budget_value: budget.1,
            budget_period: budget.2.into(),
            rounding: Rounding {
                mode: if step > 1 { RoundMode::Nearest } else { RoundMode::None },
                minutes: step,
                scope: RoundScope::Day,
            },
            archived: false,
            reprice: false,
        })
    };
    let booking = project("Booking site", Some(harbour), "azurite", true, ("hours", 40 * 60 * MIN, "total"), 15)?;
    let brand = project("Brand refresh", Some(lindqvist), "ochre", true, ("money", 240_000, "month"), 6)?;
    let portal = project("Patient portal", Some(orchard), "malachite", true, ("none", 0, "total"), 15)?;
    let office = project("Office", None, "slate", false, ("none", 0, "total"), 1)?;
    for (p, name) in [(booking, "Build"), (booking, "Design"), (portal, "Build"), (portal, "Meetings")] {
        db.save_task(&TaskInput {
            id: None,
            project_id: p,
            name: name.into(),
            rate_minor: None,
            archived: false,
        })?;
    }
    let rule = |project_id, app: Option<&str>, domain: Option<&str>, title: Option<&str>| {
        db.save_rule(&Rule {
            project_id,
            app: app.map(Into::into),
            domain: domain.map(Into::into),
            title_contains: title.map(Into::into),
            enabled: true,
            ..Rule::default()
        })
    };
    rule(booking, Some("code.exe"), None, Some("harbour-booking"))?;
    rule(booking, None, Some("harbourfinch.example"), None)?;
    rule(brand, Some("figma.exe"), None, Some("Lindqvist"))?;
    rule(portal, Some("code.exe"), None, Some("orchard-portal"))?;
    rule(office, Some("outlook.exe"), None, None)?;

    let mut player = Player {
        engine: Engine::new(Config::default(), 1, Coverage::default()),
        boot: 0,
        awake: 0,
        last_input: 0,
        ops: Vec::new(),
    };
    let mut dates = Vec::new();
    let mut d = today;
    while dates.len() < 10 {
        if d == today || !matches!(d.weekday(), jiff::civil::Weekday::Saturday | jiff::civil::Weekday::Sunday) {
            dates.push(d);
        }
        d = d.yesterday().unwrap_or(d);
    }
    dates.reverse();

    let mut given: Vec<AssignInput> = Vec::new();
    let last = dates.len() - 1;
    let mut slept_since: Option<i64> = None;
    for (n, date) in dates.iter().enumerate() {
        let (start_minute, steps) = DAYS[(n + 2) % DAYS.len()];
        let shift = i64::try_from(dice.roll(17)).unwrap_or(0) - 8;
        let mut wall = day::bounds(*date, tz).0 + (start_minute + shift) * MIN;
        // The PC slept since the evening before.
        player.boot += slept_since.map_or(0, |t| wall - t);
        player.last_input = player.boot;
        for step in steps {
            let from = wall;
            match *step {
                Work(scene, minutes) => {
                    let mut left = minutes;
                    let mut title = dice.roll(4);
                    while left > 0 {
                        let chunk = (3 + i64::try_from(dice.roll(9)).unwrap_or(0)).min(left);
                        let detour = scene.app != "zoom.exe" && dice.roll(3) == 0 && left < minutes;
                        let f = if detour {
                            focus([&MAIL, &DOCS][dice.roll(2)], dice.roll(2))
                        } else {
                            title += 1;
                            focus(scene, title)
                        };
                        let chunk = if detour { chunk.min(2) } else { chunk };
                        player.play(&mut wall, chunk, false, !f.keep_active, Some(f));
                        left -= chunk;
                    }
                    let owner = match scene.titles[0] {
                        t if t == CODE.titles[0] || t == STAGING.titles[0] => Some(booking),
                        t if t == BRAND.titles[0] => Some(brand),
                        t if t == PORTAL.titles[0] => Some(portal),
                        t if t == CALL.titles[0] => Some(portal),
                        t if t == MAIL.titles[0] => Some(office),
                        _ => None,
                    };
                    // Today waits for review, and yesterday is half done.
                    let done = n + 1 < last || (n + 1 == last && wall < day::bounds(*date, tz).0 + 780 * MIN);
                    if done {
                        given.push(AssignInput {
                            start: from,
                            end: wall,
                            project_id: owner,
                            note: if scene.app == "zoom.exe" { "Weekly call".into() } else { String::new() },
                            ..AssignInput::default()
                        });
                    }
                }
                Idle(m) => player.play(&mut wall, m, false, false, Some(focus(&CODE, 0))),
                Lock(m) => player.play(&mut wall, m, true, false, None),
                Private(m) => player.play(
                    &mut wall,
                    m,
                    false,
                    true,
                    Some(Focus {
                        private: true,
                        ..Focus::default()
                    }),
                ),
            }
        }
        slept_since = Some(wall);
    }
    db.apply_ops(&player.ops)?;
    db.assign(&given)?;

    let (lo, _) = day::bounds(today, tz);
    db.import_calendar(
        "Sample calendar",
        lo,
        &[
            crate::core::ics::Event {
                uid: "1".into(),
                title: "Harbour & Finch check-in".into(),
                start: lo + 690 * MIN,
                end: lo + 720 * MIN,
            },
            crate::core::ics::Event {
                uid: "2".into(),
                title: "Lunch with Ines".into(),
                start: lo + 750 * MIN,
                end: lo + 800 * MIN,
            },
        ],
    )?;
    // Invented too: what this freelancer would have written down from memory.
    for (date, minutes) in dates.iter().zip([255, 240, 300, 330]) {
        db.save_guess(&date.to_string(), Some(minutes * MIN))?;
    }
    // One sheet already went out, and an hour of that time was missed on it.
    if let Some(sent) = dates.get(5) {
        let client = db.projects(0, 0)?.into_iter().find(|p| p.id == booking).and_then(|p| p.client_id);
        let desk = crate::sheets::desk(&db, client, *sent, tz)?;
        let missed = desk.lines.iter().filter(|l| l.line.ms >= 30 * MIN).min_by_key(|l| l.line.ms);
        let key = missed.map(|l| (l.line.date.clone(), l.line.project_id, l.line.task_id.unwrap_or(0)));
        let line = |included| DraftLine { text: None, included };
        if let Some(k) = &key {
            db.save_draft_line(k, &line(false))?;
        }
        let ready = crate::sheets::ready(&db, client, *sent, tz)?;
        let heading = Heading {
            business: "Sample Studio".into(),
            client: ready.client.clone(),
            period: format!("{} to {}", ready.report.from, ready.report.to),
            ..Heading::default()
        };
        let options = SheetOptions {
            reference: "2026-014".into(),
            ..SheetOptions::default()
        };
        let content = crate::sheets::Content { report: ready.report.clone(), heading, options };
        crate::sheets::send(&db, &ready, Some(&content), day::bounds(*sent, tz).0 + 18 * 60 * MIN)?;
        if let Some(k) = &key {
            db.save_draft_line(k, &line(true))?;
        }
    }
    db.clear_undo()?;
    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn sample_days_are_plausible_and_never_double_counted() {
        let tz = TimeZone::get("Europe/Berlin").unwrap();
        let today = date(2026, 12, 24);
        let db = build(today, &tz, "EUR").unwrap();
        assert!(db.clock_changes(0, i64::MAX).unwrap().is_empty());
        let (lo, hi) = day::bounds(today, &tz);
        let ms = db.active_ms(lo, hi).unwrap();
        assert!((5 * 60 * MIN..9 * 60 * MIN).contains(&ms), "{}", ms / MIN);
        assert!(db.entries(lo, hi).unwrap().is_empty());
        let all = db.activities(0, i64::MAX).unwrap();
        for w in all.windows(2) {
            assert!(w[0].end <= w[1].start);
        }
        assert_eq!(db.undo_state().unwrap().undo, None);
        assert_eq!(db.projects(0, i64::MAX).unwrap().len(), 4);
    }
}
