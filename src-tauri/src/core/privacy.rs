// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

//! The single gate between what Windows reports and what is kept. Everything
//! passes through `filter` before the engine or the database can see it.

use std::collections::HashSet;

use super::engine::Focus;

/// What a source reports, straight from the operating system.
#[derive(Debug, Clone, Default)]
pub struct RawFocus {
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub domain: Option<String>,
    /// The browser says this is a private or incognito window.
    pub private_window: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Policy {
    pub record_titles: bool,
    pub record_domains: bool,
    pub private_apps: HashSet<String>,
    pub keep_active_apps: HashSet<String>,
    /// Lower case.
    pub excluded_titles: Vec<String>,
}

/// How browsers mark private windows in their titles, in the larger languages.
pub const PRIVATE_MARKS: &[&str] = &[
    "inprivate", "incognito", "inkognito", "incógnito", "private browsing", "privater modus",
    "privates fenster", "navigation privée", "navegación privada", "navegação privada",
    "navigazione anonima", "privénavigatie", "przeglądanie prywatne", "приватный просмотр",
    "инкогнито",
];

pub fn filter(raw: RawFocus, p: &Policy) -> Focus {
    let app = raw.app.to_lowercase();
    let lower_title = raw.title.to_lowercase();
    let keep_active = p.keep_active_apps.contains(&app);
    if raw.private_window
        || p.private_apps.contains(&app)
        || PRIVATE_MARKS.iter().any(|m| lower_title.contains(m))
    {
        return Focus {
            private: true,
            keep_active,
            ..Focus::default()
        };
    }
    let excluded = p.excluded_titles.iter().any(|x| lower_title.contains(x));
    Focus {
        app,
        app_name: raw.app_name,
        title: if p.record_titles && !excluded {
            tidy(&raw.title)
        } else {
            String::new()
        },
        domain: raw.domain.filter(|_| p.record_domains && !excluded),
        private: false,
        keep_active,
    }
}

/// Unread counters and "unsaved" dots change all the time without meaning
/// anything; without them one window stays one activity.
fn tidy(title: &str) -> String {
    let mut t = title.trim();
    if let Some(rest) = t.strip_prefix('(')
        && let Some((n, after)) = rest.split_once(')')
        && !n.is_empty()
        && n.chars().all(|c| c.is_ascii_digit() || c == '+')
    {
        t = after.trim_start();
    }
    let t = t.trim_start_matches(['\u{25cf}', '*', '\u{2022}']).trim();
    t.chars().filter(|c| !c.is_control()).take(300).collect()
}

/// Reduces an address bar's text to its host. Everything after the host is
/// dropped here and never kept.
pub fn host_of(address: &str) -> Option<String> {
    let a = address.trim();
    let rest = match a.split_once("://") {
        Some(("http" | "https", rest)) => rest,
        Some(_) => return None,
        None => a,
    };
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.trim_end_matches('.').to_lowercase();
    let ok = !host.is_empty()
        && host.len() <= 253
        && (host.contains('.') || host == "localhost")
        && !host.starts_with(['.', '-'])
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || c == '.' || c == '-');
    ok.then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(app: &str, title: &str) -> RawFocus {
        RawFocus {
            app: app.into(),
            app_name: "App".into(),
            title: title.into(),
            domain: Some("bank.example".into()),
            private_window: false,
        }
    }

    fn policy() -> Policy {
        Policy {
            record_titles: true,
            record_domains: true,
            private_apps: HashSet::from(["signal.exe".into()]),
            keep_active_apps: HashSet::new(),
            excluded_titles: vec!["salary".into()],
        }
    }

    #[test]
    fn private_apps_and_windows_leave_no_trace() {
        for f in [
            filter(raw("Signal.EXE", "Alice"), &policy()),
            filter(raw("msedge.exe", "Bank - [InPrivate] - Edge"), &policy()),
            filter(
                RawFocus {
                    private_window: true,
                    ..raw("chrome.exe", "Bank")
                },
                &policy(),
            ),
        ] {
            assert_eq!(
                f,
                Focus {
                    private: true,
                    ..Focus::default()
                }
            );
        }
    }

    #[test]
    fn excluded_titles_drop_title_and_domain_but_keep_the_app() {
        let f = filter(raw("excel.exe", "SALARY 2026.xlsx"), &policy());
        assert_eq!((f.app.as_str(), f.title.as_str(), f.domain), ("excel.exe", "", None));
    }

    #[test]
    fn titles_and_domains_can_be_switched_off() {
        let mut p = policy();
        p.record_titles = false;
        p.record_domains = false;
        let f = filter(raw("excel.exe", "Budget"), &p);
        assert!(f.title.is_empty() && f.domain.is_none());
    }

    #[test]
    fn noise_is_removed_from_titles() {
        assert_eq!(tidy("(12) Inbox - Mail"), "Inbox - Mail");
        assert_eq!(tidy("● main.rs - x"), "main.rs - x");
        assert_eq!(tidy("(draft) Plan"), "(draft) Plan");
    }

    #[test]
    fn only_the_host_survives() {
        let h = |s| host_of(s);
        assert_eq!(
            h("https://user:pw@Docs.Example.com:8443/secret?q=1#x").as_deref(),
            Some("docs.example.com")
        );
        assert_eq!(h("example.org/path").as_deref(), Some("example.org"));
        assert_eq!(h("localhost:1437/x").as_deref(), Some("localhost"));
        assert_eq!(h("how to bake bread"), None);
        assert_eq!(h("file:///C:/private.pdf"), None);
        assert_eq!(h("chrome://settings"), None);
        assert_eq!(h(""), None);
    }
}
