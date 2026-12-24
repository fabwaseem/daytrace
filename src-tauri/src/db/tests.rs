// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

use super::*;
use crate::core::engine::{Focus, Kind, Op};
use crate::core::reports::Rounding;

const MIN: i64 = 60_000;

fn seg(id: i64, start: i64, end: i64, app: &str, title: &str) -> Op {
    Op::Open {
        id,
        kind: Kind::Active,
        start: start * MIN,
        end: end * MIN,
        focus: Some(Focus {
            app: app.into(),
            app_name: app.into(),
            title: title.into(),
            ..Focus::default()
        }),
    }
}

fn project(db: &Db, name: &str, rate: Option<i64>, client: Option<i64>) -> i64 {
    db.save_project(&ProjectInput {
        id: None,
        client_id: client,
        name: name.into(),
        color: "azurite".into(),
        rate_minor: rate,
        currency: "EUR".into(),
        billable: true,
        budget_kind: "hours".into(),
        budget_value: 0,
        budget_period: "total".into(),
        rounding: Rounding {
            minutes: 15,
            ..Rounding::default()
        },
        archived: false,
        reprice: false,
    })
    .unwrap()
}

fn give(start: i64, end: i64, project: Option<i64>) -> AssignInput {
    AssignInput {
        start: start * MIN,
        end: end * MIN,
        project_id: project,
        ..AssignInput::default()
    }
}

fn spans(db: &Db) -> Vec<(i64, i64, Option<i64>)> {
    db.entries(0, i64::MAX)
        .unwrap()
        .iter()
        .map(|e| (e.start / MIN, e.end / MIN, e.project_id))
        .collect()
}

#[test]
fn the_database_refuses_overlapping_segments() {
    let db = Db::in_memory().unwrap();
    db.apply_ops(&[seg(1, 0, 10, "a.exe", ""), seg(2, 10, 20, "a.exe", "")]).unwrap();
    assert!(db.apply_ops(&[seg(3, 5, 6, "a.exe", "")]).is_err());
    assert!(db.apply_ops(&[seg(3, 19, 30, "a.exe", "")]).is_err());
    assert!(db.apply_ops(&[Op::SetEnd { id: 1, end: 11 * MIN }]).is_err());
    db.apply_ops(&[seg(3, 20, 30, "a.exe", "")]).unwrap();
    assert_eq!(db.active_ms(5 * MIN, 25 * MIN).unwrap(), 20 * MIN);
}

#[test]
fn a_failed_batch_leaves_nothing_behind() {
    let db = Db::in_memory().unwrap();
    assert!(db.apply_ops(&[seg(1, 0, 10, "a.exe", ""), seg(2, 5, 9, "a.exe", "")]).is_err());
    assert!(db.activities(0, i64::MAX).unwrap().is_empty());
}

#[test]
fn deleting_a_range_cuts_exactly() {
    let db = Db::in_memory().unwrap();
    db.apply_ops(&[seg(1, 0, 60, "a.exe", "secret"), seg(2, 60, 90, "b.exe", "x")]).unwrap();
    db.delete_activity(20 * MIN, 30 * MIN).unwrap();
    let left: Vec<_> = db
        .activities(0, i64::MAX)
        .unwrap()
        .iter()
        .map(|a| (a.start / MIN, a.end / MIN))
        .collect();
    assert_eq!(left, [(0, 20), (30, 60), (60, 90)]);
    db.delete_activity(10 * MIN, 70 * MIN).unwrap();
    let left: Vec<_> = db
        .activities(0, i64::MAX)
        .unwrap()
        .iter()
        .map(|a| (a.start / MIN, a.end / MIN))
        .collect();
    assert_eq!(left, [(0, 10), (70, 90)]);
}

#[test]
fn assigning_over_existing_entries_replaces_only_that_part() {
    let db = Db::in_memory().unwrap();
    let (a, b) = (project(&db, "A", None, None), project(&db, "B", None, None));
    db.assign(&[give(0, 60, Some(a))]).unwrap();
    db.assign(&[give(20, 30, Some(b))]).unwrap();
    assert_eq!(spans(&db), [(0, 20, Some(a)), (20, 30, Some(b)), (30, 60, Some(a))]);
    db.assign(&[give(10, 50, None)]).unwrap();
    assert_eq!(spans(&db), [(0, 10, Some(a)), (10, 50, None), (50, 60, Some(a))]);
    let total: i64 = spans(&db).iter().map(|s| s.1 - s.0).sum();
    assert_eq!(total, 60);
}

#[test]
fn undo_and_redo_restore_every_step_exactly() {
    let db = Db::in_memory().unwrap();
    let a = project(&db, "A", None, None);
    let b = project(&db, "B", None, None);
    let mut states = vec![spans(&db)];
    db.assign(&[give(0, 60, Some(a))]).unwrap();
    states.push(spans(&db));
    db.assign(&[give(20, 30, Some(b)), give(40, 70, Some(b))]).unwrap();
    states.push(spans(&db));
    db.delete_project(b).unwrap();
    states.push(spans(&db));
    for want in states.iter().rev().skip(1) {
        db.undo().unwrap().unwrap();
        assert_eq!(&spans(&db), want);
    }
    for want in states.iter().skip(1) {
        db.redo().unwrap().unwrap();
        assert_eq!(&spans(&db), want);
    }
    assert_eq!(db.redo().unwrap(), None);
    db.undo().unwrap();
    db.assign(&[give(100, 110, Some(a))]).unwrap();
    assert_eq!(db.undo_state().unwrap().redo, None);
}

#[test]
fn a_failed_change_is_not_undoable() {
    let db = Db::in_memory().unwrap();
    assert!(db.assign(&[give(0, 10, Some(99))]).is_err());
    assert!(db.assign(&[give(10, 5, None)]).is_err());
    assert_eq!(db.undo_state().unwrap(), UndoState::default());
}

#[test]
fn rates_fall_back_and_are_kept_on_past_entries() {
    let db = Db::in_memory().unwrap();
    let client = db
        .save_client(&ClientInput {
            id: None,
            name: "Northwind".into(),
            rate_minor: Some(8_000),
            currency: "eur".into(),
            archived: false,
            details: String::new(),
        })
        .unwrap();
    let p = project(&db, "A", None, Some(client));
    db.assign(&[give(0, 60, Some(p))]).unwrap();
    let mut input = ProjectInput {
        id: Some(p),
        client_id: Some(client),
        name: "A".into(),
        color: "azurite".into(),
        rate_minor: Some(9_500),
        currency: "EUR".into(),
        billable: true,
        budget_kind: "money".into(),
        budget_value: 100_000,
        budget_period: "total".into(),
        rounding: Rounding {
            minutes: 15,
            ..Rounding::default()
        },
        archived: false,
        reprice: false,
    };
    db.save_project(&input).unwrap();
    assert_eq!(db.entries(0, i64::MAX).unwrap()[0].rate_minor, 8_000);
    assert_eq!(db.projects(0, 1).unwrap()[0].budget_used, 8_000);
    input.reprice = true;
    db.save_project(&input).unwrap();
    assert_eq!(db.entries(0, i64::MAX).unwrap()[0].rate_minor, 9_500);
}

#[test]
fn rules_are_learned_strengthened_and_silenced() {
    let db = Db::in_memory().unwrap();
    let (a, b) = (project(&db, "A", None, None), project(&db, "B", None, None));
    db.apply_ops(&[
        seg(1, 0, 30, "code.exe", "main.rs - harbour-api - Code"),
        seg(2, 30, 60, "code.exe", "lib.rs - harbour-api - Code"),
        seg(3, 60, 90, "code.exe", "x.rs - harbour-api - Code"),
    ])
    .unwrap();
    db.assign(&[give(0, 30, Some(a))]).unwrap();
    let r = db.rules().unwrap();
    assert_eq!((r.len(), r[0].project_id, r[0].hits), (1, a, 1));
    db.assign(&[give(30, 60, Some(a))]).unwrap();
    assert_eq!(db.rules().unwrap()[0].hits, 2);
    // Corrected twice: the old rule loses its majority and the new one leads.
    db.assign(&[give(60, 90, Some(b))]).unwrap();
    db.assign(&[give(30, 60, Some(b))]).unwrap();
    let r = db.rules().unwrap();
    let old = r.iter().find(|r| r.project_id == a).unwrap();
    assert!(old.misses >= 1);
    assert!(r.iter().any(|r| r.project_id == b && r.trusted()));
}

#[test]
fn private_apps_and_excluded_titles_clean_up_the_past() {
    let db = Db::in_memory().unwrap();
    db.apply_ops(&[
        seg(1, 0, 10, "signal.exe", "Alice"),
        seg(2, 10, 20, "chrome.exe", "Medical RESULTS"),
    ])
    .unwrap();
    db.set_app_pref("Signal.exe", "Signal", true, false).unwrap();
    db.add_excluded("medical").unwrap();
    let dump = db.export_all().unwrap()["segments"].to_string();
    assert!(!dump.contains("Alice") && !dump.contains("signal") && !dump.contains("RESULTS"));
    assert_eq!(db.active_ms(0, 60 * MIN).unwrap(), 20 * MIN);
}

#[test]
fn the_file_is_encrypted_and_needs_the_right_key() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("daytrace.db");
    let key = Key::new([7; KEY_LEN]);
    {
        let db = Db::open(&path, &key).unwrap();
        db.apply_ops(&[seg(1, 0, 10, "code.exe", "very-secret-title")]).unwrap();
        // The write-ahead log must be encrypted too.
        for f in ["daytrace.db", "daytrace.db-wal"] {
            let bytes = std::fs::read(dir.path().join(f)).unwrap();
            assert!(!bytes.windows(17).any(|w| w == b"very-secret-title"));
            assert!(!bytes.starts_with(b"SQLite format 3"));
        }
    }
    assert!(matches!(
        Db::open(&path, &Key::new([8; KEY_LEN])),
        Err(AppError::WrongKey)
    ));
    let db = Db::open(&path, &key).unwrap();
    assert_eq!(db.activities(0, i64::MAX).unwrap().len(), 1);
    db.checkpoint().unwrap();
    drop(db);
    Db::verify_file(&path, &key).unwrap();
}
