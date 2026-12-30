use super::*;
use crate::outcome;
use crate::probe::Proc;
use crate::stream::St;
use chrono::Utc;

fn dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/hooklive")
        .join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn user(text: &str) -> String {
    let said = format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nx");
    json!({"step_index": 1, "source": "SYSTEM_SDK", "type": "USER_INPUT", "status": "DONE",
        "content": said})
    .to_string()
}

fn reply(text: &str, calls: bool) -> String {
    let mut r = json!({"step_index": 2, "source": "MODEL", "type": "PLANNER_RESPONSE",
        "status": "DONE", "content": text});
    if calls {
        r["tool_calls"] = json!([{"name": "run_command", "args": {}}]);
    }
    r.to_string()
}

/// A rollout's record, as Codex 0.180 writes it.
fn rollout(ty: &str, payload: &Value) -> String {
    json!({"timestamp": Utc::now().to_rfc3339(), "type": ty, "payload": payload}).to_string()
}

fn event(kind: &str) -> String {
    rollout("event_msg", &json!({"type": kind, "turn_id": "t1"}))
}

fn says(role: &str, kind: &str, text: &str) -> String {
    rollout(
        "response_item",
        &json!({"type": "message", "role": role, "content": [{"type": kind, "text": text}]}),
    )
}

fn call(kind: &str) -> String {
    rollout("response_item", &json!({"type": kind, "call_id": "c"}))
}

fn done(last: Option<&str>) -> String {
    rollout(
        "event_msg",
        &json!({"type": "task_complete", "turn_id": "t1", "last_agent_message": last}),
    )
}

/// An event of Copilot CLI 1.0's.
fn cop(ty: &str, data: &Value) -> String {
    json!({"type": ty, "data": data, "id": "x", "timestamp": "2026-12-29T17:21:52.232Z"})
        .to_string()
}

fn cop_done(content: &str) -> String {
    cop(
        "tool.execution_complete",
        &json!({"toolCallId": "a", "success": true, "result": {"content": content}}),
    )
}

fn exit0() -> Proc {
    Proc {
        exit_code: 0,
        std_err: String::new(),
        stopped: None,
        pid: 1,
    }
}

#[test]
fn only_a_plain_prompt_with_the_chats_own_settings_goes_in() {
    for tool in Tool::ALL {
        let job = json!({"provider": tool.word(), "kind": "resume", "modeAtQueue": "default"});
        let work = Some(At::Work);
        assert!(takes(&job, tool, "fix the build\n", work));
        for p in ["", " \n", "/plan", "  /clear"] {
            assert!(!takes(&job, tool, p, work), "{p:?}");
        }
        for (k, v) in [
            ("provider", json!("claude")),
            ("kind", json!("continue")),
            ("retryAs", json!("continue")),
            ("auto", json!(true)),
            ("mode", json!("plan")),
            ("runModel", json!("x")),
            ("effort", json!("high")),
            ("liveOff", json!(true)),
        ] {
            let mut j = job.clone();
            j[k] = v.clone();
            assert!(!takes(&j, tool, "fix the build", work), "{k}");
            // one at rest goes on when it is told to
            let goes = v == "continue";
            let idle = takes(&j, tool, "fix the build", Some(At::Ended));
            assert_eq!(idle, goes, "{k}");
        }
        // what the model would get cut
        let long = "x".repeat(CAP);
        assert_eq!(takes(&job, tool, &long, work), tool == Tool::Antigravity);
    }
}

#[test]
fn a_copilot_chat_is_steered_while_its_own_shell_runs_and_nothing_asks() {
    let ev = |ty: &str, data: &Value| format!("{}\n", cop(ty, data));
    let begun = |id: &str, name: &str| {
        ev(
            "tool.execution_start",
            &json!({"toolCallId": id, "toolName": name}),
        )
    };
    let sub = |ty: &str| ev(ty, &json!({"toolCallId": "s"}));
    let ask = |ty: &str| ev(ty, &json!({"requestId": "r"}));
    let shell = begun("a", "powershell");
    // cop's own time
    let then = chrono::DateTime::parse_from_rfc3339("2026-12-29T17:21:52.232Z")
        .unwrap()
        .to_utc();
    let later = then + TimeDelta::seconds(2);
    let f = dir("steer").join("events.jsonl");
    for (name, text, want) in [
        ("shell", shell.clone(), true),
        ("mac", begun("a", "bash"), true),
        ("idle", ev("assistant.turn_end", &json!({})), false),
        ("ended", shell.clone() + &cop_done("x") + "\n", false),
        ("another tool", begun("a", "ask_user"), false),
        ("beside one", shell.clone() + &begun("b", "view"), false),
        ("subagent", shell.clone() + &sub("subagent.started"), false),
        (
            "subagent done",
            shell.clone() + &sub("subagent.started") + &sub("subagent.failed"),
            true,
        ),
        (
            "approval",
            shell.clone() + &ask("permission.requested"),
            false,
        ),
        (
            "approved",
            shell.clone() + &ask("permission.requested") + &ask("permission.completed"),
            true,
        ),
        ("stopped", shell.clone() + &ev("abort", &json!({})), false),
    ] {
        fs::write(&f, text).unwrap();
        assert_eq!(steerable(&f, later), want, "{name}");
        assert!(!steerable(&f, then), "{name}: written just now");
    }
    assert!(!steerable(&f.with_extension("gone"), later));
}

#[test]
fn every_cli_is_on_until_the_list_is_set() {
    for all in [
        json!({}),
        json!({"live": {}}),
        json!({"live": {"chatsIn": null}}),
    ] {
        assert_eq!(tools_on(&all), Tool::ALL);
    }
    let of = |v: Value| tools_on(&json!({"live": {"chatsIn": v}}));
    assert!(of(json!([])).is_empty());
    assert_eq!(of(json!(["Codex", "x"])), [Tool::Codex]);
    assert_eq!(of(json!("copilotcli")), [Tool::Copilot]);
}

#[test]
fn a_hook_knows_its_chat_and_no_subagent() {
    for (tool, id) in [
        (Tool::Antigravity, "conversationId"),
        (Tool::Codex, "session_id"),
        (Tool::Copilot, "sessionId"),
    ] {
        assert_eq!(tool.chat_of(&json!({id: "c1"})).as_deref(), Some("c1"));
        assert_eq!(tool.chat_of(&json!({"other": "c1"})), None);
        for sub in ["agent_id", "agentId"] {
            assert_eq!(tool.chat_of(&json!({id: "c1", sub: "a"})), None);
        }
        assert_eq!(Tool::of(&tool.word().to_uppercase()), Some(tool));
    }
    assert_eq!(Tool::of("claude"), None);
}

/// Each record, and how the chat stands after it.
fn stands(tool: Tool, name: &str, steps: &[(String, At)]) {
    let f = dir(name).join("t.jsonl");
    assert_eq!(at(tool, &f, Utc::now()), None);
    let mut text = String::new();
    for (line, want) in steps {
        text += &format!("{line}\n");
        // and a line that is being written
        fs::write(&f, format!("{text}{{\"type\":\"PLA")).unwrap();
        assert_eq!(at(tool, &f, Utc::now()), Some(*want), "{line}");
    }
}

#[test]
fn an_antigravity_chat_is_at_work_until_a_reply_that_calls_no_tool() {
    stands(
        Tool::Antigravity,
        "at-agy",
        &[
            (user("go"), At::Work),
            (reply("", true), At::Work),
            (r#"{"type":"GENERIC","status":"RUNNING"}"#.into(), At::Work),
            (reply("done", false), At::Ended),
            (
                r#"{"type":"PLANNER_RESPONSE","status":"CANCELED"}"#.into(),
                At::Stopped,
            ),
        ],
    );
}

#[test]
fn a_codex_chat_is_at_work_from_a_turns_start_to_its_end() {
    stands(
        Tool::Codex,
        "at-codex",
        &[
            // a tail that begins inside a turn
            (call("custom_tool_call"), At::Work),
            (done(Some("ok")), At::Ended),
            (event("token_count"), At::Ended),
            (event("task_started"), At::Work),
            (event("turn_aborted"), At::Stopped),
        ],
    );
    // a turn that died and left no end
    let f = dir("at-codex-dead").join("t.jsonl");
    fs::write(&f, format!("{}\n", event("task_started"))).unwrap();
    let later = Utc::now() + TimeDelta::minutes(11);
    assert_eq!(at(Tool::Codex, &f, later), Some(At::Ended));
}

#[test]
fn a_copilot_chat_is_at_work_until_a_step_that_calls_no_tool() {
    let none = json!({});
    stands(
        Tool::Copilot,
        "at-copilot",
        &[
            (cop("session.start", &none), At::Ended),
            (cop("user.message", &none), At::Work),
            (cop("assistant.turn_start", &none), At::Work),
            (
                cop("assistant.message", &json!({"toolRequests": [{"a": 1}]})),
                At::Work,
            ),
            (cop("tool.execution_start", &none), At::Work),
            (cop_done("x"), At::Work),
            (cop("assistant.turn_end", &none), At::Work),
            (cop("assistant.turn_start", &none), At::Work),
            // a subagent's
            (
                cop("assistant.turn_end", &json!({"agentId": "s"})),
                At::Work,
            ),
            (
                cop("assistant.message", &json!({"toolRequests": []})),
                At::Work,
            ),
            (cop("assistant.turn_end", &none), At::Ended),
            (cop("session.shutdown", &none), At::Ended),
            (cop("user.message", &none), At::Work),
            (cop("abort", &none), At::Stopped),
            (cop_done("late"), At::Stopped),
        ],
    );
}

#[test]
fn an_antigravity_turn_is_followed_from_the_prompt_to_its_last_reply() {
    let long = "x".repeat(300);
    let mut f = Follow::new(
        Tool::Antigravity,
        "c1",
        &format!("fix it\r\nnow {long}\n"),
        At::Work,
    );
    assert!(f.line(&reply("the step before", true)).is_empty());
    assert!(f.line(&user("something else")).is_empty());
    assert_eq!((f.landed, f.passed), (false, 1));
    // the transcript cuts a long prompt
    let mut out = f.line(&user(&format!("fix it\nnow {}", &long[..200])));
    assert!(f.landed);
    out.extend(f.line(&reply("on it", true)));
    assert_eq!(f.at(), At::Work);
    assert!(f.line(r#"{"type":"GENERIC","content":"ok"}"#).is_empty());
    out.extend(f.line(&reply("fixed", false)));
    assert_eq!((f.at(), f.over()), (At::Ended, false));
    out.push(f.result());
    let mut st = St::new();
    for l in &out {
        st.update_agy(l, Flavour::Core);
    }
    let o = outcome::agy(&st, &exit0(), Flavour::Core)
        .unwrap()
        .to_json();
    assert_eq!(o["kind"], "done", "{o}");
    assert_eq!((&o["excerpt"], &o["turns"]), (&json!("fixed"), &json!(2)));
}

/// The steps as agy 1.6.5 writes them.
#[test]
fn an_antigravity_turn_waits_for_the_background_tasks_begun_in_it() {
    let began = |n: u32| {
        json!({"type": "GENERIC", "status": "RUNNING", "content": format!(
            "Created At: x\nTool is running as a background task with task id: c1/task-{n}\nTask")})
        .to_string()
    };
    let ended = |n: u32| {
        json!({"type": "SYSTEM_MESSAGE", "status": "DONE", "content": format!(
            "sender=c1/task-{n} content=Task id \"c1/task-{n}\" finished with result:")})
        .to_string()
    };
    let mut f = Follow::new(Tool::Antigravity, "c1", "do it", At::Work);
    f.line(&user("do it"));
    f.line(&began(2));
    f.line(&began(21));
    f.line(&reply("waiting for it", false));
    assert_eq!((f.at(), f.waits()), (At::Ended, true));
    f.line(&ended(21));
    assert!(f.waits());
    f.line(&ended(2));
    // one that began before the offer is not the run's
    f.line(&ended(1));
    f.line(&reply("all done", false));
    assert_eq!((f.at(), f.waits()), (At::Ended, false));
    assert!(f.result().contains("all done"));
}

/// A Codex chat given "do\nit", through `after`, as the watcher reads it.
fn codex_run(after: &[String]) -> (Follow, St) {
    let mut f = Follow::new(Tool::Codex, "c1", "do\r\nit\n", At::Work);
    assert!(
        f.line(&says("assistant", "output_text", "before"))
            .is_empty()
    );
    assert!(f.line(&call("custom_tool_call_output")).is_empty());
    // the user's own words are not the hook's
    assert!(f.line(&says("user", "input_text", "do\nit")).is_empty());
    assert!(
        f.line(&says("developer", "input_text", "do\nit"))
            .is_empty()
    );
    assert_eq!((f.landed, f.passed), (false, 1));
    let mut out = f.line(&says("developer", "input_text", &framed("do\nit")));
    assert!(f.landed);
    for l in after {
        out.extend(f.line(l));
    }
    out.push(f.result());
    let mut st = St::new();
    for l in &out {
        st.update_codex(l, Flavour::Core);
    }
    (f, st)
}

#[test]
fn a_codex_turn_is_followed_from_the_prompt_to_its_end() {
    let (f, st) = codex_run(&[
        call("custom_tool_call_output"),
        call("custom_tool_call"),
        says("assistant", "output_text", "all done"),
        done(Some("all done")),
    ]);
    assert!(f.over() && f.at() == At::Ended);
    assert_eq!(st.thread, json!("c1"));
    assert_eq!((st.turn_done, st.assistant), (true, 1));
    assert_eq!(st.last_text, json!("all done"));
    assert_eq!(st.tools, ["custom_tool_call"]);

    // an error it got over is no failure, one it ended on is
    let error = rollout(
        "event_msg",
        &json!({"type": "error", "message": "at capacity"}),
    );
    let (_, st) = codex_run(&[error.clone(), done(Some("ok"))]);
    assert!(st.turn_done && st.turn_failed.is_none());
    let (_, st) = codex_run(&[error, done(None)]);
    assert_eq!(st.turn_failed.as_deref(), Some("at capacity"));

    let (f, _) = codex_run(&[event("turn_aborted")]);
    assert!(f.over() && f.at() == At::Stopped);
}

#[test]
fn a_copilot_turn_is_followed_from_the_prompt_to_its_end() {
    let none = json!({});
    let prompt = |text: &str| cop("user.message", &json!({"content": text}));
    let mut f = Follow::new(Tool::Copilot, "c1", "do\r\nit\n", At::Work);
    assert!(f.line(&cop_done("do\nit")).is_empty());
    assert!(f.line(&cop("assistant.turn_end", &none)).is_empty());
    assert!(f.line(&prompt("something else")).is_empty());
    // the turn it waits for ends before the hook's own record, and its prompt
    assert!(f.line(&cop("assistant.turn_start", &none)).is_empty());
    assert!(f.line(&cop("assistant.turn_end", &none)).is_empty());
    let own = cop(
        "hook.end",
        &json!({"output": {"decision": "block", "reason": "do\nit"}}),
    );
    assert!(f.line(&own).is_empty());
    assert_eq!((f.landed, f.passed, f.over()), (false, 0, false));
    assert_eq!(f.at(), At::Ended);
    let mut out = f.line(&prompt("do\nit"));
    assert!(f.landed && f.at() == At::Work);
    for l in [
        cop("assistant.turn_start", &none),
        cop(
            "assistant.message",
            &json!({"content": "sub", "agentId": "s"}),
        ),
        cop(
            "assistant.message",
            &json!({"content": "", "toolRequests": [{"a": 1}]}),
        ),
        cop(
            "tool.execution_start",
            &json!({"toolName": "powershell", "toolCallId": "b"}),
        ),
        cop(
            "tool.execution_complete",
            &json!({"toolCallId": "b", "error": {"code": "denied"}}),
        ),
        cop("assistant.turn_end", &none),
        cop("assistant.turn_start", &none),
        cop(
            "assistant.message",
            &json!({"content": "all done", "toolRequests": []}),
        ),
    ] {
        out.extend(f.line(&l));
        assert!(!f.over(), "{l}");
    }
    out.extend(f.line(&cop("assistant.turn_end", &none)));
    assert!(f.over() && f.at() == At::Ended);
    out.push(f.result());
    let mut st = St::new();
    for l in &out {
        st.update_copilot(l, Flavour::Core);
    }
    let o = outcome::copilot(&st, &exit0(), "", Flavour::Core).unwrap();
    let o = o.to_json();
    assert_eq!(
        (&o["kind"], &o["excerpt"]),
        (&json!("done"), &json!("all done"))
    );
    assert_eq!(st.tools, ["powershell"]);

    // closed in the middle of the turn
    let mut f = Follow::new(Tool::Copilot, "c1", "do it", At::Work);
    f.line(&prompt("do it"));
    f.line(&cop("session.shutdown", &none));
    assert_eq!(f.at(), At::Stopped);
}

#[test]
fn an_offer_goes_once_and_only_while_its_run_lives() {
    let f = dir("offer").join("sub").join("c1.json");
    let alive = |p: u32| (p == 7).then_some(99);
    offer(&f, "do \"it\"", 7, Some(99)).unwrap();
    assert_eq!(take(&f, &alive).as_deref(), Some("do \"it\""));
    assert_eq!(take(&f, &alive), None);
    assert!(!withdraw(&f), "the hook had it");
    // the run is gone, or its pid is another's now
    for (pid, start) in [(8, Some(99)), (7, Some(98)), (7, None)] {
        offer(&f, "p", pid, start).unwrap();
        assert_eq!(take(&f, &alive), None, "{pid} {start:?}");
    }
    offer(&f, "p", 7, Some(99)).unwrap();
    assert!(withdraw(&f));
    assert_eq!(take(&f, &alive), None);
    assert_eq!(fs::read_dir(f.parent().unwrap()).unwrap().count(), 0);
}

#[test]
fn the_hook_answers_each_cli_in_its_own_words() {
    let said = |t| serde_json::from_str::<Value>(&hook_answer(t, Some("a\"b\n"))).unwrap();
    assert_eq!(
        said(Tool::Antigravity),
        json!({"injectSteps": [{"userMessage": "a\"b\n"}]})
    );
    let text = format!("{FRAME}a\"b");
    assert_eq!(
        said(Tool::Codex),
        json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": text}})
    );
    assert_eq!(
        said(Tool::Copilot),
        json!({"decision": "block", "reason": "a\"b\n"})
    );
    for t in Tool::ALL {
        assert_eq!(hook_answer(t, None), "{}");
    }
}

// --- the hooks file --------------------------------------------------------

fn homes(d: &Path) -> Homes {
    Homes {
        user: d.to_path_buf(),
        codex: d.join(".codex"),
        copilot: d.join(".copilot"),
    }
}

/// What the tool's file runs, by chatq's entry.
fn runs(tool: Tool, f: &Path) -> String {
    let v: Value = serde_json::from_slice(&fs::read(f).unwrap()).unwrap();
    line_of(match tool {
        Tool::Antigravity => &v["chatq"]["PreInvocation"][0],
        Tool::Codex => {
            let all = v["hooks"]["PostToolUse"].as_array().unwrap();
            &all.last().unwrap()["hooks"][0]
        }
        Tool::Copilot => &v["hooks"]["agentStop"][0],
    })
    .trim()
    .to_string()
}

/// The hook's line, by hand.
fn said(tool: Tool, exe: &str, root: &str, unix: bool) -> String {
    let word = tool.word();
    let (exe, root) = if unix {
        (exe.to_string(), root.to_string())
    } else {
        (exe.replace('/', "\\"), root.replace('/', "\\"))
    };
    match tool {
        Tool::Copilot => format!("{exe} offer-hook --tool {word} --root {root}"),
        _ if unix => format!("'{exe}' offer-hook --tool {word} --root '{root}'"),
        Tool::Antigravity => format!(r#"call "{exe}" offer-hook --tool {word} --root "{root}""#),
        Tool::Codex => {
            format!(r#"cmd.exe /d /c call "{exe}" offer-hook --tool {word} --root "{root}""#)
        }
    }
}

/// Both systems' lines, on either: each names its root back.
#[test]
fn the_hooks_line_is_the_shells_of_its_system() {
    for tool in Tool::ALL {
        for (exe, root, unix) in [
            ("/Users/a b/chatqd", "/Users/a b/my \"chatq\"", true),
            ("C:/a b/chatqd.exe", "C:/my chatq", false),
        ] {
            let e = entry(tool, exe, &format!("{root}/"), unix);
            // Copilot CLI's arguments have a quote in neither
            if tool == Tool::Copilot && unix {
                assert_eq!(e, None);
                continue;
            }
            let e = e.unwrap();
            let h = match tool {
                Tool::Antigravity => &e["PreInvocation"][0],
                Tool::Codex => &e["hooks"][0],
                Tool::Copilot => &e,
            };
            assert_eq!(line_of(h).trim(), said(tool, exe, root, unix));
            let back = root_of(h, tool).unwrap();
            assert!(ieq(&backslashed(&back), &backslashed(root)), "{back}");
        }
        // a quote that would end the word
        let quoted = entry(tool, "/Users/o'b/chatqd", "/r", true);
        assert_eq!(quoted.is_some(), tool == Tool::Copilot);
    }
}

#[test]
fn the_hook_is_added_renewed_and_taken_out_to_the_byte() {
    for tool in Tool::ALL {
        let d = dir(&format!("hooks-{}", tool.word()));
        let h = homes(&d);
        let f = h.file(tool);
        let go = |exe: Option<&str>| sync(tool, &h, exe, "C:/my chatq/", false, Flavour::Core);
        assert_eq!(go(None), Ok(false));
        assert!(!f.exists());
        // a file of its own, gone with it
        assert_eq!(go(Some("C:/a b/chatqd.exe")), Ok(true));
        let want = said(tool, "C:/a b/chatqd.exe", "C:/my chatq", !cfg!(windows));
        assert_eq!(runs(tool, &f), want);
        assert_eq!(go(Some("C:/a b/chatqd.exe")), Ok(false));
        assert_eq!(go(None), Ok(true));
        assert!(!f.exists(), "{tool:?}");

        let theirs: &[&str] = match tool {
            Tool::Antigravity => &[
                "{\n    \"mine\": {\"PreToolUse\": []}\n}\n",
                "\u{feff}{\r\n  \"mine\": {}\r\n}",
                "{\"mine\":{}}",
            ],
            // beside the approvals' hook, and one of the user's own
            Tool::Codex => &[
                "{\n  \"hooks\": {\n    \"PermissionRequest\": []\n  }\n}\n",
                "{\"hooks\":{\"PostToolUse\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"mine\"}]}]}}",
            ],
            Tool::Copilot => &["{\n  \"version\": 1,\n  \"mine\": 2\n}\n"],
        };
        for theirs in theirs {
            fs::write(&f, theirs).unwrap();
            assert_eq!(go(Some("C:/old/chatqd.exe")), Ok(true));
            assert_eq!(go(Some("C:/new/chatqd.exe")), Ok(true));
            let text = fs::read_to_string(&f).unwrap();
            assert!(text.contains("new") && !text.contains("old"), "{text}");
            assert_eq!(go(None), Ok(true));
            assert_eq!(fs::read_to_string(&f).unwrap(), *theirs);
        }
    }
}

/// Two chatq folders on one PC: the hook is the one's that is there first,
/// until the user's own switch says otherwise.
#[test]
fn another_chatqs_hook_stays_while_its_folder_does() {
    for tool in Tool::ALL {
        let d = dir(&format!("other-{}", tool.word()));
        let d = std::path::absolute(d).unwrap();
        let h = homes(&d);
        let f = h.file(tool);
        let first = d.join("first");
        fs::create_dir_all(&first).unwrap();
        let first = first.to_string_lossy().into_owned();
        let go = |exe, root: &str, over| sync(tool, &h, exe, root, over, Flavour::Core);
        let exe = Some("C:/c.exe");
        assert_eq!(go(exe, &first, false), Ok(true));
        let was = fs::read(&f).unwrap();
        assert!(go(exe, "C:/second", false).is_err());
        assert_eq!(go(None, "C:/second", false), Ok(false));
        assert_eq!(fs::read(&f).unwrap(), was);
        // the same folder, written another way
        assert_eq!(
            go(exe, &format!("{}/", first.to_uppercase()), false),
            Ok(true)
        );

        assert_eq!(go(exe, "C:/second", true), Ok(true));
        assert!(runs(tool, &f).contains("second"));
        // one whose folder is gone is nobody's
        assert_eq!(go(exe, &first, false), Ok(true));
        assert!(!runs(tool, &f).contains("second"));
    }
}

#[test]
fn a_hooks_file_in_doubt_is_left_alone() {
    for tool in Tool::ALL {
        let h = homes(&dir(&format!("doubt-{}", tool.word())));
        let f = h.file(tool);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        let go = |exe| sync(tool, &h, exe, "C:/r", false, Flavour::Core);
        for theirs in [
            "{\"a\": 1,}",
            "[]",
            "{\"chatq\": {\"PreInvocation\": []}, \"hooks\": 1}",
            "{\"a\": 1, \"A\": 2}",
        ] {
            fs::write(&f, theirs).unwrap();
            assert!(go(Some("C:/c.exe")).is_err(), "{theirs}");
            assert_eq!(go(None), Ok(false));
            assert_eq!(fs::read_to_string(&f).unwrap(), theirs);
        }
        assert!(go(Some("C:/a\"'b/c.exe")).is_err());
    }
}

#[test]
fn a_cli_is_used_here_where_its_chats_are() {
    let d = dir("used");
    let h = homes(&d);
    for (tool, at) in [
        (Tool::Antigravity, ".gemini/antigravity-cli"),
        (Tool::Codex, ".codex/sessions"),
        (Tool::Copilot, ".copilot/session-state"),
    ] {
        assert!(!h.used(tool));
        fs::create_dir_all(d.join(at)).unwrap();
        assert!(h.used(tool));
    }
}
