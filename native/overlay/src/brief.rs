// The briefly shown words a mark can stand for, taken apart where they are
// drawn: the words themselves are the host's and PowerShell's and stay as
// they are (tooltips, logs, what a driven run reads). Only the exact known
// forms are taken; a suffix, a miss or another sentence is None, so nothing
// said is lost to a mark. Each view picks the forms it draws, and none draws
// a mark for words in a warning's tone.

/// A title, a time, a job's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brief<'a> {
    /// "queuing - a moment" (the Queue window's Send)
    Queuing,
    /// "snoozed 'T' until 14:05", `until` with its "tomorrow " where said
    Snoozed { title: &'a str, until: &'a str },
    /// 'Archived "T".'
    Archived(&'a str),
    /// 'Deleted "T".'
    Deleted(&'a str),
    /// "queued #12 for 'T'", with " with 2 files (..): .." where files went
    Queued {
        seq: &'a str,
        title: &'a str,
        files: Option<&'a str>,
    },
    /// "removed #12 - the queued prompt; the chat itself stays"
    Removed(&'a str),
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn clock(s: &str) -> bool {
    s.split_once(':')
        .is_some_and(|(h, m)| h.len() == 2 && m.len() == 2 && digits(h) && digits(m))
}

/// "2 files (1 KB): a.png, b.png"'s count; None for any other words.
fn file_count(with: &str) -> Option<&str> {
    let (n, rest) = with.split_once(' ')?;
    let rest = rest
        .strip_prefix("files (")
        .or_else(|| rest.strip_prefix("file ("))?;
    (digits(n) && rest.contains("): ")).then_some(n)
}

fn queued(rest: &str) -> Option<Brief<'_>> {
    // a file left out is never a mark
    if rest.contains(" - could not take in ") {
        return None;
    }
    let (seq, rest) = rest.split_once(" for '")?;
    // the title may hold quotes: it ends at the first "' with " that the
    // files' own words follow, else at the last quote
    let with = rest
        .match_indices("' with ")
        .find_map(|(i, sep)| Some((&rest[..i], file_count(&rest[i + sep.len()..])?)));
    let (title, files) = match with {
        Some((title, n)) => (title, Some(n)),
        None => (rest.strip_suffix('\'')?, None),
    };
    (digits(seq) && !title.is_empty()).then_some(Brief::Queued { seq, title, files })
}

/// `text` as a known brief form; None for every other words.
pub fn take_apart(text: &str) -> Option<Brief<'_>> {
    let quoted = |head: &str| {
        text.strip_prefix(head)?
            .strip_suffix("\".")
            .filter(|t| !t.is_empty() && !text.contains('\n'))
    };
    if text == "queuing - a moment" {
        return Some(Brief::Queuing);
    }
    if text.contains('\n') {
        return None;
    }
    if let Some(rest) = text.strip_prefix("snoozed '") {
        let (title, until) = rest.rsplit_once("' until ")?;
        let time = until.strip_prefix("tomorrow ").unwrap_or(until);
        return (!title.is_empty() && clock(time)).then_some(Brief::Snoozed { title, until });
    }
    if let Some(t) = quoted("Archived \"") {
        return Some(Brief::Archived(t));
    }
    if let Some(t) = quoted("Deleted \"") {
        return Some(Brief::Deleted(t));
    }
    if let Some(rest) = text.strip_prefix("queued #") {
        return queued(rest);
    }
    let seq = text
        .strip_prefix("removed #")?
        .strip_suffix(" - the queued prompt; the chat itself stays")?;
    digits(seq).then_some(Brief::Removed(seq))
}

/// A host's said of a snooze, an archive or a delete, as the speech box and
/// the notes' strip draw it: the mark's name and the words left beside it.
/// Only the dim said of that kind: a warning keeps its words, and so does a
/// skin's line that happens to read like one.
pub fn said_mark(kind: &str, tone: &str, text: &str) -> Option<(&'static str, String)> {
    if tone != "dim" {
        return None;
    }
    match (kind, take_apart(text)?) {
        ("snooze", Brief::Snoozed { title, until }) => {
            Some(("hold", format!("{title} \u{b7} {until}")))
        }
        ("archive", Brief::Archived(t)) => Some(("box", t.to_string())),
        ("delete", Brief::Deleted(t)) => Some(("bin", t.to_string())),
        _ => None,
    }
}

/// The Queue window's foot line as marks: the first mark's name, the words
/// left beside it, and how many files went ("" for none, whose page mark is
/// then not drawn). None for every other words, and for any warning.
pub fn foot_mark(tone: &str, text: &str) -> Option<(&'static str, String, String)> {
    if tone != "dim" {
        return None;
    }
    match take_apart(text)? {
        Brief::Queuing => Some(("hold", String::new(), String::new())),
        Brief::Queued { seq, title, files } => Some((
            "queued",
            format!("#{seq} {title}"),
            files.unwrap_or_default().to_string(),
        )),
        Brief::Removed(seq) => Some((
            "bin",
            format!("#{seq} \u{b7} the chat itself stays"),
            String::new(),
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queued_as<'a>(seq: &'a str, title: &'a str, files: Option<&'a str>) -> Option<Brief<'a>> {
        Some(Brief::Queued { seq, title, files })
    }

    #[test]
    fn every_known_form_is_taken_apart() {
        for (text, want) in [
            ("queuing - a moment", Brief::Queuing),
            (
                "snoozed 'Cast the blade' until 14:05",
                Brief::Snoozed {
                    title: "Cast the blade",
                    until: "14:05",
                },
            ),
            (
                "snoozed 'T' until tomorrow 08:00",
                Brief::Snoozed {
                    title: "T",
                    until: "tomorrow 08:00",
                },
            ),
            (
                "Archived \"Cast the blade\".",
                Brief::Archived("Cast the blade"),
            ),
            (
                "Deleted \"Cast the blade\".",
                Brief::Deleted("Cast the blade"),
            ),
            (
                "removed #12 - the queued prompt; the chat itself stays",
                Brief::Removed("12"),
            ),
        ] {
            assert_eq!(take_apart(text), Some(want), "{text}");
        }
        assert_eq!(take_apart("queued #1 for 'T'"), queued_as("1", "T", None));
        assert_eq!(
            take_apart("queued #1 for 'T' with 1 file (1 KB): shot.png"),
            queued_as("1", "T", Some("1"))
        );
        assert_eq!(
            take_apart("queued #12 for 'T' with 2 files (1.5 MB): a.png, it's.png"),
            queued_as("12", "T", Some("2"))
        );
    }

    /// Quotes, Korean and the words the forms are split on, in a title.
    #[test]
    fn a_title_holds_what_the_forms_are_split_on() {
        let title = "Fix 'the' \"build\" until Friday, for Kim with care";
        assert_eq!(
            take_apart(&format!("queued #3 for '{title}'")),
            queued_as("3", title, None)
        );
        assert_eq!(
            take_apart(&format!("queued #3 for '{title}' with 1 file (1 KB): a")),
            queued_as("3", title, Some("1"))
        );
        assert_eq!(
            take_apart("queued #3 for 'the dog's' with toys'"),
            queued_as("3", "the dog's' with toys", None)
        );
        assert_eq!(
            take_apart("snoozed 'wait' until ' until 09:00"),
            Some(Brief::Snoozed {
                title: "wait' until ",
                until: "09:00"
            })
        );
        assert_eq!(
            take_apart("Deleted \"say \"hi\".\"."),
            Some(Brief::Deleted("say \"hi\"."))
        );
        assert_eq!(
            take_apart("Archived \"빌드 고치기\"."),
            Some(Brief::Archived("빌드 고치기"))
        );
        assert_eq!(
            take_apart("queued #4 for '빌드 고치기'"),
            queued_as("4", "빌드 고치기", None)
        );
    }

    #[test]
    fn a_miss_a_suffix_or_another_sentence_is_none() {
        for text in [
            "",
            "queuing - a moment ",
            "a moment",
            "snoozed 'T' until later",
            "snoozed 'T' until 14:05 - the chat is running",
            "snoozed '' until 14:05",
            "Archived \"T\" - its tab in web may still be open (its label is shared with another chat). Close it there.",
            "Archived \"T\"",
            "Deleted \"\".",
            "Nothing deleted.",
            "\"T\" may not be deleted - the delete did not finish (x). Any tab of it was left open; try again.",
            "queued #4",
            "queued #x for 'T'",
            "queued #1 for 'T' - could not take in 1 file(s)",
            "queued #1 for 'T' with 1 file (1 KB): a.png - could not take in 1 file(s)",
            "queued #1 for 'T', and more",
            "queued #1 for 'T'\nthe watcher did not start",
            "removed #12",
            "removed # - the queued prompt; the chat itself stays",
            "removed #12 - the queued prompt; the chat itself stays. More.",
            "#12 could not be removed - its file is in use; try again",
        ] {
            assert_eq!(take_apart(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_said_is_marked_by_its_own_kind_and_never_in_a_warning() {
        let snooze = "snoozed 'T' until tomorrow 08:00";
        assert_eq!(
            said_mark("snooze", "dim", snooze),
            Some(("hold", "T \u{b7} tomorrow 08:00".into()))
        );
        assert_eq!(
            said_mark("archive", "dim", "Archived \"T\"."),
            Some(("box", "T".into()))
        );
        assert_eq!(
            said_mark("delete", "dim", "Deleted \"T\"."),
            Some(("bin", "T".into()))
        );
        assert_eq!(said_mark("delete", "warn", "Deleted \"T\"."), None);
        assert_eq!(said_mark("line", "dim", "Deleted \"T\"."), None);
        assert_eq!(said_mark("delete", "dim", "Archived \"T\"."), None);
        assert_eq!(said_mark("delete", "dim", "queued #1 for 'T'"), None);
    }

    #[test]
    fn the_foot_line_is_marked_for_its_three_forms_and_never_in_a_warning() {
        let marked = |mark, words: &str, files: &str| Some((mark, words.into(), files.into()));
        assert_eq!(
            foot_mark("dim", "queuing - a moment"),
            marked("hold", "", "")
        );
        assert_eq!(
            foot_mark("dim", "queued #1 for 'T' with 1 file (1 KB): a"),
            marked("queued", "#1 T", "1")
        );
        assert_eq!(
            foot_mark("dim", "queued #1 for 'T'"),
            marked("queued", "#1 T", "")
        );
        assert_eq!(
            foot_mark(
                "dim",
                "removed #12 - the queued prompt; the chat itself stays"
            ),
            marked("bin", "#12 \u{b7} the chat itself stays", "")
        );
        assert_eq!(foot_mark("warn", "queued #1 for 'T'"), None);
        assert_eq!(foot_mark("dim", "Deleted \"T\"."), None);
        assert_eq!(foot_mark("dim", "a moment"), None);
    }
}
