// How an operation reports (docs/maintenance-spec.md 4.4): progress lines,
// which have "kind", then one outcome, which has "outcome", each a
// serde_json Value. In-process the window's sink hands each to its event
// loop and the panel's keeps the outcome; on the command line [JsonLines]
// writes each as one JSON object per line on stdout, UTF-8, `\n`, flushed per
// line, so the last line is the outcome (as packcli's one line is, and the
// palette reads it the same way).

use std::io::Write;

use serde_json::{Value, json};

/// Where an operation's lines go. One outcome comes last.
pub trait Sink {
    fn emit(&mut self, line: Value);
}

impl<S: Sink + ?Sized> Sink for &mut S {
    fn emit(&mut self, line: Value) {
        (**self).emit(line)
    }
}

/// A progress line: `{"kind":"step","step":"files","done":120,"of":812}`.
pub fn step(step: &str, done: u64, of: u64) -> Value {
    json!({"kind": "step", "step": step, "done": done, "of": of})
}

/// A progress line about one item of a step:
/// `{"kind":"step","step":"winget","item":"Git.Git","done":1,"of":9}`.
pub fn step_item(step: &str, item: &str, done: u64, of: u64) -> Value {
    json!({"kind": "step", "step": step, "item": item, "done": done, "of": of})
}

/// A line of words for the user: `{"kind":"note","text":"..."}`.
pub fn note(text: &str) -> Value {
    json!({"kind": "note", "text": text})
}

/// The operation did not happen, and why in one line.
pub fn refused(error: &str) -> Value {
    json!({"outcome": "refused", "error": error})
}

/// The plan a `--yes` run carried is not the plan now (in-process only).
pub fn changed() -> Value {
    json!({"outcome": "changed", "error": "the setup changed since it was shown; look again"})
}

/// The user said no: a Save dialog cancelled, UAC declined (in-process only).
#[cfg(test)]
pub fn cancelled() -> Value {
    json!({"outcome": "cancelled"})
}

/// Whether a line is the outcome rather than progress.
pub fn is_outcome(line: &Value) -> bool {
    line.get("outcome").is_some()
}

/// What the exe's exit code says of an outcome (spec 4.4): 0 done, 1
/// refused, 6 partly done. 64 is usage and belongs to the command line, not
/// to an outcome; 3 is never used: it meant "not mine" to rust-port-spec's
/// two-engine launcher, and stays free. `changed` and `cancelled` exist only in-process; if one
/// reached a command line it would be a refusal.
pub fn exit_code(outcome: &Value) -> i32 {
    match outcome.get("outcome").and_then(Value::as_str) {
        Some("refused" | "changed" | "cancelled") => 1,
        Some("partly") => 6,
        _ => 0,
    }
}

/// The lines an operation said, kept: for work.rs, which plans an export
/// before it runs one, and for tests.
#[derive(Debug, Default)]
pub struct Collect(pub Vec<Value>);

impl Collect {
    /// The outcome, the last line when the operation ended as it should.
    pub fn outcome(&self) -> Option<&Value> {
        self.0.last().filter(|l| is_outcome(l))
    }
}

impl Sink for Collect {
    fn emit(&mut self, line: Value) {
        self.0.push(line);
    }
}

/// The command line's sink: one JSON object per line on `W` (stdout),
/// flushed per line. A pipe the caller closed is not an error to report
/// anywhere (nothing is written to stderr): the lines stop and `broken` says
/// so.
pub struct JsonLines<W: Write> {
    w: W,
    pub broken: bool,
}

impl<W: Write> JsonLines<W> {
    pub fn new(w: W) -> JsonLines<W> {
        JsonLines { w, broken: false }
    }
}

impl<W: Write> Sink for JsonLines<W> {
    fn emit(&mut self, line: Value) {
        if self.broken {
            return;
        }
        // serde_json's Display is compact and escapes control characters, so
        // a line holds no raw newline
        let ok = writeln!(self.w, "{line}").and_then(|()| self.w.flush());
        if ok.is_err() {
            self.broken = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_have_kind_and_outcomes_have_outcome() {
        for l in [
            step("files", 1, 2),
            step_item("winget", "Git.Git", 1, 9),
            note("x"),
        ] {
            assert!(l.get("kind").is_some() && !is_outcome(&l), "{l}");
        }
        for l in [refused("no"), changed(), cancelled()] {
            assert!(is_outcome(&l) && l.get("kind").is_none(), "{l}");
        }
        assert_eq!(
            step_item("winget", "Git.Git", 1, 9),
            json!({"kind":"step","step":"winget","item":"Git.Git","done":1,"of":9})
        );
    }

    #[test]
    fn exit_codes_follow_the_outcome_and_never_three() {
        let code = |o: &str| exit_code(&json!({ "outcome": o }));
        assert_eq!(code("plan"), 0);
        assert_eq!(code("exported"), 0);
        assert_eq!(code("imported"), 0);
        assert_eq!(code("backedUp"), 0);
        assert_eq!(code("refused"), 1);
        assert_eq!(code("changed"), 1);
        assert_eq!(code("cancelled"), 1);
        assert_eq!(code("partly"), 6);
        for o in [
            "plan",
            "exported",
            "imported",
            "partly",
            "undone",
            "checked",
            "applied",
            "backedUp",
            "restored",
            "saver",
            "switched",
            "view",
            "refused",
            "changed",
            "cancelled",
        ] {
            assert_ne!(code(o), 3, "{o}");
        }
    }

    #[test]
    fn collect_keeps_the_lines_and_finds_the_outcome_last() {
        let mut c = Collect::default();
        c.emit(step("files", 1, 3));
        assert!(c.outcome().is_none());
        c.emit(refused("nope"));
        assert_eq!(c.outcome().unwrap()["error"], "nope");
        assert_eq!(c.0.len(), 2);
    }

    #[test]
    fn json_lines_are_one_object_per_line_with_unicode_and_newlines_escaped() {
        let mut buf = Vec::new();
        {
            let mut s = JsonLines::new(&mut buf);
            s.emit(note("한글\nsecond"));
            s.emit(json!({"outcome":"cancelled"}));
        }
        let text = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = text.split('\n').collect();
        assert_eq!(lines.len(), 3, "two lines and the end");
        assert_eq!(lines[2], "");
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["text"], "한글\nsecond");
        assert!(is_outcome(
            &serde_json::from_str::<Value>(lines[1]).unwrap()
        ));
    }

    #[test]
    fn a_closed_pipe_stops_the_lines_and_says_so() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut s = JsonLines::new(Closed);
        s.emit(note("a"));
        assert!(s.broken);
        s.emit(note("b"));
    }
}
