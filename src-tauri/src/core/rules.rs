// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Rules suggest a project for an activity. Some are written by the user, most
//! are learned when the user assigns time. All of them are visible and editable.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::blocks::Activity;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: i64,
    pub project_id: i64,
    pub task_id: Option<i64>,
    /// Executable name, such as `code.exe`.
    pub app: Option<String>,
    /// Matches the domain and its subdomains.
    pub domain: Option<String>,
    pub title_contains: Option<String>,
    pub learned: bool,
    pub enabled: bool,
    pub hits: i64,
    pub misses: i64,
    /// Assigns time without asking.
    #[serde(default)]
    pub auto: bool,
}

impl Rule {
    /// How specific the match is, or `None` when it does not match.
    pub fn score(&self, a: &Activity) -> Option<i64> {
        if !self.enabled || (self.app.is_none() && self.domain.is_none() && self.title_contains.is_none())
        {
            return None;
        }
        let mut score = 0;
        if let Some(app) = &self.app {
            if !a.app.eq_ignore_ascii_case(app) {
                return None;
            }
            score += 10;
        }
        if let Some(d) = &self.domain {
            let have = a.domain.as_deref()?;
            if !domain_matches(have, d) {
                return None;
            }
            score += 30;
        }
        if let Some(t) = &self.title_contains {
            if !a.title.to_lowercase().contains(&t.to_lowercase()) {
                return None;
            }
            score += 40 + i64::try_from(t.chars().count().min(20)).unwrap_or(20);
        }
        // A rule the user wrote beats one we guessed.
        if !self.learned {
            score += 5;
        }
        Some(score)
    }

    /// A learned rule that is wrong more often than right goes quiet.
    pub fn trusted(&self) -> bool {
        !self.learned || self.hits > self.misses
    }
}

pub fn domain_matches(have: &str, rule: &str) -> bool {
    let (have, rule) = (have.to_ascii_lowercase(), rule.to_ascii_lowercase());
    have == rule || have.strip_suffix(&rule).is_some_and(|rest| rest.ends_with('.'))
}

pub fn best_match<'a>(rules: &'a [Rule], a: &Activity) -> Option<&'a Rule> {
    rules
        .iter()
        .filter(|r| r.trusted())
        .filter_map(|r| r.score(a).map(|s| (s, r.hits - r.misses, r)))
        .max_by_key(|(s, h, r)| (*s, *h, -r.id))
        .map(|(_, _, r)| r)
}

/// The most telling feature of what the user just assigned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    pub app: Option<String>,
    pub domain: Option<String>,
    pub title_contains: Option<String>,
}

/// Domains where everybody's work lives side by side, so the domain alone says
/// nothing about the project.
const SHARED_DOMAINS: &[&str] = &[
    "google.com", "github.com", "gitlab.com", "bitbucket.org", "atlassian.net", "notion.so",
    "notion.com", "figma.com", "slack.com", "office.com", "live.com", "microsoft.com",
    "sharepoint.com", "linear.app", "trello.com", "asana.com", "dropbox.com", "youtube.com",
    "stackoverflow.com", "chatgpt.com", "claude.ai", "bing.com", "duckduckgo.com", "canva.com",
    "miro.com", "airtable.com", "localhost",
];

/// Programs used for every project, where the program alone says nothing.
const SHARED_APPS: &[&str] = &[
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe",
    "arc.exe", "explorer.exe", "outlook.exe", "olk.exe", "slack.exe", "ms-teams.exe", "teams.exe",
    "zoom.exe", "windowsterminal.exe", "cmd.exe", "powershell.exe", "pwsh.exe", "notepad.exe",
];

/// Works out what the assigned activities have in common. Returns `None` when
/// nothing is distinctive enough to be worth a rule.
pub fn learn(activities: &[Activity]) -> Option<Signature> {
    let total: i64 = activities.iter().map(Activity::ms).sum();
    if total == 0 {
        return None;
    }

    let mut by_place: HashMap<(&str, Option<&str>), i64> = HashMap::new();
    for a in activities.iter().filter(|a| !a.app.is_empty()) {
        *by_place.entry((&a.app, a.domain.as_deref())).or_default() += a.ms();
    }
    let ((app, domain), place_ms) = by_place
        .into_iter()
        .max_by(|x, y| x.1.cmp(&y.1).then_with(|| y.0.cmp(&x.0)))?;
    if place_ms * 2 < total {
        return None;
    }
    let here: Vec<&Activity> = activities
        .iter()
        .filter(|a| a.app == app && a.domain.as_deref() == domain)
        .collect();

    // A name that keeps coming back in the titles, such as a folder or client.
    let mut parts: HashMap<String, (i64, usize, String)> = HashMap::new();
    for a in &here {
        for (i, p) in title_parts(&a.title, &a.app_name).into_iter().enumerate() {
            let e = parts.entry(p.to_lowercase()).or_insert((0, 0, p.to_string()));
            e.0 += a.ms();
            e.1 = e.1.max(i);
        }
    }
    let distinct_titles = here
        .iter()
        .map(|a| a.title.as_str())
        .collect::<std::collections::HashSet<_>>()
        .len();
    let phrase = parts
        .into_values()
        .filter(|(ms, ..)| *ms * 10 >= place_ms * 6)
        .max_by(|a, b| {
            a.0.cmp(&b.0)
                // With equal time prefer the last part: programs put the folder
                // or client after the file name.
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| b.2.cmp(&a.2))
        })
        .map(|(_, _, p)| p);

    let shared_domain =
        domain.is_some_and(|d| SHARED_DOMAINS.iter().any(|s| domain_matches(d, s)));
    if let Some(d) = domain
        && !shared_domain
    {
        return Some(Signature {
            app: None,
            domain: Some(d.trim_start_matches("www.").to_string()),
            title_contains: None,
        });
    }
    if let Some(p) = phrase
        && (distinct_titles > 1 || p.chars().count() >= 4)
    {
        return Some(Signature {
            app: Some(app.to_string()),
            domain: domain.map(str::to_string),
            title_contains: Some(p),
        });
    }
    if domain.is_none() && !SHARED_APPS.contains(&app) {
        return Some(Signature {
            app: Some(app.to_string()),
            domain: None,
            title_contains: None,
        });
    }
    None
}

/// Splits a window title at its separators and drops the program's own name.
pub fn title_parts<'a>(title: &'a str, app_name: &str) -> Vec<&'a str> {
    let mut parts = vec![title];
    for sep in [" - ", " \u{2013} ", " \u{2014} ", " | ", " \u{b7} ", " \u{2022} "] {
        parts = parts.into_iter().flat_map(|p| p.split(sep)).collect();
    }
    let app = app_name.to_lowercase();
    parts
        .into_iter()
        .map(|p| p.trim().trim_start_matches(['\u{25cf}', '*']).trim())
        .filter(|p| p.chars().count() >= 3 && p.chars().any(char::is_alphabetic))
        .filter(|p| {
            let l = p.to_lowercase();
            app.is_empty() || !(l == app || app.contains(&l) || l.contains(&app))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::engine::Kind;

    fn act(app: &str, title: &str, domain: Option<&str>, min: i64) -> Activity {
        Activity {
            kind: Kind::Active,
            start: 0,
            end: min * 60_000,
            app: app.into(),
            app_name: match app {
                "code.exe" => "Visual Studio Code",
                "chrome.exe" => "Google Chrome",
                _ => "",
            }
            .into(),
            title: title.into(),
            domain: domain.map(Into::into),
        }
    }

    fn rule(id: i64, project: i64) -> Rule {
        Rule {
            id,
            project_id: project,
            enabled: true,
            hits: 1,
            learned: true,
            ..Rule::default()
        }
    }

    #[test]
    fn learns_the_folder_from_editor_titles() {
        let s = learn(&[
            act("code.exe", "main.rs - harbour-api - Visual Studio Code", None, 20),
            act("code.exe", "● lib.rs - harbour-api - Visual Studio Code", None, 15),
            act("chrome.exe", "Rust docs - Google Chrome", None, 5),
        ]);
        assert_eq!(
            s,
            Some(Signature {
                app: Some("code.exe".into()),
                domain: None,
                title_contains: Some("harbour-api".into())
            })
        );
    }

    #[test]
    fn learns_a_clients_own_domain_but_not_a_shared_one() {
        let s = learn(&[act("chrome.exe", "Admin", Some("www.northwind.example"), 9)]);
        assert_eq!(s.and_then(|s| s.domain).as_deref(), Some("northwind.example"));
        let s = learn(&[act("chrome.exe", "", Some("mail.google.com"), 9)]);
        assert_eq!(s, None);
    }

    #[test]
    fn nothing_dominant_means_nothing_learned() {
        assert_eq!(
            learn(&[
                act("a.exe", "Alpha", None, 5),
                act("b.exe", "Beta", None, 5),
                act("c.exe", "Gamma", None, 5)
            ]),
            None
        );
    }

    #[test]
    fn the_more_specific_rule_wins() {
        let mut general = rule(1, 10);
        general.app = Some("code.exe".into());
        let mut exact = rule(2, 20);
        exact.app = Some("code.exe".into());
        exact.title_contains = Some("Harbour".into());
        let rules = [general, exact];
        let a = act("code.exe", "x - harbour-api", None, 1);
        assert_eq!(best_match(&rules, &a).map(|r| r.project_id), Some(20));
        let a = act("code.exe", "x - other", None, 1);
        assert_eq!(best_match(&rules, &a).map(|r| r.project_id), Some(10));
    }

    #[test]
    fn wrong_rules_go_quiet_and_empty_rules_match_nothing() {
        let mut r = rule(1, 10);
        assert_eq!(r.score(&act("code.exe", "x", None, 1)), None);
        r.app = Some("code.exe".into());
        r.misses = 1;
        assert!(best_match(&[r], &act("code.exe", "x", None, 1)).is_none());
    }

    #[test]
    fn domains_match_whole_labels_only() {
        assert!(domain_matches("app.example.com", "example.com"));
        assert!(!domain_matches("badexample.com", "example.com"));
    }
}
