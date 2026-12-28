//! native/vectors/pair-state.json (tests/vectors/pair-state.ps1): what
//! pairing changes, through [chatq_core::pairing], [chatq_core::replystate]
//! and [chatq_core::configfile] on a data/ of the case's own. PowerShell is
//! given no clock there, so neither is this: a time in an input is `@+n`
//! seconds from now, one in an answer `now+n` to the minute. The order each
//! flow calls them in is the flow's here, as section by section of
//! src/phone.ps1.

#![cfg(windows)] // DPAPI seals what is in the files

mod common;

use chatq_core::config::read_config;
use chatq_core::pairing::{self, Begin};
use chatq_core::paths::Paths;
use chatq_core::replystate::{self, Added, Candidate, ReplyState};
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use chatq_core::{configfile, replyconfig, secret};
use chrono::{TimeDelta, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// `New-ChatqRandomName`, as the generator answers it.
const ABC: &str = "abcdefghijklmnopqrstuvwxyz234567";

fn now() -> Instant {
    Utc::now()
}

/// `@+n` as a stamp, `{seal}` sealed.
fn expand(v: &Value, now: Instant) -> Value {
    match v {
        Value::String(s) => match s.strip_prefix('@').and_then(|n| n.parse::<i64>().ok()) {
            Some(n) => stamp_utc(now + TimeDelta::seconds(n)).into(),
            None => v.clone(),
        },
        Value::Object(m) if m.len() == 1 && m.contains_key("seal") => {
            configfile::protect(m["seal"].as_str().expect("a seal is a text")).expect("sealed")
        }
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), expand(x, now)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| expand(x, now)).collect()),
        x => x.clone(),
    }
}

fn age(seconds: f64) -> String {
    let r = (seconds / 60.0).round_ties_even() as i64 * 60;
    if r >= 0 {
        format!("now+{r}")
    } else {
        format!("now{r}")
    }
}

/// A file's value with its times as ages and its secrets opened.
fn hide(v: &Value, now: Instant) -> Value {
    match v {
        Value::String(s) => match parse_stamp_in(s, Flavour::Core, Zone::Local) {
            Some(t) if s.len() > 18 && s.as_bytes()[10] == b'T' => {
                age((t - now).num_milliseconds() as f64 / 1000.0).into()
            }
            _ => v.clone(),
        },
        Value::Object(m)
            if m.len() == 2 && m.contains_key("value") && m.contains_key("protected") =>
        {
            let t = secret::unprotect(Some(v))
                .map(|t| t.to_string())
                .unwrap_or_default();
            let t = if t.starts_with("{\"Modulus\"") {
                "*".into()
            } else {
                t
            };
            json!({"seal": t})
        }
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), hide(x, now)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| hide(x, now)).collect()),
        x => x.clone(),
    }
}

fn read_file(path: &Path, now: Instant) -> Value {
    let Ok(text) = fs::read_to_string(path) else {
        return Value::Null;
    };
    let mut v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect("JSON");
    if let Some(since) = v.get("since").and_then(Value::as_i64) {
        v["since"] = age((since - now.timestamp()) as f64).into();
    }
    hide(&v, now)
}

fn data_of(name: &str) -> Paths {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/pair_state_vectors")
        .join(safe);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).expect("a scratch data/");
    Paths::new(root.to_str().expect("a UTF-8 path"))
}

/// The case's data/, its files written and its flows run.
struct Run {
    p: Paths,
    fl: Flavour,
}

impl Run {
    fn config(&self) -> Value {
        read_config(&self.p.config(), self.fl)
    }

    fn change(&self, f: impl FnOnce(&mut Map<String, Value>) -> Result<bool, String>) {
        configfile::change(&self.p, self.fl, f).expect("config.json saved");
    }

    fn state<T>(&self, f: impl FnOnce(&mut ReplyState) -> T) -> T {
        replystate::use_state(&self.p, 0.0, now(), self.fl, Zone::Local, f)
            .expect("replies.json saved")
    }

    fn standing(&self) {
        if pairing::standing_wanted(&self.config()) {
            self.state(|s| s.start_standing(now()));
        }
    }

    /// Start-ChatqReplyPairing.
    fn start(&self, input: &Value) -> Value {
        let qr = input["qr"].as_bool().expect("qr");
        let sent = input["sent"].as_bool().expect("sent");
        let via: Vec<&str> = input["via"]
            .as_array()
            .expect("via")
            .iter()
            .map(|v| v.as_str().expect("a channel"))
            .collect();
        let cfg = self.config();
        if !pairing::link_channel(&cfg) {
            return json!({"code": "no-link-channel", "trusted": false, "link": null});
        }
        let join_plan =
            !qr && pairing::trust_join(&cfg) && pairing::pair_channels(&cfg) == ["join"];
        let fixture: Value = serde_json::from_str(
            &fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../tests/fixtures/pair-vector.json"),
            )
            .expect("the fixture"),
        )
        .expect("JSON");
        let number = |n: &str| {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD
                .decode(fixture["private"][n].as_str().expect("a number"))
                .expect("base64")
        };
        let pair_id = &ABC[..10];
        let until = now() + TimeDelta::minutes(15);
        self.state(|s| s.reset_for_pairing(until, now()));
        let topic = format!("chatq-{}", &ABC[..24]);
        self.change(|c| {
            pairing::start_edit(
                c,
                &Begin {
                    pair_id,
                    topic: &topic,
                    key_json: &fixture["private"].to_string(),
                    until: &stamp_utc(until),
                    qr,
                },
                self.fl,
            )?;
            Ok(true)
        });
        let rc = replyconfig::read(&self.config(), now(), self.fl);
        let link = pairing::link(
            &pairing::Link {
                server: &rc.server,
                relay: rc.relay.as_deref(),
                topic: &topic,
                page: &rc.page,
                pair_id,
                modulus: &number("Modulus"),
                exponent: &number("Exponent"),
                host: "PC",
                join_only: join_plan,
            },
            self.fl,
        );
        let mut trusted = false;
        let mut code = None;
        if qr || sent {
            if !qr && join_plan && via == ["join"] {
                self.change(|c| {
                    trusted = pairing::mark_join_only(c, pair_id);
                    Ok(trusted)
                });
            }
        } else {
            code = Some("not-sent");
            self.change(|c| Ok(pairing::remove_pairing(c, pair_id)));
        }
        json!({"code": code, "trusted": trusted, "link": link.as_str()})
    }

    /// Receive-ChatqPairing with the answer opened already.
    fn receive(&self, input: &Value) -> Value {
        let id = input["id"].as_str().expect("an id");
        let mut payload = Map::new();
        payload.insert("v".into(), "2".into());
        for (k, v) in input["payload"].as_object().expect("a payload") {
            if k == "age" {
                let age = v.as_i64().expect("an age");
                payload.insert("ts".into(), (now().timestamp_millis() - 1000 * age).into());
            } else {
                payload.insert(k.clone(), v.clone());
            }
        }
        let rc = replyconfig::read(&self.config(), now(), self.fl);
        let mark = |s: &mut ReplyState| {
            s.last_id = Some(id.to_string());
            s.last_polled_at = Some(now());
        };
        let answer = match pairing::judge(&Value::Object(payload), now(), self.fl) {
            Ok(a) => a,
            Err(why) => {
                self.state(mark);
                // an age is counted from the call, so it may be a second on
                let why = match why
                    .strip_prefix("sent ")
                    .and_then(|r| r.strip_suffix(" s ago"))
                {
                    Some(n) if !n.is_empty() => "sent # s ago".to_string(),
                    _ => match why.strip_suffix(" s ahead") {
                        Some(n) if !n.is_empty() => "# s ahead".to_string(),
                        _ => why,
                    },
                };
                return json!({"taken": "refused", "why": why});
            }
        };
        let candidate = Candidate {
            id: ABC[..6].to_string(),
            pid: rc.pair_id.clone().expect("a pairing waits"),
            d: configfile::protect(&answer.d).expect("sealed"),
            label: answer.label.clone(),
            code: answer.code.clone(),
            at: Some(now()),
            expires: rc.pair_until,
        };
        let added = self.state(|s| {
            mark(s);
            s.add_candidate(candidate, &answer.d)
        });
        match added {
            Added::Full => json!({"taken": "full"}),
            a => json!({
                "taken": if a == Added::Again { "again" } else { "added" },
                "label": answer.label,
                "codeShown": answer.code,
            }),
        }
    }

    /// Confirm-ChatqPairCandidate, the push aside.
    fn confirm(&self, input: &Value) -> Value {
        let code = input["code"].as_str().unwrap_or_default();
        let id = input["id"].as_str();
        let cfg = self.config();
        let confirmed = || -> Result<String, pairing::Refused> {
            let pair_id = pairing::confirmable(&cfg, code, id, now(), self.fl)?;
            let st = replystate::read(&self.p.replies(), self.fl, Zone::Local)
                .expect("replies.json reads");
            let (c, d) = pairing::select(&st.candidates_of(&pair_id), code, id)?;
            let mut done = false;
            self.change(|m| {
                done = pairing::confirm_edit(m, &pair_id, &d, &c.label, &stamp_utc(now()))?;
                Ok(done)
            });
            assert!(done, "the pairing is still the one");
            self.state(|s| s.reset_after_pairing(now()));
            self.standing();
            Ok(c.label.clone())
        };
        match confirmed() {
            Ok(label) => json!({"code": null, "error": null, "label": label}),
            Err(r) => json!({"code": r.code, "error": r.error, "label": null}),
        }
    }

    /// Stop-ChatqReplyPairing.
    fn cancel(&self) -> Value {
        let mut found = None;
        self.change(|c| {
            let x = pairing::cancel_edit(c, now(), self.fl);
            found = Some(x);
            Ok(x.changed)
        });
        let found = found.expect("config.json was read");
        self.state(|s| {
            s.clear_candidates();
            if !found.paired {
                s.open_until = None;
            }
        });
        json!({"code": null, "was": found.was})
    }

    /// Remove-ChatqReplyPhone.
    fn forget(&self) -> Value {
        let mut found = None;
        self.change(|c| {
            let x = pairing::forget_edit(c);
            found = Some(x);
            Ok(x.changed)
        });
        let found = found.expect("config.json was read");
        self.state(|s| {
            s.clear_candidates();
            s.close_cursor(now());
        });
        json!({"code": null, "was": found.was})
    }
}

fn answer(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let kind = input["kind"].as_str().expect("a kind");
    if kind == "link" {
        use base64::Engine as _;
        let fixture: Value = serde_json::from_str(
            &fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../tests/fixtures/pair-vector.json"),
            )
            .expect("the fixture"),
        )
        .expect("JSON");
        let number = |n: &str| {
            base64::engine::general_purpose::STANDARD
                .decode(fixture["private"][n].as_str().expect("a number"))
                .expect("base64")
        };
        let text = |n: &str| input[n].as_str().expect("a text");
        let link = pairing::link(
            &pairing::Link {
                server: text("server"),
                relay: input["relay"].as_str(),
                topic: text("topic"),
                page: text("page"),
                pair_id: "pairidabcd",
                modulus: &number("Modulus"),
                exponent: &number("Exponent"),
                host: "PC",
                join_only: input["joinOnly"].as_bool().expect("joinOnly"),
            },
            fl,
        );
        return json!({"link": link.as_str()});
    }
    let run = Run {
        p: data_of(&format!("{}_{}", case.name, common::edition(fl))),
        fl,
    };
    let start = now();
    let write = |path: PathBuf, v: &Value| {
        fs::write(path, expand(v, start).to_string()).expect("written");
    };
    if let Some(c) = input.get("config") {
        write(run.p.config(), c);
    }
    if kind == "channels" {
        let cfg = run.config();
        return json!({
            "link": pairing::link_channel(&cfg),
            "channels": pairing::pair_channels(&cfg),
            "trusted": pairing::trusted(&cfg, now(), fl),
        });
    }
    if let Some(r) = input.get("replies") {
        write(run.p.replies(), r);
    }
    let mut res = match kind {
        "start" => run.start(input),
        "receive" => run.receive(input),
        "confirm" => run.confirm(input),
        "cancel" => run.cancel(),
        "forget" => run.forget(),
        k => panic!("{k}"),
    };
    res["config"] = read_file(&run.p.config(), start);
    res["replies"] = read_file(&run.p.replies(), start);
    res
}

#[test]
fn pairing_changes_the_files_as_powershell_does() {
    let mut report = Report::new("pair-state");
    for case in load("pair-state") {
        for fl in case.flavours() {
            let got = answer(&case, fl);
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}
