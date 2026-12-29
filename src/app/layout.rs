use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::config::{SavedWindow, Settings};

const MAX_CLUE_CHARS: usize = 36;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenWindow {
    pub id: usize,
    pub exe: String,
    pub title: String,
    pub desktop_guid: String,
}

pub fn build_snapshot(
    windows: &[OpenWindow],
    active_guids: &[String],
) -> BTreeMap<String, Vec<SavedWindow>> {
    let active: BTreeSet<&str> = active_guids.iter().map(String::as_str).collect();
    let mut snapshot: BTreeMap<String, Vec<SavedWindow>> = active_guids
        .iter()
        .map(|guid| (guid.clone(), Vec::new()))
        .collect();

    let valid: Vec<&OpenWindow> = windows
        .iter()
        .filter(|w| !w.exe.trim().is_empty() && active.contains(w.desktop_guid.as_str()))
        .collect();

    let mut by_exe: HashMap<String, Vec<usize>> = HashMap::new();
    for (idx, window) in valid.iter().enumerate() {
        by_exe
            .entry(window.exe.trim().to_ascii_lowercase())
            .or_default()
            .push(idx);
    }

    let mut clues: Vec<Option<String>> = vec![None; valid.len()];
    for indices in by_exe.values() {
        if indices.len() < 2 {
            continue;
        }
        let titles: Vec<&str> = indices.iter().map(|&i| valid[i].title.as_str()).collect();
        let derived = derive_title_clues(&titles);
        for (&idx, clue) in indices.iter().zip(derived) {
            clues[idx] = clue;
        }
    }

    for (window, clue) in valid.into_iter().zip(clues) {
        snapshot
            .entry(window.desktop_guid.clone())
            .or_default()
            .push(SavedWindow {
                exe: window.exe.trim().to_owned(),
                title_contains: clue,
            });
    }
    snapshot
}

fn derive_title_clues(titles: &[&str]) -> Vec<Option<String>> {
    let cleaned: Vec<String> = titles.iter().map(|t| clean_title(t)).collect();
    let mut cleaned_counts: HashMap<String, usize> = HashMap::new();
    for title in &cleaned {
        if !title.is_empty() {
            *cleaned_counts.entry(title.to_lowercase()).or_default() += 1;
        }
    }

    let parts_per_window: Vec<Vec<&str>> = cleaned
        .iter()
        .map(|title| split_spaced_dividers(title))
        .collect();

    let non_empty_sets: Vec<BTreeSet<String>> = parts_per_window
        .iter()
        .filter(|parts| !parts.is_empty())
        .map(|parts| parts.iter().map(|p| p.to_lowercase()).collect())
        .collect();

    let shared: BTreeSet<String> = if non_empty_sets.len() >= 2 {
        let mut common = non_empty_sets[0].clone();
        for set in &non_empty_sets[1..] {
            common.retain(|part| set.contains(part));
        }
        common
    } else {
        BTreeSet::new()
    };

    cleaned
        .iter()
        .zip(parts_per_window.iter())
        .map(|(title, parts)| {
            if title.is_empty()
                || cleaned_counts
                    .get(&title.to_lowercase())
                    .copied()
                    .unwrap_or(0)
                    > 1
            {
                return None;
            }
            let clue = parts
                .iter()
                .rev()
                .find(|part| !shared.contains(&part.to_lowercase()))?;
            let trimmed = trim_clue(clue);
            (!trimmed.is_empty()).then_some(trimmed)
        })
        .collect()
}

fn clean_title(title: &str) -> String {
    let mut s = title.trim();
    loop {
        let before = s;
        s = s.trim_start();
        if let Some(rest) = strip_leading_count(s) {
            s = rest;
        } else if let Some(rest) = strip_leading_marker(s) {
            s = rest;
        }
        if s == before {
            break;
        }
    }
    s.trim().to_owned()
}

fn strip_leading_count(s: &str) -> Option<&str> {
    let (open, close) = [
        ('(', ')'),
        ('[', ']'),
        ('\u{FF08}', '\u{FF09}'),
        ('\u{3010}', '\u{3011}'),
    ]
    .into_iter()
    .find(|&(o, _)| s.starts_with(o))?;
    let after_open = &s[open.len_utf8()..];
    let close_idx = after_open.find(close)?;
    let inner = after_open[..close_idx].trim();
    let digits = inner.strip_suffix('+').unwrap_or(inner);
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        Some(&after_open[close_idx + close.len_utf8()..])
    } else {
        None
    }
}

fn strip_leading_marker(s: &str) -> Option<&str> {
    let first = s.chars().next()?;
    let is_marker = matches!(
        first,
        '*' | '\u{25CF}'
            | '\u{2022}'
            | '\u{25E6}'
            | '\u{25CB}'
            | '\u{25C9}'
            | '\u{25AA}'
            | '\u{25AB}'
            | '\u{00B7}'
    );
    is_marker.then(|| &s[first.len_utf8()..])
}

fn split_spaced_dividers(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut parts = Vec::new();
    let mut start = 0usize;
    for i in 1..chars.len().saturating_sub(1) {
        let (byte_idx, ch) = chars[i];
        if matches!(ch, '-' | '\u{2013}' | '\u{2014}' | '|')
            && chars[i - 1].1.is_whitespace()
            && chars[i + 1].1.is_whitespace()
        {
            let segment = s[start..byte_idx].trim();
            if !segment.is_empty() {
                parts.push(segment);
            }
            start = byte_idx + ch.len_utf8();
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn trim_clue(clue: &str) -> String {
    let trimmed = clue.trim();
    let mut char_positions = trimmed.char_indices();
    let Some((byte_end, next_ch)) = char_positions.nth(MAX_CLUE_CHARS) else {
        return trimmed.to_owned();
    };
    let prefix = &trimmed[..byte_end];
    if !next_ch.is_whitespace() {
        if let Some((ws_idx, _)) = prefix.char_indices().rev().find(|(_, c)| c.is_whitespace()) {
            let candidate = prefix[..ws_idx].trim_end();
            if candidate.chars().count() >= MAX_CLUE_CHARS / 2 {
                return candidate.to_owned();
            }
        }
    }
    prefix.trim_end().to_owned()
}

pub fn plan_restore(
    settings: &Settings,
    windows: &[OpenWindow],
    active_guids: &[String],
) -> Vec<(usize, String)> {
    struct Entry<'a> {
        guid: &'a str,
        exe: &'a str,
        title_contains: Option<&'a str>,
        matched: bool,
    }

    let mut entries = Vec::new();
    for guid in active_guids {
        let Some(pref) = settings.desktops.get(guid) else {
            continue;
        };
        for saved in &pref.windows {
            let exe = saved.exe.trim();
            if exe.is_empty() {
                continue;
            }
            let title_contains = saved
                .title_contains
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            entries.push(Entry {
                guid: guid.as_str(),
                exe,
                title_contains,
                matched: false,
            });
        }
    }

    let mut claimed = BTreeSet::new();
    let mut moves = Vec::new();

    // Pass 1: entries with title clues match first, preferring windows already on target.
    for entry in &mut entries {
        let Some(needle) = entry.title_contains else {
            continue;
        };
        let needle_lower = needle.to_lowercase();
        let matches = |w: &&OpenWindow| {
            !claimed.contains(&w.id)
                && w.exe.eq_ignore_ascii_case(entry.exe)
                && w.title.to_lowercase().contains(&needle_lower)
        };
        let picked = windows
            .iter()
            .find(|w| w.desktop_guid == entry.guid && matches(w))
            .or_else(|| windows.iter().find(matches));
        if let Some(window) = picked {
            entry.matched = true;
            claimed.insert(window.id);
            if window.desktop_guid != entry.guid {
                moves.push((window.id, entry.guid.to_owned()));
            }
        }
    }

    // Pass 2a: lock in leftover or title-changed windows already sitting on their target desktop.
    for entry in &mut entries {
        if entry.matched {
            continue;
        }
        if let Some(window) = windows.iter().find(|w| {
            !claimed.contains(&w.id)
                && w.desktop_guid == entry.guid
                && w.exe.eq_ignore_ascii_case(entry.exe)
        }) {
            entry.matched = true;
            claimed.insert(window.id);
        }
    }

    // Pass 2b: pair remaining unmatched entries 1-to-1 by program name.
    for entry in &mut entries {
        if entry.matched {
            continue;
        }
        if let Some(window) = windows
            .iter()
            .find(|w| !claimed.contains(&w.id) && w.exe.eq_ignore_ascii_case(entry.exe))
        {
            entry.matched = true;
            claimed.insert(window.id);
            if window.desktop_guid != entry.guid {
                moves.push((window.id, entry.guid.to_owned()));
            }
        }
    }

    moves
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AutoAssignDecision {
    MoveTo(String),
    AlreadyOnTarget,
    WaitForTitle,
    NoMatch,
}

pub fn match_auto_assign(
    settings: &Settings,
    window: &OpenWindow,
    active_guids: &[String],
) -> AutoAssignDecision {
    let exe = window.exe.trim();
    if exe.is_empty() {
        return AutoAssignDecision::NoMatch;
    }

    let title_lower = window.title.to_lowercase();
    let mut has_title_rule_for_exe = false;
    let mut fallback_guid: Option<&str> = None;

    for guid in active_guids {
        let Some(pref) = settings.desktops.get(guid) else {
            continue;
        };
        for saved in &pref.windows {
            let rule_exe = saved.exe.trim();
            if rule_exe.is_empty() || !rule_exe.eq_ignore_ascii_case(exe) {
                continue;
            }
            match saved
                .title_contains
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(needle) => {
                    has_title_rule_for_exe = true;
                    if !title_lower.is_empty() && title_lower.contains(&needle.to_lowercase()) {
                        return if window.desktop_guid == *guid {
                            AutoAssignDecision::AlreadyOnTarget
                        } else {
                            AutoAssignDecision::MoveTo(guid.clone())
                        };
                    }
                }
                None => {
                    if fallback_guid.is_none() {
                        fallback_guid = Some(guid.as_str());
                    }
                }
            }
        }
    }

    if let Some(guid) = fallback_guid {
        return if window.desktop_guid == guid {
            AutoAssignDecision::AlreadyOnTarget
        } else {
            AutoAssignDecision::MoveTo(guid.to_owned())
        };
    }

    if has_title_rule_for_exe {
        AutoAssignDecision::WaitForTitle
    } else {
        AutoAssignDecision::NoMatch
    }
}

#[cfg(test)]
mod tests {
    use super::{build_snapshot, match_auto_assign, plan_restore, AutoAssignDecision, OpenWindow};
    use crate::config::{SavedWindow, Settings};
    use std::collections::BTreeMap;

    fn win(id: usize, exe: &str, title: &str, desktop_guid: &str) -> OpenWindow {
        OpenWindow {
            id,
            exe: exe.into(),
            title: title.into(),
            desktop_guid: desktop_guid.into(),
        }
    }

    #[test]
    fn build_snapshot_captures_all_active_desktops_including_empty_and_omits_single_window_clue() {
        let active = vec!["{A}".into(), "{B}".into(), "{EMPTY}".into()];
        let windows = vec![
            win(1, "code.exe", "tag-desktop - Visual Studio Code", "{A}"),
            win(2, "chrome.exe", "GitHub - Google Chrome", "{B}"),
            win(3, "notepad.exe", "Notes", "{STALE}"),
            win(4, "  ", "Empty exe", "{A}"),
        ];
        let snap = build_snapshot(&windows, &active);
        assert_eq!(snap.len(), 3);
        assert_eq!(
            snap["{A}"],
            vec![SavedWindow {
                exe: "code.exe".into(),
                title_contains: None,
            }]
        );
        assert_eq!(
            snap["{B}"],
            vec![SavedWindow {
                exe: "chrome.exe".into(),
                title_contains: None,
            }]
        );
        assert!(snap["{EMPTY}"].is_empty());
    }

    #[test]
    fn build_snapshot_derives_rightmost_unique_clue_after_stripping_markers_and_shared_parts() {
        let active = vec!["{A}".into(), "{B}".into()];
        let windows = vec![
            win(
                1,
                "Code.exe",
                "● main.rs - tag-desktop - Visual Studio Code",
                "{A}",
            ),
            win(
                2,
                "code.exe",
                "  * lib.rs - other-repo - visual studio code",
                "{B}",
            ),
            win(
                3,
                "chrome.exe",
                "(12) Inbox - user@example.com | Gmail — Google Chrome",
                "{A}",
            ),
            win(
                4,
                "chrome.exe",
                "[3+] PRs - tag-desktop | GitHub — Google Chrome",
                "{B}",
            ),
        ];
        let snap = build_snapshot(&windows, &active);
        assert_eq!(
            snap["{A}"],
            vec![
                SavedWindow {
                    exe: "Code.exe".into(),
                    title_contains: Some("tag-desktop".into()),
                },
                SavedWindow {
                    exe: "chrome.exe".into(),
                    title_contains: Some("Gmail".into()),
                },
            ]
        );
        assert_eq!(
            snap["{B}"],
            vec![
                SavedWindow {
                    exe: "code.exe".into(),
                    title_contains: Some("other-repo".into()),
                },
                SavedWindow {
                    exe: "chrome.exe".into(),
                    title_contains: Some("GitHub".into()),
                },
            ]
        );
    }

    #[test]
    fn build_snapshot_compares_cleaned_titles_without_dividers_and_drops_empty_or_identical() {
        let active = vec!["{A}".into(), "{B}".into()];
        let windows = vec![
            win(1, "wt.exe", "AlphaShell", "{A}"),
            win(2, "wt.exe", "BetaShell", "{B}"),
            win(3, "notepad.exe", "Untitled - Notepad", "{A}"),
            win(4, "notepad.exe", "*Untitled - Notepad", "{B}"),
            win(5, "slack.exe", "(3) ", "{A}"),
            win(6, "slack.exe", "Engineering - Slack", "{B}"),
        ];
        let snap = build_snapshot(&windows, &active);
        assert_eq!(
            snap["{A}"],
            vec![
                SavedWindow {
                    exe: "wt.exe".into(),
                    title_contains: Some("AlphaShell".into()),
                },
                SavedWindow {
                    exe: "notepad.exe".into(),
                    title_contains: None,
                },
                SavedWindow {
                    exe: "slack.exe".into(),
                    title_contains: None,
                },
            ]
        );
        assert_eq!(
            snap["{B}"],
            vec![
                SavedWindow {
                    exe: "wt.exe".into(),
                    title_contains: Some("BetaShell".into()),
                },
                SavedWindow {
                    exe: "notepad.exe".into(),
                    title_contains: None,
                },
                SavedWindow {
                    exe: "slack.exe".into(),
                    title_contains: Some("Slack".into()),
                },
            ]
        );
    }

    #[test]
    fn build_snapshot_trims_overly_long_clues_cleanly() {
        let active = vec!["{A}".into(), "{B}".into()];
        let windows = vec![
            win(
                1,
                "chrome.exe",
                "This is a very long document title about virtual desktop layouts - Chrome",
                "{A}",
            ),
            win(2, "chrome.exe", "Short - Chrome", "{B}"),
        ];
        let snap = build_snapshot(&windows, &active);
        let clue = snap["{A}"][0].title_contains.as_deref().unwrap();
        assert!(clue.chars().count() <= 36);
        assert_eq!(clue, "This is a very long document title");
        assert!(windows[0].title.contains(clue));
    }

    #[test]
    fn plan_restore_matches_clues_first_then_pairs_title_changed_and_keeps_placed_windows() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[
                ("{A}".into(), "Work".into(), "#112233".into()),
                ("{B}".into(), "Browse".into(), "#445566".into()),
            ])
            .unwrap();
        settings.set_desktop_windows(&BTreeMap::from([
            (
                "{A}".into(),
                vec![SavedWindow {
                    exe: "chrome.exe".into(),
                    title_contains: Some("old-tab".into()),
                }],
            ),
            (
                "{B}".into(),
                vec![SavedWindow {
                    exe: "chrome.exe".into(),
                    title_contains: Some("github".into()),
                }],
            ),
        ]));
        let windows = vec![
            win(1, "CHROME.EXE", "GitHub - tag-desktop", "{A}"),
            win(2, "chrome.exe", "Renamed Tab", "{B}"),
        ];
        let moves = plan_restore(&settings, &windows, &["{A}".into(), "{B}".into()]);
        assert_eq!(moves, vec![(1, "{B}".into()), (2, "{A}".into())]);
    }

    #[test]
    fn plan_restore_does_not_swap_windows_already_on_target_and_skips_closed_or_extra() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[
                ("{A}".into(), "Work".into(), "#112233".into()),
                ("{B}".into(), "Play".into(), "#445566".into()),
            ])
            .unwrap();
        settings.set_desktop_windows(&BTreeMap::from([
            (
                "{A}".into(),
                vec![
                    SavedWindow {
                        exe: "code.exe".into(),
                        title_contains: None,
                    },
                    SavedWindow {
                        exe: "closed.exe".into(),
                        title_contains: None,
                    },
                ],
            ),
            (
                "{B}".into(),
                vec![SavedWindow {
                    exe: "code.exe".into(),
                    title_contains: None,
                }],
            ),
        ]));
        let windows = vec![
            win(10, "code.exe", "One", "{B}"),
            win(20, "code.exe", "Two", "{A}"),
            win(30, "code.exe", "Extra", "{A}"),
        ];
        let moves = plan_restore(&settings, &windows, &["{A}".into(), "{B}".into()]);
        assert!(moves.is_empty());
    }

    #[test]
    fn match_auto_assign_prefers_title_clue_over_exe_fallback() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[
                ("{A}".into(), "Local".into(), "#112233".into()),
                ("{B}".into(), "Dev".into(), "#445566".into()),
            ])
            .unwrap();
        settings.set_desktop_windows(&BTreeMap::from([
            (
                "{A}".into(),
                vec![SavedWindow {
                    exe: "Code.exe".into(),
                    title_contains: None,
                }],
            ),
            (
                "{B}".into(),
                vec![SavedWindow {
                    exe: "Code.exe".into(),
                    title_contains: Some("tag-desktop".into()),
                }],
            ),
        ]));
        let active = vec!["{A}".into(), "{B}".into()];
        assert_eq!(
            match_auto_assign(
                &settings,
                &win(1, "code.exe", "main.rs - tag-desktop - VS Code", "{A}"),
                &active
            ),
            AutoAssignDecision::MoveTo("{B}".into())
        );
        assert_eq!(
            match_auto_assign(
                &settings,
                &win(2, "code.exe", "other - VS Code", "{B}"),
                &active
            ),
            AutoAssignDecision::MoveTo("{A}".into())
        );
        assert_eq!(
            match_auto_assign(
                &settings,
                &win(3, "code.exe", "other - VS Code", "{A}"),
                &active
            ),
            AutoAssignDecision::AlreadyOnTarget
        );
    }

    #[test]
    fn match_auto_assign_waits_for_title_when_only_title_rules_exist() {
        let mut settings = Settings::default();
        settings
            .set_desktops(&[("{B}".into(), "Dev".into(), "#445566".into())])
            .unwrap();
        settings.set_desktop_windows(&BTreeMap::from([(
            "{B}".into(),
            vec![SavedWindow {
                exe: "Notepad.exe".into(),
                title_contains: Some("agent.txt".into()),
            }],
        )]));
        let active = vec!["{B}".into()];
        assert_eq!(
            match_auto_assign(&settings, &win(1, "notepad.exe", "", "{A}"), &active),
            AutoAssignDecision::WaitForTitle
        );
        assert_eq!(
            match_auto_assign(
                &settings,
                &win(1, "notepad.exe", "agent.txt", "{A}"),
                &active
            ),
            AutoAssignDecision::MoveTo("{B}".into())
        );
        assert_eq!(
            match_auto_assign(&settings, &win(2, "calc.exe", "Calculator", "{A}"), &active),
            AutoAssignDecision::NoMatch
        );
    }
}
