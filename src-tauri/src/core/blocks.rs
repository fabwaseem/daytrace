// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Groups a day's raw activity into a short list of readable blocks.
//!
//! People flick between windows constantly. A block is a stretch mostly about one
//! thing; short detours are folded into it rather than listed.

use serde::Serialize;
use std::collections::HashMap;

use super::engine::Kind;
use super::rules::{Rule, best_match};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub kind: Kind,
    pub start: i64,
    pub end: i64,
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub domain: Option<String>,
}

impl Activity {
    pub fn ms(&self) -> i64 {
        self.end - self.start
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Grouping {
    /// Anything shorter is folded into its neighbour.
    pub min_block_ms: i64,
    /// Breaks shorter than this do not split a block.
    pub bridge_ms: i64,
}

impl Default for Grouping {
    fn default() -> Self {
        Self {
            min_block_ms: 5 * 60_000,
            bridge_ms: 3 * 60_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub label: String,
    pub ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Work,
    Private,
    /// Idle, locked or asleep. Can still be assigned, for example to a meeting.
    Away,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub kind: BlockKind,
    pub start: i64,
    pub end: i64,
    /// Time in use, without the short breaks inside the block.
    pub active_ms: i64,
    pub label: String,
    pub title: String,
    pub apps: Vec<Part>,
    pub titles: Vec<Part>,
    pub suggested_project: Option<i64>,
    pub suggested_task: Option<i64>,
    pub suggested_rule: Option<i64>,
    /// Set when a rule may assign the block without asking.
    #[serde(skip)]
    pub auto_rule: Option<i64>,
}

struct Run {
    from: usize,
    to: usize,
    span: i64,
    keys: HashMap<String, i64>,
    key: String,
}

impl Run {
    fn absorb(&mut self, other: Run) {
        self.from = self.from.min(other.from);
        self.to = self.to.max(other.to);
        self.span += other.span;
        for (k, ms) in other.keys {
            *self.keys.entry(k).or_default() += ms;
        }
        self.key = dominant(&self.keys);
    }
}

fn dominant(keys: &HashMap<String, i64>) -> String {
    keys.iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(k, _)| k.clone())
        .unwrap_or_default()
}

/// `activities` must be sorted and must not overlap.
pub fn group(activities: &[Activity], rules: &[Rule], g: Grouping) -> Vec<Block> {
    let mut blocks = Vec::new();

    let counted: Vec<&Activity> = activities.iter().filter(|a| a.kind.counts()).collect();
    let mut i = 0;
    while i < counted.len() {
        let mut j = i + 1;
        while j < counted.len() && counted[j].start - counted[j - 1].end < g.bridge_ms {
            j += 1;
        }
        group_stretch(&counted[i..j], rules, g, &mut blocks);
        i = j;
    }

    away_blocks(activities, g, &mut blocks);
    blocks.sort_by_key(|b| b.start);
    blocks
}

fn key_of(a: &Activity, rules: &[Rule]) -> String {
    if a.kind == Kind::Private {
        return "private".into();
    }
    if let Some(r) = best_match(rules, a) {
        return format!("p{}:{}", r.project_id, r.task_id.unwrap_or(0));
    }
    format!("a{}:{}", a.app, a.domain.as_deref().unwrap_or(""))
}

fn group_stretch(acts: &[&Activity], rules: &[Rule], g: Grouping, out: &mut Vec<Block>) {
    let mut runs: Vec<Run> = Vec::new();
    for (i, a) in acts.iter().enumerate() {
        let key = key_of(a, rules);
        match runs.last_mut() {
            Some(r) if r.key == key => {
                r.to = i;
                r.span += a.ms();
                *r.keys.entry(key).or_default() += a.ms();
            }
            _ => runs.push(Run {
                from: i,
                to: i,
                span: a.ms(),
                keys: HashMap::from([(key.clone(), a.ms())]),
                key,
            }),
        }
    }

    // Fold the shortest run into a neighbour until every run is long enough.
    while runs.len() > 1 {
        let Some((at, _)) = runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.span < g.min_block_ms)
            .min_by_key(|(i, r)| (r.span, *i))
        else {
            break;
        };
        let into_previous = match (at.checked_sub(1).map(|p| &runs[p]), runs.get(at + 1)) {
            (Some(p), Some(n)) => p.span >= n.span,
            (Some(_), None) => true,
            _ => false,
        };
        let target = if into_previous { at - 1 } else { at };
        let right = runs.remove(target + 1);
        runs[target].absorb(right);
        join_equal(&mut runs, target);
    }

    for r in &runs {
        out.push(describe(&acts[r.from..=r.to], rules));
    }
}

/// After a merge the neighbours may be about the same thing.
fn join_equal(runs: &mut Vec<Run>, at: usize) {
    if at + 1 < runs.len() && runs[at].key == runs[at + 1].key {
        let r = runs.remove(at + 1);
        runs[at].absorb(r);
    }
    if at > 0 && runs[at - 1].key == runs[at].key {
        let r = runs.remove(at);
        runs[at - 1].absorb(r);
    }
}

fn top<'a>(items: impl Iterator<Item = (&'a str, i64)>, n: usize) -> Vec<Part> {
    let mut sums: HashMap<&str, i64> = HashMap::new();
    for (label, ms) in items.filter(|(l, _)| !l.is_empty()) {
        *sums.entry(label).or_default() += ms;
    }
    let mut v: Vec<Part> = sums
        .into_iter()
        .map(|(l, ms)| Part {
            label: l.to_string(),
            ms,
        })
        .collect();
    v.sort_by(|a, b| b.ms.cmp(&a.ms).then_with(|| a.label.cmp(&b.label)));
    v.truncate(n);
    v
}

fn describe(acts: &[&Activity], rules: &[Rule]) -> Block {
    let active_ms: i64 = acts.iter().map(|a| a.ms()).sum();
    let private_ms: i64 = acts
        .iter()
        .filter(|a| a.kind == Kind::Private)
        .map(|a| a.ms())
        .sum();
    let private = private_ms * 2 > active_ms;

    let apps = top(
        acts.iter().map(|a| {
            let l = a.domain.as_deref().unwrap_or(if a.app_name.is_empty() {
                &a.app
            } else {
                &a.app_name
            });
            (l, a.ms())
        }),
        4,
    );
    let titles = top(acts.iter().map(|a| (a.title.as_str(), a.ms())), 6);

    let mut votes: HashMap<(i64, Option<i64>), (i64, i64)> = HashMap::new();
    for a in acts.iter().filter(|a| a.kind == Kind::Active) {
        if let Some(r) = best_match(rules, a) {
            let v = votes.entry((r.project_id, r.task_id)).or_insert((0, r.id));
            v.0 += a.ms();
        }
    }
    let sure = |project: i64, task: Option<i64>| {
        let mut own: HashMap<i64, i64> = HashMap::new();
        for a in acts.iter().filter(|a| a.kind == Kind::Active) {
            if let Some(r) = best_match(rules, a)
                && r.auto
                && (r.project_id, r.task_id) == (project, task)
            {
                *own.entry(r.id).or_default() += a.ms();
            }
        }
        // Stricter than a suggestion: nearly the whole block has to agree.
        (own.values().sum::<i64>() * 10 >= active_ms * 8)
            .then(|| own.into_iter().max_by_key(|(id, ms)| (*ms, -id)).map(|(id, _)| id))
            .flatten()
    };
    let suggestion = votes
        .into_iter()
        .max_by_key(|(k, (ms, _))| (*ms, *k))
        // A suggestion must rest on a fair share of the block.
        .filter(|(_, (ms, _))| *ms * 10 >= active_ms * 4);

    Block {
        kind: if private {
            BlockKind::Private
        } else {
            BlockKind::Work
        },
        start: acts[0].start,
        end: acts[acts.len() - 1].end,
        active_ms,
        label: if private {
            "Private".into()
        } else {
            apps.first().map_or_else(|| "Desktop".into(), |p| p.label.clone())
        },
        title: if private {
            String::new()
        } else {
            titles.first().map(|p| p.label.clone()).unwrap_or_default()
        },
        apps,
        titles,
        suggested_project: suggestion.map(|(k, _)| k.0),
        suggested_task: suggestion.and_then(|(k, _)| k.1),
        suggested_rule: suggestion.map(|(_, v)| v.1),
        auto_rule: suggestion.and_then(|(k, _)| sure(k.0, k.1)),
    }
}

fn away_blocks(activities: &[Activity], g: Grouping, out: &mut Vec<Block>) {
    let rest: Vec<&Activity> = activities.iter().filter(|a| !a.kind.counts()).collect();
    let mut i = 0;
    while i < rest.len() {
        let paused = rest[i].kind == Kind::Paused;
        let mut j = i + 1;
        while j < rest.len()
            && rest[j].start == rest[j - 1].end
            && (rest[j].kind == Kind::Paused) == paused
        {
            j += 1;
        }
        let (start, end) = (rest[i].start, rest[j - 1].end);
        if end - start >= g.bridge_ms {
            let longest = rest[i..j].iter().max_by_key(|a| a.ms()).map(|a| a.kind);
            out.push(Block {
                kind: if paused {
                    BlockKind::Paused
                } else {
                    BlockKind::Away
                },
                start,
                end,
                active_ms: 0,
                label: match longest {
                    Some(Kind::Asleep) => "Computer asleep",
                    Some(Kind::Locked) => "Screen locked",
                    Some(Kind::Paused) => "Recording paused",
                    _ => "Away",
                }
                .into(),
                title: String::new(),
                apps: Vec::new(),
                titles: Vec::new(),
                suggested_project: None,
                suggested_task: None,
                suggested_rule: None,
                auto_rule: None,
            });
        }
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: i64 = 60_000;

    fn seq(parts: &[(&str, i64)]) -> Vec<Activity> {
        let mut at = 0;
        parts
            .iter()
            .map(|(app, min)| {
                let start = at;
                at += min * MIN;
                let kind = Kind::parse(app).unwrap_or(Kind::Active);
                let named = kind == Kind::Active;
                Activity {
                    kind,
                    start,
                    end: at,
                    app: if named { format!("{app}.exe") } else { String::new() },
                    app_name: if named { (*app).into() } else { String::new() },
                    title: String::new(),
                    domain: None,
                }
            })
            .collect()
    }

    fn labels(b: &[Block]) -> Vec<(&str, i64)> {
        b.iter()
            .map(|b| (b.label.as_str(), (b.end - b.start) / MIN))
            .collect()
    }

    #[test]
    fn short_detours_disappear_into_the_block() {
        let a = seq(&[("Code", 20), ("Mail", 1), ("Code", 15), ("Chat", 2), ("Code", 5)]);
        let b = group(&a, &[], Grouping::default());
        assert_eq!(labels(&b), vec![("Code", 43)]);
        assert_eq!(b[0].apps.len(), 3);
    }

    #[test]
    fn real_changes_of_subject_stay_apart() {
        let a = seq(&[("Code", 20), ("Figma", 30), ("Mail", 8)]);
        assert_eq!(
            labels(&group(&a, &[], Grouping::default())),
            vec![("Code", 20), ("Figma", 30), ("Mail", 8)]
        );
    }

    #[test]
    fn constant_flicking_becomes_one_block() {
        let parts: Vec<(&str, i64)> = (0..60)
            .map(|i| if i % 2 == 0 { ("Code", 2) } else { ("Docs", 1) })
            .collect();
        let b = group(&seq(&parts), &[], Grouping::default());
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].label, "Code");
        assert_eq!(b[0].active_ms, 90 * MIN);
    }

    #[test]
    fn a_long_break_splits_and_a_short_one_does_not() {
        let a = seq(&[("Code", 20), ("idle", 2), ("Code", 20), ("locked", 40), ("Code", 10)]);
        let b = group(&a, &[], Grouping::default());
        assert_eq!(
            labels(&b),
            vec![("Code", 42), ("Screen locked", 40), ("Code", 10)]
        );
        assert_eq!(b[0].active_ms, 40 * MIN);
    }

    #[test]
    fn blocks_never_overlap_and_keep_all_active_time() {
        let names = ["Code", "Mail", "Figma", "idle", "locked", "Chat", "private"];
        let mut seed = 7u64;
        for _ in 0..200 {
            let parts: Vec<(&str, i64)> = (0..50)
                .map(|_| {
                    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    let r = (seed >> 33) as usize;
                    (names[r % names.len()], 1 + (r / 7 % 12) as i64)
                })
                .collect();
            let a = seq(&parts);
            let b = group(&a, &[], Grouping::default());
            let active: i64 = a.iter().filter(|x| x.kind.counts()).map(Activity::ms).sum();
            assert_eq!(b.iter().map(|x| x.active_ms).sum::<i64>(), active);
            for w in b.windows(2) {
                assert!(w[0].end <= w[1].start);
            }
        }
    }

    #[test]
    fn a_rule_joins_different_apps_into_one_project_block() {
        let rules: Vec<Rule> = ["Code.exe", "Figma.exe"]
            .iter()
            .enumerate()
            .map(|(i, app)| Rule {
                id: i as i64,
                project_id: 9,
                app: Some((*app).into()),
                enabled: true,
                ..Rule::default()
            })
            .collect();
        let b = group(&seq(&[("Code", 20), ("Figma", 30)]), &rules, Grouping::default());
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].suggested_project, Some(9));
    }

    #[test]
    fn private_blocks_show_nothing() {
        let b = group(&seq(&[("private", 20)]), &[], Grouping::default());
        assert_eq!(b[0].kind, BlockKind::Private);
        assert!(b[0].apps.is_empty() && b[0].titles.is_empty());
    }
}
