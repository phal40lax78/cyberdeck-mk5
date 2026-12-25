//! The panel's `opened` verb, as the PowerShell headless host carries it
//! out ([Invoke-ChatOverlayPanelVerb](src/overlay-host.ps1)): its open's
//! child ended, and the panel says how - an exit code and how its window
//! was found, or a word of its own. The words are
//! [Get-ChatOverlayOpenBalloon](src/overlay-host.ps1)'s (a balloon),
//! [Get-ChatOverlayOpenSay](src/overlay-host.ps1)'s (the said marker) and
//! [Get-ChatOverlayRaisePlan](src/overlay-data.ps1)'s (what a window in
//! front says instead). Pinned by native/vectors/overlay-says.json.
//!
//! Get-ChatOverlayOpenSay's `busy` is the WPF panel's alone: the headless
//! panel draws its own while the open runs.
//!
//! Codes 22 and 23 are the native chip's alone (a console of the overlay's
//! own, [crate::resume]), and so is 28 (the chat's terminal shown):
//! PowerShell has no twin, and the vector has none.

use super::events::{Balloon, Say};
use crate::words::{format_title, text};
use chatq_core::json::{get, truthy};
use chrono::NaiveDateTime;
use serde_json::Value;

/// [Get-ChatOverlayOpenBalloon](src/overlay-host.ps1): what the tray says
/// when an open ends, by its child's exit code; None for 0, and for 28, whose
/// terminal is in front of the user.
pub fn open_balloon(code: i32) -> Option<String> {
    let t = match code {
        0 | 28 => return None,
        15 => "A queued prompt is running in that chat - open it once it finishes.",
        16 => "A queued prompt is running in that chat - its live view opens in VS Code.",
        20 => "That chat is open in a terminal - not opened in VS Code as well.",
        21 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal instead of a tab."
        }
        22 => {
            "Claude Code does not list that chat, and no VS Code window took it, so it was opened in a console window instead (claude --resume)."
        }
        23 => {
            "Claude Code does not list that chat, and no VS Code window took it - and it could not be opened in a console either; see data/logs/watcher.log."
        }
        25 => "Shown in its window, which also has other folders open - bring it forward yourself.",
        26 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal - that window also has other folders open, so bring it forward yourself."
        }
        30 => "That chat has not started yet.",
        40 => {
            "Asked its window to show it, but VS Code's code command was not found, so the window was not brought forward."
        }
        41 => "code failed - see data/logs/watcher.log.",
        42 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal - but VS Code's code command was not found, so the window was not brought forward."
        }
        43 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal - but code failed, so the window was not brought forward; see data/logs/watcher.log."
        }
        10 => {
            "Asked its window to open it - the chat is at work, so VS Code may hold it until the turn ends."
        }
        50 => "Not opened - its id or its folder is not right any more.",
        c => {
            return Some(format!(
                "Not opened - the open ended with code {c}; see data/logs/watcher.log."
            ));
        }
    };
    Some(t.to_string())
}

/// What the tray says when an overlay "new chat" ends
/// ([crate::chip::show_new]), by its exit code; None for 0. The native chip's
/// alone: PowerShell has no twin, and the vector has none. Any other code is
/// the open's own failure (a panic after the write ends 1), worded as
/// [open_balloon]'s catch-all is.
pub fn new_balloon(code: i32) -> Option<String> {
    let t = match code {
        0 => return None,
        24 => {
            "No VS Code window took the new chat - the Cyberdeck extension may be missing, old or still starting."
        }
        27 => "A VS Code window took the new chat but no tab opened - see the window's log.",
        40 => {
            "VS Code's code command was not found, and no window on that folder took the new chat."
        }
        41 => "code failed and no window took the new chat - see data/logs/watcher.log.",
        50 => "No new chat - that folder is not there any more.",
        c => {
            return Some(format!(
                "No new chat - the open ended with code {c}; see data/logs/watcher.log."
            ));
        }
    };
    Some(t.to_string())
}

/// [Get-ChatOverlayRaisePlan](src/overlay-data.ps1)'s Words: the code
/// whose words an open's end says once its window is in front; None where
/// no window was asked for.
pub fn raise_words(code: i32) -> Option<i32> {
    match code {
        0 | 10 | 16 | 21 | 22 | 23 => Some(code),
        40 | 41 | 25 => Some(0),
        42 | 43 | 26 => Some(21),
        _ => None,
    }
}

/// [Get-ChatOverlayOpenSay](src/overlay-host.ps1) of a row's title:
/// `state` behind, late or nostart, else done with `code`. Behind says what
/// an open that worked says: a window left behind is no warning (its
/// triangle read as the open having failed).
pub fn open_say(title: &str, state: &str, code: i32) -> Say {
    let t = format!("'{}'", format_title(title, 40));
    let warn = |kind, text| Say {
        kind,
        text,
        tone: "warn",
        keep: 20,
    };
    match state {
        "late" => {
            return warn(
                "late",
                format!("opening {t} - no answer in 60 s; see data/logs/watcher.log"),
            );
        }
        "nostart" => {
            return warn(
                "nostart",
                format!("could not open {t} - its helper did not start; see data/logs/overlay.log"),
            );
        }
        _ => {}
    }
    if code == 0 || state == "behind" {
        return Say {
            kind: "done",
            text: format!("now tracking {t}"),
            tone: "dim",
            keep: 5,
        };
    }
    if code == 28 {
        return Say {
            kind: "done",
            text: format!("{t} - shown in its terminal"),
            tone: "dim",
            keep: 5,
        };
    }
    let text = format!("{t} - {}", open_balloon(code).unwrap_or_default());
    if matches!(code, 16 | 21 | 22) {
        return Say {
            kind: "done",
            text,
            tone: "dim",
            keep: 8,
        };
    }
    warn("done", text)
}

/// `@($x)`: an array's items, or a lone value as one.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(x) => vec![x],
    }
}

/// [Find-ChatOverlayRow](src/overlay-host.ps1): the row of a snapshot whose
/// `key` is `key`, case-sensitive, in its rows, recent and recentMore.
pub fn find_row<'a>(snap: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    if !truthy(snap) || key.is_empty() {
        return None;
    }
    ["rows", "recent", "recentMore"]
        .iter()
        .flat_map(|f| items(get(snap, f)))
        .find(|r| truthy(Some(r)) && text(get(Some(r), "key")) == key)
}

/// A row key's chat id: its `row`'s session id (the row found for the key,
/// if any). With no row, the id is the key past `s:` (any case); a key of
/// any other shape has no id.
pub fn sid_of(key: &str, row: Option<&Value>) -> String {
    match row {
        Some(r) => text(get(Some(r), "sessionId")),
        None if key.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("s:")) => key[2..].to_string(),
        None => String::new(),
    }
}

/// What a snooze says when it is set, dim for 5 s: `until` is when the chat
/// wakes, `now` the wall time of the click; a later date than today's says
/// `tomorrow`.
pub fn snooze_say(title: &str, until: NaiveDateTime, now: NaiveDateTime) -> Say {
    let day = if until.date() > now.date() {
        "tomorrow "
    } else {
        ""
    };
    Say {
        kind: "snooze",
        text: format!(
            "snoozed '{}' until {day}{}",
            format_title(title, 40),
            until.format("%H:%M")
        ),
        tone: "dim",
        keep: 5,
    }
}

/// What an `opened` comes to, for the host to carry out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// said every time (`-Always`)
    pub log: Option<String>,
    /// the chat whose unread dot goes
    pub read: Option<String>,
    pub balloon: Option<Balloon>,
    pub said: Say,
    /// the key the said marker is about
    pub about: String,
}

/// `opened <key> <exit> [<look>]` or `opened <key> behind|late|nostart`,
/// its words after the verb: the row looked for in this pass's snapshot,
/// then the pass's before, where it may have been at the click. None for
/// words [super::verbs::verb_arg] would not have let through.
pub fn opened(words: &[&str], snap: Option<&Value>, before: Option<&Value>) -> Option<Opened> {
    let (key, end) = (*words.first()?, *words.get(1)?);
    // An overlay new chat has a synthetic key (`new:<hex>`, hud::new_key):
    // no row finds it, sid_of gives "" and nothing is read, so it is said
    // before any of that is computed. Its look is always `none`: `code -n`
    // already raised the window.
    if key.starts_with("new:") {
        // the open's helper never started (native_fallback): there is no
        // row title to name, so it says so in the new chat's own words
        if end == "nostart" {
            return Some(Opened {
                log: None,
                read: None,
                balloon: None,
                said: Say {
                    kind: "nostart",
                    text: "new chat - its helper did not start; see data/logs/overlay.log"
                        .to_string(),
                    tone: "warn",
                    keep: 20,
                },
                about: key.to_string(),
            });
        }
        let code: i32 = end.parse().ok()?;
        let balloon = new_balloon(code);
        let said = match &balloon {
            None => Say {
                kind: "done",
                text: "a new chat opens in VS Code".to_string(),
                tone: "dim",
                keep: 5,
            },
            Some(b) => Say {
                kind: "done",
                text: format!("new chat - {b}"),
                tone: "warn",
                keep: 20,
            },
        };
        return Some(Opened {
            log: Some(format!("open: new ended {code}")),
            read: None,
            balloon: balloon.map(Balloon::new),
            said,
            about: key.to_string(),
        });
    }
    let row = find_row(snap, key).or_else(|| find_row(before, key));
    let title = row.map_or_else(String::new, |r| text(get(Some(r), "title")));
    if matches!(end, "behind" | "late" | "nostart") {
        let balloon = (end == "late")
            .then(|| Balloon::new("The open got no answer in 60 s - see data/logs/watcher.log."));
        return Some(Opened {
            log: None,
            read: None,
            balloon,
            said: open_say(&title, end, 0),
            about: key.to_string(),
        });
    }
    let code: i32 = end.parse().ok()?;
    let look = words.get(2).copied().unwrap_or("none");
    let sid = sid_of(key, row);
    let short: Vec<u16> = sid.encode_utf16().take(8).collect();
    let log = format!("open: {} ended {code}", String::from_utf16_lossy(&short));
    let read = (matches!(code, 0 | 22 | 25 | 28 | 40 | 41) && !sid.is_empty()).then_some(sid);
    let words = if look == "front" {
        raise_words(code)
    } else {
        Some(code)
    };
    let balloon = open_balloon(words.unwrap_or(0)).map(Balloon::new);
    Some(Opened {
        log: Some(log),
        read,
        balloon,
        said: open_say(&title, "done", words.unwrap_or(0)),
        about: key.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_window_in_front_says_what_it_does_there() {
        let snap = json!({ "rows": [{ "key": "s:abc", "title": "Fix it", "sessionId": "abc" }] });
        let o = opened(&["s:abc", "41", "front"], Some(&snap), None).unwrap();
        assert_eq!(o.log.as_deref(), Some("open: abc ended 41"));
        assert_eq!(o.read.as_deref(), Some("abc"));
        assert_eq!(o.balloon, None);
        assert_eq!(o.said.text, "now tracking 'Fix it'");
        // not in front: the code's own words
        let o = opened(&["s:abc", "41"], Some(&snap), None).unwrap();
        assert_eq!(
            o.balloon.unwrap().text,
            "code failed - see data/logs/watcher.log."
        );
        assert_eq!(o.said.tone, "warn");
    }

    #[test]
    fn a_terminal_shown_is_said_dim_and_read_with_no_balloon() {
        let o = opened(&["s:a", "28", "none"], None, None).unwrap();
        assert_eq!(o.read.as_deref(), Some("a"));
        assert!(o.balloon.is_none());
        assert_eq!((o.said.tone, o.said.keep), ("dim", 5));
        assert!(o.said.text.ends_with(" - shown in its terminal"));
    }

    #[test]
    fn a_console_opened_for_an_unlisted_chat_is_said_dim_and_read_and_a_failed_one_warns() {
        assert!(
            open_balloon(22)
                .unwrap()
                .contains("opened in a console window")
        );
        assert!(
            open_balloon(23)
                .unwrap()
                .contains("could not be opened in a console")
        );
        assert!(open_balloon(22).unwrap().is_ascii() && open_balloon(23).unwrap().is_ascii());
        let (a, b) = (
            open_say("Fix it", "done", 22),
            open_say("Fix it", "done", 23),
        );
        assert_eq!((a.tone, a.keep), ("dim", 8));
        assert_eq!((b.tone, b.keep), ("warn", 20));
        assert_eq!(raise_words(22), Some(22));
        assert_eq!(raise_words(23), Some(23));
        let o = opened(&["s:a", "22", "front"], None, None).unwrap();
        assert_eq!(o.log.as_deref(), Some("open: a ended 22"));
        assert_eq!(o.read.as_deref(), Some("a"));
        assert_eq!(o.balloon.unwrap().text, open_balloon(22).unwrap());
        // a failed one is not read
        assert_eq!(opened(&["s:a", "23"], None, None).unwrap().read, None);
    }

    #[test]
    fn a_row_gone_is_looked_for_in_the_pass_before_or_its_key() {
        let before =
            json!({ "recentMore": [null, { "key": "s:x", "title": "Old", "sessionId": "x" }] });
        let o = opened(&["s:x", "0"], None, Some(&before)).unwrap();
        assert_eq!(o.said.text, "now tracking 'Old'");
        let o = opened(&["S:0123456789", "25"], None, None).unwrap();
        assert_eq!(o.read.as_deref(), Some("0123456789"));
        assert_eq!(o.log.as_deref(), Some("open: 01234567 ended 25"));
        assert_eq!(
            o.said.text,
            format!("'(empty)' - {}", open_balloon(25).unwrap())
        );
        // a key in another case is no row of it
        assert!(find_row(Some(&before), "S:X").is_none());
    }

    #[test]
    fn a_row_menus_key_names_its_rows_chat_or_the_key_past_s() {
        let row = json!({ "key": "recent:b", "title": "Old", "sessionId": "SID-B" });
        assert_eq!(sid_of("recent:b", Some(&row)), "SID-B");
        assert_eq!(sid_of("S:xyz", None), "xyz");
        assert_eq!(sid_of("j:1", None), "");
        assert_eq!(sid_of("c:1", None), "");
    }

    #[test]
    fn a_snooze_says_until_when_today_or_tomorrow() {
        let at = |d, h, m| {
            chrono::NaiveDate::from_ymd_opt(2026, 11, d)
                .unwrap()
                .and_hms_opt(h, m, 0)
                .unwrap()
        };
        let s = snooze_say("Fix it", at(5, 14, 5), at(5, 13, 5));
        assert_eq!(
            (s.kind, s.tone, s.keep, s.text.as_str()),
            ("snooze", "dim", 5, "snoozed 'Fix it' until 14:05")
        );
        assert_eq!(
            snooze_say("Fix it", at(6, 8, 0), at(5, 13, 5)).text,
            "snoozed 'Fix it' until tomorrow 08:00"
        );
        let long = snooze_say(&"x".repeat(60), at(5, 9, 0), at(5, 8, 0));
        assert_eq!(
            long.text,
            format!(
                "snoozed '{}' until 09:00",
                format_title(&"x".repeat(60), 40)
            )
        );
    }

    #[test]
    fn a_new_chats_words_are_ascii_and_none_for_0() {
        assert_eq!(new_balloon(0), None);
        for (code, has) in [
            (24, "extension may be missing"),
            (27, "no tab opened"),
            (40, "code command was not found"),
            (41, "code failed"),
            (50, "folder is not there"),
        ] {
            let b = new_balloon(code).unwrap();
            assert!(b.contains(has) && b.is_ascii(), "{code}: {b}");
        }
        // a panic after the write ends 1, worded as open_balloon's catch-all
        assert!(new_balloon(1).unwrap().contains("code 1"));
    }

    #[test]
    fn a_new_chat_end_reads_no_row_and_says_its_own_words() {
        // a snapshot row can never carry the synthetic key, so none is read
        let snap =
            json!({ "rows": [{ "key": "new:abc123def456", "title": "T", "sessionId": "sid" }] });
        let o = opened(&["new:abc123def456", "0", "none"], Some(&snap), None).unwrap();
        assert_eq!(o.log.as_deref(), Some("open: new ended 0"));
        assert_eq!(o.read, None);
        assert_eq!(o.balloon, None);
        assert_eq!(o.about, "new:abc123def456");
        assert_eq!(
            (o.said.kind, o.said.tone, o.said.keep, o.said.text.as_str()),
            ("done", "dim", 5, "a new chat opens in VS Code")
        );
        let o = opened(&["new:abc123def456", "24", "none"], None, None).unwrap();
        assert_eq!(o.log.as_deref(), Some("open: new ended 24"));
        assert_eq!(o.read, None);
        assert_eq!(o.balloon.unwrap().text, new_balloon(24).unwrap());
        assert_eq!(o.said.tone, "warn");
        assert_eq!(
            o.said.text,
            format!("new chat - {}", new_balloon(24).unwrap())
        );
        // a chat's 41 marks it read; a new chat has nothing to mark
        let o = opened(&["new:abc123def456", "41"], None, None).unwrap();
        assert_eq!(o.read, None);
        // the helper never started
        let o = opened(&["new:abc123def456", "nostart"], None, None).unwrap();
        assert_eq!((o.said.kind, o.said.tone), ("nostart", "warn"));
        assert!(o.said.text.starts_with("new chat - ") && o.balloon.is_none());
        // a code that is no number says nothing
        assert!(opened(&["new:abc123def456", "x"], None, None).is_none());
    }

    #[test]
    fn late_says_a_balloon_too_behind_and_nostart_do_not() {
        let o = opened(&["s:a", "late"], None, None).unwrap();
        assert_eq!(o.said.kind, "late");
        assert!(o.balloon.is_some());
        assert_eq!(o.log, None);
        assert!(
            opened(&["s:a", "nostart"], None, None)
                .unwrap()
                .balloon
                .is_none()
        );
    }

    /// A window left behind is no warning: both its ends say what an open
    /// that worked says, dim for 5 s.
    #[test]
    fn a_window_left_behind_says_what_an_open_that_worked_does() {
        let snap = json!({ "rows": [{ "key": "s:abc", "title": "Fix it", "sessionId": "abc" }] });
        for words in [&["s:abc", "behind"][..], &["s:abc", "0", "behind"][..]] {
            let o = opened(words, Some(&snap), None).unwrap();
            assert_eq!(
                (o.said.kind, o.said.text.as_str(), o.said.tone, o.said.keep),
                ("done", "now tracking 'Fix it'", "dim", 5),
                "{words:?}"
            );
            assert_eq!(o.balloon, None, "{words:?}");
        }
    }
}
