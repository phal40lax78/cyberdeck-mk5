//! The outbox's sender ([Send-ChatqOutbox](src/phone.ps1)): every alert in
//! data/outbox, oldest first, each deleted once it went
//! ([Send-ChatqOutboxFile](src/phone.ps1)), with data/outbox.lock held all
//! the while. What the alert is sent through is the caller's ([Outlet]):
//! chatqd's `outbox`. Vector: native/vectors/outbox-send.json
//! (tests/vectors/outbox-send.ps1); runner: tests/outbox_send_vectors.rs.
//!
//! Before the held summary and before each file the caller is asked whether
//! it is PowerShell's to send ([Outlet::theirs]). One that is stays where it
//! is, with every file after it: alerts keep their order.

use crate::alert::{Alert, Outcome};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::outbox::{self, Read};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chatq_core::{fsx, gates, jobs};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, SystemTime};

/// `-MaxAgeMinutes`
const MAX_AGE_MINUTES: f64 = 30.0;

/// Where the sender's alerts go.
pub trait Outlet {
    /// Why `next` is left to PowerShell's sender, None for one sent here.
    /// `next` is None for the held summary.
    fn theirs(&mut self, next: Option<&Path>) -> Option<String>;
    /// Send-ChatqHeldSummary
    fn summary(&mut self);
    /// Send-ChatqAlert, and what it left in `$script:ChatqAlertReport`
    fn send(&mut self, alert: &Alert) -> Outcome;
}

/// The data folder the sender works in and what it reads it with.
pub struct Cx<'a> {
    pub paths: &'a Paths,
    pub fl: Flavour,
    pub zone: Zone,
    /// `Get-Date`
    pub now: &'a dyn Fn() -> Instant,
    /// a line of data/logs/outbox.log
    pub log: &'a dyn Fn(&str),
}

/// What stopped the sender: `name` is PowerShell's to send, for `why`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub name: String,
    pub why: String,
}

/// Send-ChatqOutbox: how many went, or what was left to PowerShell's. The
/// lock is free when it returns. A sender that cannot have the lock leaves
/// at once.
pub fn send_all(cx: &Cx, outlet: &mut dyn Outlet) -> Result<usize, Left> {
    // quiet hours over with alerts held: the summary first
    if gates::held_waiting(cx.paths, SystemTime::from((cx.now)())) {
        if let Some(why) = outlet.theirs(None) {
            return Err(Left {
                name: "the held summary".into(),
                why,
            });
        }
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| outlet.summary())) {
            (cx.log)(&format!("the held summary: {}", panic_text(&*p)));
        }
    }
    let dir = cx.paths.outbox_dir();
    let mut done = HashSet::new();
    let mut n = 0;
    loop {
        let _ = fs::create_dir_all(&cx.paths.data);
        let mut lock = None;
        for _ in 0..5 {
            match fsx::try_lock(&cx.paths.outbox_lock()) {
                Ok(f) => {
                    lock = Some(f);
                    break;
                }
                Err(_) => sleep(Duration::from_millis(40)),
            }
        }
        let Some(lock) = lock else {
            return Ok(n);
        };
        loop {
            let files = outbox::list(&dir, &done);
            if files.is_empty() {
                break;
            }
            for f in files {
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                // once each, whatever happens: a file that cannot be deleted
                // is not sent again and again
                done.insert(name.clone());
                if let Some(why) = outlet.theirs(Some(&f)) {
                    return Err(Left { name, why });
                }
                match catch_unwind(AssertUnwindSafe(|| one(cx, outlet, &f, &name))) {
                    Ok(Ok(sent)) => n += usize::from(sent),
                    Ok(Err(why)) => (cx.log)(&format!("{name}: {why}")),
                    Err(p) => (cx.log)(&format!("{name}: {}", panic_text(&*p))),
                }
            }
        }
        drop(lock);
        // a file written just before the lock was let go, by a host that
        // still saw it held
        if outbox::list(&dir, &done).is_empty() {
            return Ok(n);
        }
    }
}

fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".to_string())
}

/// `[int]$a.priority`
fn priority(v: Option<&Value>) -> Result<i32, String> {
    let bad = || format!("the priority is no number: {}", to_ps_string(v));
    let n = match v {
        None | Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().ok_or_else(bad)?,
        Some(Value::String(s)) if s.trim().is_empty() => 0.0,
        Some(Value::String(s)) => s.trim().parse().map_err(|_| bad())?,
        Some(_) => return Err(bad()),
    };
    let n = n.round_ties_even();
    if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&n) {
        Ok(n as i32)
    } else {
        Err(bad())
    }
}

/// Send-ChatqOutboxFile: true when it was given to the sender. Err leaves
/// the file, as a throw does.
fn one(cx: &Cx, outlet: &mut dyn Outlet, path: &Path, name: &str) -> Result<bool, String> {
    let mut sent = false;
    match outbox::read(path, cx.fl) {
        Read::Alert(a) => {
            let now = (cx.now)();
            let at = date_of_in(get(Some(&a), "at"), cx.fl, cx.zone)
                .or_else(|| {
                    let m = fs::metadata(path).and_then(|m| m.modified()).ok()?;
                    Some(Instant::from(m))
                })
                .unwrap_or(now);
            let event = to_ps_string(get(Some(&a), "event"));
            let age = now.signed_duration_since(at).num_milliseconds() as f64 / 60000.0;
            if age > MAX_AGE_MINUTES {
                (cx.log)(&format!(
                    "{name}: {event} dropped unsent - {} min old",
                    age.round_ties_even()
                ));
            } else {
                let alert = alert_of(cx, &a, event.clone(), at)?;
                let o = outlet.send(&alert);
                sent = true;
                (cx.log)(&format!(
                    "{name}: {event} {} - {}",
                    if o.sent { "sent" } else { "not sent" },
                    o.report.join(", ")
                ));
            }
        }
        // PsOnly is asked about before this: a file changed since
        Read::NotAnAlert | Read::PsOnly => (cx.log)(&format!("{name}: not an alert - dropped")),
    }
    let _ = fs::remove_file(path);
    Ok(sent)
}

/// The send an alert's file asks for. An alert about no chat goes with no
/// job; one with a job goes about that job while it still waits, else about
/// the chat you run yourself; a VS Code task's has a name and no chat.
fn alert_of(cx: &Cx, a: &Value, event: String, at: Instant) -> Result<Alert, String> {
    let field = |n: &str| get(Some(a), n);
    let mut about = truthy(field("sessionId")).then(|| outbox::live_job(a));
    let jid = to_ps_string(field("jobId"));
    if !jid.is_empty() {
        let all = jobs::get_jobs(&cx.paths.queue_dir(), cx.fl, cx.zone);
        if let Some(j) = jobs::find_exact(&all, &jid)
            && ieq(&to_ps_string(get(Some(j), "state")), "queued")
        {
            about = Some(j.clone());
        }
    }
    let kind = to_ps_string(field("kind"));
    let task = ieq(&kind, "task");
    if task {
        about = Some(json!({ "title": to_ps_string(field("title")), "task": true }));
    }
    Ok(Alert {
        job: about,
        usage_kind: (!task && !kind.is_empty()).then_some(kind),
        // its words are as old as the file: an answer is judged from then
        seen_at: Some(at),
        ..Alert::new(
            &event,
            &to_ps_string(field("text")),
            priority(field("priority"))?,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outlet that writes one more alert while it sends the first.
    struct Late<'a> {
        paths: &'a Paths,
        sent: Vec<String>,
    }

    impl Outlet for Late<'_> {
        fn theirs(&mut self, _next: Option<&Path>) -> Option<String> {
            None
        }

        fn summary(&mut self) {}

        fn send(&mut self, alert: &Alert) -> Outcome {
            if self.sent.is_empty() {
                let late = r#"{"event":"done","text":"second"}"#;
                fs::write(self.paths.outbox_dir().join("b.json"), late).unwrap();
            }
            self.sent.push(alert.text.clone());
            Outcome::default()
        }
    }

    #[test]
    fn a_file_written_during_a_send_goes_in_the_same_run() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/send-outbox-late");
        let _ = fs::remove_dir_all(&dir);
        let paths = Paths::new(dir.to_str().unwrap());
        fs::create_dir_all(paths.outbox_dir()).unwrap();
        let first = r#"{"event":"done","text":"first"}"#;
        fs::write(paths.outbox_dir().join("a.json"), first).unwrap();
        let cx = Cx {
            paths: &paths,
            fl: Flavour::Desktop,
            zone: Zone::Local,
            now: &chrono::Utc::now,
            log: &|_| {},
        };
        let mut outlet = Late {
            paths: &paths,
            sent: Vec::new(),
        };
        assert_eq!(send_all(&cx, &mut outlet), Ok(2));
        assert_eq!(outlet.sent, ["first", "second"]);
    }
}
