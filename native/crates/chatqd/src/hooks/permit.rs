//! `chatqd permit` (native/SPEC.md 5.5.2): the permit bridge
//! over the pure core in `chatq_core::permitbridge`, with the files, the
//! clock and the phone's key. claude's stdio MCP server for one run: a reader
//! thread sends the lines, the loop waits up to 250 ms on them and then looks
//! at every waiting request. Only the replies go to stdout. A fault in one
//! line or one request is answered and logged, never the end of the loop.

use super::ask::random_rid;
use super::{log_line, write_stdout};
use chatq_core::config::read_config;
use chatq_core::devicekey::{self, DeviceKey};
use chatq_core::fsx;
use chatq_core::json::truthy;
use chatq_core::paths::Paths;
use chatq_core::permit::Where;
use chatq_core::permitbridge::{
    Effect, Env, FAILED, Heard, Host, Pending, State, is_blank, panic_text, request, trim_bom,
    update_pending, verdict,
};
use chatq_core::permitrun::{self, json_text};
use chatq_core::replyconfig;
use chatq_core::time::{Flavour, Zone};
use chatq_send::answer::{self, PermitReq, Used, Verdict};
use chrono::Utc;
use serde_json::Value;
use std::io::{self, BufRead};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Both bridges run under Windows PowerShell 5.1's layout (native/SPEC.md
/// 5.5.6 Q10).
const FL: Flavour = Flavour::Desktop;

/// What a bridge holds for one run besides the core's [State].
struct Bridge {
    st: State,
    files: Files,
    here: Where,
    data: String,
}

/// The run's folder under data/permit: what [Host] reads and the effects
/// write.
struct Files {
    dir: PathBuf,
    config: PathBuf,
    /// the device's answer key as read at the start
    device: Option<DeviceKey>,
    /// the nonces and alerts taken so far, across this run's requests
    used: Used,
}

impl Bridge {
    /// What the bridge reads at start:
    /// config.json once, `wait` seconds in place of the minutes when above 0.
    fn new(root: &str, job: &str, run: &str, wait: u32) -> Bridge {
        let paths = Paths::new(root);
        let raw = read_config(&paths.config(), FL);
        let cfg = permitrun::config(&raw, FL);
        let device = devicekey::read(&raw);
        let mut st = State::new(job, run, i64::from(wait), &cfg);
        st.device_key = device.is_some();
        Bridge {
            st,
            files: Files {
                dir: paths.permit_dir().join(job),
                config: paths.config(),
                device,
                used: Used::default(),
            },
            here: Where::from_os(),
            data: paths.data,
        }
    }

    /// One line from claude, answered. A fault is logged as
    /// `bridge: <message>`.
    fn line(&mut self, line: &str) {
        let line = trim_bom(line);
        if is_blank(line) {
            return;
        }
        let Bridge {
            st,
            files,
            here,
            data,
        } = self;
        let r = panic::catch_unwind(AssertUnwindSafe(|| {
            let h = request(
                line,
                st,
                &Env {
                    version: crate::VERSION,
                    fl: FL,
                    now: Utc::now(),
                    data,
                    here,
                    rid: &random_rid,
                },
            );
            match files.apply(h.effects) {
                None => h.reply,
                // a request that cannot be written would never reach the
                // watcher: take it back and fail the call at once, as the
                // PowerShell save throwing inside the call does
                Some(rid) => {
                    let id = st.pending.iter().position(|p| p.rid == rid).map(|i| {
                        st.asked -= 1;
                        st.pending.remove(i).id
                    });
                    id.map(|id| {
                        st.by_id.retain(|(k, _)| !k.eq_ignore_ascii_case(&id));
                        verdict(&id, Some(FAILED), FL)
                    })
                }
            }
        }));
        match r {
            Ok(Some(reply)) => send(&reply),
            Ok(None) => {}
            Err(p) => log_line(&format!("bridge: {}", panic_text(&*p))),
        }
    }

    /// Every waiting request looked at: the watcher's word, the phone's
    /// answer, the deadline.
    fn pending(&mut self) {
        let Bridge { st, files, .. } = self;
        let r = panic::catch_unwind(AssertUnwindSafe(|| {
            let fx = update_pending(st, Utc::now(), FL, files);
            // the pass writes no request file
            let _ = files.apply(fx);
        }));
        if let Err(p) = r {
            log_line(&format!("bridge: {}", panic_text(&*p)));
        }
    }
}

/// One reply line, UTF-8 and a LF, flushed at once.
fn send(text: &str) {
    if let Err(e) = write_stdout(format!("{text}\n").as_bytes()) {
        log_line(&format!("bridge: the reply was not written: {e}"));
    }
}

impl Files {
    /// What the core asked for, in the order it asked. A request file that
    /// cannot be written stops it there and comes back as that request's id.
    fn apply(&self, effects: Vec<Effect>) -> Option<String> {
        for e in effects {
            match e {
                Effect::Log(t) => log_line(&t),
                Effect::Send(t) => send(&t),
                Effect::Write { rid, text } => {
                    if let Err(e) = fsx::save_text(&self.req(&rid), &text) {
                        log_line(&format!("bridge: the call failed - {e}"));
                        return Some(rid);
                    }
                }
                Effect::Update { rid, fields } => update_request(&self.req(&rid), &fields),
            }
        }
        None
    }

    fn req(&self, rid: &str) -> PathBuf {
        self.dir.join(format!("{rid}.req.json"))
    }
}

/// A few fields added to the
/// request as the file holds it, nothing where it does not read.
fn update_request(path: &Path, fields: &[(String, Value)]) {
    let Some(mut o) = fsx::read_json(path, FL).filter(|o| truthy(Some(o))) else {
        return;
    };
    let Value::Object(m) = &mut o else {
        return;
    };
    for (k, v) in fields {
        m.insert(k.clone(), v.clone());
    }
    let _ = fsx::save_text(path, &json_text(&o, FL));
}

impl Host for Files {
    fn sent(&mut self, rid: &str) -> Option<Value> {
        fsx::read_json(&self.dir.join(format!("{rid}.sent.json")), FL)
    }

    /// `GetLastWriteTimeUtc(...).Ticks` of the answer file, in 100 ns steps
    /// from 1970: only a change of it is looked at.
    fn ans_stamp(&mut self, rid: &str) -> Option<i64> {
        let t = std::fs::metadata(self.dir.join(format!("{rid}.ans.json")))
            .ok()?
            .modified()
            .ok()?;
        let d = t.duration_since(UNIX_EPOCH).ok()?;
        Some((d.as_nanos() / 100) as i64)
    }

    /// The answer file checked against the phone's key as config.json holds
    /// it now: a phone paired again mid-run is seen. The device's key is
    /// tried too, unless it changed or went since the start.
    /// The answer may be the phone's or this PC's console's, sealed with the
    /// same key.
    fn answer(&mut self, rid: &str, p: &Pending) -> Result<Option<Heard>, String> {
        let Some(a) = fsx::read_json(&self.dir.join(format!("{rid}.ans.json")), FL)
            .filter(|a| truthy(Some(a)))
        else {
            return Ok(None);
        };
        let cfg = read_config(&self.config, FL);
        let key = replyconfig::read_in(&cfg, Utc::now(), FL, Zone::Local).master;
        let device = devicekey::read(&cfg).filter(|k| self.device.as_ref() == Some(k));
        let key = answer::key_for(
            &a,
            key.as_deref().map(Vec::as_slice),
            device.as_deref().map(Vec::as_slice),
            FL,
        );
        let v = answer::permit(
            &PermitReq {
                aid: p.aid.as_deref(),
                digest: &p.digest,
                at_ms: p.at.timestamp_millis(),
                until_ms: p.until.timestamp_millis(),
            },
            &a,
            key,
            &mut self.used,
            FL,
        );
        Ok(Some(match v.verdict {
            Verdict::Allow => Heard::Allow,
            Verdict::Refuse => Heard::Refuse(v.note),
            Verdict::RefuseUnverified => Heard::RefuseUnverified,
            Verdict::Wait => Heard::Wait(v.why),
        }))
    }
}

/// The loop. Exit 0 when stdin closes; 1 for a failure before it starts,
/// which claude reports as a failed server (the run is requeued once without
/// permits, as for a PowerShell load failure).
pub fn run(root: &str, job: &str, run_id: &str, wait: u32) -> ExitCode {
    let t0 = Instant::now();
    let Ok(mut b) = panic::catch_unwind(AssertUnwindSafe(|| Bridge::new(root, job, run_id, wait)))
    else {
        return ExitCode::from(1);
    };
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        let mut lines = Lines::default();
        loop {
            let chunk = match stdin.fill_buf() {
                Ok([]) => break,
                Err(e) => {
                    log_line(&format!("bridge: stdin failed - {e}"));
                    break;
                }
                Ok(c) => c.to_vec(),
            };
            stdin.consume(chunk.len());
            for line in lines.push(&chunk) {
                if tx.send(line).is_err() {
                    return;
                }
            }
        }
        if let Some(line) = lines.finish() {
            let _ = tx.send(line);
        }
    });
    log_line(&format!(
        "bridge: up for job {job} run {run_id} in {} ms since the call - chatqd {}{}, wait {} s",
        t0.elapsed().as_millis(),
        crate::VERSION,
        // what a Windows server needs of the env claude hands it
        if !cfg!(windows) {
            ""
        } else if std::env::var_os("SystemRoot").is_some_and(|v| !v.is_empty()) {
            ", SystemRoot set"
        } else {
            ", SystemRoot missing"
        },
        b.st.wait_seconds
    ));
    // Deferred: DEFERRED.md "IPC between the hooks and chatqd"
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(line) => b.line(&line),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        b.pending();
    }
    log_line(&format!(
        "bridge: stdin closed - leaving ({} still waiting)",
        b.st.pending.len()
    ));
    ExitCode::SUCCESS
}

/// Lines as `StreamReader.ReadLineAsync` ends them: at CR, LF or CRLF,
/// the terminator not part of the line, the rest at EOF a last line.
#[derive(Default)]
struct Lines {
    held: Vec<u8>,
    // the last byte seen was a CR: an LF next belongs to it
    after_cr: bool,
}

impl Lines {
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == b'\n' && self.after_cr {
                self.after_cr = false;
                continue;
            }
            self.after_cr = b == b'\r';
            if b == b'\r' || b == b'\n' {
                out.push(String::from_utf8_lossy(&self.held).into_owned());
                self.held.clear();
            } else {
                self.held.push(b);
            }
        }
        out
    }

    fn finish(&mut self) -> Option<String> {
        (!self.held.is_empty()).then(|| String::from_utf8_lossy(&self.held).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::wire::{Sealed, b64url_encode, label_keys};
    use chatq_send::seal::seal;
    use serde_json::json;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-permit-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_line_ends_at_cr_lf_or_crlf_across_reads() {
        let mut l = Lines::default();
        let mut got = l.push(b"a\rb\nc\r");
        got.extend(l.push(b"\nd\r\n\ne"));
        assert_eq!(got, ["a", "b", "c", "d", ""]);
        assert_eq!(l.finish().as_deref(), Some("e"));
    }

    #[test]
    fn fields_join_the_request_where_it_stands_and_a_missing_file_stays_missing() {
        let d = dir("update");
        let p = d.join("r.req.json");
        update_request(&p, &[("answer".into(), json!("allowed"))]);
        assert!(!p.exists());
        std::fs::write(&p, r#"{"v":1,"rid":"r","tool":"Bash"}"#).unwrap();
        update_request(
            &p,
            &[
                ("answer".into(), json!("timeout")),
                ("timedOut".into(), json!(true)),
                ("tool".into(), json!("Edit")),
            ],
        );
        let o: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        let keys: Vec<&String> = o.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["v", "rid", "tool", "answer", "timedOut"]);
        assert_eq!(o["tool"], "Edit");
        assert_eq!(o["timedOut"], true);
    }

    #[test]
    fn a_device_answer_holds_only_under_the_key_the_bridge_started_with() {
        let d = dir("device");
        let key = [5u8; 32];
        let now = Utc::now();
        let aid = "abcdefghij";
        let payload = json!({"v": 1, "act": "permit", "text": "", "nonce": "n1",
            "ts": now.timestamp_millis(), "h": "dig"});
        let keys = label_keys(&key, Sealed::Reply.label(), aid);
        let raw = seal(
            &keys,
            "chatq1",
            aid,
            payload.to_string().as_bytes(),
            &[9; 16],
        );
        std::fs::write(
            d.join("r.ans.json"),
            json!({"act": "permit", "raw": raw}).to_string(),
        )
        .unwrap();
        let config = |k: &[u8]| {
            let c = json!({"device": {"on": true, "answerKey": {"value": b64url_encode(k)}}});
            std::fs::write(d.join("config.json"), c.to_string()).unwrap();
        };
        config(&key);
        let p = Pending {
            aid: Some(aid.into()),
            digest: "dig".into(),
            at: now,
            until: now + chrono::Duration::minutes(5),
            ..Pending::default()
        };
        let heard = |start: Option<&[u8]>| {
            let mut f = Files {
                dir: d.clone(),
                config: d.join("config.json"),
                device: start.map(|k| DeviceKey::new(k.to_vec())),
                used: Used::default(),
            };
            f.answer("r", &p).unwrap().unwrap()
        };
        assert!(matches!(heard(Some(&key)), Heard::Allow));
        // none at the start, or another one since: the key is not tried
        assert!(matches!(heard(None), Heard::Wait(_)));
        assert!(matches!(heard(Some(&[6; 32])), Heard::Wait(_)));
        config(&[6; 32]);
        assert!(matches!(heard(Some(&key)), Heard::Wait(_)));
    }

    #[test]
    fn the_answer_files_stamp_changes_with_a_write() {
        let d = dir("stamp");
        let mut f = Files {
            dir: d.clone(),
            config: d.join("config.json"),
            device: None,
            used: Used::default(),
        };
        assert_eq!(f.ans_stamp("r"), None);
        std::fs::write(d.join("r.ans.json"), "{}").unwrap();
        let a = f.ans_stamp("r").unwrap();
        std::thread::sleep(Duration::from_millis(30));
        std::fs::write(d.join("r.ans.json"), "{ }").unwrap();
        assert_ne!(f.ans_stamp("r").unwrap(), a);
    }
}
