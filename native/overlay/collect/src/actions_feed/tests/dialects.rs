//! The other providers' records. The fixtures beside this file are records
//! each program wrote, trimmed, their folders made `C:\w\shop`; a few of
//! their commands are made ones that leave a line in the log.

use super::*;

const CODEX: &str = include_str!("codex.jsonl");
const CODEX_TWO: &str = include_str!("codex-two.jsonl");
const CODEX_OLD: &str = include_str!("codex-old.jsonl");
const CODEX_DECLINED: &str = include_str!("codex-declined.jsonl");
const CODEX_LEGACY: &str = include_str!("codex-legacy.jsonl");
const CODEX_CHILD: &str = include_str!("codex-child.jsonl");
const AGY: &str = include_str!("agy.jsonl");
const AGY_SHORT: &str = include_str!("agy-short.jsonl");
const AGY_BG: &str = include_str!("agy-bg.jsonl");
const AGY_CHILD: &str = include_str!("agy-child.jsonl");
const COPILOT_SHELL: &str = include_str!("copilot-shell.jsonl");
const COPILOT_FILES: &str = include_str!("copilot-files.jsonl");
const COPILOT_PATCH: &str = include_str!("copilot-patch.jsonl");
const COPILOT_SUB: &str = include_str!("copilot-sub.jsonl");
const COPILOT_BG: &str = include_str!("copilot-background.jsonl");
const COPILOT_CHAT: &str = include_str!("copilot-chat.jsonl");

const SHOP: &str = "C:\\w\\shop";
const ROLLOUT: &str = "rollout.jsonl";
const FULL: &str = "brain/agy/.system_generated/logs/transcript_full.jsonl";
const SHORT: &str = "brain/agy/.system_generated/logs/transcript.jsonl";
const CHILD: &str = "brain/child/.system_generated/logs/transcript_full.jsonl";
const EVENTS: &str = "events.jsonl";

/// A rig whose clock stands just after the records were written.
fn rig(name: &str) -> Rig {
    let mut r = Rig::new(name);
    r.now = "2026-12-25T02:12:00Z".parse().unwrap();
    r.feed.start = Some((r.now - Duration::hours(1)).timestamp_millis());
    r
}

/// A running chat in `C:\w\shop` of another provider, its record at `file`
/// with `lines`.
fn other(r: &mut Rig, sid: &str, dialect: Dialect, file: &str, lines: &str) -> PathBuf {
    let path = r.dir.join(sid).join(file);
    append(&path, lines);
    r.also.push(Live {
        sid: sid.into(),
        dialect,
        path: path.clone(),
        others: Vec::new(),
        cwd: SHOP.into(),
        since: r.env.zone.wall(r.ago(30)),
        title: String::new(),
    });
    r.titles.push((sid.into(), format!("title of {sid}")));
    path
}

/// The verbs of one chat of these lines.
fn of(name: &str, dialect: Dialect, file: &str, lines: &str) -> Vec<String> {
    let mut r = rig(name);
    other(&mut r, "x", dialect, file, lines);
    verbs(&r.pass())
}

fn ids(snap: &Value) -> Vec<String> {
    picks(snap).into_iter().map(|p| p.0).collect()
}

/// The lines of `text` that hold `part`, or those that do not.
fn only(text: &str, part: &str, holds: bool) -> String {
    text.lines()
        .filter(|l| l.contains(part) == holds)
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The first `n` lines, and the rest.
fn cut(text: &str, n: usize) -> (String, String) {
    let all: Vec<&str> = text.lines().collect();
    let text = |l: &[&str]| l.iter().map(|l| format!("{l}\n")).collect();
    (text(&all[..n]), text(&all[n..]))
}

const CODEX_VERBS: [&str; 8] = [
    "committed add alpha",
    "pushed main",
    "created notes/new.txt",
    "deleted notes/new.txt",
    "created notes/moved.txt",
    "deleted old.txt",
    "created multi.txt",
    "outside C:/w/outside/out.txt",
];

#[test]
fn codex_items_are_logged_a_move_is_two_and_a_failed_command_none() {
    let mut r = rig("codex");
    other(&mut r, "x", Dialect::Codex, ROLLOUT, CODEX);
    let snap = r.pass();
    assert_eq!(verbs(&snap), CODEX_VERBS);
    let ids = ids(&snap);
    let call = |n: u8| format!("call_direct_main_appdirect_{n}");
    assert_eq!(ids[3..5], [call(7), format!("{}#2", call(7))]);
    assert_eq!(ids[6..8], [call(13), format!("{}#2", call(13))]);
}

#[test]
fn codex_patch_apply_end_and_its_file_change_are_one_line() {
    let item: Value = serde_json::from_str(CODEX.lines().nth(10).unwrap()).unwrap();
    let item = &item["payload"]["item"];
    assert_eq!(item["type"], "FileChange");
    let end = json!({ "timestamp": "2026-12-25T02:06:01.000Z", "type": "event_msg",
        "payload": { "type": "patch_apply_end", "call_id": item["id"], "success": true,
            "changes": item["changes"] } });
    let lines = format!("{CODEX}{end}\n");
    assert_eq!(
        of("codex-both", Dialect::Codex, ROLLOUT, &lines),
        CODEX_VERBS
    );
}

#[test]
fn codex_records_without_items_are_read_as_calls_outputs_and_patch_ends() {
    let want = &CODEX_VERBS[..6];
    assert_eq!(of("codex-old", Dialect::Codex, ROLLOUT, CODEX_OLD), want);
}

#[test]
fn codex_calls_at_once_and_a_sub_agents_own_file_are_read() {
    let want = ["committed par-A", "committed par-B"];
    assert_eq!(of("codex-two", Dialect::Codex, ROLLOUT, CODEX_TWO), want);
    let calls = only(CODEX_TWO, "item_completed", false);
    assert_eq!(of("codex-two-old", Dialect::Codex, ROLLOUT, &calls), want);

    let mut r = rig("codex-child");
    other(&mut r, "x", Dialect::Codex, ROLLOUT, CODEX_TWO);
    let child = r.dir.join("x/child.jsonl");
    append(&child, CODEX_CHILD);
    r.also[0].others = vec![child];
    let got = verbs(&r.pass());
    assert_eq!(got.len(), 4, "{got:?}");
    assert!(got.contains(&"committed from-child".to_string()), "{got:?}");
    assert!(got.contains(&"created child.txt".to_string()), "{got:?}");
}

#[test]
fn codex_declined_patches_and_split_reads() {
    let none: [&str; 0] = [];
    let got = of("codex-no", Dialect::Codex, ROLLOUT, CODEX_DECLINED);
    assert_eq!(got, none);

    let (call, rest) = cut(CODEX_OLD, 1);
    let mut r = rig("codex-split");
    let path = other(&mut r, "x", Dialect::Codex, ROLLOUT, &call);
    assert_eq!(verbs(&r.pass()), none);
    append(&path, rest.lines().next().unwrap());
    append(&path, "\n");
    assert_eq!(verbs(&r.pass()), ["committed add alpha"]);
}

/// A script and what it printed, as a record of the `legacy` history has
/// them.
fn script(id: &str, js: &str, head: &str, texts: &[&str]) -> String {
    let texts: Vec<Value> = std::iter::once(&head)
        .chain(texts)
        .map(|t| json!({ "type": "input_text", "text": t }))
        .collect();
    let call = json!({ "timestamp": "2026-12-25T02:10:02Z", "type": "response_item",
        "payload": { "type": "custom_tool_call", "name": "exec", "call_id": id, "input": js } });
    let done = json!({ "timestamp": "2026-12-25T02:10:03Z", "type": "response_item",
        "payload": { "type": "custom_tool_call_output", "call_id": id, "output": texts } });
    format!("{call}\n{done}\n")
}

const WELL: &str = "Script completed\nWall time 1.1 seconds\nOutput:\n";

#[test]
fn a_codex_record_of_scripts_alone_is_read() {
    assert_eq!(
        of("codex-legacy", Dialect::Codex, ROLLOUT, CODEX_LEGACY),
        [
            "committed add alpha",
            "pushed main",
            "deleted scratch.tmp",
            "created notes/new.txt",
            "deleted notes/new.txt",
            "created notes/moved.txt",
            "deleted old.txt",
            "outside C:/w/outside/out.txt",
            "created multi.txt",
            "committed rest",
        ]
    );
    // where the commands are items, the scripts say nothing more
    let item = r#"{"timestamp":"2026-12-25T02:09:00Z","type":"event_msg","payload":{"type":"item_completed","item":{"type":"CommandExecution","id":"i1","command":["ls"],"status":"completed","exit_code":0}}}"#;
    let got = of(
        "codex-legacy-items",
        Dialect::Codex,
        ROLLOUT,
        &format!("{item}\n{CODEX_LEGACY}"),
    );
    assert!(!got.iter().any(|v| v.starts_with("committed")), "{got:?}");
}

#[test]
fn a_codex_script_counts_by_its_exit_code_or_by_gits_line() {
    let run = "const r = await tools.exec_command(";
    let made = "[main 1a2b3c4] one\n 1 file changed\n";
    let lines = [
        // the output alone: git's line tells, and nothing does of a delete
        script(
            "s1",
            &format!("{run}{{cmd: 'git commit -m \"it\\'s one\"'}}); text(r.output)"),
            WELL,
            &[made],
        ),
        script("s2", &format!("{run}{{cmd: \"rm a\"}}); text(r.output)"), WELL, &[""]),
        // the result whole
        script(
            "s3",
            &format!("{run}{{cmd: `rm b`, yield_time_ms: 1000}}); text(JSON.stringify(r))"),
            WELL,
            &[r#"{"output":"","exit_code":0}"#],
        ),
        script(
            "s4",
            &format!("{run}{{cmd: \"rm c\"}}); text(JSON.stringify(r))"),
            WELL,
            &[r#"{"output":"no such file","exit_code":1}"#],
        ),
        // put together from a variable, and a script that failed
        script("s5", &format!("{run}{{cmd: `rm ${{x}}`}}); text(r)"), WELL, &["", "0"]),
        script("s6", &format!("{run}{{cmd: \"rm \" + x}}); text(r)"), WELL, &["", "0"]),
        script(
            "s7",
            &format!("{run}{{cmd: \"rm d\"}}); text(\"0\")"),
            "Script failed\nWall time 0.1 seconds\nOutput:\n",
            &["", "0"],
        ),
        script(
            "s8",
            "const x = await Promise.all([tools.exec_command({cmd:\"rm e\"}), tools.exec_command({cmd:\"rm f\"})]); text(JSON.stringify(x))",
            WELL,
            &[r#"[{"output":"","exit_code":1},{"output":"","exit_code":0}]"#],
        ),
        script(
            "s9",
            r#"await tools.exec_command({"workdir": "C:/w/shop/sub", "cmd": "rm \u0067.txt"}); text(""); text("0")"#,
            WELL,
            &["", "0"],
        ),
    ]
    .concat();
    assert_eq!(
        of("codex-scripts", Dialect::Codex, ROLLOUT, &lines),
        [
            "committed it's one",
            "deleted b",
            "deleted f",
            "deleted sub/g.txt"
        ]
    );
}

#[test]
fn a_codex_scripts_line_or_code_is_given_to_no_other_command() {
    let run = |cmds: &[&str], print: &str| {
        let calls: String = cmds
            .iter()
            .map(|c| format!("await tools.exec_command({{cmd: {c}}}); "))
            .collect();
        calls + print
    };
    let one = "[main 1a2b3c4] one\n 1 file changed\nOn branch main\nnothing to commit\n";
    let sent = "[main 1a2b3c4] two\nTo C:/w/remote.git\n   1a2b3c4..5d6e7f8  main -> main\n";
    let lines = [
        // no code: what only names git is not known to have gone well
        script(
            "s1",
            &run(
                &["'git commit -am x && rm a'", "'Remove-Item .gitkeep'"],
                "text(o)",
            ),
            WELL,
            &["[main 1a2b3c4] x\n"],
        ),
        // two commits and one line: whose is not known
        script(
            "s2",
            &run(
                &["'git -C lib commit -am one'", "'git -C app commit -am two'"],
                "text(o)",
            ),
            WELL,
            &[one],
        ),
        script(
            "s3",
            &run(
                &["'git add -A'", "'git commit -m two'", "'git push'"],
                "text(o)",
            ),
            WELL,
            &[sent],
        ),
        // the code printed is another's
        script(
            "s4",
            &run(
                &["'rm b'", "`ls ${dir}`"],
                "text(o); text(String(b.exit_code))",
            ),
            WELL,
            &["x", "0"],
        ),
        script(
            "s5",
            &run(&["'rm c'", "`ls ${dir}`"], "text(b)"),
            WELL,
            &[r#"{"output":"","exit_code":0}"#],
        ),
    ]
    .concat();
    assert_eq!(
        of("codex-scripts-two", Dialect::Codex, ROLLOUT, &lines),
        ["committed x", "committed two", "pushed main"]
    );
}

#[test]
fn codex_argv_and_output_as_json_are_read() {
    let item = |id: &str, command: Value, output: &str| {
        json!({ "timestamp": "2026-12-25T02:10:00Z", "type": "event_msg",
            "payload": { "type": "item_completed", "item": { "type": "CommandExecution",
                "id": id, "command": command, "cwd": "file:///C:/w/shop",
                "status": "completed", "aggregated_output": output, "exit_code": 0 } } })
        .to_string()
            + "\n"
    };
    let asked = |id: &str, exit: u8| {
        let args = json!({ "command": ["bash", "-lc", "git push"] }).to_string();
        let output = json!({ "output": "To C:/w/remote.git\n   1a2b3c4..5d6e7f8  dev -> dev\n",
            "metadata": { "exit_code": exit } })
        .to_string();
        let call = json!({ "timestamp": "2026-12-25T02:10:02Z", "type": "response_item",
            "payload": { "type": "function_call", "name": "shell", "call_id": id,
                "arguments": args } });
        let done = json!({ "timestamp": "2026-12-25T02:10:03Z", "type": "response_item",
            "payload": { "type": "function_call_output", "call_id": id, "output": output } });
        format!("{call}\n{done}\n")
    };
    let lines = [
        item(
            "c1",
            json!(["/usr/bin/bash", "-lc", "git commit -m one"]),
            "[main 1a2b3c4] one\n",
        ),
        item(
            "c2",
            json!(["git", "commit", "-m", "two words"]),
            "[main 5d6e7f8] two words\n",
        ),
        asked("c3", 1),
        asked("c4", 0),
    ]
    .concat();
    assert_eq!(
        of("codex-argv", Dialect::Codex, ROLLOUT, &lines),
        ["committed one", "committed two words", "pushed dev"]
    );
}

/// The full record's, with the second of the three calls at once made one
/// that commits.
fn agy_lines() -> String {
    AGY.replace("Write-Output fast-second", "git commit -m fast-second")
        .replace(
            "Command output:\\nfast-second",
            "Command output:\\n[main eeeeeee] fast-second",
        )
}

#[test]
fn agy_calls_are_answered_in_order_and_refused_ones_are_none() {
    assert_eq!(
        of("agy", Dialect::Agy, FULL, &agy_lines()),
        [
            "committed shell commit",
            "pushed main",
            "deleted doomed.txt",
            "committed delete doomed",
            "created made.txt",
            "outside C:/w/outside/escape.txt",
            "committed fast-second",
            "created pair.txt",
        ]
    );
}

#[test]
fn agy_short_record_is_decoded_and_a_cut_value_reads_nothing() {
    let want = [
        "committed shell commit",
        "pushed main",
        "deleted doomed.txt",
        "committed delete doomed",
    ];
    assert_eq!(of("agy-short", Dialect::Agy, SHORT, AGY_SHORT), want);

    // the full one beside it is read instead
    let mut r = rig("agy-full");
    let short = other(&mut r, "x", Dialect::Agy, SHORT, "");
    append(&short.with_file_name("transcript_full.jsonl"), AGY);
    assert!(verbs(&r.pass()).contains(&"created made.txt".to_string()));
}

#[test]
fn agy_background_command_counts_when_its_task_says_so() {
    let lines = AGY_BG
        .replace("Write-Output bg-finished", "git commit -m bg-commit")
        .replace(
            "Command output:\\nbg-finished",
            "Command output:\\n[main bbbbbbb] bg-commit",
        );
    let (before, after) = cut(&lines, 6);
    let none: [&str; 0] = [];
    let mut r = rig("agy-bg");
    let path = other(&mut r, "x", Dialect::Agy, FULL, &before);
    assert_eq!(verbs(&r.pass()), none);
    append(&path, &after);
    assert_eq!(verbs(&r.pass()), ["committed bg-commit"]);

    let failed = lines.replace("Command exited with code 0", "Command exited with code 1");
    assert_eq!(of("agy-bg-failed", Dialect::Agy, FULL, &failed), none);
}

#[test]
fn agy_sub_agent_record_and_a_split_read() {
    let (asked, answer) = cut(AGY, 2);
    let none: [&str; 0] = [];
    let mut r = rig("agy-child");
    let path = other(&mut r, "agy", Dialect::Agy, FULL, &asked);
    assert_eq!(verbs(&r.pass()), none);
    append(&path, answer.lines().next().unwrap());
    append(&path, "\n");
    assert_eq!(verbs(&r.pass()), ["committed shell commit"]);
    // its steps are counted from 0 again
    let child = r.dir.join("agy").join(CHILD);
    append(&child, AGY_CHILD);
    r.also[0].others = vec![child];
    let snap = r.pass();
    assert_eq!(
        verbs(&snap),
        [
            "committed shell commit",
            "created from-child.txt",
            "committed child commit"
        ]
    );
    assert_eq!(ids(&snap), ["agy:1:1", "child:1:1", "child:3:1"]);
}

#[test]
fn copilot_cli_shell_calls_count_by_their_exit_code() {
    assert_eq!(
        of("cli-shell", Dialect::CopilotCli, EVENTS, COPILOT_SHELL),
        [
            "committed add gamma",
            "pushed main",
            "deleted doomed.txt",
            "committed from sub",
        ]
    );
}

#[test]
fn copilot_cli_commands_that_outlive_their_call_count_at_their_end() {
    // begun async or past their wait, ended in the chat's look or the CLI's
    // own; those that exit 3 are none
    let want = [
        "committed slow sync",
        "committed slow noid",
        "committed async ok",
        "committed async ok slow",
        "committed ends mid turn",
        "committed never read",
        "committed never read sync",
    ];
    assert_eq!(of("cli-bg", Dialect::CopilotCli, EVENTS, COPILOT_BG), want);

    // begun, looked at while it runs, then ended: each in a read of its own
    let (begun, rest) = cut(COPILOT_BG, 2);
    let (looked, rest) = cut(&rest, 2);
    let none: [&str; 0] = [];
    let mut r = rig("cli-bg-split");
    let path = other(&mut r, "x", Dialect::CopilotCli, EVENTS, &begun);
    assert_eq!(verbs(&r.pass()), none);
    append(&path, &looked);
    assert_eq!(verbs(&r.pass()), none);
    append(&path, &cut(&rest, 2).0);
    let snap = r.pass();
    assert_eq!(verbs(&snap), want[..1]);
    // the line is the command's own call's
    assert_eq!(ids(&snap), ["call_1_0"]);
}

#[test]
fn copilot_cli_file_edits_are_made_edited_and_deleted() {
    assert_eq!(
        of("cli-files", Dialect::CopilotCli, EVENTS, COPILOT_FILES),
        [
            "created new.txt",
            "outside C:/w/outside2.txt",
            "created two_a.txt",
            "created two_b.txt",
        ]
    );
    assert_eq!(
        of("cli-patch", Dialect::CopilotCli, EVENTS, COPILOT_PATCH),
        [
            "created added.txt",
            "deleted gone.txt",
            // the CLI's own order for a move
            "created moved.txt",
            "deleted mv.txt",
            "committed patched",
            "pushed main",
        ]
    );
}

#[test]
fn copilot_cli_sub_agent_calls_count_and_a_split_read() {
    let want = ["created child.txt", "committed child commit"];
    assert_eq!(
        of("cli-sub", Dialect::CopilotCli, EVENTS, COPILOT_SUB),
        want
    );

    let (start, end) = cut(COPILOT_SHELL, 1);
    let none: [&str; 0] = [];
    let mut r = rig("cli-split");
    let path = other(&mut r, "x", Dialect::CopilotCli, EVENTS, &start);
    assert_eq!(verbs(&r.pass()), none);
    append(&path, end.lines().next().unwrap());
    append(&path, "\n");
    assert_eq!(verbs(&r.pass()), ["committed add gamma"]);
}

#[test]
fn copilot_chat_file_tools_are_read_and_its_transcripts_terminal_is_not() {
    let mut r = rig("chat");
    let lines: Vec<&str> = COPILOT_CHAT.lines().collect();
    let none: [&str; 0] = [];
    // the create's start, then its end in a later read
    let path = other(&mut r, "x", Dialect::CopilotChat, EVENTS, "");
    append(&path, &format!("{}\n", lines[2]));
    assert_eq!(verbs(&r.pass()), none);
    let rest: String = lines.iter().map(|l| format!("{l}\n")).collect();
    append(&path, &rest);
    assert_eq!(verbs(&r.pass()), ["created hello.txt", "deleted old.txt"]);
}

#[test]
fn copilot_chat_refused_at_once_and_from_a_sub_agent() {
    let start = |id: &str, file: &str| {
        let args = json!({ "filePath": format!("c:\\w\\shop\\{file}") }).to_string();
        json!({ "type": "tool.execution_start", "agentId": "sub-1",
            "data": { "toolCallId": id, "toolName": "create_file", "arguments": args },
            "timestamp": "2026-12-25T02:10:00Z" })
        .to_string()
            + "\n"
    };
    let end = |id: &str, success: bool| {
        json!({ "type": "tool.execution_complete", "agentId": "sub-1",
            "data": { "toolCallId": id, "success": success },
            "timestamp": "2026-12-25T02:10:01Z" })
        .to_string()
            + "\n"
    };
    let lines = [
        start("c1", "one.txt"),
        start("c2", "two.txt"),
        start("c3", "refused.txt"),
        end("c2", true),
        end("c3", false),
        end("c1", true),
    ]
    .concat();
    assert_eq!(
        of("chat-two", Dialect::CopilotChat, EVENTS, &lines),
        // one time: by their ids
        ["created one.txt", "created two.txt"]
    );
}

#[test]
fn after_a_restart_old_lines_are_not_logged_but_old_edits_still_warn() {
    for (name, dialect, file, lines, shared) in [
        ("codex", Dialect::Codex, ROLLOUT, CODEX, "a.txt"),
        ("agy", Dialect::Agy, FULL, AGY, "a.txt"),
        ("cli", Dialect::CopilotCli, EVENTS, COPILOT_FILES, "old.txt"),
        (
            "chat",
            Dialect::CopilotChat,
            EVENTS,
            COPILOT_CHAT,
            "hello.txt",
        ),
    ] {
        let mut r = rig(&format!("restart-{name}"));
        r.feed.start = Some(r.ago(1).timestamp_millis());
        let t = r.chat("c", SHOP, 30);
        append(&t, &edit("e1", r.ago(0), &format!("{SHOP}\\{shared}")));
        other(&mut r, "x", dialect, file, lines);
        let snap = r.pass();
        assert!(snap.get("pickups").is_none(), "{name}: {snap}");
        assert_eq!(same(&snap, 0)["key"], "s:x", "{name}");
        assert_eq!(same(&snap, 1)["key"], "s:c", "{name}");
    }
}

#[test]
fn two_providers_on_one_file_each_name_the_other() {
    let mut r = rig("across");
    let t = r.chat("c", SHOP, 30);
    append(&t, &edit("e1", r.ago(1), "c:\\w\\shop\\A.txt"));
    other(&mut r, "x", Dialect::Codex, ROLLOUT, CODEX);
    let snap = r.pass();
    assert_eq!(
        same(&snap, 0),
        &json!({ "file": "A.txt", "key": "s:x", "title": "title of x" })
    );
    assert_eq!(
        same(&snap, 1),
        &json!({ "file": "a.txt", "key": "s:c", "title": "title of c" })
    );
}

#[test]
fn a_running_queued_runs_row_is_the_chats_row() {
    let mut r = rig("job-row");
    let t = r.chat("c", SHOP, 30);
    append(&t, &edit("e1", r.ago(1), "c:\\w\\shop\\a.txt"));
    other(&mut r, "x", Dialect::Codex, ROLLOUT, CODEX);
    r.pass();
    let job = |status: &str| {
        json!({ "rows": [
            { "key": "j:7", "kind": "job", "status": status, "sessionId": "x", "title": "run" },
            { "key": "s:c", "kind": "session", "sessionId": "c", "title": "mine" },
        ] })
    };
    let stamped = |mut snap: Value| {
        r.feed.stamp(&mut snap, r.now, r.env.zone);
        snap
    };
    let snap = stamped(job("running"));
    assert_eq!(snap["pickups"][0]["key"], "j:7");
    assert_eq!(same(&snap, 0)["key"], "s:c");
    assert_eq!(same(&snap, 1)["key"], "j:7");
    // a run still queued is no chat's row yet
    let snap = stamped(job("queued"));
    assert_eq!(snap["pickups"][0]["key"], "s:x");
    assert!(same(&snap, 0).is_null() && same(&snap, 1).is_null());
}
