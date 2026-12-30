//! The words the VS Code extension asks chatq-cli, through the built exe on
//! a scratch root: the queue's, auto-continue, the processes, the overlay's
//! settings and the restart. Under the tests' root nothing is started. The
//! overlay's start is overlay_auto.rs's, the phone window setup.rs's.

use chatq_core::fsx::{read_json, try_lock};
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

struct Root(PathBuf);

struct Ran {
    code: i32,
    json: Value,
    err: String,
}

impl Root {
    /// A root with a loader of version 9.9.9.
    fn new(name: &str) -> Root {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("words-{name}"));
        let _ = fs::remove_dir_all(&base);
        for d in ["root/data/queue", "home", "claude/sessions"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        fs::write(
            base.join("root").join(chatq_core::paths::LOADER),
            "$script:ChatVersion = '9.9.9'\r\n",
        )
        .unwrap();
        Root(base)
    }

    fn data(&self, rel: &str) -> PathBuf {
        self.0.join("root").join("data").join(rel)
    }

    fn put(&self, rel: &str, text: &str) {
        fs::write(self.data(rel), text).unwrap();
    }

    fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.data(rel)).unwrap_or_default()
    }

    fn json(&self, rel: &str) -> Value {
        read_json(&self.data(rel), Flavour::Core).unwrap()
    }

    /// `words` on `root`, the processes as `procs` has them ("" for the
    /// machine's own).
    fn run_on(&self, root: &Path, words: &[&str], procs: &str) -> Ran {
        let mut c = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        c.args(words)
            .arg("--root")
            .arg(root)
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env_remove("CHATQ_CLI_TEST_SPAWN")
            .env_remove("CHATQ_CLI_TEST_PROCS")
            .env_remove("CHATQ_CHATQD")
            .stdin(Stdio::null());
        for home in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            c.env(home, self.0.join("home"));
        }
        if !procs.is_empty() {
            c.env("CHATQ_CLI_TEST_PROCS", procs);
        }
        let out = c.output().unwrap();
        Ran {
            code: out.status.code().unwrap_or(-1),
            json: serde_json::from_slice(&out.stdout).unwrap_or_default(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    fn run(&self, words: &[&str]) -> Ran {
        self.run_on(&self.0.join("root"), words, "")
    }

    /// The word's answer, which it must give.
    fn word(&self, words: &[&str]) -> Value {
        let got = self.run(words);
        assert_eq!(got.code, 0, "{words:?}: {}", got.err);
        got.json
    }

    fn job(&self, id: &str, state: &str, why: &str) {
        let until = chrono::Utc::now() + chrono::Duration::minutes(5);
        let job = json!({"id": id, "seq": 900, "state": state, "sessionId": id, "title": "w",
            "createdAt": chrono::Utc::now().to_rfc3339(), "history": [], "deferWhy": why,
            "deferUntil": until.to_rfc3339()});
        self.put(&format!("queue/{id}.json"), &job.to_string());
    }
}

#[test]
fn hand_over_clears_the_wait_for_a_tab_alone() {
    let t = Root::new("hand-over");
    for (id, state, why, waits) in [
        ("wd-a", "queued", "in-use", true),
        ("wd-b", "queued", "turn", true),
        ("wd-c", "queued", "limit", false),
        ("wd-d", "running", "turn", false),
    ] {
        t.job(id, state, why);
        let _ = fs::remove_file(t.data("wake"));
        let said = t.word(&["hand-over", "--job", id]);
        let want = if waits { "now" } else { "not waiting" };
        assert_eq!(said, json!({"word": want}), "{id}");
        let job = t.json(&format!("queue/{id}.json"));
        assert_eq!(job["deferUntil"].is_null(), waits, "{job}");
        assert_eq!(
            (&job["state"], &job["deferWhy"]),
            (&json!(state), &json!(why))
        );
        // the watcher is poked for one that waited, and for no other
        assert_eq!(t.text("wake").trim_end(), if waits { "poke" } else { "" });
    }
    let said = t.word(&["hand-over", "--job", "wd-none"]);
    assert_eq!(said, json!({"word": "not waiting"}));
}

#[test]
fn job_stop_leaves_the_end_of_a_run_to_its_watcher() {
    let t = Root::new("job-stop");
    let stop = |id: &str| t.word(&["job-stop", "--job", id])["said"].clone();
    assert_eq!(stop("wd-none"), "no such job");
    t.job("wd-q", "queued", "");
    assert_eq!(stop("wd-q"), "not running");
    assert_eq!(t.json("queue/wd-q.json")["state"], "queued");

    t.job("wd-r", "running", "");
    let watcher = try_lock(&t.data("watcher.lock")).unwrap();
    assert_eq!(stop("wd-r"), "cancelling");
    assert!(t.data("queue/wd-r.cancel").exists());
    assert_eq!(t.json("queue/wd-r.json")["state"], "running");
    drop(watcher);

    // no watcher is left to end it
    fs::remove_file(t.data("queue/wd-r.cancel")).unwrap();
    assert_eq!(stop("wd-r"), "failed");
    let job = t.json("queue/wd-r.json");
    assert_eq!(
        (&job["state"], &job["result"]["kind"]),
        (&json!("failed"), &json!("failed"))
    );
    let why = "cancelled - its watcher was already gone";
    assert_eq!(job["result"]["reason"], why);
}

#[test]
fn auto_continue_keeps_the_other_settings() {
    let t = Root::new("auto-continue");
    t.put("config.json", r#"{"kept":"yes","overlay":{"skin":"x"}}"#);
    for value in ["on", "ask", "off"] {
        let said = t.word(&["auto-continue", value]);
        assert_eq!(said, json!({"result": value}));
        let cfg = t.json("config.json");
        assert_eq!(cfg["autoContinue"], value);
        assert_eq!(
            (&cfg["kept"], &cfg["overlay"]),
            (&json!("yes"), &json!({"skin": "x"}))
        );
    }
    let got = t.run(&["auto-continue", "maybe"]);
    assert!(
        got.code == 1 && got.err.contains("on, ask or off"),
        "{}",
        got.err
    );
    assert_eq!(t.json("config.json")["autoContinue"], "off");
}

/// The names have no .exe, which the extension's patterns take either way.
#[cfg(windows)]
#[test]
fn procs_gives_a_process_and_its_parent_and_leaves_out_one_that_is_gone() {
    use chatq_core::live::procs::{snapshot, start_of};
    let t = Root::new("procs");
    let me = std::process::id();
    let said = t.word(&["procs", "--pids", &format!("{me},4294000000")]);
    let list = snapshot().unwrap();
    let of = |pid: u32| list.iter().find(|p| p.pid == pid);
    let mine = of(me).unwrap();
    let up = of(mine.parent);
    let exe = std::env::current_exe().unwrap();
    assert_eq!(mine.name, exe.file_stem().unwrap().to_string_lossy());
    let start = |pid: u32| start_of(pid).unwrap_or(0).to_string();
    let want = json!({me.to_string(): {
        "start": start(me),
        "ppid": mine.parent,
        "parentStart": up.map_or("0".into(), |p| start(p.pid)),
        "name": mine.name,
        "parentName": up.map_or("", |p| p.name.as_str()),
    }});
    assert_ne!(want[me.to_string()]["start"], "0");
    assert_eq!(said, json!({"procs": want}));
}

#[test]
fn an_overlay_that_is_up_is_shown_not_started() {
    let t = Root::new("up");
    t.put("config.json", r#"{"overlay":{"autoStart":true}}"#);
    let _up = try_lock(&t.data("overlay.lock")).unwrap();
    assert_eq!(t.word(&["overlay-open"]), json!({"result": "shown"}));
    let cmd = t.text("overlay-cmd");
    assert!(cmd.trim_end().ends_with(" show"), "{cmd}");
    assert!(!t.data("spawned.txt").exists());
}

/// Only an overlay that reads as false, or a list of one object, takes the
/// value; any other is left as it was.
#[test]
fn overlay_autostart_on_an_overlay_that_is_no_object() {
    let t = Root::new("autostart");
    let set = r#"{"overlay":{"autoStart":"vscode"}}"#;
    for (was, want) in [
        (r#"{"overlay":""}"#, set),
        (r#"{"overlay":0}"#, set),
        (r#"{"overlay":[]}"#, set),
        (r#"{"overlay":"x"}"#, r#"{"overlay":"x"}"#),
        (r#"{"overlay":5}"#, r#"{"overlay":5}"#),
        (r#"{"overlay":true}"#, r#"{"overlay":true}"#),
        (r#"{"overlay":[1,2]}"#, r#"{"overlay":[1,2]}"#),
        (
            r#"{"overlay":[{"a":1}]}"#,
            r#"{"overlay":{"a":1,"autoStart":"vscode"}}"#,
        ),
        (
            r#"{"Overlay":{"AutoStart":true,"skin":"s"}}"#,
            r#"{"Overlay":{"AutoStart":"vscode","skin":"s"}}"#,
        ),
    ] {
        t.put("config.json", was);
        let said = t.word(&["overlay-autostart", "vscode"]);
        assert_eq!(said, json!({"result": "vscode"}), "{was}");
        let want: Value = serde_json::from_str(want).unwrap();
        assert_eq!(t.json("config.json"), want, "{was}");
    }
    // a close by hand is lifted by all but off
    let closed = r#"{"closedSignIn":1700000000000}"#;
    for (value, stored, lifted) in [
        ("off", json!(false), false),
        ("vscode", json!("vscode"), true),
    ] {
        t.put("config.json", "{}");
        t.put("overlay-state.json", closed);
        t.word(&["overlay-autostart", value]);
        assert_eq!(t.json("config.json")["overlay"]["autoStart"], stored);
        let state = read_json(&t.data("overlay-state.json"), Flavour::Core).unwrap_or_default();
        assert_eq!(state["closedSignIn"].is_null(), lifted, "{value}: {state}");
    }
}

#[test]
fn a_root_outside_the_tests_is_refused() {
    let t = Root::new("guard");
    let got = t.run_on(t.0.parent().unwrap(), &["overlay-auto"], "");
    assert!(
        got.code == 1 && got.err.contains("test guard"),
        "{}",
        got.err
    );
}

#[test]
fn restart_background_asks_only_what_runs_and_is_no_newer() {
    let t = Root::new("restart");
    let ask = || t.word(&["restart-background"]);
    let both = |s: &str| json!({"watcher": s, "overlay": s});
    let none = || !t.data("restart").exists() && !t.data("overlay-cmd").exists();
    assert_eq!(ask(), both("not running"));
    assert!(none());

    let _watcher = try_lock(&t.data("watcher.lock")).unwrap();
    let _overlay = try_lock(&t.data("overlay.lock")).unwrap();
    let version = |v: &str| {
        for file in ["state.json", "overlay.json"] {
            t.put(file, &json!({"version": v}).to_string());
        }
    };
    version("999.0.0");
    assert_eq!(ask(), both("newer"));
    assert!(none());

    // the watcher reads data/restart after its job, the overlay its commands
    version("0.0.1");
    assert_eq!(ask(), both("asked"));
    assert_eq!(t.text("restart").trim(), "restart");
    let cmd = t.text("overlay-cmd");
    assert!(cmd.trim_end().ends_with(" restart"), "{cmd}");
}

/// No test: this exe under the name of claude.exe, a chat's process for
/// [host_work_notes_the_windows_chats_at_work]. It ends by itself.
#[test]
fn stand_in() {
    if std::env::var_os("CHATQ_TEST_STAND_IN").is_some() {
        std::thread::sleep(std::time::Duration::from_secs(60));
    }
}

/// The processes a test started, ended with it.
#[cfg(windows)]
struct Kids(Vec<std::process::Child>);

#[cfg(windows)]
impl Drop for Kids {
    fn drop(&mut self) {
        for kid in &mut self.0 {
            let _ = kid.kill();
            let _ = kid.wait();
        }
    }
}

/// This test stands for a window's extension host, its children for that
/// window's claude processes.
#[cfg(windows)]
#[test]
fn host_work_notes_the_windows_chats_at_work() {
    use chatq_core::live::procs::start_of;
    use chatq_core::live::transcript::slug;
    use std::os::windows::process::CommandExt as _;
    use std::time::{Duration, SystemTime};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let t = Root::new("host-work");
    let claude = t.0.join("claude");
    let cwd = t.0.join("home").to_string_lossy().into_owned();
    let exe = t.0.join("claude.exe");
    fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let mut kids = Kids(Vec::new());
    let mut chats = Vec::new();
    for (n, status, why) in [
        ("a1", "busy", "turn"),
        ("b2", "waiting", "prompt"),
        ("c3", "idle", ""),
    ] {
        let sid = format!("{n}{n}{n}{n}-{n}{n}-4{n}1-8{n}1-{n}{n}{n}{n}{n}{n}");
        let folder = claude.join("projects").join(slug(&cwd));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join(format!("{sid}.jsonl"));
        let user = json!({"type": "user", "cwd": cwd, "sessionId": sid,
            "message": {"role": "user", "content": "go"}});
        fs::write(&file, format!("{user}\n")).unwrap();
        // two hours old, so none counts as written just now
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(7200))
            .unwrap();
        let kid = Command::new(&exe)
            .args(["--exact", "stand_in"])
            .env("CHATQ_TEST_STAND_IN", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let pid = kid.id();
        kids.0.push(kid);
        let at = chrono::Utc::now().timestamp_millis();
        let domain = format!("win32:{}", chatq_overlay_collect::sys::machine_name());
        let entry = json!({"pid": pid, "sessionId": sid, "cwd": cwd, "startedAt": at,
            "kind": "interactive", "entrypoint": "claude-vscode", "pidDomain": domain,
            "status": status, "updatedAt": at});
        fs::write(
            claude.join("sessions").join(format!("{pid}.json")),
            entry.to_string(),
        )
        .unwrap();
        chats.push((sid, pid, why, file));
    }

    let me = std::process::id();
    // a FILETIME, in ms since 1970
    let began = (start_of(me).unwrap() - 116_444_736_000_000_000) / 10_000;
    let (pid, start) = (me.to_string(), began.to_string());
    let root = t.0.join("root");
    let home = claude.to_string_lossy().into_owned();
    let words = [
        "host-work",
        "--host-pid",
        &pid,
        "--host-start",
        &start,
        "--claude",
        &home,
    ];
    let of = |all: &Value, sid: &str| {
        let mut rows = all.as_array().unwrap().iter();
        rows.find(|c| c["sessionId"] == sid).cloned()
    };
    let path = |v: &Value| PathBuf::from(v.as_str().unwrap());

    let said = t.word(&words);
    assert_eq!(
        (&said["hostPid"], &said["known"]),
        (&json!(me), &json!(true))
    );
    assert_eq!(said["chats"].as_array().unwrap().len(), 3, "{said}");
    for (sid, pid, why, file) in &chats {
        let c = of(&said["chats"], sid).unwrap();
        assert_eq!((&c["why"], &c["written"]), (&json!(why), &json!(false)));
        assert_eq!((&c["pids"], &path(&c["file"])), (&json!([pid]), file));
    }

    let rel = format!("host-work/{me}.json");
    let note = t.json(&rel);
    assert_eq!((&note["v"], &note["hostPid"]), (&json!(1), &json!(me)));
    let noted = chrono::DateTime::parse_from_rfc3339(note["hostStart"].as_str().unwrap()).unwrap();
    assert_eq!(u64::try_from(noted.timestamp_millis()).unwrap(), began);
    // the idle one, with nothing left running, is not at work
    assert_eq!(note["chats"].as_array().unwrap().len(), 2, "{note}");
    for (sid, _, why, file) in &chats[..2] {
        let c = of(&note["chats"], sid).unwrap();
        let size = fs::metadata(file).unwrap().len();
        assert_eq!((&c["why"], &c["size"]), (&json!(why), &json!(size)));
        assert_eq!((&c["cwd"], &path(&c["file"])), (&json!(cwd), file));
        assert!(c["since"].is_string(), "{c}");
    }

    // processes that cannot be listed are not "no chats": the note stays
    let was = t.text(&rel);
    for procs in ["none", "empty"] {
        for words in [&words[..], &["procs", "--pids", &pid]] {
            let got = t.run_on(&root, words, procs);
            assert_eq!(got.code, 1, "{words:?} {procs}: {}", got.json);
        }
        assert_eq!(t.text(&rel), was);
    }
}
