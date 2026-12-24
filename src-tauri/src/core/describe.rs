// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! Drafts what a client may read about a stretch of work, from the titles of the
//! windows used for it. Works by leaving out: whatever could be somebody else's
//! business never reaches the text, and the user sees what was left out.

use std::collections::HashSet;

use serde::Serialize;

use super::blocks::Activity;
use super::engine::Kind;
use super::rules::{Rule, best_match, title_parts};

const MIN: i64 = 60_000;
const PHRASES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub text: String,
    pub why: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    pub left_out: Vec<LeftOut>,
}

/// What must not appear for this client.
#[derive(Debug, Default)]
pub struct Guard {
    /// Names of other clients and their projects.
    pub others: Vec<String>,
    /// The user's hidden words.
    pub hidden: Vec<String>,
    /// Projects this client may read about.
    pub projects: HashSet<i64>,
}

const MAIL: &[&str] = &[
    "outlook.exe", "olk.exe", "thunderbird.exe", "hxoutlook.exe", "slack.exe", "whatsapp.exe",
    "telegram.exe", "signal.exe", "discord.exe", "ms-teams.exe", "teams.exe",
];
const CALLS: &[&str] = &["zoom.exe", "webex.exe", "ciscocollabhost.exe"];
const BROWSERS: &[&str] = &[
    "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "vivaldi.exe", "arc.exe",
];
const MAIL_SITES: &[&str] = &[
    "mail.google.com", "outlook.live.com", "outlook.office.com", "web.whatsapp.com", "slack.com",
    "teams.microsoft.com", "messenger.com", "mail.yahoo.com", "proton.me",
];
/// Say nothing about the work.
const EMPTY: &[&str] = &[
    "new tab", "untitled", "home", "settings", "start", "search", "desktop", "loading",
    "document1", "book1", "presentation1", "inbox", "blank page", "start page", "welcome",
    "program manager", "open", "save as",
];
const EXTENSIONS: &[&str] = &[
    "ts", "tsx", "js", "jsx", "rs", "py", "rb", "go", "java", "kt", "cs", "cpp", "c", "h", "php",
    "swift", "css", "scss", "html", "vue", "svelte", "sql", "json", "yml", "yaml", "toml", "xml",
    "sh", "ps1", "md", "txt", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv", "psd",
    "ai", "indd", "fig", "sketch", "png", "jpg", "jpeg", "svg", "dwg", "blend", "mp4", "mov",
    "odt", "ods", "odp", "rtf", "tex",
];

fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()
}

fn date_like(word: &str) -> bool {
    let w = word.trim_matches(|c: char| !c.is_ascii_digit());
    ['-', '.', '/'].iter().any(|sep| {
        let p: Vec<&str> = w.split(*sep).collect();
        let len: Vec<usize> = p.iter().map(|x| x.len()).collect();
        p.iter().all(|x| x.chars().all(|c| c.is_ascii_digit()))
            && matches!(len.as_slice(), [4, 1 | 2, 1 | 2] | [1 | 2, 1 | 2, 2 | 4])
    })
}

/// Marks every word that should not be read by a client, with the reason.
fn marks(words: &[&str], g: &Guard) -> Vec<Option<&'static str>> {
    const MONEY: &[char] = &['€', '$', '£', '¥'];
    let mut out: Vec<Option<&'static str>> = vec![None; words.len()];
    let digits = |w: &str| w.chars().filter(char::is_ascii_digit).count();
    for (i, w) in words.iter().enumerate() {
        let lower = w.to_lowercase();
        out[i] = if w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.')) {
            Some("email address")
        } else if lower.contains("://") || lower.starts_with("www.") {
            Some("web address")
        } else if w.contains('\\') || lower.starts_with("/users/") || lower.starts_with("/home/") {
            Some("folder path")
        } else if digits(w) > 0 && w.contains(MONEY) {
            Some("amount")
        } else {
            None
        };
        let coin = ["eur", "usd", "gbp", "chf", "euro", "euros", "dollars"].contains(&bare(w).as_str())
            || (w.chars().count() == 1 && w.contains(MONEY));
        if coin {
            for n in [i.checked_sub(1), Some(i + 1)].into_iter().flatten() {
                if words.get(n).is_some_and(|x| digits(x) > 0) {
                    out[n] = Some("amount");
                    out[i] = Some("amount");
                }
            }
        }
    }
    // Phone, account and card numbers, also when written in groups.
    let number = |w: &str| {
        digits(w) > 0 && !date_like(w) && w.chars().all(|c| c.is_ascii_digit() || "+()-./,;:#".contains(c))
    };
    let mut i = 0;
    while i < words.len() {
        let mut j = i;
        while j < words.len() && number(words[j]) {
            j += 1;
        }
        if words[i..j].iter().map(|w| digits(w)).sum::<usize>() >= 6 {
            for m in &mut out[i..j] {
                m.get_or_insert("long number");
            }
        }
        i = j.max(i + 1);
    }
    let plain: Vec<String> = words.iter().map(|w| bare(w)).collect();
    for (names, why) in [(&g.others, "another client"), (&g.hidden, "hidden word")] {
        for name in names {
            let want: Vec<String> = name.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
            let have: Vec<(usize, &String)> = plain.iter().enumerate().filter(|(_, w)| !w.is_empty()).collect();
            if want.is_empty() || want.iter().map(|w| w.chars().count()).sum::<usize>() < 3 {
                continue;
            }
            for at in have.windows(want.len()) {
                if at.iter().zip(&want).all(|((_, h), w)| *h == w) {
                    for m in &mut out[at[0].0..=at[at.len() - 1].0] {
                        *m = Some(why);
                    }
                }
            }
        }
        // Inside longer words too, as in file names.
        for (i, w) in plain.iter().enumerate() {
            let hit = names.iter().any(|n| {
                let n = n.to_lowercase().replace(' ', "");
                n.chars().count() >= 5 && w.replace(['-', '_', '.'], "").contains(&n)
            });
            if hit {
                out[i] = Some(why);
            }
        }
    }
    out
}

/// What in a text the client should probably not read.
pub fn concerns(text: &str, g: &Guard) -> Vec<LeftOut> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let m = marks(&words, g);
    let mut out: Vec<LeftOut> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let Some(why) = m[i] else {
            i += 1;
            continue;
        };
        let mut j = i;
        while j < words.len() && m[j] == Some(why) {
            j += 1;
        }
        out.push(LeftOut {
            text: words[i..j].join(" "),
            why,
        });
        i = j;
    }
    out
}

/// `availability.test.ts` becomes `availability test`.
fn readable(part: &str) -> String {
    let mut t = part.trim();
    let mut file = false;
    if let Some((name, ext)) = t.rsplit_once('.')
        && EXTENSIONS.contains(&ext.to_lowercase().as_str())
        && !name.is_empty()
    {
        t = name;
        file = true;
    }
    if !file || t.contains(' ') {
        return t.to_string();
    }
    let mut out = String::new();
    let mut before = ' ';
    for c in t.chars() {
        if matches!(c, '-' | '_' | '.') {
            out.push(' ');
        } else {
            if c.is_uppercase() && before.is_lowercase() {
                out.push(' ');
                out.extend(c.to_lowercase());
            } else {
                out.push(c);
            }
        }
        before = c;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn draft(acts: &[Activity], rules: &[Rule], g: &Guard) -> Draft {
    let mut phrases: Vec<(String, i64)> = Vec::new();
    let mut left: Vec<(LeftOut, i64)> = Vec::new();
    let mut leave = |text: &str, why: &'static str, ms: i64| {
        let text: String = text.chars().take(120).collect();
        match left.iter_mut().find(|(l, _)| l.text == text) {
            Some((_, n)) => *n += ms,
            None => left.push((LeftOut { text, why }, ms)),
        }
    };
    let mut say = |text: String, ms: i64| {
        match phrases.iter_mut().find(|(p, _)| p.eq_ignore_ascii_case(&text)) {
            Some((_, n)) => *n += ms,
            None => phrases.push((text, ms)),
        }
    };
    for a in acts.iter().filter(|a| a.kind == Kind::Active && !a.title.is_empty()) {
        let app = a.app.to_lowercase();
        let on = |list: &[&str]| list.contains(&app.as_str());
        let mail_site = a
            .domain
            .as_deref()
            .is_some_and(|d| MAIL_SITES.iter().any(|m| super::rules::domain_matches(d, m)));
        if on(CALLS) {
            say("call".into(), a.ms());
            continue;
        }
        if on(MAIL) || mail_site {
            say("correspondence".into(), a.ms());
            leave(&a.title, "mail or chat", a.ms());
            continue;
        }
        let rule = best_match(rules, a);
        let own = rule.is_some_and(|r| g.projects.contains(&r.project_id));
        if rule.is_some() && !own {
            leave(&a.title, "another project", a.ms());
            continue;
        }
        if on(BROWSERS) && !own {
            leave(&a.title, "website without a rule", a.ms());
            continue;
        }
        // The folder or name that every title of the project carries.
        let common = rule.and_then(|r| r.title_contains.as_deref()).map(str::to_lowercase);
        let parts = title_parts(&a.title, &a.app_name);
        let several = parts.len() > 1;
        for part in parts {
            let lower = part.to_lowercase();
            if EMPTY.contains(&lower.as_str()) || (several && common.as_deref() == Some(lower.as_str())) {
                continue;
            }
            let bad = concerns(part, g);
            if let Some(c) = bad.first() {
                leave(part, c.why, a.ms());
                continue;
            }
            let text = readable(part);
            if text.chars().any(char::is_alphabetic) {
                say(text, a.ms());
            }
        }
    }
    phrases.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
    let longest = phrases.first().map_or(0, |(_, ms)| *ms);
    let mut text = phrases
        .into_iter()
        // A short look at something is not what the time was spent on.
        .filter(|(_, ms)| *ms >= (2 * MIN).min(longest) && *ms * 8 >= longest)
        .take(PHRASES)
        .map(|(p, _)| p.chars().take(80).collect::<String>())
        .collect::<Vec<_>>()
        .join(", ");
    if let Some(c) = text.chars().next() {
        text.replace_range(..c.len_utf8(), &c.to_uppercase().to_string());
    }
    left.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
    Draft {
        text,
        left_out: left.into_iter().map(|(l, _)| l).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn act(app: &str, name: &str, title: &str, domain: Option<&str>, min: i64) -> Activity {
        Activity {
            kind: Kind::Active,
            start: 0,
            end: min * MIN,
            app: app.into(),
            app_name: name.into(),
            title: title.into(),
            domain: domain.map(Into::into),
        }
    }

    fn setup() -> (Vec<Rule>, Guard) {
        let rule = |id, project_id, title: &str| Rule {
            id,
            project_id,
            title_contains: Some(title.into()),
            enabled: true,
            ..Rule::default()
        };
        (
            vec![rule(1, 10, "harbour-booking"), rule(2, 20, "orchard-portal")],
            Guard {
                others: vec!["Orchard Clinic".into(), "Patient portal".into()],
                hidden: vec!["payroll".into()],
                projects: HashSet::from([10]),
            },
        )
    }

    const CODE: &str = "Visual Studio Code";

    #[test]
    fn writes_what_was_worked_on_in_readable_words() {
        let (rules, g) = setup();
        let d = draft(
            &[
                act("code.exe", CODE, "rates.ts - harbour-booking - Visual Studio Code", None, 20),
                act("code.exe", CODE, "availability.test.ts - harbour-booking - Visual Studio Code", None, 30),
                act("code.exe", CODE, "bookingForm.tsx - harbour-booking - Visual Studio Code", None, 9),
                act("code.exe", CODE, "x.ts - harbour-booking - Visual Studio Code", None, 1),
                act("figma.exe", "Figma", "Untitled - Figma", None, 15),
            ],
            &rules,
            &g,
        );
        assert_eq!(d.text, "Availability test, rates, booking form");
        assert!(d.left_out.is_empty());
    }

    #[test]
    fn private_details_and_other_clients_stay_out() {
        let (rules, g) = setup();
        let d = draft(
            &[
                act("winword.exe", "Word", "Offer berths.docx - Word", None, 20),
                act("winword.exe", "Word", "Letter to ana@example.org - Word", None, 20),
                act("winword.exe", "Word", "Payroll March - Word", None, 20),
                act("winword.exe", "Word", "Orchard Clinic contract.docx - Word", None, 20),
                act("excel.exe", "Excel", "orchardclinic_costs.xlsx - Excel", None, 20),
                act("code.exe", CODE, "letters.rs - orchard-portal - Visual Studio Code", None, 20),
                act("outlook.exe", "Outlook", "Re: My salary - Outlook", None, 20),
                act("chrome.exe", "Google Chrome", "Symptoms of flu - Google Chrome", None, 20),
            ],
            &rules,
            &g,
        );
        assert_eq!(d.text, "Offer berths, correspondence");
        assert_eq!(d.left_out.len(), 7);
        for word in ["ana", "ayroll", "rchard", "etters", "alary", "flu"] {
            assert!(!d.text.contains(word), "{word}");
        }
    }

    #[test]
    fn finds_contact_details_numbers_and_amounts() {
        let g = setup().1;
        let why = |t: &str| concerns(t, &g).into_iter().map(|c| (c.text, c.why)).collect::<Vec<_>>();
        let one = |t: &str, w| vec![(t.to_string(), w)];
        assert_eq!(why("Call +49 170 1234567 back"), one("+49 170 1234567", "long number"));
        assert_eq!(why("Offer of €1,200 sent"), one("€1,200", "amount"));
        assert_eq!(why("Offer of 1200 EUR sent"), one("1200 EUR", "amount"));
        assert_eq!(why("see https://x.example/a"), one("https://x.example/a", "web address"));
        assert_eq!(why("Like for Orchard Clinic."), one("Orchard Clinic.", "another client"));
        assert_eq!(why("Release 2026-12-24, version 3.2, ticket 4471"), vec![]);
        assert_eq!(why("Orchard trees by the clinic"), vec![]);
    }

    #[test]
    fn nothing_to_say_stays_empty() {
        let (rules, g) = setup();
        assert_eq!(draft(&[], &rules, &g), Draft::default());
        let d = draft(&[act("explorer.exe", "Explorer", "12345", None, 9)], &rules, &g);
        assert_eq!(d.text, "");
    }

    proptest! {
        /// Whatever a title holds, nothing marked as private gets into the text.
        #[test]
        fn no_marked_word_survives(words in proptest::collection::vec("[a-zA-Z0-9@.€+\\-_ ]{1,14}", 1..9), pick in 0usize..5) {
            let (rules, g) = setup();
            let mut title = words.join(" ");
            title.push_str([" ana@example.org", " Orchard Clinic", " payroll", " +49 170 1234567", " €900"][pick]);
            let d = draft(&[act("winword.exe", "Word", &title, None, 30)], &rules, &g);
            prop_assert!(concerns(&d.text, &g).is_empty(), "{:?}", d.text);
        }
    }
}
