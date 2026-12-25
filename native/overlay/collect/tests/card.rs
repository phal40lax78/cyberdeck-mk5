//! native/vectors/overlay-card.json: the card the host answers itself
//! (src/card/), against the PowerShell functions behind the panel's `card`
//! verb (tests/vectors/overlay-card.ps1).

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::card::source::{SourceIn, card_source};
use chatq_overlay_collect::card::tail::{CardTail, Edge, older_pages, read_card_tail, read_older};
use chatq_overlay_collect::card::{self, Ask, CardEnv, secrets, words};
use chatq_overlay_collect::text;
use chrono::{DateTime, FixedOffset, NaiveDateTime};
use common::{Case, Report, hex, load};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or_else(|| panic!("a count, not {v}"))
}

fn has<'v>(v: &'v Value, k: &str) -> Option<&'v Value> {
    v.get(k).filter(|x| !x.is_null())
}

fn utc(t: &str) -> Instant {
    DateTime::parse_from_rfc3339(t)
        .unwrap_or_else(|e| panic!("{t}: {e}"))
        .to_utc()
}

/// Korea Standard Time, or the DST change the case names.
fn zone(input: &Value) -> Zone {
    match has(input, "zone") {
        None => Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
        Some(z) => {
            let off = |k: &str| FixedOffset::east_opt(z[k].as_i64().unwrap() as i32 * 60).unwrap();
            Zone::Change {
                at: utc(s(&z["at"])),
                before: off("before"),
                after: off("after"),
            }
        }
    }
}

/// Get-NvOverlayCardBytes: a recipe's bytes. The items are overlay-text's,
/// and `{expand, n, ch}`: the line with each `@@` made n copies of ch.
fn bytes(items: &Value, eol: &str) -> Vec<u8> {
    let eol = if eol.is_empty() { "\n" } else { eol };
    let mut b = Vec::new();
    for it in items
        .as_array()
        .unwrap_or_else(|| panic!("a recipe, not {items}"))
    {
        if let Some(l) = it.as_str() {
            b.extend_from_slice(l.as_bytes());
            b.extend_from_slice(eol.as_bytes());
        } else if let Some(h) = has(it, "hex") {
            b.extend(hex(s(h)));
        } else if let Some(o) = has(it, "open") {
            b.extend_from_slice(s(o).as_bytes());
        } else if let Some(p) = has(it, "pad") {
            let y = "y".repeat(n(p) as usize);
            b.extend_from_slice(
                format!(
                    r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","content":"{y}"}}]}}}}{eol}"#
                )
                .as_bytes(),
            );
        } else if let Some(t) = has(it, "expand") {
            let fill = s(&it["ch"]).repeat(n(&it["n"]) as usize);
            b.extend_from_slice(s(t).replace("@@", &fill).as_bytes());
            b.extend_from_slice(eol.as_bytes());
        } else {
            panic!("an item of no known kind: {it}");
        }
    }
    b
}

/// A fresh folder for one case and flavour, under the target's temp dir.
fn scratch(case: &Case, fl: Flavour) -> PathBuf {
    let name: String = case
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-card")
        .join(format!("{name}-{}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    d
}

fn fn_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let z = zone(i);
    match s(&i["fn"]) {
        "excerpt" => json!(words::excerpt(s(&i["text"]), n(&i["max"]) as usize)),
        "whole" => json!(words::whole(s(&i["text"]))),
        "limit" => json!(words::limit_text(
            s(&i["text"]),
            n(&i["max"]) as i64,
            i["ellipsis"] == json!(true)
        )),
        "jsonText" => json!(words::json_text(s(&i["raw"]), n(&i["max"]) as usize, fl)),
        "toolArg" => json!(words::tool_arg(s(&i["name"]), s(&i["json"]), fl)),
        "cardArg" => json!(words::card_arg(
            s(&i["name"]),
            s(&i["arg"]),
            s(&i["cwd"]),
            fl
        )),
        "cardTime" => {
            let now = NaiveDateTime::parse_from_str(s(&i["now"]), "%Y-%m-%d %H:%M").unwrap();
            match words::card_time(has(i, "ms").and_then(Value::as_i64), now, z) {
                Ok(t) => json!(t),
                Err(_) => json!({"error": true}),
            }
        }
        "stamp" => {
            let t = s(&i["text"]);
            json!(words::card_stamp(
                t,
                0,
                t.len(),
                i["last"] == json!(true),
                fl
            ))
        }
        "prompt" => {
            let t = s(&i["text"]);
            json!(words::card_prompt(
                t,
                0,
                t.len(),
                i["typed"] == json!(true),
                fl
            ))
        }
        f => panic!("no fn {f}"),
    }
}

fn tail_json(t: &CardTail) -> Value {
    let step = |x: &chatq_overlay_collect::card::tail::Step| json!({"id": x.id, "name": x.name, "arg": x.arg, "at": x.at});
    let todo = t.todo.as_ref().map(|d| {
        json!({
            "done": d.done, "count": d.count, "active": d.active,
            "items": d.items.iter().map(|(x, st)| json!({"text": x, "state": st})).collect::<Vec<_>>()
        })
    });
    let said = |l: &[chatq_overlay_collect::card::tail::Said]| {
        l.iter()
            .map(|u| json!({"who": u.who, "text": u.text, "at": u.at}))
            .collect::<Vec<_>>()
    };
    let mut v = json!({
        "length": t.length,
        "steps": t.steps.iter().map(step).collect::<Vec<_>>(),
        "calls": t.calls.iter().map(step).collect::<Vec<_>>(),
        "open": t.open.as_ref().map(step),
        "reply": t.reply, "replyAt": t.reply_at, "prompt": t.prompt, "promptAt": t.prompt_at,
        "lastPrompt": t.last_prompt, "stopped": t.stopped, "stoppedAt": t.stopped_at,
        "todo": todo,
        "talk": said(&t.talk),
    });
    // only a tail that has some, as the vector's PowerShell side writes it
    if !t.answers.is_empty() {
        v["answers"] = json!(said(&t.answers));
    }
    v
}

fn tail_case(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let dir = scratch(case, fl);
    let p = dir.join("t.jsonl");
    if !has(i, "missing").is_some_and(|m| m.as_bool() == Some(true)) {
        let eol = has(i, "eol").map_or("", s);
        fs::write(&p, bytes(&i["lines"], eol)).unwrap();
    }
    let size = has(i, "size").map(|v| n(v) as usize);
    let t = read_card_tail(&p, size, fl, zone(i)).unwrap_or_else(|e| panic!("{}: {e}", case.name));
    tail_json(&t)
}

/// What Get-NvOverlayCardRig sets up: the files, the row, and what the host
/// holds for it.
struct Rig {
    env: CardEnv,
    ask: Ask,
    dir: PathBuf,
}

fn rig(case: &Case, fl: Flavour) -> Rig {
    let i = &case.input;
    let dir = scratch(case, fl);
    let home = dir.join("home");
    fs::create_dir_all(home.join("projects")).unwrap();
    let queue = dir.join("queue");
    let abs = |rel: &str| dir.join(rel);
    let mut row = has(i, "row").cloned();
    if let (Some(r), Some(c)) = (row.as_mut(), has(i, "cutoffPath")) {
        r["path"] = json!(abs(s(c)).to_string_lossy());
    }
    if let Some(l) = has(i, "lines") {
        let rel = if has(i, "recent").is_some_and(|r| r == &json!(true)) {
            let r = i["row"].clone();
            format!(
                "home/projects/{}/{}.jsonl",
                text::slug_in(s(&r["cwd"]), fl),
                s(&r["sessionId"])
            )
        } else {
            "t.jsonl".to_string()
        };
        let f = abs(&rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, bytes(l, has(i, "eol").map_or("", s))).unwrap();
    }
    let mut inp = SourceIn::default();
    if let Some(t) = has(i, "text") {
        inp.text = Some((
            has(t, "path").map(|p| abs(s(p))),
            has(t, "prompt").map(|p| s(p).to_string()),
            has(t, "typedAt").and_then(Value::as_i64),
        ));
    }
    if let Some(j) = has(i, "job") {
        let mut job = j.clone();
        if let Some(p) = has(j, "path") {
            job["path"] = json!(abs(s(p)).to_string_lossy());
        }
        // the host's pick: the job whose j:<id> is the row's key
        let mine = format!("j:{}", s(&j["id"]));
        if mine.eq_ignore_ascii_case(s(&i["row"]["key"])) {
            inp.job = Some(job);
        }
        if let Some(p) = has(i, "promptText") {
            fs::create_dir_all(&queue).unwrap();
            fs::write(queue.join(s(&j["promptFile"])), s(p)).unwrap();
        }
    }
    Rig {
        env: CardEnv {
            fl,
            zone: zone(i),
            claude_home: home,
            queue_dir: queue,
        },
        ask: Ask {
            key: String::new(),
            row,
            inp,
            more: 0,
        },
        dir,
    }
}

fn rel(dir: &Path, p: &Path) -> String {
    p.strip_prefix(dir)
        .unwrap_or_else(|_| panic!("{} is not under {}", p.display(), dir.display()))
        .to_string_lossy()
        .replace('\\', "/")
}

fn source_case(case: &Case, fl: Flavour) -> Value {
    let r = rig(case, fl);
    let Some(row) = &r.ask.row else {
        return Value::Null;
    };
    let src = card_source(row, &r.ask.inp, &r.env);
    let known = |k: &Option<chatq_overlay_collect::card::source::Known>| {
        k.as_ref().map(|k| json!({"text": k.text, "at": k.at}))
    };
    json!({
        "path": src.path.as_ref().map(|p| rel(&r.dir, p)),
        "prompt": known(&src.prompt),
        "known": known(&src.known),
    })
}

fn card_case(case: &Case, fl: Flavour) -> Value {
    let r = rig(case, fl);
    let size = has(&case.input, "size").map(|v| n(v) as usize);
    match card::answer_at(
        &r.ask,
        &r.env,
        size,
        Some(case.input["nowMs"].as_i64().unwrap()),
    ) {
        Ok(mut v) => {
            // Rust-only keys, the PowerShell twin is being retired
            v.as_object_mut().map(|o| o.remove("Call"));
            v.as_object_mut().map(|o| o.remove("Older"));
            if let Some(ts) = v.get_mut("Turns").and_then(Value::as_array_mut) {
                ts.retain(|t| t["Who"] != "NOTE");
            }
            for t in v
                .get_mut("Turns")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                if t["Who"] == "CALL" {
                    t.as_object_mut()
                        .unwrap()
                        .retain(|k, _| k != "Label" && k != "Id");
                }
            }
            v
        }
        Err(_) => json!({"error": true}),
    }
}

#[test]
fn overlay_card_matches_powershell() {
    let mut rep = Report::new("overlay-card");
    for case in load("overlay-card") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "secrets" => json!(secrets::hide_secrets(s(&case.input["text"]), fl)),
                "fn" => fn_case(&case, fl),
                "tail" => tail_case(&case, fl),
                "source" => source_case(&case, fl),
                "card" => card_case(&case, fl),
                k => panic!("no kind {k}"),
            };
            rep.check(&case, fl, &got);
        }
    }
    rep.finish();
}

// The cases below are the brief's own, from inline strings: the vector holds
// the same ground against PowerShell, these hold it with no vector file.

fn line(kind: &str, body: &str, min: i64) -> String {
    let at = (1_792_040_400_000_i64 - min * 60_000) / 1000;
    let t = DateTime::from_timestamp(at, 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S.000Z");
    format!(r#"{{"type":"{kind}",{body},"timestamp":"{t}"}}"#)
}

fn user(text: &str, min: i64) -> String {
    line(
        "user",
        &format!(
            r#""isSidechain":false,"message":{{"role":"user","content":[{{"type":"text","text":"{text}"}}]}},"origin":{{"kind":"human"}},"promptSource":"sdk""#
        ),
        min,
    )
}

fn call(id: &str, name: &str, input: &str, min: i64) -> String {
    line(
        "assistant",
        &format!(
            r#""isSidechain":false,"message":{{"role":"assistant","content":[{{"type":"tool_use","id":"toolu_{id}","name":"{name}","input":{input}}}]}}"#
        ),
        min,
    )
}

fn result(id: &str, min: i64, content: &str) -> String {
    line(
        "user",
        &format!(
            r#""isSidechain":false,"message":{{"role":"user","content":[{{"tool_use_id":"toolu_{id}","type":"tool_result","content":"{content}"}}]}}"#
        ),
        min,
    )
}

fn unit_tail(name: &str, lines: &[String], size: Option<usize>) -> CardTail {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("card-unit");
    fs::create_dir_all(&d).unwrap();
    let p = d.join(format!("{name}.jsonl"));
    fs::write(&p, lines.join("\n") + "\n").unwrap();
    let fl = Flavour::Core;
    read_card_tail(
        &p,
        size,
        fl,
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
    )
    .unwrap()
}

#[test]
fn busy_tail_keeps_its_steps_and_the_open_call() {
    let t = unit_tail(
        "x1",
        &[
            user("make the card", 9),
            call("r1", "Read", r#"{"file_path":"C:/p/a.ps1"}"#, 7),
            result("r1", 6, "ok"),
            call("b1", "Bash", r#"{"command":"git status"}"#, 1),
        ],
        None,
    );
    assert_eq!(t.prompt.as_deref(), Some("make the card"));
    assert_eq!(t.steps.len(), 2);
    assert_eq!(t.open.as_ref().unwrap().id, "toolu_b1");
    assert_eq!(t.open.as_ref().unwrap().name, "Bash");
}

#[test]
fn a_batch_with_all_results_has_no_open_call() {
    let t = unit_tail(
        "x3",
        &[
            user("two at once", 5),
            call("p1", "Read", r#"{"file_path":"a"}"#, 4),
            call("p2", "Read", r#"{"file_path":"b"}"#, 4),
            result("p1", 3, "ok"),
            result("p2", 3, "ok"),
        ],
        None,
    );
    assert!(t.open.is_none());
    assert_eq!(t.steps.len(), 2);
}

#[test]
fn far_prompt_is_the_last_prompt_line_of_a_small_window() {
    let t = unit_tail(
        "x16",
        &[
            user("a prompt long ago", 30),
            call("f1", "Read", r#"{"file_path":"big"}"#, 20),
            result("f1", 19, &"y".repeat(9000)),
            r#"{"type":"last-prompt","lastPrompt":"a prompt long ago","sessionId":"x"}"#
                .to_string(),
            line(
                "assistant",
                r#""isSidechain":false,"message":{"role":"assistant","content":[{"type":"text","text":"Read it all."}]}"#,
                2,
            ),
        ],
        Some(4096),
    );
    assert!(t.prompt.is_none());
    assert_eq!(t.last_prompt.as_deref(), Some("a prompt long ago"));
    assert_eq!(t.reply.as_deref(), Some("Read it all."));
}

#[test]
fn a_last_line_longer_than_the_window_grows_it() {
    let t = unit_tail(
        "x18",
        &[
            user("read the big one", 5),
            call("l1", "Read", r#"{"file_path":"big"}"#, 3),
            result("l1", 2, &"z".repeat(9000)),
        ],
        Some(4096),
    );
    assert_eq!(t.prompt.as_deref(), Some("read the big one"));
    assert!(t.open.is_none());
}

#[test]
fn a_busy_model_keeps_powershells_key_order() {
    let r = rig_for_unit();
    let m = card::answer_at(&r.0, &r.1, None, Some(1_792_040_400_000)).unwrap();
    let keys: Vec<&str> = m.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "Project", "Title", "Label", "Tone", "Tool", "What", "Call", "From", "At", "Steps",
            "Tasks", "Todos", "Turns", "Older"
        ]
    );
    assert_eq!(m["Label"], "NOW");
    assert_eq!(m["Tool"], "Bash");
    // the call at work: its words, and its label for the foot (Rust only)
    assert_eq!(m["What"], "git status");
    assert_eq!(m["Call"], "Show the state");
}

fn rig_for_unit() -> (Ask, CardEnv) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("card-unit");
    fs::create_dir_all(&d).unwrap();
    let p = d.join("model.jsonl");
    fs::write(
        &p,
        [
            user("go", 3),
            call(
                "b1",
                "Bash",
                r#"{"command":"git status","description":"Show the state"}"#,
                1,
            ),
        ]
        .join("\n")
            + "\n",
    )
    .unwrap();
    let row = json!({"key": "s:1", "kind": "session", "status": "busy", "project": "hc",
        "title": "T", "sessionId": "1", "cwd": "C:/p", "since": 0, "detail": null});
    let inp = SourceIn {
        text: Some((Some(p), None, None)),
        job: None,
    };
    (
        Ask {
            key: "s:1".into(),
            row: Some(row),
            inp,
            more: 0,
        },
        CardEnv {
            fl: Flavour::Core,
            zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
            claude_home: d.clone(),
            queue_dir: d,
        },
    )
}

#[test]
fn calls_are_every_turns_oldest_first_without_a_todo_list() {
    let t = unit_tail(
        "x50",
        &[
            user("first", 20),
            call("a1", "Read", r#"{"file_path":"a"}"#, 19),
            result("a1", 18, "ok"),
            call("t1", "TodoWrite", r#"{"todos":[]}"#, 17),
            result("t1", 16, "ok"),
            user("second", 10),
            call("b1", "Bash", r#"{"command":"ls"}"#, 9),
            result("b1", 8, "ok"),
            call("b2", "Grep", r#"{"pattern":"x"}"#, 1),
        ],
        None,
    );
    let ids: Vec<&str> = t.calls.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["toolu_a1", "toolu_b1", "toolu_b2"]);
    // the steps stay the newest turn's
    assert_eq!(t.steps.len(), 2);
    assert_eq!(t.open.as_ref().unwrap().id, "toolu_b2");
}

#[test]
fn calls_stop_at_the_newest_forty_and_ask_nothing_of_the_talk() {
    let mut lines = vec![user("many", 100)];
    for i in 1..=45 {
        lines.push(call(
            &format!("c{i}"),
            "Read",
            r#"{"file_path":"f"}"#,
            99 - i,
        ));
        lines.push(result(&format!("c{i}"), 98 - i, "ok"));
    }
    let t = unit_tail("x51", &lines, None);
    assert_eq!(t.calls.len(), 40);
    assert_eq!(t.calls[0].id, "toolu_c6");
    assert_eq!(t.calls[39].id, "toolu_c45");
    assert!(t.talk.is_empty());
}

/// The model of a chat whose transcript is `lines`, in the state `status`.
fn model_of(name: &str, lines: &[String], status: &str) -> Value {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("card-unit");
    fs::create_dir_all(&d).unwrap();
    let p = d.join(format!("{name}.jsonl"));
    fs::write(
        &p,
        lines.join(
            "
",
        ) + "
",
    )
    .unwrap();
    let row = json!({"key": "s:1", "kind": "session", "status": status, "project": "hc",
        "title": "T", "sessionId": "1", "cwd": "C:/p", "since": 0, "detail": null});
    let ask = Ask {
        key: "s:1".into(),
        row: Some(row),
        inp: SourceIn {
            text: Some((Some(p), None, None)),
            job: None,
        },
        more: 0,
    };
    let env = CardEnv {
        fl: Flavour::Core,
        zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
        claude_home: d.clone(),
        queue_dir: d,
    };
    card::answer_at(&ask, &env, None, Some(1_792_040_400_000)).unwrap()
}

fn who(m: &Value) -> Vec<String> {
    m["Turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| match t["Who"].as_str().unwrap() {
            "CALL" => format!("CALL {}", t["Tool"].as_str().unwrap()),
            w => w.to_string(),
        })
        .collect()
}

#[test]
fn the_stream_holds_calls_among_the_talk_by_time() {
    let lines = [
        user("first", 20),
        call("a1", "Read", r#"{"file_path":"a"}"#, 19),
        result("a1", 18, "ok"),
        line(
            "assistant",
            r#""isSidechain":false,"message":{"role":"assistant","content":[{"type":"text","text":"one"}]}"#,
            17,
        ),
        user("second", 10),
        call("b1", "Bash", r#"{"command":"ls"}"#, 9),
        result("b1", 8, "ok"),
        line(
            "assistant",
            r#""isSidechain":false,"message":{"role":"assistant","content":[{"type":"text","text":"two"}]}"#,
            7,
        ),
    ];
    let m = model_of("m1", &lines, "idle");
    assert_eq!(
        who(&m),
        ["YOU", "CALL Read", "CLAUDE", "YOU", "CALL Bash", "CLAUDE"]
    );
    assert_eq!(m["Turns"][4]["What"], "ls");
    assert_eq!(
        m["Steps"].as_array().unwrap().len(),
        1,
        "Steps keep their key and the newest turn's calls"
    );
}

#[test]
fn the_call_at_the_foot_is_not_in_the_stream_unless_it_is_not_shown() {
    let lines = [
        user("go", 5),
        call("a1", "Read", r#"{"file_path":"a"}"#, 4),
        result("a1", 3, "ok"),
        call("b1", "Bash", r#"{"command":"ls"}"#, 1),
    ];
    let busy = model_of("m2", &lines, "busy");
    assert_eq!(busy["Tool"], "Bash");
    assert_eq!(who(&busy), ["YOU", "CALL Read"]);
    // a state that shows no call: it is the stream's newest
    let idle = model_of("m3", &lines, "idle");
    assert_eq!(who(&idle), ["YOU", "CALL Read", "CALL Bash"]);
}

#[test]
fn a_call_says_its_label_and_its_id_in_the_stream() {
    let lines = [
        user("go", 9),
        call(
            "d1",
            "Bash",
            r#"{"command":"git status","description":"Show the state"}"#,
            8,
        ),
        result("d1", 7, "ok"),
        call("d2", "Read", r#"{"file_path":"C:\p\src\card.rs"}"#, 6),
        result("d2", 5, "ok"),
        call("d3", "Bash", r#"{"command":"ls -la"}"#, 4),
        result("d3", 3, "ok"),
        call(
            "d4",
            "Bash",
            r#"{"command":"x","description":"curl -H 'x-token: abc'"}"#,
            2,
        ),
        result("d4", 1, "ok"),
    ];
    // a command past the input's 6000-unit cut, its description after it
    let long = format!(
        r#"{{"command":"echo {}","description":"Write the long one"}}"#,
        "y".repeat(7000)
    );
    let mut lines = lines.to_vec();
    lines.push(call("d5", "Bash", &long, 1));
    lines.push(result("d5", 0, "ok"));
    let m = model_of("m4", &lines, "idle");
    let t = m["Turns"].as_array().unwrap();
    let call_of = |i: usize| {
        (
            t[i]["Label"].as_str().unwrap(),
            t[i]["Id"].as_str().unwrap(),
        )
    };
    assert_eq!(call_of(1), ("Show the state", "toolu_d1"));
    // the file tool's name; What keeps its words
    assert_eq!(call_of(2), ("card.rs", "toolu_d2"));
    assert_eq!(t[2]["What"], "src/card.rs");
    // no description: what it works on
    assert_eq!(call_of(3), ("ls -la", "toolu_d3"));
    assert_eq!(call_of(4).0, "curl -H 'x-token: ***");
    assert_eq!(call_of(5), ("Write the long one", "toolu_d5"));
}

/// An assistant text line; `text` is JSON as it sits between the quotes.
fn said(text: &str, min: i64) -> String {
    line(
        "assistant",
        &format!(
            r#""isSidechain":false,"message":{{"role":"assistant","content":[{{"type":"text","text":"{text}"}}]}}"#
        ),
        min,
    )
}

#[test]
fn a_long_reply_is_shown_whole_with_its_paragraphs() {
    let head = "A long reply. ".repeat(30);
    let tail = "more ".repeat(80);
    let raw =
        format!("{head}\\n\\n## Steps\\n\\nrun it:\\n\\n```bash\\none\\ntwo\\n```\\n\\n{tail}");
    let want = format!(
        "{}\n\nSteps\n\nrun it:\n\n[code, 2 lines]\n\n{}",
        head.trim(),
        tail.trim()
    );
    // the newest reply and an older turn's: neither is cut at 280
    let lines = [
        user("first", 20),
        said(&raw, 19),
        user("second", 10),
        said(&raw, 9),
    ];
    let m = model_of("whole1", &lines, "idle");
    let t = m["Turns"].as_array().unwrap();
    assert_eq!(who(&m), ["YOU", "CLAUDE", "YOU", "CLAUDE"]);
    assert_eq!(t[1]["Text"], want.as_str());
    assert_eq!(t[3]["Text"], want.as_str());
    assert!(want.chars().count() > 280 && !want.contains('\u{2026}'));
}

#[test]
fn a_long_prompt_is_not_cut() {
    let prompt = "long prompt ".repeat(60);
    let lines = [
        user(&prompt, 20),
        said("one", 19),
        user(&prompt, 10),
        said("two", 9),
    ];
    let m = model_of("whole2", &lines, "idle");
    let t = m["Turns"].as_array().unwrap();
    assert_eq!(t[0]["Text"], prompt.trim());
    assert_eq!(t[2]["Text"], prompt.trim());
    assert!(prompt.trim().len() > 280);
}

// Older talk, on demand, and the note at each compaction
// (native/SPEC.md, `card`).

fn nine() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn stamp(min: i64) -> String {
    let at = (1_792_040_400_000_i64 - min * 60_000) / 1000;
    DateTime::from_timestamp(at, 0)
        .unwrap()
        .format("%Y-%m-%dT%H:%M:%S.000Z")
        .to_string()
}

/// Claude Code's compaction boundary: it names no kind first, and its time
/// comes late in the line. `content` is the JSON the field holds, None for
/// no field; `min` None for no timestamp.
fn boundary(content: Option<&str>, min: Option<i64>) -> String {
    let content = content.map_or(String::new(), |c| format!(r#""content":{c},"#));
    let at = min.map_or(String::new(), |m| format!(r#","timestamp":"{}""#, stamp(m)));
    format!(
        r#"{{"parentUuid":null,"isSidechain":false,"type":"system","subtype":"compact_boundary",{content}"isMeta":false,"compactMetadata":{{"trigger":"auto","preTokens":170000}}{at}}}"#
    )
}

/// A compaction's summary: Claude Code's own, no turn.
fn summary(min: i64) -> String {
    line(
        "user",
        r#""isSidechain":false,"isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation."}"#,
        min,
    )
}

fn unit_path(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("card-unit");
    fs::create_dir_all(&d).unwrap();
    d.join(format!("{name}.jsonl"))
}

fn write_lines(name: &str, lines: &[String], eol: &str) -> PathBuf {
    let p = unit_path(name);
    fs::write(&p, lines.join(eol) + eol).unwrap();
    p
}

/// Where line `i` of `lines` starts in a file written with `eol` between.
fn start_of(lines: &[String], eol: &str, i: usize) -> u64 {
    lines[..i]
        .iter()
        .map(|l| (l.len() + eol.len()) as u64)
        .sum()
}

/// Turns `r`, a prompt and its reply each, `p<i>` and `a<i>`, a minute
/// apart, the last one ending now.
fn turns_in(r: std::ops::RangeInclusive<i64>) -> Vec<String> {
    let hi = *r.end();
    r.flat_map(|i| {
        [
            user(&format!("p{i}"), (hi - i) * 2 + 1),
            said(&format!("a{i}"), (hi - i) * 2),
        ]
    })
    .collect()
}

fn turns(n: i64) -> Vec<String> {
    turns_in(1..=n)
}

fn texts(talk: &[chatq_overlay_collect::card::tail::Said]) -> Vec<String> {
    talk.iter().map(|u| u.text.clone()).collect()
}

fn names(range: std::ops::RangeInclusive<i64>) -> Vec<String> {
    range
        .flat_map(|i| [format!("p{i}"), format!("a{i}")])
        .collect()
}

#[test]
fn a_compaction_is_a_note_and_leaves_the_talk_as_it_was() {
    let plain_chat = [
        user("p1", 30),
        said("a1", 29),
        user("p2", 26),
        said("a2", 25),
    ];
    let compacted = [
        user("p1", 30),
        said("a1", 29),
        boundary(Some(r#""Conversation compacted""#), Some(28)),
        summary(27),
        user("p2", 26),
        said("a2", 25),
    ];
    let a = unit_tail("c1-plain", &plain_chat, None);
    let b = unit_tail("c1-note", &compacted, None);
    assert_eq!(b.talk, a.talk, "the boundary and its summary say nothing");
    assert_eq!(b.prompt, a.prompt);
    assert_eq!(b.reply, a.reply);
    assert_eq!(b.compacts.len(), 1);
    assert_eq!(b.compacts[0].text, "Conversation compacted");
    assert_eq!(b.compacts[0].at, Some(1_792_040_400_000 - 28 * 60_000));
    assert!(a.compacts.is_empty());
    let m = model_of("c1-model", &compacted, "idle");
    assert_eq!(who(&m), ["YOU", "CLAUDE", "NOTE", "YOU", "CLAUDE"]);
    let note = &m["Turns"][2];
    assert_eq!(note["Text"], "Conversation compacted");
    assert!(!note["At"].as_str().unwrap().is_empty());
    // a boundary with no content string says nothing; none with no time
    let odd = [
        boundary(None, Some(30)),
        boundary(Some("5"), Some(30)),
        boundary(Some(r#""Conversation compacted""#), None),
        user("p1", 20),
        said("a1", 19),
    ];
    let t = unit_tail("c1-odd", &odd, None);
    assert_eq!(t.compacts.len(), 1);
    assert_eq!(t.compacts[0].at, None);
    let m = model_of("c1-odd-model", &odd, "idle");
    assert_eq!(who(&m), ["NOTE", "YOU", "CLAUDE"]);
    assert_eq!(m["Turns"][0]["At"], "");
}

#[test]
fn the_tails_edge_is_the_start_of_the_oldest_line_it_read() {
    let lines = turns(12);
    for eol in ["\n", "\r\n"] {
        let p = write_lines("edge1", &lines, eol);
        let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
        assert_eq!(t.talk.len(), 8);
        // read back to the 8th talk entry: turn 8's prompt
        assert_eq!(t.talk[0].text, "p8");
        assert_eq!(
            t.edge.at,
            start_of(&lines, eol, 14),
            "p8's own line start, whatever the eol is ({eol:?})"
        );
        assert!(!t.edge.said);
    }
    // a chat that is all read: its start
    let short = turns(2);
    let p = write_lines("edge2", &short, "\n");
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert_eq!(t.edge.at, 0);
    // a window that does not reach the start: the first whole line's
    let lines = turns(400);
    let p = write_lines("edge3", &lines, "\n");
    let t = read_card_tail(&p, Some(4096), Flavour::Core, nine()).unwrap();
    assert!(t.edge.at > 0);
    let all = fs::read(&p).unwrap();
    assert_eq!(all[t.edge.at as usize - 1], b'\n', "at a line start");
    // appended to, an edge still names its line: the page before it is the
    // same, and the file's growth shifts nothing
    let lines = turns(30);
    let p = write_lines("edge4", &lines, "\n");
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    let before = read_older(&p, t.edge, Flavour::Core, nine()).unwrap();
    let mut grown = fs::read(&p).unwrap();
    grown.extend_from_slice((user("late", 0) + "\n" + &said("later", 0) + "\n").as_bytes());
    fs::write(&p, grown).unwrap();
    assert_eq!(
        read_older(&p, t.edge, Flavour::Core, nine()).unwrap(),
        before
    );
}

#[test]
fn older_pages_go_back_ten_at_a_time_to_the_transcripts_start() {
    let lines = turns(30);
    let p = write_lines("pages1", &lines, "\n");
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert_eq!(texts(&t.talk), names(26..=29));
    let mut edge = t.edge;
    let mut got: Vec<Vec<String>> = Vec::new();
    while edge.at > 0 {
        let page = read_older(&p, edge, Flavour::Core, nine()).unwrap();
        assert!(page.edge.at < edge.at, "the edge always moves back");
        got.push(texts(&page.talk));
        edge = page.edge;
    }
    assert_eq!(
        got,
        [
            names(21..=25),
            names(16..=20),
            names(11..=15),
            names(6..=10),
            names(1..=5)
        ]
    );
    // the pages and the tail are the whole list, none twice
    let mut all: Vec<String> = got.into_iter().rev().flatten().collect();
    all.extend(texts(&t.talk));
    let want: Vec<String> = names(1..=29);
    assert_eq!(all, want);
    // chained as one
    let page = older_pages(t.edge, 99, |e| read_older(&p, e, Flavour::Core, nine())).unwrap();
    assert_eq!(texts(&page.talk), names(1..=25));
    assert_eq!(page.edge.at, 0);
    let two = older_pages(t.edge, 2, |e| read_older(&p, e, Flavour::Core, nine())).unwrap();
    assert_eq!(texts(&two.talk), names(16..=25));
    assert!(two.edge.at > 0);
}

#[test]
fn a_page_seam_inside_a_turn_keeps_its_words_on_the_way_out() {
    // every turn says something on the way, then its reply; every fourth
    // turn has no reply at all: the pages end in every place of a turn
    let mut lines = Vec::new();
    let mut want = Vec::new();
    for i in 1..=31i64 {
        let m = (31 - i) * 10 + 9;
        lines.push(user(&format!("p{i}"), m));
        want.push(format!("p{i}"));
        if i % 4 != 0 {
            lines.push(said(&format!("mid{i}"), m - 1));
            lines.push(call(
                &format!("k{i}"),
                "Read",
                r#"{"file_path":"a"}"#,
                m - 2,
            ));
            lines.push(result(&format!("k{i}"), m - 3, "ok"));
            lines.push(said(&format!("a{i}"), m - 4));
            want.push(format!("a{i}"));
        } else {
            lines.push(call(
                &format!("k{i}"),
                "Read",
                r#"{"file_path":"a"}"#,
                m - 2,
            ));
            lines.push(result(&format!("k{i}"), m - 3, "ok"));
        }
    }
    let p = write_lines("seam1", &lines, "\n");
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    let mut edge = t.edge;
    let mut said_edges = 0;
    let mut all = texts(&t.talk);
    while edge.at > 0 {
        said_edges += usize::from(edge.said);
        let page = read_older(&p, edge, Flavour::Core, nine()).unwrap();
        assert!(page.talk.len() <= 10);
        let mut next = texts(&page.talk);
        next.append(&mut all);
        all = next;
        edge = page.edge;
    }
    assert!(said_edges > 0, "a page did end after a reply, in its turn");
    // the newest turn's prompt and reply are the card's own
    let n = want.len();
    assert_eq!(all, want[..n - 2], "no word said on the way, none twice");
    // a seam by hand: the same turn's earlier words are not a reply
    let turn = [
        user("p1", 9),
        said("mid", 8),
        said("final", 7),
        user("p2", 5),
        said("a2", 4),
    ];
    let p = write_lines("seam2", &turn, "\n");
    let at = start_of(&turn, "\n", 2);
    let taken = read_older(
        &p,
        Edge {
            at,
            said: true,
            turn: false,
        },
        Flavour::Core,
        nine(),
    )
    .unwrap();
    assert_eq!(texts(&taken.talk), ["p1"]);
    let open = read_older(
        &p,
        Edge {
            at,
            said: false,
            turn: false,
        },
        Flavour::Core,
        nine(),
    )
    .unwrap();
    assert_eq!(texts(&open.talk), ["p1", "mid"]);
}

/// A transcript's blob line of about `n` bytes: Claude Code replays a request
/// in one, and a reader skips it.
fn blob(n: usize) -> String {
    format!(
        r#"{{"type":"api-request-blob","sessionId":"x","message":{{"role":"user","content":[{{"type":"text","text":"{}"}}]}}}}"#,
        "x".repeat(n)
    )
}

#[test]
fn an_older_page_reads_past_the_tails_4_mb() {
    let mut lines = turns_in(1..=20);
    for _ in 0..60 {
        lines.push(blob(100_000));
    }
    let tail_from = lines.len();
    lines.extend(turns_in(21..=26));
    let p = write_lines("far1", &lines, "\n");
    assert!(fs::metadata(&p).unwrap().len() > 6_000_000);
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert_eq!(texts(&t.talk), names(22..=25));
    assert_eq!(t.edge.at, start_of(&lines, "\n", tail_from + 2));
    // turn 21 is before the edge, then 6 MB of blob lines, then the old turns
    let page = read_older(&p, t.edge, Flavour::Core, nine()).unwrap();
    assert_eq!(texts(&page.talk), names(17..=21));
    assert_eq!(page.edge.at, start_of(&lines, "\n", 32));
}

#[test]
fn a_line_past_the_cap_is_skipped_and_the_edge_still_moves_back() {
    let mut lines = turns(2);
    let huge = lines.len();
    lines.push(blob(17 * 1024 * 1024));
    lines.extend(turns(2));
    let p = write_lines("cap1", &lines, "\n");
    let after = start_of(&lines, "\n", huge + 1);
    let page = read_older(
        &p,
        Edge {
            at: after,
            ..Edge::default()
        },
        Flavour::Core,
        nine(),
    )
    .unwrap();
    assert!(page.talk.is_empty());
    assert_eq!(
        page.compacts,
        [too_long_note()],
        "a note, as a compaction's"
    );
    assert_eq!(
        page.edge.at,
        start_of(&lines, "\n", huge),
        "before the line"
    );
    // the next page goes on from there: the talk before the long line
    let next = read_older(&p, page.edge, Flavour::Core, nine()).unwrap();
    assert_eq!(texts(&next.talk), names(1..=2));
    assert!(next.compacts.is_empty(), "the page after has no note");
    assert_eq!(next.edge.at, 0);
    // a long line at the file's start: its edge is the start
    let lone_lines = [blob(17 * 1024 * 1024), user("p", 1)];
    let lone = write_lines("cap2", &lone_lines, "\n");
    let page = read_older(
        &lone,
        Edge {
            at: start_of(&lone_lines, "\n", 1),
            ..Edge::default()
        },
        Flavour::Core,
        nine(),
    )
    .unwrap();
    assert_eq!(page.compacts, [too_long_note()]);
    assert_eq!(page.edge.at, 0);
}

/// What a page that left a line out says: no time, so no ` · `.
fn too_long_note() -> chatq_overlay_collect::card::tail::Compact {
    chatq_overlay_collect::card::tail::Compact {
        at: None,
        text: "a line too long to read was left out".into(),
    }
}

/// The page that left a line out is a NOTE turn in the model, at its place:
/// after the talk older than the line the next page reads, before the talk
/// newer than it (the pages already asked for).
#[test]
fn a_line_left_out_is_a_note_turn_in_the_card() {
    // one run of talk, the long line between turns 2 and 3
    let mut lines = turns_in(1..=14);
    lines.insert(4, blob(17 * 1024 * 1024));
    let p = write_lines("cap3", &lines, "\n");
    // the tail is turns 10..14, one page 5..9, the next 3..4 and the line
    // is not yet reached: no note
    let m = model_more(&p, 2);
    assert_eq!(who(&m).iter().filter(|w| *w == "NOTE").count(), 0);
    // the third page meets it: the note stands before the newer talk
    let m = model_more(&p, 3);
    let w = who(&m);
    assert_eq!(w[0], "NOTE", "first, nothing older is read yet");
    assert_eq!(w.iter().filter(|w| *w == "NOTE").count(), 1);
    assert_eq!(
        m["Turns"][0]["Text"],
        "a line too long to read was left out"
    );
    assert_eq!(m["Turns"][0]["At"], "", "no time, no stamp");
    assert_eq!(m["Turns"][1]["Text"], "p3");
    assert_eq!(m["Older"], json!({"Asked": 3, "Start": false}));
    // and the page after it goes on to the talk before the line, which
    // stands above the note, the newer talk below it
    let m = model_more(&p, 4);
    let t = |i: usize| m["Turns"][i]["Text"].as_str().unwrap().to_string();
    assert_eq!(
        (0..6).map(t).collect::<Vec<_>>(),
        [
            "p1",
            "a1",
            "p2",
            "a2",
            "a line too long to read was left out",
            "p3"
        ]
    );
    assert_eq!(m["Turns"][4]["At"], "", "no time, no stamp");
    assert_eq!(m["Older"], json!({"Asked": 4, "Start": true}));
}

#[test]
fn an_invalid_byte_does_not_shift_the_edge() {
    // bytes that decode longer than they are (U+FFFD is three), in lines
    // the read window holds and the scan does not reach
    let lines = turns(12);
    let mut bytes = Vec::new();
    let mut starts = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        starts.push(bytes.len() as u64);
        let mut b = l.clone().into_bytes();
        if i < 4 {
            // inside the text of an early line
            let k = b.windows(8).position(|w| w == b"\"text\":\"").unwrap() + 8;
            b.splice(k..k, [0xFF, 0xFE, 0xE2, 0x82]);
        }
        bytes.extend(b);
        bytes.push(b'\n');
    }
    let p = unit_path("bad1");
    fs::write(&p, &bytes).unwrap();
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert_eq!(t.talk[0].text, "p8");
    assert_eq!(t.edge.at, starts[14], "raw bytes, not decoded lengths");
    // the page before it reads on from there, and stops short of the bad lines
    let page = read_older(&p, t.edge, Flavour::Core, nine()).unwrap();
    assert_eq!(texts(&page.talk), names(3..=7));
    assert_eq!(page.edge.at, starts[4]);
    // a BOM at the file's start moves nothing either
    let mut with_bom = vec![0xEF, 0xBB, 0xBF];
    with_bom.extend(&bytes);
    fs::write(&p, &with_bom).unwrap();
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert_eq!(t.edge.at, starts[14] + 3);
}

#[test]
fn the_model_puts_each_compaction_in_the_stream_by_time() {
    let lines = [
        user("p1", 40),
        call("c1", "Read", r#"{"file_path":"a"}"#, 39),
        result("c1", 38, "ok"),
        boundary(Some(r#""Conversation compacted""#), Some(37)),
        summary(36),
        call("c2", "Grep", r#"{"pattern":"x"}"#, 35),
        result("c2", 34, "ok"),
        said("a1", 33),
        boundary(Some(r#""Compacted by hand""#), Some(32)),
        user("p2", 30),
        said("a2", 29),
    ];
    let m = model_of("note1", &lines, "idle");
    assert_eq!(
        who(&m),
        [
            "YOU",
            "CALL Read",
            "NOTE",
            "CALL Grep",
            "CLAUDE",
            "NOTE",
            "YOU",
            "CLAUDE"
        ]
    );
    let t = m["Turns"].as_array().unwrap();
    assert_eq!(t[2]["Text"], "Conversation compacted");
    assert_eq!(t[5]["Text"], "Compacted by hand", "the line's own words");
    // the same chat with no boundary has the same stream but for the notes
    let bare: Vec<String> = lines
        .iter()
        .filter(|l| !l.contains("compact_boundary"))
        .cloned()
        .collect();
    let m2 = model_of("note2", &bare, "idle");
    let calls = |m: &Value| -> Vec<Value> {
        m["Turns"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["Who"] != "NOTE")
            .cloned()
            .collect()
    };
    assert_eq!(calls(&m), calls(&m2));
    // one with no time of its own comes first
    let first = [
        user("p1", 20),
        said("a1", 19),
        boundary(Some(r#""Conversation compacted""#), None),
    ];
    let m3 = model_of("note3", &first, "idle");
    assert_eq!(who(&m3), ["NOTE", "YOU", "CLAUDE"]);
}

/// The model of the transcript at `p` with `more` pages of earlier talk.
fn ask_more(p: &Path, more: usize) -> (Ask, CardEnv) {
    let row = json!({"key": "s:1", "kind": "session", "status": "idle", "project": "hc",
        "title": "T", "sessionId": "1", "cwd": "C:/p", "since": 0, "detail": null});
    let ask = Ask {
        key: "s:1".into(),
        row: Some(row),
        inp: SourceIn {
            text: Some((Some(p.to_path_buf()), None, None)),
            job: None,
        },
        more,
    };
    let d = p.parent().unwrap().to_path_buf();
    let env = CardEnv {
        fl: Flavour::Core,
        zone: nine(),
        claude_home: d.clone(),
        queue_dir: d,
    };
    (ask, env)
}

fn model_more(p: &Path, more: usize) -> Value {
    let (ask, env) = ask_more(p, more);
    card::answer_at(&ask, &env, None, Some(1_792_040_400_000)).unwrap()
}

/// A page that cannot be read does not freeze the card: the answer is the
/// tail alone, with `Asked` 0 so the panel sees its ask unmet. The tail is
/// kept by the cache while the file is overwritten, same length and stamp,
/// with bytes that have no line starts: the page fails, the tail stands.
#[test]
fn an_older_page_that_fails_leaves_the_tail_and_asks_zero() {
    let p = write_lines("fail1", &turns(30), "\n");
    let row = json!({"key": "s:1", "kind": "session", "status": "idle", "project": "hc",
        "title": "T", "sessionId": "1", "cwd": "C:/p", "since": 0, "detail": null});
    let d = p.parent().unwrap().to_path_buf();
    let env = CardEnv {
        fl: Flavour::Core,
        zone: nine(),
        claude_home: d.clone(),
        queue_dir: d,
    };
    let ask = |more| Ask {
        key: "s:1".into(),
        row: Some(row.clone()),
        inp: SourceIn {
            text: Some((Some(p.clone()), None, None)),
            job: None,
        },
        more,
    };
    let cache = chatq_overlay_collect::card::tail::TailCache::default();
    let _ = card::answer_cached(&ask(0), &env, &cache).unwrap();
    let written = fs::metadata(&p).unwrap().modified().unwrap();
    let length = fs::metadata(&p).unwrap().len() as usize;
    fs::write(&p, vec![b'x'; length]).unwrap();
    fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(written)
        .unwrap();
    let m = card::answer_cached(&ask(2), &env, &cache).unwrap();
    // `Failed` tells the panel it was this ask's read, so it drops to depth 0
    assert_eq!(
        m["Older"],
        json!({"Asked": 0, "Start": false, "Failed": true})
    );
    // an ask that read nothing is not failed
    assert_eq!(
        card::answer_cached(&ask(0), &env, &cache).unwrap()["Older"],
        json!({"Asked": 0, "Start": false})
    );
    let said: Vec<&str> = m["Turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["Text"].as_str().unwrap())
        .collect();
    assert_eq!(said, names(26..=30));
}

/// A last line with no line feed that is longer than the tail's 4 MB: the
/// edge is its start, not 0, which would say the chat starts there.
#[test]
fn a_last_line_longer_than_the_window_has_the_edge_at_its_start() {
    let mut lines = turns(3);
    let huge = lines.len();
    lines.push("x".repeat(4_600_000));
    let p = unit_path("longlast");
    fs::write(&p, lines.join("\n")).unwrap();
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert!(t.talk.is_empty());
    assert_eq!(t.edge.at, start_of(&lines, "\n", huge));
    let page = read_older(&p, t.edge, Flavour::Core, nine()).unwrap();
    // the newest turn's own words are the card's, as in a tail that has them
    assert_eq!(texts(&page.talk), names(1..=2));
    assert_eq!(page.prompt.as_deref(), Some("p3"));
    assert_eq!(page.reply.as_deref(), Some("a3"));
    assert_eq!(page.edge.at, 0);
}

/// A turn longer than the tail's 4 MB: the prompt is the one the pass found,
/// until an older page has it. Then it is there once, in its place, with what
/// was answered in the turn after it - seen as two bubbles of the same words
/// on 2026-12-24.
#[test]
fn a_prompt_past_the_tails_window_is_there_once_with_its_page() {
    let big = "x".repeat(2_300_000);
    let old = [
        user("p1", 30),
        said("a1", 29),
        user("p2", 28),
        said("a2", 27),
    ];
    let turn = |last: Option<String>| -> Vec<String> {
        let mut l = old.to_vec();
        l.extend([
            user("long", 20),
            said("on the way", 19),
            call("q", "AskUserQuestion", ASKED, 18),
            answer("q", 17, ASKED_QS, r#"{"Which card?":"A"}"#),
            call("k1", "Read", r#"{"file_path":"a"}"#, 16),
            result("k1", 15, &big),
            call("k2", "Read", r#"{"file_path":"a"}"#, 14),
            result("k2", 13, &big),
        ]);
        l.extend(last);
        l
    };
    let texts_of = |p: &Path, more: usize| -> Vec<String> {
        let mut ask = ask_more(p, more);
        ask.0.inp.text = Some((
            Some(p.to_path_buf()),
            Some("long".into()),
            Some(1_792_040_400_000 - 20 * 60_000),
        ));
        let m = card::answer_at(&ask.0, &ask.1, None, Some(1_792_040_400_000)).unwrap();
        m["Turns"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["Who"] != "CALL")
            .map(|t| t["Text"].as_str().unwrap().to_string())
            .collect()
    };
    let p = write_lines("longturn1", &turn(Some(said("final", 1))), "\n");
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert!(t.prompt.is_none() && t.edge.turn && t.edge.said);
    assert_eq!(texts_of(&p, 0), ["long", "final"]);
    for more in [1, 2, 9] {
        assert_eq!(
            texts_of(&p, more),
            ["p1", "a1", "p2", "a2", "long", "A", "final"],
            "{more}"
        );
    }
    // nothing said yet in what the tail holds: the page has the reply too
    let p = write_lines("longturn2", &turn(None), "\n");
    let t = read_card_tail(&p, None, Flavour::Core, nine()).unwrap();
    assert!(t.reply.is_none() && t.edge.turn && !t.edge.said);
    assert_eq!(texts_of(&p, 0), ["long"]);
    assert_eq!(
        texts_of(&p, 1),
        ["p1", "a1", "p2", "a2", "long", "on the way", "A"]
    );
}

#[test]
fn an_ask_for_more_puts_older_pages_before_the_talk_and_says_where_it_ends() {
    let p = write_lines("more1", &turns(30), "\n");
    let texts_of = |m: &Value| -> Vec<String> {
        m["Turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["Text"].as_str().unwrap().to_string())
            .collect()
    };
    let m0 = model_more(&p, 0);
    assert_eq!(texts_of(&m0), names(26..=30));
    assert_eq!(m0["Older"], json!({"Asked": 0, "Start": false}));
    let m1 = model_more(&p, 1);
    assert_eq!(texts_of(&m1), names(21..=30)[..].to_vec());
    assert_eq!(m1["Older"], json!({"Asked": 1, "Start": false}));
    let m2 = model_more(&p, 2);
    assert_eq!(texts_of(&m2), names(16..=30));
    assert_eq!(m2["Older"], json!({"Asked": 2, "Start": false}));
    let m5 = model_more(&p, 5);
    assert_eq!(texts_of(&m5), names(1..=30));
    assert_eq!(m5["Older"], json!({"Asked": 5, "Start": true}));
    let m99 = model_more(&p, 99);
    assert_eq!(texts_of(&m99), names(1..=30));
    assert_eq!(m99["Older"], json!({"Asked": 99, "Start": true}));
    // Older is the last key
    assert_eq!(
        m99.as_object().unwrap().keys().next_back().unwrap(),
        "Older"
    );
    // a chat all in the tail: the start, with no ask
    let short = write_lines("more2", &turns(2), "\n");
    assert_eq!(
        model_more(&short, 0)["Older"],
        json!({"Asked": 0, "Start": true})
    );
    assert_eq!(
        model_more(&short, 3)["Older"],
        json!({"Asked": 3, "Start": true})
    );
    // no transcript: no Older, and no page asked for
    let row = json!({"key": "s:9", "kind": "session", "status": "idle", "project": "hc",
        "title": "T", "sessionId": "9", "cwd": "C:/p", "since": 0, "detail": null});
    let d = unit_path("more3").parent().unwrap().join("empty-home");
    fs::create_dir_all(&d).unwrap();
    let env = CardEnv {
        fl: Flavour::Core,
        zone: nine(),
        claude_home: d.clone(),
        queue_dir: d,
    };
    let none = Ask {
        key: "s:9".into(),
        row: Some(row),
        inp: SourceIn::default(),
        more: 2,
    };
    let m = card::answer_at(&none, &env, None, Some(1_792_040_400_000)).unwrap();
    assert!(m.get("Older").is_none());
}

// What the user answered to AskUserQuestion: their words, in the talk

const ASKED: &str = r#"{"questions":[{"question":"Which card?","header":"Card","multiSelect":false,"options":[{"label":"A","description":"x"}]}]}"#;

/// An AskUserQuestion's result line: `questions` and `answers` are JSON.
fn answer(id: &str, min: i64, questions: &str, answers: &str) -> String {
    line(
        "user",
        &format!(
            r#""isSidechain":false,"message":{{"role":"user","content":[{{"tool_use_id":"toolu_{id}","type":"tool_result","content":"Your questions have been answered: x"}}]}},"toolUseResult":{{"questions":{questions},"answers":{answers}}}"#
        ),
        min,
    )
}

fn pick(answers: &str) -> Vec<String> {
    vec![
        user("pick one", 9),
        call("q1", "AskUserQuestion", ASKED, 8),
        answer("q1", 7, ASKED_QS, answers),
        said("Building it.", 6),
    ]
}

const ASKED_QS: &str = r#"[{"question":"Which card?","header":"Card","multiSelect":false,"options":[{"label":"A","description":"x"}]}]"#;

#[test]
fn an_answer_in_the_newest_turn_stands_among_its_items_by_time() {
    let lines = pick(r#"{"Which card?":"A"}"#);
    let t = unit_tail("ans1", &lines, None);
    assert!(t.talk.is_empty());
    assert_eq!(t.answers.len(), 1);
    assert_eq!((t.answers[0].who, t.answers[0].text.as_str()), ("YOU", "A"));
    assert!(t.answers[0].at.is_some());
    // the call is answered, so none is open
    assert!(t.open.is_none());
    let m = model_of("ans1m", &lines, "idle");
    assert_eq!(who(&m), ["YOU", "CALL AskUserQuestion", "YOU", "CLAUDE"]);
    assert_eq!(m["Turns"][2]["Text"], "A");
    assert_eq!(m["Turns"][0]["Text"], "pick one");
    // after the reply it followed, when it came after
    let after = [
        user("pick one", 9),
        said("Which one do you want?", 8),
        call("q1", "AskUserQuestion", ASKED, 7),
        answer("q1", 6, ASKED_QS, r#"{"Which card?":"B"}"#),
    ];
    let m = model_of("ans1n", &after, "idle");
    assert_eq!(who(&m), ["YOU", "CLAUDE", "CALL AskUserQuestion", "YOU"]);
    assert_eq!(m["Turns"][3]["Text"], "B");
}

#[test]
fn answers_are_one_a_line_in_the_questions_order_with_no_question_or_note() {
    let two = r#"[{"question":"First?","header":"One","multiSelect":false,"options":[]},{"question":"Second?","header":"Two","multiSelect":true,"options":[]}]"#;
    // the map in the other order, a multiSelect's labels joined, words typed
    // under Other with line breaks, a stray the questions do not name, and a
    // note that is left out
    let a = r#"{"zzz":"stray","Second?":"x, y","First?":"go on,\n\n  but wait"}"#;
    let mut lines = pick("{}");
    lines[2] = answer("q1", 7, two, a).replace(
        r#"{"questions""#,
        r#"{"annotations":{"First?":{"notes":"a note"}},"questions""#,
    );
    let t = unit_tail("ans2", &lines, None);
    assert_eq!(t.answers.len(), 1);
    assert_eq!(t.answers[0].text, "go on, but wait\nx, y\nstray");
}

#[test]
fn a_declined_empty_or_quoted_answer_shows_nothing() {
    let declined = line(
        "user",
        r#""isSidechain":false,"message":{"role":"user","content":[{"type":"tool_result","content":"The user doesn't want to proceed with this tool use.","is_error":true,"tool_use_id":"toolu_q1"}]},"toolUseResult":"User rejected tool use""#,
        7,
    );
    let mut lines = pick("{}");
    lines[2] = declined;
    let t = unit_tail("ans3", &lines, None);
    assert!(t.answers.is_empty() && t.talk.is_empty());
    assert!(t.open.is_none(), "the result is still seen");
    for a in [
        "{}",
        r#"["A"]"#,
        r#"{"Which card?":"  "}"#,
        r#"{"Which card?":null}"#,
    ] {
        let t = unit_tail("ans3b", &pick(a), None);
        assert!(t.answers.is_empty(), "{a}");
    }
    // the word quoted in another result's text, escaped
    let quoted = [
        user("show it", 9),
        call("r9", "Read", r#"{"file_path":"a.json"}"#, 8),
        result("r9", 7, r#"{\"answers\":{\"a\":\"b\"}}"#),
        said("Shown.", 6),
    ];
    assert!(unit_tail("ans3c", &quoted, None).answers.is_empty());
    // a side chat's
    let mut side = pick(r#"{"Which card?":"A"}"#);
    side[2] = side[2].replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
    assert!(unit_tail("ans3d", &side, None).answers.is_empty());
}

#[test]
fn an_answer_of_an_earlier_turn_is_in_the_talk() {
    let lines = [
        user("first ask", 20),
        call("q1", "AskUserQuestion", ASKED, 19),
        answer("q1", 18, ASKED_QS, r#"{"Which card?":"B"}"#),
        said("Did B.", 17),
        user("second ask", 10),
        said("Done.", 9),
    ];
    let t = unit_tail("ans4", &lines, None);
    assert!(t.answers.is_empty());
    assert_eq!(texts(&t.talk), ["first ask", "B", "Did B."]);
    assert_eq!(t.talk[1].who, "YOU");
    assert_eq!(
        who(&model_of("ans4m", &lines, "idle")),
        [
            "YOU",
            "CALL AskUserQuestion",
            "YOU",
            "CLAUDE",
            "YOU",
            "CLAUDE"
        ]
    );
}

// Copilot CLI's events.jsonl (src/card/cli.rs). The lines are recorded ones of
// 1.0.129, cut of the fields the card does not read; the system message's
// words are filled out to the size of a real one.

fn co_system() -> String {
    let words = " x".repeat(20_000);
    format!(
        r#"{{"type":"system.message","data":{{"role":"system","content":"You are the GitHub Copilot CLI, a terminal assistant built by GitHub.{words}"}},"id":"s","timestamp":"2026-12-24T15:32:25.100Z","parentId":"p"}}"#
    )
}

fn co_user(text: &str) -> String {
    format!(
        r#"{{"type":"user.message","data":{{"content":"{text}","hasSubmittedTask":true,"transformedContent":"<current_datetime>2026-12-25T00:32:25.086+09:00</current_datetime>\n\n{text}","delivery":"idle","turnId":"0"}},"id":"u","timestamp":"2026-12-24T15:32:25.087Z","parentId":"p"}}"#
    )
}

fn co_agent(text: &str) -> String {
    format!(
        r#"{{"type":"assistant.message","data":{{"model":"gpt-4.1","content":"{text}","toolRequests":[],"turnId":"0","outputTokens":5}},"id":"a","timestamp":"2026-12-24T15:32:26.839Z","parentId":"p"}}"#
    )
}

const CO_CALL: &str = r#"{"type":"assistant.message","data":{"model":"gpt-4.1","content":"","toolRequests":[{"toolCallId":"call_9195faf7","name":"powershell","arguments":{"command":"New-Item -ItemType File made-by-tool.txt","description":"make a file"},"type":"function","intentionSummary":"make a file","toolTitle":"Running command"}],"turnId":"0"},"id":"c","timestamp":"2026-12-24T15:32:25.151Z","parentId":"p"}"#;
const CO_START: &str = r#"{"type":"tool.execution_start","data":{"toolCallId":"call_9195faf7","toolName":"powershell","arguments":{"command":"New-Item -ItemType File made-by-tool.txt","description":"make a file"},"turnId":"0"},"id":"t","timestamp":"2026-12-24T15:32:25.152Z","parentId":"c"}"#;
const CO_RAN: &str = r#"{"type":"tool.execution_complete","data":{"toolCallId":"call_9195faf7","model":"gpt-4.1","turnId":"0","success":true,"result":{"content":"made"}},"id":"d","timestamp":"2026-12-24T15:32:26.000Z","parentId":"t"}"#;
const CO_DENIED: &str = r#"{"type":"tool.execution_complete","data":{"toolCallId":"call_9195faf7","model":"gpt-4.1","turnId":"0","success":false,"error":{"message":"Permission denied because no interactive user response was available.","code":"denied"}},"id":"d","timestamp":"2026-12-24T15:32:26.000Z","parentId":"t"}"#;

/// The card of a Copilot CLI chat's own row, which names its file.
fn co_card(name: &str, lines: &[String], more: usize) -> Value {
    let p = write_lines(name, lines, "\n");
    let d = p.parent().unwrap().to_path_buf();
    let ask = Ask {
        key: "s:1".into(),
        row: Some(
            json!({"key": "s:1", "kind": "session", "provider": "copilotcli",
            "status": "busy", "project": "p", "title": "T", "sessionId": "1", "cwd": "C:/p",
            "path": p.to_string_lossy(), "since": 0, "detail": null}),
        ),
        inp: SourceIn::default(),
        more,
    };
    let env = CardEnv {
        fl: Flavour::Core,
        zone: nine(),
        claude_home: d.clone(),
        queue_dir: d,
    };
    card::answer_at(&ask, &env, None, Some(1_798_200_000_000)).unwrap()
}

fn co_stream(m: &Value) -> Vec<String> {
    m["Turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| match t["Who"].as_str().unwrap() {
            "CALL" => format!(
                "CALL {} {}",
                t["Tool"].as_str().unwrap(),
                t["What"].as_str().unwrap()
            ),
            w => format!("{w} {}", t["Text"].as_str().unwrap()),
        })
        .collect()
}

#[test]
fn a_copilot_cli_card_has_the_text() {
    let lines = [
        co_user("PLAIN hello"),
        co_system(),
        co_agent("stub says PLAIN"),
    ];
    assert_eq!(
        co_stream(&co_card("co-text", &lines, 0)),
        ["YOU PLAIN hello", "CLAUDE stub says PLAIN"]
    );
}

#[test]
fn a_copilot_cli_call_is_at_work_until_its_result() {
    let mut lines = vec![
        co_user("RUN it"),
        co_system(),
        CO_CALL.into(),
        CO_START.into(),
    ];
    let m = co_card("co-open", &lines, 0);
    assert_eq!(
        (&m["Tool"], &m["What"]),
        (
            &json!("powershell"),
            &json!("New-Item -ItemType File made-by-tool.txt")
        )
    );
    lines.push(CO_RAN.into());
    lines.push(co_agent("after the tool"));
    let m = co_card("co-ran", &lines, 0);
    assert_eq!(m["Tool"], Value::Null);
    assert_eq!(
        co_stream(&m),
        [
            "YOU RUN it",
            "CALL powershell New-Item -ItemType File made-by-tool.txt",
            "CLAUDE after the tool",
        ]
    );
}

#[test]
fn a_denied_copilot_cli_tool_is_not_at_work() {
    let lines = [
        co_user("RUN it"),
        CO_CALL.into(),
        CO_START.into(),
        CO_DENIED.into(),
    ];
    assert_eq!(co_card("co-denied", &lines, 0)["Tool"], Value::Null);
}

#[test]
fn a_copilot_cli_card_pages_back_over_the_system_messages() {
    let lines: Vec<String> = (0..40)
        .flat_map(|i| {
            [
                co_user(&format!("p{i}")),
                co_system(),
                co_agent(&format!("a{i}")),
            ]
        })
        .collect();
    assert_eq!(co_card("co-near", &lines, 0)["Older"]["Start"], false);
    let all = co_card("co-all", &lines, 9);
    assert_eq!(all["Older"]["Start"], true);
    let want: Vec<String> = (0..40)
        .flat_map(|i| [format!("YOU p{i}"), format!("CLAUDE a{i}")])
        .collect();
    assert_eq!(co_stream(&all), want);
}
