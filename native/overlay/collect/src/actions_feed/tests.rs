//! Made-up chats, their lines shaped as Claude Code writes them.

use super::*;
use crate::types::{Entry, Seams, TextEntry, TextState};
use chrono::{Duration, SecondsFormat, Utc};

mod copilot_chat;
mod dialects;

const MIN: i64 = 60_000;

fn use_line(id: &str, name: &str, input: Value) -> String {
    json!({ "parentUuid": "p", "isSidechain": false, "type": "assistant",
        "message": { "role": "assistant",
            "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } })
    .to_string()
}

fn result_line(id: &str, at: Instant, text: &str, extra: Value, error: bool) -> String {
    let mut o = json!({ "parentUuid": "p", "type": "user",
        "message": { "role": "user", "content": [
            { "tool_use_id": id, "type": "tool_result", "content": text, "is_error": error }] },
        "timestamp": at.to_rfc3339_opts(SecondsFormat::Millis, true) });
    if !extra.is_null() {
        o["toolUseResult"] = extra;
    }
    o.to_string()
}

/// A call and its good result, two lines.
fn call(id: &str, name: &str, input: Value, at: Instant, extra: Value) -> String {
    format!(
        "{}\n{}\n",
        use_line(id, name, input),
        result_line(id, at, "ok", extra, false)
    )
}

fn bash(id: &str, at: Instant, command: &str, extra: Value) -> String {
    call(id, "Bash", json!({ "command": command }), at, extra)
}

fn edit(id: &str, at: Instant, path: &str) -> String {
    call(
        id,
        "Edit",
        json!({ "file_path": path, "old_string": "a", "new_string": "b" }),
        at,
        json!({ "filePath": path }),
    )
}

fn append(path: &Path, text: &str) {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

/// Long enough for a later file or folder to carry a later time.
fn tick() {
    std::thread::sleep(std::time::Duration::from_millis(30));
}

struct Rig {
    dir: PathBuf,
    env: Env,
    feed: Feed,
    now: Instant,
    mono: i64,
    live: Vec<Entry>,
    /// the other providers' chats
    also: Vec<Live>,
    texts: TextState,
    titles: Vec<(String, String)>,
}

impl Rig {
    /// A host started an hour ago.
    fn new(name: &str) -> Rig {
        let dir = crate::host::test_data().join(format!("collect-feed-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let env = Env {
            claude_home: dir.join("claude"),
            user_home: PathBuf::from("C:/Users/pat"),
            ..Env::real(Flavour::Core)
        };
        let now = Utc::now();
        let feed = Feed {
            start: Some((now - Duration::hours(1)).timestamp_millis()),
            // the tests' own files may lie under the system's
            temp: Some(dir.join("temp")),
            ..Feed::default()
        };
        Rig {
            dir,
            env,
            feed,
            now,
            mono: 0,
            live: Vec::new(),
            also: Vec::new(),
            texts: TextState::default(),
            titles: Vec::new(),
        }
    }

    /// A running chat whose process started `ago` minutes back.
    fn chat(&mut self, sid: &str, cwd: &str, ago: i64) -> PathBuf {
        let path = self
            .dir
            .join("claude/projects/p")
            .join(format!("{sid}.jsonl"));
        append(&path, "");
        let started = self.now.timestamp_millis() - ago * MIN;
        self.live.push(
            serde_json::from_value(
                json!({ "Pid": 7, "SessionId": sid, "Cwd": cwd, "StartedAt": started }),
            )
            .unwrap(),
        );
        self.texts.text.insert(
            sid,
            TextEntry {
                path: Some(path.clone()),
                ..TextEntry::default()
            },
        );
        self.titles.push((sid.into(), format!("title of {sid}")));
        path
    }

    fn ago(&self, minutes: i64) -> Instant {
        self.now - Duration::minutes(minutes)
    }

    /// A pass, 2 s after the last, and its snapshot stamped.
    fn pass(&mut self) -> Value {
        self.mono += 2000;
        let mut p = Pass::start(self.now, self.env.zone);
        p.mono_ms = self.mono;
        let seams = Seams::real();
        let mut live = crate::live_chats::claude(&self.live, &self.texts, &seams, &self.env);
        live.extend(self.also.iter().cloned());
        self.feed.read(&live, &p, &self.env);
        let rows: Vec<Value> = self
            .titles
            .iter()
            .map(|(sid, title)| {
                json!({ "key": format!("s:{sid}"), "kind": "session", "sessionId": sid,
                    "title": title })
            })
            .collect();
        let mut snap = json!({ "rows": rows });
        self.feed.stamp(&mut snap, self.now, self.env.zone);
        snap
    }
}

fn picks(snap: &Value) -> Vec<(String, String, String)> {
    snap["pickups"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            let s = |k: &str| p[k].as_str().unwrap().to_string();
            (s("id"), s("verb"), s("what"))
        })
        .collect()
}

fn verbs(snap: &Value) -> Vec<String> {
    picks(snap)
        .into_iter()
        .map(|(_, v, w)| format!("{v} {w}"))
        .collect()
}

fn same(snap: &Value, row: usize) -> &Value {
    &snap["rows"][row]["sameFile"]
}

#[test]
fn each_verb_is_logged_oldest_first_and_the_red_ones_marked() {
    let mut r = Rig::new("verbs");
    let t = r.chat("a", "C:\\w\\shop", 120);
    let commit = json!({ "gitOperation": { "commit": { "sha": "abc1234", "kind": "committed" } } });
    let push = json!({ "gitOperation": { "push": { "branch": "main" } } });
    let lines = [
        bash(
            "c1",
            r.ago(9),
            "git commit -am \"fix  checkout rounding\n\nbody\"",
            commit,
        ),
        bash("c2", r.ago(8), "git push origin main", push.clone()),
        bash("c3", r.ago(7), "git push --force-with-lease", push),
        call(
            "c4",
            "Write",
            json!({ "file_path": "C:\\w\\shop\\docs\\theme.md", "content": "x" }),
            r.ago(6),
            json!({ "type": "create" }),
        ),
        call(
            "c5",
            "Write",
            json!({ "file_path": "C:/Users/pat/notes/todo.md", "content": "x" }),
            r.ago(5),
            json!({ "type": "create" }),
        ),
        edit("c6", r.ago(4), "C:\\Users\\pat\\notes\\TODO.md"),
        bash("c7", r.ago(3), "rm -rf build dist out", json!({})),
        bash("c8", r.ago(2), "npm i left-pad lodash", json!({})),
        // nobody's news: an overwrite, a temporary file, Claude's own notes
        call(
            "c9",
            "Write",
            json!({ "file_path": "C:\\w\\shop\\a.txt", "content": "x" }),
            r.ago(2),
            json!({ "type": "update" }),
        ),
        edit(
            "c10",
            r.ago(2),
            "C:\\Users\\pat\\AppData\\Local\\Temp\\s\\x.py",
        ),
        edit(
            "c11",
            r.ago(2),
            &r.env
                .claude_home
                .join("projects/p/memory/m.md")
                .to_string_lossy(),
        ),
    ];
    append(&t, &lines.concat());
    let snap = r.pass();
    assert_eq!(
        verbs(&snap),
        [
            "committed fix checkout rounding",
            "pushed main",
            "forcePushed main",
            "created docs/theme.md",
            "outside ~/notes/todo.md",
            "deleted build +2",
            "installed left-pad +1",
        ]
    );
    let red: Vec<bool> = snap["pickups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["red"].as_bool().unwrap())
        .collect();
    assert_eq!(red, [false, false, true, false, true, true, true]);
    let first = &snap["pickups"][0];
    assert_eq!(first["key"], "s:a");
    assert_eq!(first["at"], r.ago(9).timestamp_millis());
    assert_eq!(r.pass()["pickups"], snap["pickups"], "stable");
}

#[test]
fn a_failed_call_an_unanswered_one_and_a_replayed_one_are_not_counted_twice() {
    let mut r = Rig::new("failed");
    let t = r.chat("a", "C:\\w", 120);
    let good = bash("c2", r.ago(5), "rm b", json!({}));
    let lines = [
        use_line("c1", "Bash", json!({ "command": "rm a" })) + "\n",
        result_line("c1", r.ago(6), "Exit code 1", json!("Error"), true) + "\n",
        good.clone(),
        good,
        json!({ "type": "api-request-blob", "message": { "content": [
            { "type": "tool_use", "id": "c3", "name": "Bash", "input": { "command": "rm c" } }] } })
        .to_string()
            + "\n",
        result_line("c3", r.ago(4), "ok", json!({}), false) + "\n",
        use_line("c4", "Bash", json!({ "command": "rm d" })) + "\n",
        "not json but \"tool_use_id\"\n".into(),
    ];
    append(&t, &lines.concat());
    assert_eq!(verbs(&r.pass()), ["deleted b"]);
    // the answer comes later
    append(
        &t,
        &(result_line("c4", r.ago(1), "ok", json!({}), false) + "\n"),
    );
    assert_eq!(verbs(&r.pass()), ["deleted b", "deleted d"]);
}

#[test]
fn a_half_written_line_waits_and_a_shrunk_file_is_read_anew() {
    let mut r = Rig::new("half");
    let t = r.chat("a", "C:\\w", 120);
    let text = bash("c1", r.ago(5), "rm a # the longer of the two", json!({}));
    let (head, tail) = text.split_at(text.len() - 20);
    append(&t, head);
    assert_eq!(r.pass().get("pickups"), None);
    append(&t, tail);
    assert_eq!(verbs(&r.pass()), ["deleted a"]);
    std::fs::write(&t, bash("c2", r.ago(4), "rm b", json!({}))).unwrap();
    assert_eq!(verbs(&r.pass()), ["deleted a", "deleted b"]);
}

#[test]
fn agents_and_workflow_agents_calls_are_the_parents() {
    let mut r = Rig::new("agents");
    let t = r.chat("a", "C:\\w", 120);
    let dir = session_dir(&t).join("subagents");
    // an agent's transcript has no toolUseResult: git's own words are read
    let output = "[main 1a2b3c4] Add the thing\n 1 file changed\nTo example.invalid:x/y.git\n \
                  + 1a2b3c4...9f8e7d6 main -> main (forced update)";
    let committed = format!(
        "{}\n{}\n",
        use_line(
            "c1",
            "Bash",
            json!({ "command": "git add -A && git commit -q -F msg && git push" })
        ),
        result_line("c1", r.ago(5), output, Value::Null, false)
    );
    append(&dir.join("agent-one.jsonl"), &committed);
    assert_eq!(
        picks(&r.pass()),
        [
            ("c1".into(), "committed".into(), "Add the thing".into()),
            ("c1#2".into(), "forcePushed".into(), "main".into()),
        ]
    );
    // a workflow's folder made later is found
    tick();
    let made = format!(
        "{}\n{}\n",
        use_line(
            "c2",
            "Write",
            json!({ "file_path": "C:\\w\\n.md", "content": "x" })
        ),
        result_line(
            "c2",
            r.ago(4),
            "File created successfully at: C:\\w\\n.md",
            Value::Null,
            false
        )
    );
    append(&dir.join("workflows/wf_1/agent-two.jsonl"), &made);
    r.mono += LIST_MS;
    let snap = r.pass();
    assert_eq!(
        picks(&snap)[2],
        ("c2".into(), "created".into(), "n.md".into())
    );
    let all = snap["pickups"].as_array().unwrap();
    assert!(all.iter().all(|p| p["key"] == "s:a"));
}

#[test]
fn the_log_starts_with_the_host_and_the_warning_with_the_process() {
    let mut r = Rig::new("limits");
    let (a, b) = (r.chat("a", "C:\\w", 100), r.chat("b", "C:\\w", 100));
    // a's edit: after its process, before the host; b's the same file
    append(&a, &edit("c1", r.ago(90), "C:\\w\\x.rs"));
    append(&a, &bash("c2", r.ago(80), "rm old", json!({})));
    append(&b, &edit("c3", r.ago(70), "c:/w/X.rs"));
    // before the process: nothing
    append(&a, &edit("c4", r.ago(110), "C:\\w\\y.rs"));
    append(&b, &edit("c5", r.ago(5), "C:\\w\\y.rs"));
    let snap = r.pass();
    assert_eq!(snap.get("pickups"), None);
    // each row names the file as its own chat wrote it
    assert_eq!(same(&snap, 0)["file"], "x.rs");
    assert_eq!(same(&snap, 0)["key"], "s:b");
    assert_eq!(same(&snap, 0)["title"], "title of b");
    assert_eq!(same(&snap, 1)["file"], "X.rs");
}

#[test]
fn an_edit_two_hours_old_or_committed_warns_no_more() {
    let mut r = Rig::new("clearing");
    let (a, b) = (r.chat("a", "C:\\w", 400), r.chat("b", "C:\\w", 400));
    append(&a, &edit("c1", r.ago(121), "C:\\w\\old.rs"));
    append(&b, &edit("c2", r.ago(1), "C:\\w\\old.rs"));
    assert!(same(&r.pass(), 1).is_null(), "a's is past 2 hours");
    append(&a, &edit("c3", r.ago(30), "C:\\w\\x.rs"));
    append(&b, &edit("c4", r.ago(20), "C:\\w\\x.rs"));
    assert_eq!(same(&r.pass(), 0)["file"], "x.rs");
    let commit = json!({ "gitOperation": { "commit": { "sha": "abc1234", "kind": "amended" } } });
    // by an agent, read after the chat's own edits: its time is what counts
    append(
        &session_dir(&a).join("subagents/agent-c.jsonl"),
        &bash("c5", r.ago(10), "git commit --amend --no-edit", commit),
    );
    r.mono += LIST_MS;
    let snap = r.pass();
    assert!(same(&snap, 0).is_null() && same(&snap, 1).is_null());
    assert_eq!(verbs(&snap), ["committed "]);
    append(&a, &edit("c6", r.ago(2), "C:\\w\\x.rs"));
    assert_eq!(same(&r.pass(), 1)["key"], "s:a");
}

#[test]
fn the_newest_edit_by_another_wins_then_the_path_then_the_key() {
    let mut r = Rig::new("tie");
    let a = r.chat("a", "C:\\w", 100);
    let b = r.chat("b", "C:\\w", 100);
    let c = r.chat("c", "C:\\w", 100);
    let at = r.ago(10);
    append(&a, &edit("a1", r.ago(9), "C:\\w\\m.rs"));
    append(&a, &edit("a2", r.ago(9), "C:\\w\\n.rs"));
    append(&c, &edit("c1", at, "C:\\w\\n.rs"));
    append(&c, &edit("c2", at, "C:\\w\\m.rs"));
    append(&b, &edit("b1", at, "C:\\w\\m.rs"));
    for _ in 0..3 {
        let snap = r.pass();
        assert_eq!(same(&snap, 0)["file"], "m.rs");
        assert_eq!(same(&snap, 0)["key"], "s:b");
    }
    append(&c, &edit("c3", r.ago(1), "C:\\w\\n.rs"));
    let snap = r.pass();
    assert_eq!(same(&snap, 0)["file"], "n.rs");
    assert_eq!(same(&snap, 0)["key"], "s:c");
}

#[test]
fn a_pass_reads_its_budget_the_newest_transcript_first() {
    let mut r = Rig::new("budget");
    let a = r.chat("a", "C:\\w", 100);
    let b = r.chat("b", "C:\\w", 100);
    let filler = format!("{}\n", "x".repeat(1023)).repeat(5 * 1024);
    append(&a, &filler);
    append(&a, &bash("c1", r.ago(5), "rm a", json!({})));
    tick();
    append(&b, &filler);
    append(&b, &bash("c2", r.ago(4), "rm b", json!({})));
    assert_eq!(verbs(&r.pass()), ["deleted b"]);
    assert_eq!(verbs(&r.pass()), ["deleted a", "deleted b"]);
}

#[test]
fn a_chat_that_ended_is_forgotten_and_its_lines_stay() {
    let mut r = Rig::new("ended");
    let a = r.chat("a", "C:\\w", 100);
    let b = r.chat("b", "C:\\w", 100);
    for i in 0..14 {
        let line = bash(
            &format!("d{i:02}"),
            r.ago(30 - i),
            &format!("rm f{i}"),
            json!({}),
        );
        append(&a, &line);
    }
    append(&a, &edit("a1", r.ago(3), "C:\\w\\x.rs"));
    append(&b, &edit("b1", r.ago(2), "C:\\w\\x.rs"));
    let snap = r.pass();
    assert_eq!(picks(&snap).len(), 12);
    assert_eq!(picks(&snap)[0].2, "f2");
    r.live.remove(0);
    let snap = r.pass();
    assert!(same(&snap, 1).is_null());
    assert_eq!(picks(&snap).len(), 12);
    assert_eq!(r.feed.chats.len(), 1);
}

#[test]
fn a_write_under_the_git_top_is_inside() {
    let mut r = Rig::new("top");
    let repo = r.dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("sub")).unwrap();
    let t = r.chat("a", &repo.join("sub").to_string_lossy(), 100);
    let file = repo.join("root.md").to_string_lossy().into_owned();
    let line = call(
        "c1",
        "Write",
        json!({ "file_path": file, "content": "x" }),
        r.ago(2),
        json!({ "type": "create" }),
    );
    append(&t, &line);
    assert_eq!(verbs(&r.pass()), ["created ../root.md"]);
}

#[test]
fn with_no_host_start_nothing_is_read() {
    let mut r = Rig::new("shadow");
    let t = r.chat("a", "C:\\w", 100);
    append(&t, &bash("c1", r.ago(2), "rm a", json!({})));
    r.feed.start = None;
    let snap = r.pass();
    assert_eq!(snap.get("pickups"), None);
    assert!(r.feed.chats.is_empty());
}

fn places() -> Places {
    Places {
        home: "C:/Users/pat".into(),
        temp: vec!["C:/Users/pat/AppData/Local/Temp".into(), "/tmp".into()],
        own: vec!["C:/Users/pat/.claude/projects".into()],
    }
}

/// [shell] on a command, a commit taken as git said it was made.
fn ran(command: &str, ps: bool) -> Vec<String> {
    let op = if command.contains("git ") && command.contains(" commit") {
        json!({ "commit": {} })
    } else {
        Value::Null
    };
    shell(
        command,
        ps,
        &op,
        "",
        "C:\\w\\shop",
        "C:\\w\\shop",
        &places(),
    )
    .into_iter()
    .map(|(v, w)| format!("{} {w}", v.word()).trim_end().to_string())
    .collect()
}

#[test]
fn quotes_heredocs_and_comments_hide_what_is_not_a_statement() {
    let none: [&str; 0] = [];
    for c in [
        "echo \"a; rm -rf x\" && echo 'b && rm y'",
        "cat > note.sh <<'EOF'\nrm -rf /\nit's fine\nEOF",
        "cat <<-END > f\n\trm a\n\tEND\necho done",
        "grep -n rm file # ; rm z",
        "echo $(rm inner) \\; rm",
        "docker rm box; npm rm left-pad; git rm --cached a; cat <<< 'rm q'",
        "npm install; npm ci; pip install -r req.txt; pip install -e .",
        "npx cowsay hi; cargo install --path .",
    ] {
        assert_eq!(ran(c, false), none, "{c}");
    }
    assert_eq!(
        ran(
            "cd sub && sudo rm -f \"my file.txt\" 2>/dev/null; echo ok",
            false
        ),
        ["deleted sub/my file.txt"]
    );
    assert_eq!(ran("if true; then rm a b; fi", false), ["deleted a +1"]);
    assert_eq!(ran("(git rm -q src/old.rs)", false), ["deleted src/old.rs"]);
    assert_eq!(
        ran("rm C:/w/shop/a.log /c/Users/pat/b.log", false),
        ["deleted a.log +1"]
    );
    assert_eq!(ran("rm ~/b.log", false), ["deleted ~/b.log"]);
    assert_eq!(ran("rm \\\n  one", false), ["deleted one"]);
}

#[test]
fn a_target_that_is_a_variable_is_not_guessed() {
    assert_eq!(ran("rm -rf \"$OUT\" $(ls)", false), ["deleted"]);
    assert_eq!(ran("rm \"$OUT\" kept", false), ["deleted kept"]);
    assert_eq!(
        ran("Get-ChildItem x | Remove-Item -Force", true),
        ["deleted"]
    );
    assert_eq!(ran("Remove-Item (Join-Path $a b)", true), ["deleted"]);
    let none: [&str; 0] = [];
    for (c, ps) in [
        ("rm -rf /tmp/x C:/Users/pat/AppData/Local/Temp/y", false),
        ("rm /tmp/a; rm /tmp/b", false),
        ("rm \"$TMPDIR/x\"", false),
        ("Remove-Item -Recurse \"$env:TEMP\\x\"", true),
    ] {
        assert_eq!(ran(c, ps), none, "{c}");
    }
}

#[test]
fn powershell_keeps_backslashes_and_here_strings() {
    let c = "if (Test-Path .\\out) { Remove-Item -Path .\\out, .\\bin -Recurse -ErrorAction \
             SilentlyContinue }";
    assert_eq!(ran(c, true), ["deleted out +1"]);
    assert_eq!(
        ran(
            "git commit -m @'\nTidy the parser\n\nrm not; a statement\n'@\ndel a.txt",
            true
        ),
        ["committed Tidy the parser", "deleted a.txt"]
    );
}

#[test]
fn a_commit_subject_comes_from_a_heredoc_too() {
    let c = "git -C /c/w/shop commit -m \"$(cat <<'EOF'\nfix: the user's \"total\" (once)\n\n\
             body )\nEOF\n)\" && git push";
    assert_eq!(
        ran(c, false),
        ["committed fix: the user's \"total\" (once)"]
    );
    assert_eq!(ran("git commit -m\"one\" -m two", false), ["committed one"]);
    assert_eq!(
        ran("git commit --message=three", false),
        ["committed three"]
    );
    assert_eq!(ran("git commit -m \"$MSG\"", false), ["committed"]);
    assert_eq!(ran("git commit -F msg.txt", false), ["committed"]);
    // no gitOperation and no line of git's: nothing is said
    let got = |c: &str, out: &str| shell(c, false, &Value::Null, out, "C:\\w", "C:\\w", &places());
    assert!(got("git commit -m x", "").is_empty());
    assert!(got("git push", "Everything up-to-date").is_empty());
}

#[test]
fn installs_and_forced_pushes_are_named() {
    for (c, want) in [
        ("pnpm add -D vite", "installed vite"),
        ("yarn global add serve", "installed serve"),
        (
            ".venv/Scripts/pip.exe install --upgrade requests rich",
            "installed requests +1",
        ),
        (
            "python -m pip install -i http://x.invalid tqdm",
            "installed tqdm",
        ),
        ("uv pip install ruff", "installed ruff"),
        ("cargo add serde --features derive", "installed serde"),
        ("cargo install --locked ripgrep", "installed ripgrep"),
        (
            "winget install -e --id Git.Git --source winget",
            "installed Git.Git",
        ),
        ("sudo apt-get install -y jq", "installed jq"),
        ("winget install --id=Git.Git", "installed Git.Git"),
    ] {
        assert_eq!(ran(c, false), [want], "{c}");
    }
    let op = json!({ "push": { "branch": "dev" } });
    for (c, forced) in [
        ("git push -f", true),
        ("git push -uf origin dev", true),
        ("git push origin +dev", true),
        ("git push -u origin dev", false),
        ("git push --follow-tags", false),
    ] {
        let got = shell(c, false, &op, "", "C:\\w", "C:\\w", &places());
        assert_eq!(got[0].0 == Verb::ForcePushed, forced, "{c}");
    }
}

#[test]
fn a_what_is_one_line_with_no_secret_and_cut_at_120() {
    let got = shown(
        "set  token=abc123fake\n\tfor it",
        Verb::Committed,
        Flavour::Core,
    );
    assert!(!got.contains("abc123fake") && !got.contains('\n'), "{got}");
    assert_eq!(
        shown(&"a b ".repeat(100), Verb::Committed, Flavour::Core)
            .chars()
            .count(),
        120
    );
    // a path keeps its name, and starts at a folder
    let long = format!("{}total.rs", "folder/".repeat(30));
    let got = shown(&long, Verb::Created, Flavour::Core);
    assert!(got.starts_with("folder/") && got.ends_with("/total.rs"));
    assert!(got.chars().count() <= 120, "{got}");
    let mut r = Rig::new("secret");
    let t = r.chat("a", "C:\\w", 100);
    let commit = json!({ "gitOperation": { "commit": {} } });
    let line = bash(
        "c1",
        r.ago(2),
        "git commit -m 'use password=hunter2fake'",
        commit,
    );
    append(&t, &line);
    let snap = r.pass();
    let what = snap["pickups"][0]["what"].as_str().unwrap_or_default();
    assert!(what.starts_with("use"), "{snap}");
    assert!(!snap.to_string().contains("hunter2fake"), "{snap}");
}

#[test]
fn a_subject_and_a_packages_count_are_no_secrets() {
    for (text, verb) in [
        ("fix session expiry", Verb::Committed),
        ("add token refresh", Verb::Committed),
        ("express-session +1", Verb::Installed),
        ("src/auth/token +2", Verb::Deleted),
    ] {
        assert_eq!(shown(text, verb, Flavour::Core), text);
    }
}

#[test]
fn a_redirection_of_all_streams_and_a_preview_name_nothing() {
    for c in [
        "npm install *> install.log",
        "npm install *>&1 | Select-Object -Last 5",
        "Remove-Item -Recurse -WhatIf build",
        "Remove-Item build -whatif:$true",
    ] {
        assert_eq!(ran(c, true), NONE, "{c}");
    }
    assert_eq!(
        ran("Remove-Item old.txt *>$null", true),
        ["deleted old.txt"]
    );
    assert_eq!(
        ran("Remove-Item build -WhatIf:$false", true),
        ["deleted build"]
    );
    assert_eq!(ran("Remove-Item * > log", true), ["deleted *"]);
}

#[test]
fn the_programs_own_plans_are_no_writes_outside() {
    let mut r = Rig::new("plans");
    r.env.copilot_home = r.dir.join("copilot");
    let t = r.chat("a", "C:\\w", 100);
    let made = json!({ "type": "create" });
    let gemini = Path::new("C:/Users/pat/.gemini");
    for (n, p) in [
        r.dir.join("claude/plans/quiet-fox.md"),
        r.dir.join("copilot/session-state/x/plan.md"),
        gemini.join("antigravity-cli/brain/x/implementation_plan.md"),
        gemini.join("antigravity/brain/x/walkthrough.md"),
        gemini.join("settings.json"),
    ]
    .iter()
    .enumerate()
    {
        let input = json!({ "file_path": p.to_string_lossy() });
        append(
            &t,
            &call(&format!("w{n}"), "Write", input, r.ago(2), made.clone()),
        );
    }
    assert_eq!(verbs(&r.pass()), ["outside ~/.gemini/settings.json"]);
}

/// The notice of a background command's end, as Claude Code queues it.
fn notice(id: &str, at: Instant, status: &str, how: &str, output: &Path) -> String {
    let text = format!(
        "<task-notification>\n<task-id>b1</task-id>\n<tool-use-id>{id}</tool-use-id>\n\
         <output-file>{}</output-file>\n<status>{status}</status>\n\
         <summary>Background command \"x\" {how}</summary>\n</task-notification>",
        output.display()
    );
    json!({ "type": "queue-operation", "operation": "enqueue", "content": text,
        "timestamp": at.to_rfc3339_opts(SecondsFormat::Millis, true) })
    .to_string()
        + "\n"
}

#[test]
fn a_background_command_counts_when_it_has_ended_well() {
    let mut r = Rig::new("background");
    let t = r.chat("a", "C:\\w", 100);
    let out = r.dir.join("b1.output");
    append(&out, "[main 1a2b3c4] add total\n 1 file changed\n");
    let begun = json!({ "stdout": "", "backgroundTaskId": "b1" });
    for (id, command) in [
        ("c1", "npm i left-pad"),
        ("c2", "rm -rf dist"),
        ("c3", "git add -A && git commit -F msg"),
    ] {
        append(&t, &bash(id, r.ago(3), command, begun.clone()));
    }
    // an agent's file has the words alone
    for (id, words, package) in [
        (
            "c4",
            "Command running in background with ID: b2. Output",
            "chalk",
        ),
        (
            "c5",
            "Command was moved to the background (ID: b3) after running for 180s. Output",
            "ora",
        ),
    ] {
        append(
            &t,
            &format!(
                "{}\n{}\n",
                use_line(id, "Bash", json!({ "command": format!("npm i {package}") })),
                result_line(id, r.ago(3), words, Value::Null, false)
            ),
        );
    }
    assert_eq!(verbs(&r.pass()), NONE);
    let well = "completed (exit code 0)";
    for line in [
        notice("c1", r.ago(2), "completed", well, &out),
        notice("c2", r.ago(2), "failed", "failed with exit code 1", &out),
        notice("c3", r.ago(1), "completed", well, &out),
        notice("c4", r.ago(1), "completed", "completed (exit code 1)", &out),
        notice("c5", r.ago(1), "completed", well, &out),
    ] {
        // queued, then taken from the queue
        append(&t, &line);
        append(&t, &line);
    }
    assert_eq!(
        verbs(&r.pass()),
        ["installed left-pad", "committed add total", "installed ora"]
    );
}

#[test]
fn a_quiet_commit_and_push_count_on_the_calls_success() {
    let got = |c: &str, out: &str| -> Vec<String> {
        shell(c, false, &Value::Null, out, "C:\\w", "C:\\w", &places())
            .into_iter()
            .map(|(v, w)| format!("{} {w}", v.word()).trim_end().to_string())
            .collect()
    };
    assert_eq!(
        got(
            "git commit -qm one && git push -q origin HEAD:refs/heads/cand",
            ""
        ),
        ["committed one", "pushed cand"]
    );
    assert_eq!(
        got("git commit -a -q -F msg && git push --quiet", ""),
        ["committed", "pushed"]
    );
    assert!(
        got(
            "git commit -qm x; ls",
            "nothing to commit, working tree clean"
        )
        .is_empty()
    );
    assert!(got("git push -q | cat", "fatal: no upstream").is_empty());
    assert!(got("git commit -q --dry-run", "").is_empty());
}

#[test]
fn a_deleted_remote_branch_is_named_as_deleted() {
    // `gitOperation` has the later fetch's branch, not the push's
    let op = json!({ "push": { "branch": "origin/main" } });
    let output = "To example.invalid:x/y.git\n - [deleted]           tmp\nFrom example.invalid:x/y\n \
                  + 1a2b3c4...9f8e7d6 main       -> origin/main  (forced update)";
    let c = "git push origin --delete tmp && git fetch";
    let got = shell(c, false, &op, output, "C:\\w", "C:\\w", &places());
    assert_eq!(got, [(Verb::Deleted, "tmp".to_string())]);
}

#[test]
fn an_installers_option_value_is_no_package() {
    for c in [
        "npm install --prefix a --cache data/npm-cache --loglevel error left-pad",
        "pip install --cache-dir data/pip --timeout 60 left-pad",
    ] {
        assert_eq!(ran(c, false), ["installed left-pad"], "{c}");
    }
}

#[test]
fn a_cd_in_the_command_moves_what_is_removed_after_it() {
    for (c, ps, want) in [
        ("cd sub && rm x", false, "deleted sub/x"),
        ("pushd a; rm x; popd; rm y", false, "deleted a/x +1"),
        ("(cd sub && ls); rm y", false, "deleted y"),
        ("cd /c/w && rm other.txt", false, "deleted c:/w/other.txt"),
        ("cd ~/notes && rm a.md", false, "deleted ~/notes/a.md"),
        (
            "Set-Location -Path .\\out; del a.txt",
            true,
            "deleted out/a.txt",
        ),
        ("git -C sub rm old.rs", false, "deleted sub/old.rs"),
        // gone somewhere that cannot be told: nothing is guessed
        ("cd \"$D\" && rm x", false, "deleted"),
        ("cd $D; cd sub; rm x", false, "deleted"),
        ("cd - && rm x", false, "deleted"),
    ] {
        assert_eq!(ran(c, ps), [want], "{c}");
    }
    let none: [&str; 0] = [];
    for (c, ps) in [
        ("cd /tmp && rm -rf build", false),
        (
            "cd C:/Users/pat/AppData/Local/Temp/claude/x && rm a.py",
            false,
        ),
        ("cd \"$TMPDIR\" && rm x", false),
        ("Set-Location $env:TEMP; Remove-Item x", true),
    ] {
        assert_eq!(ran(c, ps), none, "{c}");
    }
}

#[test]
fn a_fetch_line_before_the_push_is_not_the_push() {
    let output = "From example.invalid:x/y\n + 1a2b3c4...9f8e7d6  other      -> origin/other  \
                  (forced update)\nTo example.invalid:x/y.git\n   9f8e7d6..1a2b3c4  main -> main";
    let got = shell(
        "git pull --rebase && git push",
        false,
        &Value::Null,
        output,
        "C:\\w",
        "C:\\w",
        &places(),
    );
    assert_eq!(got, [(Verb::Pushed, "main".to_string())]);
}

#[test]
fn a_provider_drive_and_a_lookup_delete_nothing() {
    let none: [&str; 0] = [];
    for (c, ps) in [
        ("Remove-Item Env:\\CARGO_TARGET_DIR", true),
        (
            "Remove-Item Env:FOO, Function:\\x, Alias:x, Variable:x",
            true,
        ),
        ("command -v rm >/dev/null", false),
        ("command -V del", false),
        ("rm --help", false),
    ] {
        assert_eq!(ran(c, ps), none, "{c}");
    }
    assert_eq!(ran("command rm a", false), ["deleted a"]);
    assert_eq!(ran("Remove-Item C:\\w\\shop\\a", true), ["deleted a"]);
}

#[test]
fn a_variable_that_only_starts_like_temp_is_not_temp() {
    for (c, ps) in [
        ("rm -rf \"$templates\"", false),
        ("Remove-Item $tempReport", true),
    ] {
        assert_eq!(ran(c, ps), ["deleted"], "{c}");
    }
    let none: [&str; 0] = [];
    assert_eq!(ran("rm \"${TMPDIR:-/tmp}/x\" $TMP", false), none);
}

/// [shell] on a command with no `gitOperation` and this output.
fn told(command: &str, ps: bool, output: &str) -> Vec<String> {
    shell(
        command,
        ps,
        &Value::Null,
        output,
        "C:\\w",
        "C:\\w",
        &places(),
    )
    .into_iter()
    .map(|(v, w)| format!("{} {w}", v.word()).trim_end().to_string())
    .collect()
}

const NONE: [&str; 0] = [];

#[test]
fn a_push_with_no_to_line_is_read_from_the_whole_output() {
    let c = "git push 2>&1 | tail -1";
    let line = "   1a2b3c4..9f8e7d6  main -> main";
    assert_eq!(told(c, false, line), ["pushed main"]);
    assert_eq!(
        told(
            "git push -f origin main 2>&1 | tail -1",
            false,
            " + 1a2b3c4...9f8e7d6 main -> main (forced update)"
        ),
        ["forcePushed main"]
    );
    let five = "git : To example.invalid:x/y.git\nAt line:1 char:1\n+ git push 2>&1\n    \
                + CategoryInfo          : NotSpecified\n   1a2b3c4..9f8e7d6  dev -> dev";
    assert_eq!(told("git push 2>&1", true, five), ["pushed dev"]);
    // a fetch's lines: by their names, their `From` block, a pruned one
    for output in [
        "   1a2b3c4..9f8e7d6  main       -> origin/main",
        " - [deleted]         (none)     -> origin/gone",
        "From example.invalid:x/y\n   1a2b3c4..9f8e7d6  main -> up/main\nDone\n \
         * [new branch]      x          -> up/x",
        "From example.invalid:x/y\n * [new tag]         v1         -> v1",
    ] {
        assert_eq!(
            told("git fetch; git push | tail -3", false, output),
            NONE,
            "{output}"
        );
    }
    let both = format!(
        "From example.invalid:x/y\n   1a2b3c4..9f8e7d6  a -> origin/a\nFast-forward\n{line}"
    );
    assert_eq!(
        told("git pull && git push | tail", false, &both),
        ["pushed main"]
    );
}

#[test]
fn a_quiet_remote_delete_is_a_red_delete() {
    for c in [
        "git push -q origin --delete tmp",
        "git push -q origin :tmp",
        "git push -qd origin refs/heads/tmp",
    ] {
        let got = shell(c, false, &Value::Null, "", "C:\\w", "C:\\w", &places());
        assert_eq!(got, [(Verb::Deleted, "tmp".to_string())], "{c}");
        assert!(got[0].0.red());
    }
    assert_eq!(
        told("git push -q origin :a :b", false, ""),
        ["deleted a +1"]
    );
    assert_eq!(
        told("git push -q origin :tmp", false, "fatal: no"),
        NONE,
        "refused"
    );
}

#[test]
fn n_is_a_dry_run_to_push_and_rm_and_not_to_commit() {
    let op = json!({ "push": { "branch": "main" } });
    for c in [
        "git push -n",
        "git push -nf origin main",
        "git push -qn origin :tmp",
    ] {
        let got = shell(c, false, &op, "", "C:\\w", "C:\\w", &places());
        assert!(got.is_empty(), "{c}: {got:?}");
    }
    for c in ["git rm -n a.txt", "git rm -rn dir"] {
        assert_eq!(ran(c, false), NONE, "{c}");
    }
    assert_eq!(ran("git commit -n -m x", false), ["committed x"]);
    assert_eq!(told("git commit -qnm x", false, ""), ["committed x"]);
}

#[test]
fn silence_is_no_proof_of_what_may_not_have_run() {
    let quiet = "(Bash completed with no output)";
    for (c, ps) in [
        ("false || git push -q", false),
        ("git add a || git commit -qm x", false),
        ("a ||\n git push -q", false),
        ("a || b && git push -q", false),
        ("a || { echo; git push -q; }", false),
        ("a || (cd x; git push -q)", false),
        ("if git diff --quiet; then git push -q; fi", false),
        ("if true\nthen\n  ls\n  git commit -qm x\nfi", false),
        ("if ($x) { git push -q }", true),
        ("if ($x) { ls } else {\n git commit -qm x\n}", true),
        ("git push -q origin :t || true; a || git push -q", false),
    ] {
        if c.starts_with("git push -q origin :t") {
            assert_eq!(told(c, ps, ""), ["deleted t"], "the first push is sure");
            continue;
        }
        for out in ["", quiet] {
            assert_eq!(told(c, ps, out), NONE, "{c}");
        }
    }
    for (c, ps) in [
        ("git push -q", false),
        ("a || true; git push -q", false),
        ("a || { b; }\ngit push -q", false),
        ("if true; then ls; fi; git push -q", false),
        ("git push -q || echo no", false),
        ("if ($x) { ls }\ngit push -q", true),
    ] {
        assert_eq!(told(c, ps, quiet), ["pushed"], "{c}");
    }
}

#[test]
fn a_delete_in_the_temporary_folder_is_silent_with_a_variable_in_its_name() {
    for (c, ps) in [
        ("rm -f /tmp/x-$i.log", false),
        ("rm \"C:/Users/pat/AppData/Local/Temp/claude/$name\"", false),
        ("rm /tmp/$(date +%s)", false),
        ("cd /tmp/w && rm -f out-$i.txt", false),
        (
            "cd C:/Users/pat/AppData/Local/Temp/c && rm \"sub/$f\"",
            false,
        ),
        ("Set-Location $env:TEMP; Remove-Item \"x-$n\"", true),
    ] {
        assert_eq!(ran(c, ps), NONE, "{c}");
    }
    for c in [
        "rm \"/tmp$x\"",
        "rm C:/Users/pat/AppData/Local/Temp$x",
        "cd /tmp && rm \"$REPO/a\"",
        "cd C:/Users/pat/AppData/Local/Temp/c && rm ../../a-$i",
        "rm \"build/$x\"",
    ] {
        assert_eq!(ran(c, false), ["deleted"], "{c}");
    }
}

#[test]
fn a_cargo_toolchain_is_no_verb() {
    assert_eq!(
        ran("cargo +nightly install ripgrep", false),
        ["installed ripgrep"]
    );
    assert_eq!(ran("cargo +1.90 add serde", false), ["installed serde"]);
}

#[test]
fn refusal_words_count_at_the_start_of_gits_lines_alone() {
    let subject = "1a2b3c4 fix: handle fatal: and error: and nothing to commit, Aborting";
    assert_eq!(
        told("git commit -qm x && git log -1 --oneline", false, subject),
        ["committed x"]
    );
    for out in [
        "error: pathspec 'a' did not match",
        "remote: error: denied",
        "git : fatal: not a git repository",
        " ! [rejected]        main -> main (fetch first)",
        " ! [remote rejected] main -> main (hook declined)",
    ] {
        assert_eq!(told("git push -q; ls", false, out), NONE, "{out}");
    }
}

#[test]
fn a_dollar_quoted_word_is_read_as_bash_reads_it() {
    assert_eq!(
        ran(
            "git commit -m $'fix: it\\'s a \\\\ and\\ta tab\\n\\nbody'",
            false
        ),
        ["committed fix: it's a \\ and\ta tab"]
    );
    assert_eq!(ran("rm $'a b'", false), ["deleted a b"]);
}

#[test]
fn a_later_fetch_is_cut_off_from_the_pushs_block() {
    // nothing in the push's own block names a branch
    let output = "To example.invalid:x/y.git\n = [up to date]      main -> main\n\
                  From example.invalid:x/y\n   1a2b3c4..9f8e7d6  main       -> other/main";
    assert_eq!(told("git push -v; git fetch other", false, output), NONE);
}

/// [use_line] with the folder the line names.
fn call_in(id: &str, name: &str, input: Value, cwd: &str, at: Instant) -> String {
    let mut ask: Value = serde_json::from_str(&use_line(id, name, input)).unwrap();
    ask["cwd"] = cwd.into();
    let extra = json!({ "type": "create" });
    format!("{ask}\n{}\n", result_line(id, at, "ok", extra, false))
}

#[test]
fn a_command_starts_in_the_folder_its_own_line_names() {
    let mut r = Rig::new("cwd");
    let t = r.chat("a", "C:\\w\\shop", 100);
    let rm = |id: &str, cwd: &str, command: &str, at| {
        call_in(id, "Bash", json!({ "command": command }), cwd, at)
    };
    let lines = [
        rm("c1", "C:\\w\\shop\\sub", "rm x", r.ago(9)),
        rm(
            "c2",
            "C:\\Users\\pat\\AppData\\Local\\Temp\\s",
            "rm y",
            r.ago(8),
        ),
        rm("c3", "C:\\w\\other", "rm z", r.ago(7)),
        bash("c4", r.ago(6), "rm v", json!({})),
        // the chat's folder is still what "outside" means
        call_in(
            "c5",
            "Write",
            json!({ "file_path": "n.md", "content": "x" }),
            "C:\\w\\other",
            r.ago(5),
        ),
    ];
    append(&t, &lines.concat());
    assert_eq!(
        verbs(&r.pass()),
        [
            "deleted sub/x",
            "deleted C:/w/other/z",
            "deleted v",
            "outside C:/w/other/n.md",
        ]
    );
}

fn write(id: &str, at: Instant, path: &Path, kind: &str) -> String {
    call(
        id,
        "Write",
        json!({ "file_path": path.to_string_lossy(), "content": "x" }),
        at,
        json!({ "type": kind }),
    )
}

#[test]
fn a_file_in_an_ignored_folder_is_no_news_and_no_warning() {
    let mut r = Rig::new("ignored");
    let repo = r.dir.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    let ignore = repo.join(".gitignore");
    std::fs::write(
        &ignore,
        "# x\r\ndata/\r\n/target/\r\nnode_modules\r\n*.log\r\n!keep/\r\nsrc/gen/\r\n",
    )
    .unwrap();
    let cwd = repo.to_string_lossy().into_owned();
    let (a, b) = (r.chat("a", &cwd, 100), r.chat("b", &cwd, 100));
    let files = [
        "data/x.txt",
        "sub/Data/y.txt",
        "target/z",
        "a/node_modules/m.js",
        "sub/target/w",
        "keep/k",
        "x.log",
        "src/gen/g.rs",
        "data",
    ];
    for (n, f) in files.iter().enumerate() {
        append(
            &a,
            &write(&format!("c{n}"), r.ago(9), &repo.join(f), "create"),
        );
    }
    append(
        &b,
        &write("b1", r.ago(8), &repo.join("data/x.txt"), "update"),
    );
    let snap = r.pass();
    assert_eq!(
        verbs(&snap),
        [
            "created sub/target/w",
            "created keep/k",
            "created x.log",
            "created src/gen/g.rs",
            "created data",
        ]
    );
    assert!(same(&snap, 0).is_null(), "{snap}");
    // read again once it has changed
    tick();
    std::fs::write(&ignore, "/target/\n").unwrap();
    append(
        &a,
        &write("c20", r.ago(1), &repo.join("data/n.txt"), "create"),
    );
    assert_eq!(verbs(&r.pass()).last().unwrap(), "created data/n.txt");
}

#[test]
fn another_worktree_of_the_repository_is_not_outside() {
    let mut r = Rig::new("worktree");
    let (main, side) = (r.dir.join("main"), r.dir.join("side"));
    let git = main.join(".git/worktrees/side");
    std::fs::create_dir_all(&git).unwrap();
    std::fs::create_dir_all(&side).unwrap();
    std::fs::write(side.join(".git"), format!("gitdir: {}\n", git.display())).unwrap();
    let a = r.chat("a", &main.to_string_lossy(), 100);
    let b = r.chat("b", &side.to_string_lossy(), 100);
    let elsewhere = r.dir.join("elsewhere/e.txt");
    append(
        &a,
        &[
            write("c1", r.ago(9), &side.join("src/a.rs"), "create"),
            write("c2", r.ago(8), &side.join("src/old.rs"), "update"),
            write("c3", r.ago(7), &elsewhere, "create"),
        ]
        .concat(),
    );
    append(
        &b,
        &write("c4", r.ago(6), &main.join("docs/b.md"), "create"),
    );
    let got = verbs(&r.pass());
    assert_eq!(got[0], "created src/a.rs");
    // the path is long here, and cut: the verb is what is asked
    assert!(got[1].starts_with("outside "), "{got:?}");
    assert_eq!(got[2..], ["created docs/b.md"]);
}
