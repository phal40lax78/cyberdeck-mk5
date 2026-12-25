// The five tools over fixture data folders, called
// as functions, with no protocol in between. The fixtures are built by
// common/mod.rs under the test exe's folder, data/mcp-test/<case>.

mod common;

use chatq_mcp::board::pid_alive;
use chatq_mcp::tools;
use chrono::DateTime;
use common::*;
use serde_json::{Value, json};

fn secs(v: &Value) -> i64 {
    DateTime::parse_from_rfc3339(v.as_str().unwrap_or_else(|| panic!("not a time: {v}")))
        .unwrap()
        .timestamp()
}

// ---------------------------------------------------------------- the board

#[test]
fn a_live_pid_and_a_fresh_snapshot_is_a_running_overlay() {
    let f = case("board-live");
    assert!(pid_alive(std::process::id()), "this test's own process");
    let long = "x".repeat(400);
    let mut bare = session_row("Bare", "");
    for k in [
        "project",
        "stateText",
        "where",
        "cwd",
        "unread",
        "since",
        "prompt",
    ] {
        bare.as_object_mut().unwrap().remove(k);
    }
    bare["kind"] = json!("job");
    bare["job"] = json!({ "state": "queued" });
    f.overlay(
        std::process::id(),
        3_000,
        vec![session_row("First", &long), bare, session_row("Last", "p")],
    );
    let a = ok(&f, "chat_board", json!({}));
    let s = &a["snapshot"];
    assert_eq!(s["ageSeconds"], 3);
    assert_eq!(s["overlayRunning"], true);
    assert_eq!(s["version"], "1.3.23");
    assert_eq!(secs(&s["at"]), (NOW_MS - 3_000) / 1000);
    assert!(a.get("note").is_none(), "{a}");
    assert_eq!(a["watcher"], "running");
    // the eight counts the answer names, not the snapshot's own `auto`
    assert_eq!(
        a["counts"],
        json!({ "waiting": 1, "busy": 5, "idle": 8, "running": 0, "queued": 2, "needsInput": 0, "cutOff": 0, "unread": 3 })
    );
    // every row, in the snapshot's order, with its kind
    let chats = a["chats"].as_array().unwrap();
    let titles: Vec<&str> = chats.iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["First", "Bare", "Last"]);
    assert_eq!(chats[0]["kind"], "session");
    assert_eq!(chats[0]["state"], "busy");
    assert_eq!(chats[0]["sessionId"], "abc");
    assert_eq!(secs(&chats[0]["since"]), (NOW_MS - 360_000) / 1000);
    let prompt = chats[0]["lastPrompt"].as_str().unwrap();
    assert_eq!(prompt.chars().count(), 301, "300 characters and the cut");
    assert!(prompt.ends_with('…'));
    // what a row lacks comes out null
    assert_eq!(chats[1]["kind"], "job");
    assert_eq!(chats[1]["job"], json!({ "state": "queued" }));
    for k in [
        "project",
        "stateText",
        "where",
        "cwd",
        "unread",
        "since",
        "lastPrompt",
    ] {
        assert_eq!(chats[1][k], Value::Null, "{k}");
    }
    // the usage list is 4.2's
    let u = &a["usage"][0];
    assert_eq!(u["provider"], "Claude");
    assert_eq!(u["source"], "live");
    assert_eq!(u["stale"], false);
    assert_eq!(secs(&u["readAt"]), (NOW_MS - 400_000) / 1000);
    assert_eq!(u["windows"][1]["label"], "week");
    assert_eq!(u["windows"][1]["percent"], 80);
    assert_eq!(u["windows"][1]["limited"], true);
    assert_eq!(
        secs(&u["windows"][1]["resetsAt"]),
        (NOW_MS + 86_400_000) / 1000
    );
    assert_eq!(a["usage"][1]["readAt"], Value::Null);
}

#[test]
fn a_dead_pid_or_an_old_snapshot_is_an_overlay_that_is_not_running() {
    let dead = u32::MAX - 1;
    assert!(!pid_alive(dead), "no process has this pid");
    assert!(!pid_alive(0));
    let f = case("board-dead");
    f.overlay(dead, 3_000, vec![session_row("A", "p")]);
    let a = ok(&f, "chat_board", json!({}));
    assert_eq!(a["snapshot"]["overlayRunning"], false);
    let note = a["note"].as_str().unwrap();
    assert!(
        note.starts_with("The overlay is not running; this board is from "),
        "{note}"
    );
    assert!(note.ends_with(". Start it with chatoverlay."), "{note}");
    assert_eq!(
        a["chats"].as_array().unwrap().len(),
        1,
        "the rows are still there"
    );

    // a live pid with a snapshot two minutes old: the overlay may have
    // died and the pid gone to another process
    let f = case("board-old");
    f.overlay(std::process::id(), 120_000, vec![]);
    let a = ok(&f, "chat_board", json!({}));
    assert_eq!(a["snapshot"]["ageSeconds"], 120);
    assert_eq!(a["snapshot"]["overlayRunning"], false);
    assert!(a["note"].as_str().unwrap().contains("not running"));
}

/// A VS Code task is a row of the panel, not a chat an agent can ask after.
#[test]
fn a_vscode_task_is_not_on_the_board() {
    let f = case("board-task");
    let mut task = session_row("Package", "p");
    task["kind"] = json!("task");
    f.overlay(std::process::id(), 2_000, vec![session_row("A", "p"), task]);
    let a = ok(&f, "chat_board", json!({}));
    assert_eq!(a["chats"].as_array().unwrap().len(), 1);
    assert_eq!(a["chats"][0]["title"], "A");
}

#[test]
fn no_snapshot_is_an_empty_board_and_not_an_error() {
    let f = case("board-none");
    for tool in ["chat_board", "usage"] {
        let a = ok(&f, tool, json!({}));
        assert_eq!(
            a["note"], "No board yet: the overlay has never run. Start it with chatoverlay.",
            "{tool}"
        );
        assert_eq!(a["snapshot"]["overlayRunning"], false);
        assert_eq!(a["snapshot"]["at"], Value::Null);
    }
    let a = ok(&f, "chat_board", json!({}));
    assert_eq!(a["chats"], json!([]));
}

#[test]
fn a_newer_schema_is_noted_and_read_as_far_as_it_matches() {
    let f = case("board-schema");
    let mut doc = overlay_doc(std::process::id(), 1_000, vec![session_row("A", "p")]);
    doc["schema"] = json!(2);
    f.write_json("overlay.json", &doc);
    let a = ok(&f, "chat_board", json!({}));
    assert!(a["note"].as_str().unwrap().contains("newer version"), "{a}");
    assert_eq!(a["chats"][0]["title"], "A");
    assert_eq!(a["snapshot"]["overlayRunning"], true);
}

#[test]
fn a_snapshot_that_will_not_read_is_an_error() {
    let f = case("board-bad");
    f.write("overlay.json", "{ not json");
    let e = fails(&f, "chat_board", json!({}));
    assert!(e.contains("overlay.json"), "{e}");
    f.write("overlay.json", "[1, 2]");
    assert!(fails(&f, "usage", json!({})).contains("overlay.json"));
}

#[test]
fn usage_lists_each_provider_with_the_why() {
    let f = case("usage");
    f.overlay(std::process::id(), 2_000, vec![session_row("A", "p")]);
    let a = ok(&f, "usage", json!({}));
    assert!(a.get("chats").is_none());
    assert_eq!(a["why"], "live usage asks the network");
    assert_eq!(a["usage"].as_array().unwrap().len(), 2);
    assert_eq!(a["usage"][0]["windows"][0]["label"], "5h");
    assert_eq!(a["usage"][0]["windows"][0]["percent"], 13);
    assert_eq!(a["usage"][1]["provider"], "Copilot");
    assert_eq!(a["usage"][1]["stale"], true);
    assert_eq!(a["usage"][1]["why"], "gh gave no answer in 20 s");
    assert_eq!(a["usage"][1]["windows"], json!([]));
    assert_eq!(a["snapshot"]["overlayRunning"], true);
}

// ---------------------------------------------------------------- the index

fn index_fixture(case_name: &str) -> Fixture {
    let f = case(case_name);
    let mut hidden = Chat::new(
        "claude",
        "h",
        "Hidden build chat",
        "2026-11-20T09:00:00.0000000+09:00",
    );
    hidden.hidden = true;
    let mut first = Chat::new(
        "claude",
        "f",
        "Plain title",
        "2026-11-04T09:00:00.0000000+09:00",
    );
    first.first = &["alpha", "the needle is here"];
    first.last = &["closing words"];
    let mut dir = Chat::new(
        "claude",
        "d",
        "Build docs",
        "2026-11-03T09:00:00.0000000+09:00",
    );
    dir.cwd = "D:\\work\\alpha\\";
    dir.group = "d---work-alpha";
    let mut nowhere = Chat::new("claude", "n", "Build no date", "");
    nowhere.group = "grp-n";
    let mut uni = Chat::new(
        "codex",
        "u",
        "ÉCOLE Build",
        "2026-11-02T09:00:00.0000000+09:00",
    );
    uni.cwd = "/home/me/école";
    write_index(
        &f,
        &[
            Chat::new(
                "claude",
                "a",
                "Fix the Build",
                "2026-11-05T16:34:40.8190000+09:00",
            ),
            hidden,
            Chat::new("claude", "e1", "", "2026-11-25T09:00:00.0000000+09:00"),
            Chat::new(
                "claude",
                "e2",
                "(empty)",
                "2026-11-26T09:00:00.0000000+09:00",
            ),
            first,
            dir,
            nowhere,
            uni,
            Chat::new(
                "copilot",
                "c",
                "Copilot build",
                "2026-11-10T09:00:00.0000000+09:00",
            ),
            // the same date as "b2": the index's order is kept
            Chat::new(
                "claude",
                "b1",
                "Tie build",
                "2026-11-15T09:00:00.0000000+09:00",
            ),
            Chat::new(
                "claude",
                "b2",
                "Tie build too",
                "2026-11-15T09:00:00.0000000+09:00",
            ),
            Chat::new(
                "claude",
                "z",
                "Newest build",
                "2026-12-01T09:00:00.0000000+09:00",
            ),
        ],
    );
    f
}

#[test]
fn find_chats_matches_every_word_newest_first_with_no_date_last() {
    let f = index_fixture("find-basic");
    let a = ok(&f, "find_chats", json!({ "query": "build" }));
    // hidden, untitled and "(empty)" ones are out; Z, the ties, copilot, a,
    // the directory one, the unicode one, and the dateless one last
    assert_eq!(ids(&a["chats"]), ["z", "b1", "b2", "c", "a", "d", "u", "n"]);
    assert_eq!(a["total"], 8);
    assert!(a["indexAt"].is_string());
    let z = &a["chats"][0];
    assert_eq!(z["title"], "Newest build");
    assert_eq!(z["provider"], "claude");
    assert_eq!(z["hidden"], false);
    assert_eq!(z["path"], "C:\\logs\\z.jsonl");
    assert_eq!(secs(&z["when"]), 1_796_083_200);
    assert_eq!(a["chats"][7]["when"], Value::Null);
    // two words, both needed, in any case, one of them from a preview
    let a = ok(&f, "find_chats", json!({ "query": "  NEEDLE   plain " }));
    assert_eq!(ids(&a["chats"]), ["f"]);
    let a = ok(&f, "find_chats", json!({ "query": "needle absent" }));
    assert_eq!(a["total"], 0);
    assert_eq!(a["chats"], json!([]));
    // the last previews are searched too
    assert_eq!(
        ids(&ok(&f, "find_chats", json!({ "query": "closing" }))["chats"]),
        ["f"]
    );
    // Unicode lowercase on both sides
    assert_eq!(
        ids(&ok(&f, "find_chats", json!({ "query": "école" }))["chats"]),
        ["u"]
    );
}

#[test]
fn find_chats_names_the_project_from_the_folder_else_the_group() {
    let f = index_fixture("find-project");
    let a = ok(&f, "find_chats", json!({ "query": "build" }));
    let by = |id: &str| {
        a["chats"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        by("d")["project"],
        "alpha",
        "a trailing separator is not a segment"
    );
    assert_eq!(by("d")["cwd"], "D:\\work\\alpha\\");
    assert_eq!(by("u")["project"], "école", "either separator");
    assert_eq!(by("n")["project"], "grp-n", "no folder: the group");
    assert_eq!(by("n")["cwd"], Value::Null);
}

#[test]
fn find_chats_limits_filters_by_provider_and_shows_hidden_on_asking() {
    let f = index_fixture("find-filters");
    let a = ok(&f, "find_chats", json!({ "query": "build", "limit": 2 }));
    assert_eq!(ids(&a["chats"]), ["z", "b1"]);
    assert_eq!(a["total"], 8, "total counts before the limit");
    let a = ok(
        &f,
        "find_chats",
        json!({ "query": "build", "provider": "codex" }),
    );
    assert_eq!(ids(&a["chats"]), ["u"]);
    let a = ok(
        &f,
        "find_chats",
        json!({ "query": "build", "provider": "copilot" }),
    );
    assert_eq!(ids(&a["chats"]), ["c"]);
    let a = ok(
        &f,
        "find_chats",
        json!({ "query": "build", "includeHidden": true }),
    );
    assert_eq!(a["total"], 9);
    let h = a["chats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "h")
        .unwrap();
    assert_eq!(h["hidden"], true);
    // null is the same as absent
    let a = ok(
        &f,
        "find_chats",
        json!({ "query": "build", "limit": null, "provider": null }),
    );
    assert_eq!(a["total"], 8);
}

#[test]
fn find_chats_finds_a_gemini_chat_by_its_provider() {
    let f = case("find-gemini");
    let mut g = Chat::new(
        "gemini",
        "a1b2c3d4-e5f6-4789-8abc-ef1234567890",
        "Gemini alpha summary",
        "2026-12-06T09:00:00.0000000+09:00",
    );
    g.cwd = "D:\\work\\proja";
    g.group = "proja";
    write_index(
        &f,
        &[
            g,
            Chat::new(
                "claude",
                "c1",
                "Gemini in a Claude title",
                "2026-12-05T09:00:00.0000000+09:00",
            ),
        ],
    );
    let a = ok(
        &f,
        "find_chats",
        json!({ "query": "gemini", "provider": "gemini" }),
    );
    assert_eq!(ids(&a["chats"]), ["a1b2c3d4-e5f6-4789-8abc-ef1234567890"]);
    assert_eq!(a["chats"][0]["provider"], "gemini");
    assert_eq!(a["chats"][0]["project"], "proja");
    let a = ok(&f, "find_chats", json!({ "query": "gemini" }));
    assert_eq!(a["total"], 2);
}

#[test]
fn find_chats_finds_an_antigravity_chat_by_its_provider() {
    let f = case("find-antigravity");
    let mut g = Chat::new(
        "antigravity",
        "6d758741-54bb-442e-98da-4c04cf254459",
        "Antigravity alpha summary",
        "2026-12-06T09:00:00.0000000+09:00",
    );
    g.cwd = "D:\\work\\proja";
    g.group = "proja";
    write_index(
        &f,
        &[
            g,
            Chat::new(
                "claude",
                "c1",
                "Antigravity in a Claude title",
                "2026-12-05T09:00:00.0000000+09:00",
            ),
        ],
    );
    let a = ok(
        &f,
        "find_chats",
        json!({ "query": "antigravity", "provider": "antigravity" }),
    );
    assert_eq!(ids(&a["chats"]), ["6d758741-54bb-442e-98da-4c04cf254459"]);
    assert_eq!(a["chats"][0]["provider"], "antigravity");
    assert_eq!(a["chats"][0]["project"], "proja");
    let a = ok(&f, "find_chats", json!({ "query": "antigravity" }));
    assert_eq!(a["total"], 2);
}

#[test]
fn find_chats_answers_empty_with_no_index() {
    let f = case("find-none");
    let a = ok(&f, "find_chats", json!({ "query": "anything" }));
    assert_eq!(a, json!({ "indexAt": null, "total": 0, "chats": [] }));
}

// ---------------------------------------------------------------- the queue

fn job(id: &str, seq: i64, state: &str, created: &str) -> Value {
    json!({
        "v": 1, "id": id, "seq": seq, "provider": "claude", "sessionId": "s",
        "title": format!("Title {id}"), "cwd": "c:\\work", "kind": "prompt",
        "promptFile": format!("#{seq} {id}.md"), "notBefore": null, "state": state,
        "deferUntil": null, "deferWhy": null,
        "createdAt": created, "startedAt": null, "endedAt": null, "result": null,
    })
}

const HEADER: &str = "<!-- chatq: prompt for 'x' (claude). Everything after this comment is sent as it is when the limit resets. -->\n\n";

fn queue_fixture(case_name: &str) -> Fixture {
    let f = case(case_name);
    let mut jobs = vec![
        job("j1", 1, "queued", "2026-11-29T05:00:01.0000000Z"),
        job("j2", 2, "running", "2026-11-29T05:00:02.0000000Z"),
        job("j3", 3, "needs-input", "2026-11-29T05:00:03.0000000Z"),
        job("j4", 4, "done", "2026-11-29T05:00:04.0000000Z"),
        job("j5", 5, "failed", "2026-11-29T05:00:05.0000000Z"),
        job("j6", 6, "skipped", "2026-11-29T05:00:06.0000000Z"),
    ];
    jobs[0]["notBefore"] = json!("2026-12-05T01:00:00.0000000Z");
    jobs[0]["deferUntil"] = json!("2026-12-05T02:00:00.0000000Z");
    jobs[0]["deferWhy"] = json!("limit");
    jobs[1]["startedAt"] = json!("2026-11-29T05:10:00.0000000Z");
    jobs[3]["endedAt"] = json!("2026-11-29T06:00:00.0000000Z");
    jobs[3]["result"] =
        json!({ "kind": "done", "reason": null, "excerpt": "e".repeat(400), "turns": 4 });
    jobs[4]["result"] = json!({ "kind": "failed", "reason": "chatq error", "excerpt": "short" });
    jobs[5]["result"] = json!({ "kind": "skipped", "reason": "answered in the chat" });
    jobs[2]["promptFile"] = json!("../outside.md");
    jobs[4]["promptFile"] = json!("#5 gone.md");
    jobs[5]["promptFile"] = Value::Null;
    for j in &jobs {
        f.write_json(&format!("queue/{}.json", j["id"].as_str().unwrap()), j);
    }
    // a prompt with a byte-order mark, one over 300 characters, one plain
    let mut bom = b"\xEF\xBB\xBF".to_vec();
    bom.extend(format!("{HEADER}한글 prompt").into_bytes());
    f.write("queue/#1 j1.md", bom);
    f.write("queue/#2 j2.md", format!("{HEADER}{}", "p".repeat(400)));
    f.write("queue/#4 j4.md", format!("{HEADER}done prompt\r\nline two"));
    // the file a promptFile of "../outside.md" would reach
    f.write("outside.md", "never read");
    f
}

fn jobs_ids(a: &Value) -> Vec<String> {
    a["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["id"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn queue_list_lists_the_open_jobs_and_all_on_asking() {
    let f = queue_fixture("queue-states");
    let a = ok(&f, "queue_list", json!({}));
    // the panel's own open set: a failed job is the one that needs a look
    assert_eq!(a["total"], 4);
    assert_eq!(jobs_ids(&a), ["j1", "j2", "j3", "j5"]);
    let order: Vec<String> = chatq_core::jobs::get_jobs(
        &f.data("queue"),
        chatq_core::time::Flavour::Desktop,
        chatq_core::time::Zone::Local,
    )
    .iter()
    .filter(|j| chatq_core::jobs::state_in(j, &["queued", "running", "needs-input", "failed"]))
    .map(|j| j["id"].as_str().unwrap().to_string())
    .collect();
    assert_eq!(jobs_ids(&a), order, "the queue's own order");
    let all = ok(&f, "queue_list", json!({ "all": true }));
    assert_eq!(all["total"], 6);
    assert_eq!(jobs_ids(&all).len(), 6);
    let two = ok(&f, "queue_list", json!({ "all": true, "limit": 2 }));
    assert_eq!(two["total"], 6, "total counts before the limit");
    assert_eq!(two["jobs"].as_array().unwrap().len(), 2);
}

#[test]
fn queue_list_gives_each_jobs_fields_times_and_result() {
    let f = queue_fixture("queue-fields");
    let a = ok(&f, "queue_list", json!({ "all": true }));
    let by = |id: &str| {
        a["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["id"] == id)
            .unwrap()
            .clone()
    };
    let j1 = by("j1");
    assert_eq!(j1["number"], 1);
    assert_eq!(j1["state"], "queued");
    assert_eq!(j1["provider"], "claude");
    assert_eq!(j1["title"], "Title j1");
    assert_eq!(j1["cwd"], "c:\\work");
    assert_eq!(j1["kind"], "prompt");
    assert_eq!(
        j1["prompt"], "한글 prompt",
        "BOM and the header comment are not the prompt"
    );
    assert_eq!(secs(&j1["notBefore"]), 1_796_432_400);
    assert_eq!(secs(&j1["deferUntil"]), 1_796_436_000);
    assert_eq!(j1["deferWhy"], "limit");
    assert_eq!(secs(&j1["createdAt"]), 1_795_928_401);
    assert_eq!(j1["startedAt"], Value::Null);
    assert_eq!(j1["result"], Value::Null);
    let p2 = by("j2")["prompt"].as_str().unwrap().to_string();
    assert_eq!(p2.chars().count(), 301);
    assert!(p2.ends_with("p…"));
    assert_eq!(secs(&by("j2")["startedAt"]), 1_795_929_000);
    let j4 = by("j4");
    assert_eq!(j4["prompt"], "done prompt\r\nline two");
    let r = &j4["result"];
    assert_eq!(r["kind"], "done");
    assert_eq!(r["reason"], Value::Null);
    assert_eq!(r["excerpt"].as_str().unwrap().chars().count(), 301);
    assert!(r.get("turns").is_none(), "only kind, reason and excerpt");
    assert_eq!(
        by("j5")["result"],
        json!({ "kind": "failed", "reason": "chatq error", "excerpt": "short" })
    );
    assert_eq!(by("j6")["result"]["excerpt"], Value::Null);
    // no prompt: a path for a name, a file that is gone, no name at all
    assert_eq!(by("j3")["prompt"], Value::Null);
    assert_eq!(by("j5")["prompt"], Value::Null);
    assert_eq!(by("j6")["prompt"], Value::Null);
}

#[test]
fn queue_list_with_no_queue_folder_is_an_empty_list() {
    let f = case("queue-none");
    assert_eq!(
        ok(&f, "queue_list", json!({})),
        json!({ "total": 0, "jobs": [] })
    );
}

#[test]
fn a_queue_that_is_there_and_will_not_list_is_an_error_and_not_an_empty_list() {
    // a file where the folder should be: it exists, and reading it as a
    // folder fails with something other than "not found"
    let f = case("queue-unreadable");
    f.write("queue", "not a folder");
    for (tool, args) in [
        ("queue_list", json!({})),
        ("job_log", json!({ "job": "1" })),
    ] {
        let e = fails(&f, tool, args);
        assert!(e.starts_with("data/queue cannot be read"), "{tool}: {e}");
    }
}

fn log_line(text: &str) -> String {
    json!({ "type": "assistant", "message": { "content": [{ "type": "text", "text": text }] } })
        .to_string()
}

#[test]
fn job_log_gives_the_last_entries_and_how_many_came_before() {
    let f = queue_fixture("log-last");
    let mut lines = vec![json!({ "type": "system", "subtype": "init", "session_id": "s", "model": "m", "permissionMode": "auto", "claude_code_version": "1" }).to_string()];
    for i in 0..38 {
        lines.push(log_line(&format!("reply {i}")));
    }
    lines.push(log_line(&"w".repeat(3000)));
    lines.push(
        json!({ "type": "result", "subtype": "success", "num_turns": 3, "duration_ms": 3_723_000 })
            .to_string(),
    );
    // a user line is not an entry
    lines.insert(2, "{\"type\":\"user\",\"x\":1}".into());
    f.write("logs/j4.jsonl", lines.join("\n") + "\n");
    let a = ok(&f, "job_log", json!({ "job": "j4" }));
    assert_eq!(a["id"], "j4");
    assert_eq!(a["number"], 4);
    assert_eq!(a["state"], "done");
    let e = a["entries"].as_array().unwrap();
    assert_eq!(e.len(), 30);
    assert_eq!(a["more"], 11, "41 entries, the last 30 kept");
    assert_eq!(e[0]["text"], "reply 10");
    assert_eq!(e[0]["type"], "text");
    assert_eq!(e[28]["text"].as_str().unwrap().chars().count(), 2001);
    assert!(e[28]["text"].as_str().unwrap().ends_with('…'));
    assert_eq!(e[29]["type"], "result");
    assert_eq!(e[29]["text"], "success \u{b7} 3 turns \u{b7} 01:02:03");
    let a = ok(&f, "job_log", json!({ "job": "j4", "last": 1 }));
    assert_eq!(a["entries"].as_array().unwrap().len(), 1);
    assert_eq!(a["more"], 40);
    let a = ok(&f, "job_log", json!({ "job": "j4", "last": 200 }));
    assert_eq!(a["entries"].as_array().unwrap().len(), 41);
    assert_eq!(a["more"], 0);
    assert_eq!(a["entries"][0]["type"], "init");
}

#[test]
fn job_log_finds_a_job_by_id_or_number_and_says_when_there_is_none() {
    let f = queue_fixture("log-find");
    f.write("logs/j2.jsonl", log_line("hello") + "\n");
    for key in ["j2", "2", "#2", " 2 "] {
        let a = ok(&f, "job_log", json!({ "job": key }));
        assert_eq!(a["id"], "j2", "{key}");
        assert_eq!(a["entries"][0]["text"], "hello");
    }
    // a job whose log is not there has no entries
    let a = ok(&f, "job_log", json!({ "job": "j1" }));
    assert_eq!(a["entries"], json!([]));
    assert_eq!(a["more"], 0);
    // the id is exact
    assert_eq!(
        fails(&f, "job_log", json!({ "job": "J2x" })),
        "No queued job J2x. queue_list lists them."
    );
    assert_eq!(
        fails(&f, "job_log", json!({ "job": "99" })),
        "No queued job 99. queue_list lists them."
    );
    assert_eq!(
        fails(&f, "job_log", json!({ "job": "../logs/j2" })),
        "No queued job ../logs/j2. queue_list lists them."
    );
}

#[test]
fn a_number_two_jobs_hold_names_the_open_one_else_the_newest() {
    let f = case("log-seq");
    f.write_json(
        "queue/old.json",
        &job("old", 1, "done", "2026-11-01T00:00:00.0000000Z"),
    );
    f.write_json(
        "queue/new.json",
        &job("new", 1, "skipped", "2026-11-02T00:00:00.0000000Z"),
    );
    assert_eq!(ok(&f, "job_log", json!({ "job": "1" }))["id"], "new");
    f.write_json(
        "queue/open.json",
        &job("open", 1, "queued", "2026-10-01T00:00:00.0000000Z"),
    );
    assert_eq!(ok(&f, "job_log", json!({ "job": "1" }))["id"], "open");
    // the id still names its own
    assert_eq!(ok(&f, "job_log", json!({ "job": "old" }))["id"], "old");
}

#[test]
fn a_failed_job_is_named_by_its_number_before_a_newer_finished_one() {
    let f = case("log-seq-failed");
    f.write_json(
        "queue/bad.json",
        &job("bad", 1, "failed", "2026-11-01T00:00:00.0000000Z"),
    );
    f.write_json(
        "queue/later.json",
        &job("later", 1, "done", "2026-11-02T00:00:00.0000000Z"),
    );
    assert_eq!(ok(&f, "job_log", json!({ "job": "#1" }))["id"], "bad");
}

// ---------------------------------------------------------------- arguments

#[test]
fn bad_arguments_are_an_error_naming_the_argument() {
    let f = case("args");
    f.overlay(std::process::id(), 1_000, vec![]);
    let long = "q".repeat(201);
    let cases: Vec<(&str, Value, &str)> = vec![
        ("chat_board", json!({ "x": 1 }), "unknown argument \"x\""),
        ("usage", json!({ "all": true }), "unknown argument \"all\""),
        ("find_chats", json!({}), "query is required"),
        ("find_chats", json!({ "query": null }), "query is required"),
        (
            "find_chats",
            json!({ "query": 5 }),
            "query must be a string",
        ),
        (
            "find_chats",
            json!({ "query": "   " }),
            "query must be 1 to 200 characters",
        ),
        (
            "find_chats",
            json!({ "query": long }),
            "query must be 1 to 200 characters",
        ),
        (
            "find_chats",
            json!({ "query": "a", "provider": "opencode" }),
            "provider must be one of claude, codex, copilot, gemini, antigravity, copilotcli",
        ),
        (
            "find_chats",
            json!({ "query": "a", "provider": 3 }),
            "provider must be one of",
        ),
        (
            "find_chats",
            json!({ "query": "a", "limit": 0 }),
            "limit must be an integer from 1 to 100",
        ),
        (
            "find_chats",
            json!({ "query": "a", "limit": 101 }),
            "limit must be an integer from 1 to 100",
        ),
        (
            "find_chats",
            json!({ "query": "a", "limit": "5" }),
            "limit must be an integer",
        ),
        (
            "find_chats",
            json!({ "query": "a", "limit": 1.5 }),
            "limit must be an integer",
        ),
        (
            "find_chats",
            json!({ "query": "a", "includeHidden": "yes" }),
            "includeHidden must be true or false",
        ),
        (
            "find_chats",
            json!({ "query": "a", "extra": 1 }),
            "unknown argument \"extra\"",
        ),
        (
            "queue_list",
            json!({ "all": 1 }),
            "all must be true or false",
        ),
        (
            "queue_list",
            json!({ "limit": 0 }),
            "limit must be an integer from 1 to 200",
        ),
        (
            "queue_list",
            json!({ "limit": 201 }),
            "limit must be an integer from 1 to 200",
        ),
        (
            "queue_list",
            json!({ "limit": [] }),
            "limit must be an integer",
        ),
        (
            "queue_list",
            json!({ "nope": true }),
            "unknown argument \"nope\"",
        ),
        ("job_log", json!({}), "job is required"),
        ("job_log", json!({ "job": 3 }), "job must be a string"),
        (
            "job_log",
            json!({ "job": "" }),
            "job must be 1 to 200 characters",
        ),
        (
            "job_log",
            json!({ "job": "1", "last": 0 }),
            "last must be an integer from 1 to 200",
        ),
        (
            "job_log",
            json!({ "job": "1", "last": 201 }),
            "last must be an integer from 1 to 200",
        ),
        (
            "job_log",
            json!({ "job": "1", "last": true }),
            "last must be an integer",
        ),
        (
            "job_log",
            json!({ "job": "1", "x": 1 }),
            "unknown argument \"x\"",
        ),
        ("chat_board", json!([1]), "arguments must be an object"),
        ("queue_list", json!("all"), "arguments must be an object"),
    ];
    for (tool, args, want) in cases {
        let e = fails(&f, tool, args.clone());
        assert!(e.contains(want), "{tool} {args}: {e}");
    }
    // none at all, or null, is no arguments
    let o = tools::call(&f.ctx(), "chat_board", None, now()).unwrap();
    assert!(!o.is_error);
    let o = tools::call(&f.ctx(), "queue_list", Some(&Value::Null), now()).unwrap();
    assert!(!o.is_error);
}

#[test]
fn no_such_tool_is_none() {
    let f = case("no-tool");
    assert!(tools::call(&f.ctx(), "delete_chat", Some(&json!({})), now()).is_none());
}

// ---------------------------------------------------------------- the root

#[test]
fn a_root_with_no_data_folder_answers_every_tool_with_the_install_hint() {
    let f = empty_case("no-root");
    let want = format!(
        "chatq was not found at {}. Install it (VS Code: the Cyberdeck Mk.5 extension; or install.ps1), or set the chatq folder in this extension's settings.",
        f.root_str()
    );
    for (tool, args) in [
        ("chat_board", json!({})),
        ("usage", json!({})),
        ("find_chats", json!({ "query": "a" })),
        ("queue_list", json!({})),
        ("job_log", json!({ "job": "1" })),
        // even a call that is wrong: the reason that matters is the install
        ("find_chats", json!({})),
    ] {
        assert_eq!(fails(&f, tool, args), want, "{tool}");
    }
}

// ---------------------------------------------------------------- a panic

#[test]
fn a_panic_in_a_call_is_its_error_and_the_next_call_goes_on() {
    let o = tools::guarded(|| -> Result<Value, String> { panic!("boom") });
    assert_eq!(
        o,
        tools::Outcome {
            text: "chatq-mcp failed: boom".into(),
            is_error: true
        }
    );
    let n = 7;
    let o = tools::guarded(|| -> Result<Value, String> { panic!("boom {n}") });
    assert_eq!(o.text, "chatq-mcp failed: boom 7");
    let o = tools::guarded(|| Ok(json!({ "fine": 1 })));
    assert_eq!(
        o,
        tools::Outcome {
            text: "{\"fine\":1}".into(),
            is_error: false
        }
    );
}

// ---------------------------------------------------------------- the listing

#[test]
fn the_listing_is_the_manifests_and_every_tool_says_it_only_reads() {
    let list = tools::list();
    let tools = list.as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["chat_board", "usage", "find_chats", "queue_list", "job_log"]
    );
    for t in tools {
        assert_eq!(
            t["annotations"],
            json!({ "readOnlyHint": true, "destructiveHint": false, "openWorldHint": false })
        );
        assert_eq!(t["inputSchema"]["type"], "object");
        assert_eq!(t["inputSchema"]["additionalProperties"], false);
        assert!(!t["description"].as_str().unwrap().is_empty());
    }
    // blank text is no query or job to the server, so the schema says so too
    // (a `minLength` of 1 would pass "   ")
    for (i, name) in [(2, "query"), (4, "job")] {
        let p = &tools[i]["inputSchema"]["properties"][name];
        assert_eq!(p["pattern"], "\\S", "{name}");
        assert!(p.get("minLength").is_none(), "{name}");
    }
    assert_eq!(tools[2]["inputSchema"]["required"], json!(["query"]));
    assert_eq!(tools[4]["inputSchema"]["required"], json!(["job"]));
    assert_eq!(
        tools[2]["inputSchema"]["properties"]["provider"]["enum"],
        json!([
            "claude",
            "codex",
            "copilot",
            "gemini",
            "antigravity",
            "copilotcli"
        ])
    );
    // native/overlay/mcp/manifest.json lists the same five, in the same words
    let manifest: Value = serde_json::from_str(include_str!("../manifest.json")).unwrap();
    let listed: Vec<(String, String)> = tools
        .iter()
        .map(|t| {
            (
                t["name"].as_str().unwrap().into(),
                t["description"].as_str().unwrap().into(),
            )
        })
        .collect();
    let packed: Vec<(String, String)> = manifest["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["name"].as_str().unwrap().into(),
                t["description"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(listed, packed);
}
