//! [RunLive] over a scratch Claude home, a scripted process table and the
//! seams of [LiveSeams]: each method answers what the `live::` function
//! under it answers, the parent-name chain reads as it reads today, and
//! `RunLive` has exactly the methods the design named.

use super::handover::RunHandover;
use super::*;
use chatq_core::fresh::Via;
use chatq_core::live::stop::Old;
#[cfg(windows)]
use chatq_core::live::stop::vscode_owned;
use chatq_core::live::transcript::slug_in;
use serde_json::json;
use std::fs;

const SID: &str = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";

/// A scratch world: `root` (the tool's), `user` (the home), `proj` (a cwd).
struct World {
    p: Paths,
    user: PathBuf,
    proj: PathBuf,
}

fn world(name: &str) -> World {
    let r = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(format!("chatqd-runlive-{name}"));
    let _ = fs::remove_dir_all(&r);
    let user = r.join("user");
    let proj = r.join("proj");
    fs::create_dir_all(user.join(".claude/sessions")).unwrap();
    fs::create_dir_all(&proj).unwrap();
    let root = r.join("root");
    fs::create_dir_all(root.join("data")).unwrap();
    World {
        p: Paths::new(&root.to_string_lossy()),
        user,
        proj,
    }
}

impl World {
    fn live(&self) -> RunLive<'_> {
        RunLive::new(
            &self.p,
            Flavour::Core,
            self.user.join(".claude"),
            self.user.clone(),
            "PC".into(),
        )
    }

    fn home(&self) -> String {
        self.user.join(".claude").to_string_lossy().into_owned()
    }

    fn session(&self, pid: u32, status: &str, entrypoint: &str) {
        let body = format!(
            r#"{{"pid":{pid},"sessionId":"{SID}","status":"{status}","kind":"interactive","entrypoint":"{entrypoint}"}}"#
        );
        fs::write(self.user.join(format!(".claude/sessions/{pid}.json")), body).unwrap();
    }
}

fn proc(pid: u32, parent: u32, name: &str) -> Proc {
    Proc {
        pid,
        parent,
        name: name.into(),
        created: None,
    }
}

/// `claude` (10) under `host` (9), as a chain the audit builds.
fn chain(host: &'static str) -> LiveSeams {
    LiveSeams {
        table: Some(Box::new(move || {
            Some(vec![
                proc(10, 9, "claude"),
                proc(9, 1, host),
                proc(1, 0, "System"),
            ])
        })),
        ..LiveSeams::default()
    }
}

#[test]
fn the_registry_is_read_and_a_dead_pid_is_not_live() {
    let w = world("registry");
    w.session(10, "idle", "claude-vscode");
    w.session(11, "busy", "claude-vscode");
    let live = w.live().with_seams(chain("Code"));
    let all = live.registry(&w.home()).unwrap();
    assert_eq!(all.len(), 2);
    // 11 is in no table: its file outlived it
    let alive = live.live_sessions(&w.home()).unwrap();
    assert_eq!(alive.len(), 1);
    assert_eq!(alive[0].pid, 10);
    assert_eq!(alive[0].session_id, SID);
    // no config dir: `<home>/.claude` of the user, the same files
    assert_eq!(live.registry("").unwrap().len(), 2);
}

#[test]
fn the_alive_seam_answers_for_every_entry_with_no_table_read() {
    let w = world("aliveseam");
    w.session(10, "idle", "claude-vscode");
    w.session(11, "idle", "claude-vscode");
    let seams = LiveSeams {
        // a table that cannot be read: the seam must not need it
        table: Some(Box::new(|| None)),
        alive_entry: Some(Box::new(|e| e.pid == 11)),
        ..LiveSeams::default()
    };
    let live = w.live().with_seams(seams);
    let alive = live.live_sessions(&w.home()).unwrap();
    assert_eq!(alive.iter().map(|e| e.pid).collect::<Vec<_>>(), [11]);
    assert_eq!(
        live.still_there(&w.home(), SID, &[10, 11, 0]).unwrap(),
        [11]
    );
}

#[test]
fn an_unreadable_table_is_an_error_never_nothing_running() {
    let w = world("notable");
    w.session(10, "idle", "claude-vscode");
    let seams = LiveSeams {
        table: Some(Box::new(|| None)),
        ..LiveSeams::default()
    };
    let live = w.live().with_seams(seams);
    assert!(live.live_sessions(&w.home()).is_err());
    assert!(live.still_there(&w.home(), SID, &[10]).is_err());
    // nothing asked, nothing read
    assert_eq!(
        live.still_there(&w.home(), SID, &[]).unwrap(),
        Vec::<i32>::new()
    );
    assert_eq!(
        live.still_there(&w.home(), SID, &[0]).unwrap(),
        Vec::<i32>::new()
    );
}

/// The parent-name chain: today a window's `claude` has `Code` over it; the run's has
/// `chatqd`. The readers must say what they say today for each.
#[cfg(windows)]
#[test]
fn the_parent_name_audit_chain_reads_through_the_seam() {
    let w = world("chain");
    w.session(10, "idle", "claude-vscode");
    for (host, owned) in [("Code", true), ("chatqd", false), ("powershell", false)] {
        let live = w.live().with_seams(chain(host));
        let e = live.live_sessions(&w.home()).unwrap().remove(0);
        // a re-made entry keeps the entrypoint
        let par = live.parent_of(&e).unwrap().expect("a parent");
        assert_eq!((par.pid, par.name.as_str()), (9, host));
        assert_eq!(
            vscode_owned(&e.entrypoint, &par.name, par.start, None),
            owned,
            "{host}"
        );
    }
}

/// The fake processes of tests/sections/native-step.ps1's chain check, one
/// table: an Explorer (10), a window's `Code` (100) with an extension host's
/// (200), a shell (500) in it, three `link`s (900 under the shell, 901 under
/// Explorer, 902 under the extension host) with a `claude` under each (2001
/// to 2003), and a `claude` straight under the window (2004, the control).
#[cfg(windows)]
fn audit_chain(link: &'static str) -> LiveSeams {
    LiveSeams {
        table: Some(Box::new(move || {
            Some(vec![
                proc(10, 1, "explorer"),
                proc(100, 10, "Code"),
                proc(200, 100, "Code"),
                proc(500, 100, "pwsh"),
                proc(900, 500, link),
                proc(901, 10, link),
                proc(902, 200, link),
                proc(2001, 900, "claude"),
                proc(2002, 901, "claude"),
                proc(2003, 902, "claude"),
                proc(2004, 100, "claude"),
            ])
        })),
        ..LiveSeams::default()
    }
}

/// What the readers of [RunLive] say of the audit's chain with `link` in it,
/// the link's own name masked, `owned` being the reader under test: the
/// processes alive, each one's parent and whose it is, and the judge of each.
#[cfg(windows)]
fn audit_answers(
    w: &World,
    link: &'static str,
    owned: &dyn Fn(&Entry, &Parent) -> bool,
) -> Vec<String> {
    let live = w.live().with_seams(audit_chain(link));
    let mask = |n: &str| {
        if n == link {
            "LINK".to_string()
        } else {
            n.to_string()
        }
    };
    let mut out = Vec::new();
    let mut entries = live.live_sessions(&w.home()).unwrap();
    entries.sort_by_key(|e| e.pid);
    out.push(format!(
        "alive {:?}",
        entries.iter().map(|e| e.pid).collect::<Vec<_>>()
    ));
    let reg = w.user.join(".claude/sessions");
    for e in &entries {
        let par = live.parent_of(e).unwrap().expect("a parent");
        let j = live
            .stop_idle(
                std::slice::from_ref(e),
                &StopAsk {
                    sid: SID,
                    transcript: None,
                    registry_dir: &reg,
                    judge_only: true,
                    grace_seconds: 0,
                    host_pid: 0,
                    started_before: None,
                },
                &mut || {},
            )
            .unwrap();
        out.push(format!(
            "{} under {} {} owned {} judged {} hosts {:?}",
            e.pid,
            par.pid,
            mask(&par.name),
            owned(e, &par),
            j.old.word(),
            j.host_pids
        ));
    }
    out
}

/// The parent-name audit: the chain of the audit's fake processes through the
/// native readers. A `claude` under a `chatqd` is judged as one under a
/// `powershell`, a terminal's, and the one under the window as before; a
/// reader keying on `powershell` as the CLI's parent fails the same compare.
#[cfg(windows)]
#[test]
fn the_audits_fake_chain_reads_the_same_under_each_link() {
    let w = world("audit-chain");
    // the registry: the claudes, and the link's own pid (a file that names a
    // process that is no claude is no live session)
    for pid in [2001, 2002, 2003, 2004, 900] {
        w.session(pid, "idle", "claude-vscode");
    }
    let real = |e: &Entry, p: &Parent| vscode_owned(&e.entrypoint, &p.name, p.start, None);
    let want = [
        "alive [2001, 2002, 2003, 2004]",
        "2001 under 900 LINK owned false judged other hosts []",
        "2002 under 901 LINK owned false judged other hosts []",
        "2003 under 902 LINK owned false judged other hosts []",
        "2004 under 100 Code owned true judged live hosts [100]",
    ];
    for link in ["powershell", "chatqd"] {
        assert_eq!(audit_answers(&w, link, &real), want, "{link}");
    }
    // planted: a reader that takes a `powershell` parent for a terminal's
    // CLI and anything else for a window's. It is right under the old link
    // (a terminal's claude here) and wrong under chatqd: the compare says so
    let planted = |_: &Entry, p: &Parent| p.name != "powershell";
    assert_ne!(
        audit_answers(&w, "powershell", &planted),
        audit_answers(&w, "chatqd", &planted),
        "the compare must tell a reader keyed on powershell from the real one"
    );
}

#[test]
fn the_parent_seam_replaces_the_table() {
    let w = world("parent");
    w.session(10, "idle", "claude-vscode");
    let seams = LiveSeams {
        table: Some(Box::new(|| None)),
        lookup: Some(Box::new(|_| Lookup {
            gone: false,
            child_start: None,
            parent: Some(Parent {
                pid: 77,
                name: "Code".into(),
                start: None,
            }),
        })),
        alive_entry: Some(Box::new(|_| true)),
        ..LiveSeams::default()
    };
    let live = w.live().with_seams(seams);
    let e = live.registry(&w.home()).unwrap().remove(0);
    assert_eq!(live.parent_of(&e).unwrap().unwrap().pid, 77);
}

#[test]
fn a_window_s_idle_process_is_judged_and_left_running() {
    let w = world("judge");
    w.session(10, "idle", "claude-vscode");
    let seams = LiveSeams {
        lookup: Some(Box::new(|_| Lookup {
            gone: false,
            child_start: None,
            parent: Some(Parent {
                pid: 9,
                name: "Code".into(),
                start: None,
            }),
        })),
        alive_entry: Some(Box::new(|_| true)),
        ..chain("Code")
    };
    let live = w.live().with_seams(seams);
    let entries = live.live_sessions(&w.home()).unwrap();
    let reg = w.user.join(".claude/sessions");
    let mut before = 0;
    let j = live
        .stop_idle(
            &entries,
            &StopAsk {
                sid: SID,
                transcript: None,
                registry_dir: &reg,
                judge_only: true,
                grace_seconds: 0,
                host_pid: 0,
                started_before: None,
            },
            &mut || before += 1,
        )
        .unwrap();
    assert_eq!(j.old, Old::Live);
    assert_eq!(j.host_pids, [9]);
    assert!(j.stopped.is_empty());
    assert_eq!(before, 0, "nothing ended");
    // a busy one is held, whoever's it is
    w.session(10, "busy", "claude-vscode");
    let entries = live.live_sessions(&w.home()).unwrap();
    let j = live
        .stop_idle(
            &entries,
            &StopAsk {
                sid: SID,
                transcript: None,
                registry_dir: &reg,
                judge_only: true,
                grace_seconds: 0,
                host_pid: 0,
                started_before: None,
            },
            &mut || {},
        )
        .unwrap();
    assert_eq!(j.old, Old::Held);
}

#[test]
fn show_fresh_after_a_run_writes_the_ran_request() {
    let w = world("fresh");
    w.session(10, "idle", "claude-vscode");
    let transcript = w.user.join(format!(
        ".claude/projects/{}/{SID}.jsonl",
        slug_in(&w.proj.to_string_lossy(), Flavour::Core)
    ));
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    fs::write(&transcript, "{\"type\":\"user\"}\n").unwrap();
    let seams = LiveSeams {
        lookup: Some(Box::new(|_| Lookup {
            gone: false,
            child_start: None,
            parent: Some(Parent {
                pid: 9,
                name: "Code".into(),
                start: None,
            }),
        })),
        alive_entry: Some(Box::new(|_| true)),
        ..chain("Code")
    };
    let live = w.live().with_seams(seams);
    let entries = live.live_sessions(&w.home()).unwrap();
    let cwd = w.proj.to_string_lossy().into_owned();
    let tpath = transcript.to_string_lossy().into_owned();
    let ask = FreshAsk {
        via: Via::Run,
        sid: SID,
        cwd: &cwd,
        title: "a title",
        config_dir: "",
        transcript: Some(&tpath),
        seconds: 60,
        away: Some(false),
        auto: false,
        handover_pids: &[],
        job_id: "j1",
        judge_only: true,
        grace_seconds: 0,
        host_pid: 0,
        started_before: None,
    };
    let f = live.show_fresh_run(&ask, &entries).unwrap();
    assert_eq!(f.outcome, "ok");
    assert_eq!(f.old_process, Old::Live);
    assert_eq!(f.host_pids, [9]);
    let asked = live.requests("reload-request");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0]["kind"], "ran");
    assert_eq!(asked[0]["sessionId"], SID);
    assert_eq!(asked[0]["oldProcess"], "live");
    assert_eq!(asked[0]["jobId"], "j1");
    // a sid that is no GUID is "bad", and writes nothing more
    let bad = FreshAsk { sid: "nope", ..ask };
    assert_eq!(live.show_fresh_run(&bad, &entries).unwrap().outcome, "bad");
    assert_eq!(live.requests("reload-request").len(), 1);
}

#[test]
fn a_reload_request_is_written_and_read_back() {
    let w = world("reload");
    let live = w.live();
    assert!(live.requests("reload-request").is_empty());
    live.reload_request(&Request {
        kind: "ran",
        cwd: "C:\\proj",
        title: "t",
        session_id: SID,
        old_process: "none",
        ..Request::default()
    });
    let got = live.requests("reload-request");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["sessionId"], SID);
    assert_eq!(got[0]["kind"], "ran");
    assert!(live.requests("open-request").is_empty());
}

/// Runs that end in one look finish one a
/// turn, each writing its `ran` request under the lock with a fresh id, so
/// each carries the ones before it: `CARRY_MAX` and one are all kept, and one
/// more drops the oldest.
#[test]
fn runs_ending_in_one_look_all_keep_their_ran_request() {
    let w = world("ran-all");
    let live = w.live();
    let sid = |n: u32| format!("{n:08}-4b5a-6978-8796-a5b4c3d2e1f0");
    let ran = |n: u32| {
        live.reload_request(&Request {
            kind: "ran",
            cwd: "C:\\proj",
            title: "t",
            session_id: &sid(n),
            old_process: "none",
            ..Request::default()
        });
    };
    let kept = || -> Vec<String> {
        let asked = live.requests("reload-request");
        let sids = asked.iter().map(|r| r["sessionId"].as_str().unwrap_or(""));
        sids.map(str::to_string).collect()
    };
    let most = chatq_core::live::signals::CARRY_MAX as u32 + 1;
    (1..=most).for_each(ran);
    assert_eq!(kept(), (1..=most).map(sid).collect::<Vec<_>>());
    ran(most + 1);
    assert_eq!(kept(), (2..=most + 1).map(sid).collect::<Vec<_>>());
}

#[test]
fn a_note_that_the_idle_process_was_ended_is_kept() {
    let w = world("ended");
    w.live().idle_ended(SID, 4242, None);
    let text = fs::read_to_string(Path::new(&w.p.data).join("idle-ended.json")).unwrap();
    assert!(text.contains(SID) && text.contains("4242"), "{text}");
    // a host pid of 0 is no window: no note
    w.live().idle_ended("other", 0, None);
    let text = fs::read_to_string(Path::new(&w.p.data).join("idle-ended.json")).unwrap();
    assert!(!text.contains("other"));
}

#[test]
fn a_transcript_is_found_and_its_ends_are_read() {
    let w = world("files");
    let live = w.live();
    let home = w.user.join(".claude");
    let cwd = w.proj.to_string_lossy().into_owned();
    // not there yet
    assert_eq!(live.find_transcript(&home, &cwd, SID), None);
    let dir = home.join(format!("projects/{}", slug_in(&cwd, Flavour::Core)));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{SID}.jsonl"));
    let text: String = (0..40).map(|i| format!("line {i:02}\n")).collect();
    fs::write(&file, &text).unwrap();
    assert_eq!(live.find_transcript(&home, &cwd, SID), Some(file.clone()));
    // another folder's slug: found by its id in every project
    let moved = home.join("projects/renamed");
    fs::create_dir_all(&moved).unwrap();
    fs::rename(&file, moved.join(format!("{SID}.jsonl"))).unwrap();
    assert_eq!(
        live.find_transcript(&home, &cwd, SID),
        Some(moved.join(format!("{SID}.jsonl")))
    );
    let file = moved.join(format!("{SID}.jsonl"));
    // the tail, the chunk and a range
    assert_eq!(live.read_tail(&file, 8).unwrap(), "line 39\n");
    assert_eq!(live.read_tail(&file, 1 << 20).unwrap(), text);
    assert_eq!(live.read_tail(&dir.join("none.jsonl"), 8), None);
    let c = live.read_chunk(&file, 16).unwrap();
    assert!(c.split);
    assert!(c.head.starts_with("line 00\n") && c.tail.ends_with("line 39\n"));
    assert_eq!(live.read_range(&file, 8, 7).unwrap(), "line 01");
    assert_eq!(live.read_range(&file, 1000, 7).unwrap(), "");
    assert!(live.read_range(&dir.join("none.jsonl"), 0, 1).is_err());
}

#[test]
fn what_a_transcript_has_out_is_read_and_selected() {
    let w = world("background");
    let live = w.live();
    let file = w.proj.join("t.jsonl");
    // a background agent launched, never reported back: out
    let started = r#"{"type":"user","timestamp":"2026-01-01T00:00:00.000Z","toolUseResult":{"status":"async_launched","agentId":"a1","description":"look"}}"#;
    fs::write(&file, format!("{started}\n")).unwrap();
    let open = live.background_open(&file).expect("read");
    let since = NaiveDateTime::parse_from_str("2025-01-01 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
    let got = live.select_open(&open, since, false, true, None);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].id, "a1");
    assert_eq!(got[0].note.as_deref(), Some("look"));
    // started before the process did: not its
    let later = NaiveDateTime::parse_from_str("2030-01-01 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
    assert!(live.select_open(&open, later, false, true, None).is_empty());
    assert!(live.background_open(&w.proj.join("none.jsonl")).is_none());
}

#[test]
fn an_entry_starts_when_it_says_else_when_its_process_did() {
    let w = world("start");
    let seams = LiveSeams {
        table: Some(Box::new(|| {
            Some(vec![Proc {
                pid: 10,
                parent: 9,
                name: "claude".into(),
                // 2026-01-01T00:00:00Z
                created: Some(134_116_992_000_000_000),
            }])
        })),
        ..LiveSeams::default()
    };
    let live = w.live().with_seams(seams);
    let said = Entry {
        pid: 10,
        started_at: Some(Value::from(1_767_225_600_000_i64)),
        ..Entry::default()
    };
    let own = Entry {
        pid: 10,
        ..Entry::default()
    };
    assert_eq!(live.entry_start(&said), live.entry_start(&own));
    let none = Entry {
        pid: 99,
        ..Entry::default()
    };
    assert!(live.entry_start(&none) < live.entry_start(&own), "MinValue");
}

#[test]
fn the_pid_check_and_the_table_have_seams() {
    let w = world("pid");
    let live = w.live().with_seams(LiveSeams {
        alive_pid: Some(Box::new(|p| p == 5)),
        table: Some(Box::new(|| Some(vec![proc(5, 1, "x")]))),
        ..LiveSeams::default()
    });
    assert!(live.process_alive(5) && !live.process_alive(6));
    assert_eq!(live.process_table().unwrap().len(), 1);
    // unset: this very process runs
    let real = w.live();
    assert!(real.process_alive(std::process::id()));
}

#[test]
fn from_ctx_takes_the_home_powershell_would() {
    use crate::seams::Seams;
    use crate::watch::Args;
    use chatq_core::culture::Culture;
    let w = world("ctx");
    let root = w.p.root.clone();
    let ctx = Ctx {
        p: Paths::new(&root),
        pid: 1,
        fl: Flavour::Core,
        culture: Culture::invariant(),
        seams: Seams::default(),
        args: Args {
            root,
            script: "x.ps1".into(),
            ps: "ps.exe".into(),
            culture: None,
        },
    };
    let live = RunLive::from_ctx(&ctx);
    assert_eq!(live.fl, Flavour::Core);
    assert_eq!(live.p.root, w.p.root);
    assert!(live.env_home.ends_with(".claude") || std::env::var_os("CLAUDE_CONFIG_DIR").is_some());
}

// ------------------------------------------------ the post-run's leaves

/// A transcript of the world's chat under its Claude home, in the folder the
/// cwd's slug names.
fn transcript_of(w: &World, lines: &[&str]) -> PathBuf {
    let home = w.user.join(".claude");
    let cwd = w.proj.to_string_lossy().into_owned();
    let dir = home.join(format!("projects/{}", slug_in(&cwd, Flavour::Core)));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{SID}.jsonl"));
    fs::write(&file, lines.join("\n") + "\n").unwrap();
    file
}

fn alive(on: bool) -> LiveSeams {
    LiveSeams {
        alive_entry: Some(Box::new(move |_| on)),
        alive_pid: Some(Box::new(move |_| on)),
        ..LiveSeams::default()
    }
}

#[test]
fn the_seam_file_sets_the_idle_clock_and_liveness() {
    use crate::seams::Seams;
    let w = world("seamfile");
    let mut s = Seams::default();
    s.idle_seconds = Some(12.5);
    s.alive = Some(true);
    let live = w.live().with_seams(LiveSeams::of(&s));
    assert_eq!(live.idle_seconds(), Some(12.5));
    assert!(live.process_alive(u32::MAX - 1));
    w.session(10, "idle", "claude-vscode");
    // a pid in no table, alive by the seam: no table is read either
    assert_eq!(live.live_sessions(&w.home()).unwrap().len(), 1);
    let mut off = Seams::default();
    off.alive = Some(false);
    let gone = w.live().with_seams(LiveSeams::of(&off));
    assert!(gone.live_sessions(&w.home()).unwrap().is_empty());
    assert!(!gone.process_alive(std::process::id()));
    // unset: the machine's own, which may say it cannot be told
    let real = w.live();
    assert!(real.idle_seconds().is_none_or(|s| s >= 0.0));
    assert!(LiveSeams::of(&Seams::default()).idle.is_none());
}

#[test]
fn away_and_the_show_arguments_follow_the_config_and_the_idle_clock() {
    let w = world("away");
    let idle = |s: Option<f64>| LiveSeams {
        idle: Some(Box::new(move || s)),
        ..LiveSeams::default()
    };
    // no config: 5 minutes
    assert_eq!(w.live().config(), serde_json::json!({}));
    let at = |s: f64| w.live().with_seams(idle(Some(s)));
    let cfg = w.live().config();
    assert!(!at(299.0).user_away(&cfg).unwrap());
    assert!(at(300.0).user_away(&cfg).unwrap());
    // config.json is read as Get-ChatqConfig reads it
    fs::write(w.p.config(), r#"{"quietMinutes": 10}"#).unwrap();
    let cfg = w.live().config();
    assert!(!at(599.0).user_away(&cfg).unwrap());
    assert!(at(600.0).user_away(&cfg).unwrap());
    // nobody to tell: not away
    assert!(!w.live().with_seams(idle(None)).user_away(&cfg).unwrap());
    let job = serde_json::json!({"id": "j1", "auto": true});
    let a = at(600.0).show_args(&job, &cfg, true, &[7, 8]).unwrap();
    assert_eq!(
        (
            a.seconds,
            a.away,
            a.auto,
            a.handover_pids.clone(),
            a.job_id.as_str()
        ),
        (600, true, true, vec![7, 8], "j1")
    );
    let a = at(1.0).show_args(&job, &cfg, false, &[7]).unwrap();
    assert!(!a.away && a.handover_pids.is_empty());
    // a quietMinutes that does not cast is PowerShell's throw
    let bad = serde_json::json!({"quietMinutes": "soon"});
    assert!(at(1.0).user_away(&bad).is_err());
    assert!(at(1.0).show_args(&job, &bad, false, &[]).is_err());
}

#[test]
fn a_window_that_opened_the_chat_during_the_run_is_late() {
    let w = world("late");
    let now = Utc::now();
    let write = |pid: u32, kind: &str, entrypoint: &str, at: i64| {
        let body = format!(
            r#"{{"pid":{pid},"sessionId":"{SID}","status":"idle","kind":"{kind}","entrypoint":"{entrypoint}","startedAt":{at}}}"#
        );
        fs::write(w.user.join(format!(".claude/sessions/{pid}.json")), body).unwrap();
    };
    let live = w.live().with_seams(alive(true));
    let run_start = (now - chrono::TimeDelta::seconds(60))
        .with_timezone(&chrono::Local)
        .naive_local();
    let ms = |s: i64| (now + chrono::TimeDelta::seconds(s)).timestamp_millis();
    // opened before the run: not late; of print kind or an SDK's: not a window
    write(10, "interactive", "claude-vscode", ms(-3600));
    write(11, "print", "cli", ms(-10));
    write(12, "interactive", "sdk-cli", ms(-10));
    assert!(!live.late_window(&w.home(), SID, run_start).unwrap());
    // another chat's window
    assert!(!live.late_window(&w.home(), "another", run_start).unwrap());
    write(13, "interactive", "claude-vscode", ms(-10));
    assert!(live.late_window(&w.home(), SID, run_start).unwrap());
    assert!(
        live.late_window(&w.home(), &SID.to_uppercase(), run_start)
            .unwrap()
    );
    // a registry that cannot be told alive: Err, never "no window"
    let broken = w.live().with_seams(LiveSeams {
        table: Some(Box::new(|| None)),
        ..LiveSeams::default()
    });
    assert!(broken.late_window(&w.home(), SID, run_start).is_err());
}

#[test]
fn a_new_chat_gets_its_path_and_a_held_title_its_claude_one() {
    let w = world("newchat");
    let live = w.live();
    let cwd = w.proj.to_string_lossy().into_owned();
    let mut job = serde_json::json!({
        "provider": "claude", "sessionId": SID, "cwd": cwd,
        "titleHeld": true, "title": "phone chat 14:02",
    });
    // not on disk yet
    assert!(!live.new_chat_path(&mut job));
    assert!(!live.held_title(&mut job));
    let file = transcript_of(
        &w,
        &[
            r#"{"type":"user","message":{"role":"user","content":"hi"}}"#,
            r#"{"type":"ai-title","aiTitle":"Fix the build"}"#,
        ],
    );
    assert!(live.new_chat_path(&mut job));
    assert_eq!(PathBuf::from(job["path"].as_str().unwrap()), file);
    assert_eq!(job["group"], slug_in(&cwd, Flavour::Core).as_str());
    // found: asked again, nothing changes
    assert!(!live.new_chat_path(&mut job));
    // its mark in held-titles.json goes with the title
    fs::write(
        w.p.held_titles(),
        format!(
            r#"{{"{SID}":{{"title":"phone chat 14:02","at":"2026-10-14T03:00:00.0000000Z"}}}}"#
        ),
    )
    .unwrap();
    assert!(live.held_title(&mut job));
    assert_eq!(job["title"], "Fix the build");
    assert_eq!(job["titleHeld"], false);
    assert!(!w.p.held_titles().exists(), "the only mark");
    assert!(!live.held_title(&mut job), "no longer held");
    // a Codex job is not asked
    let mut codex = serde_json::json!({"provider": "codex", "sessionId": SID, "cwd": cwd});
    assert!(!live.new_chat_path(&mut codex));
}

#[test]
fn a_chat_left_out_of_the_lists_is_listed_again_unless_a_process_holds_it() {
    let w = world("relist");
    let filler = format!(r#"{{"type":"progress","data":"{}"}}"#, "y".repeat(70_000));
    let file = transcript_of(
        &w,
        &[&filler, r#"{"type":"user","entrypoint":"sdk-cli","n":1}"#],
    );
    w.session(10, "busy", "claude-vscode");
    let live = w.live().with_seams(alive(true));
    let before = fs::metadata(&file).unwrap();
    assert_eq!(live.relist(&file, SID, &w.home()).unwrap(), Listed::Held);
    assert_eq!(fs::metadata(&file).unwrap().len(), before.len());
    w.session(10, "idle", "claude-vscode");
    assert_eq!(
        live.relist(&file, SID, &w.home()).unwrap(),
        Listed::Relisted
    );
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.ends_with(&format!(
        "{{\"type\":\"chatq-listed\",\"entrypoint\":\"claude-vscode\",\"sessionId\":\"{SID}\"}}\n"
    )));
    // the write time is the one it had
    assert_eq!(
        fs::metadata(&file).unwrap().modified().unwrap(),
        before.modified().unwrap()
    );
    assert_eq!(live.relist(&file, SID, &w.home()).unwrap(), Listed::Listed);
    assert_eq!(
        live.relist(&w.proj.join("none.jsonl"), SID, &w.home())
            .unwrap(),
        Listed::Unknown
    );
    let broken = w.live().with_seams(LiveSeams {
        table: Some(Box::new(|| None)),
        ..LiveSeams::default()
    });
    assert!(broken.relist(&file, SID, &w.home()).is_err());
}

#[test]
fn the_prompt_that_landed_and_the_last_turn_are_read_from_the_transcript() {
    let w = world("turn");
    let live = w.live();
    let file = transcript_of(
        &w,
        &[
            r#"{"type":"user","timestamp":"2026-10-15T03:00:10.000Z","cwd":"D:\\work","message":{"role":"user","content":"fix the build"}}"#,
            r#"{"type":"assistant","uuid":"a-1","timestamp":"2026-10-15T03:00:20.000Z","isApiErrorMessage":true,"error":"rate_limit","message":{"role":"assistant","content":[{"type":"text","text":"You've hit your limit"}]}}"#,
        ],
    );
    let at = |s: &str| Some(chrono::DateTime::parse_from_rfc3339(s).unwrap().to_utc());
    assert!(live.prompt_landed(&file, "fix the build", None, "claude"));
    assert!(live.prompt_landed(&file, "fix the build", at("2026-10-15T03:00:00Z"), "claude"));
    assert!(!live.prompt_landed(&file, "fix the build", at("2026-10-15T04:00:00Z"), "claude"));
    assert!(!live.prompt_landed(&file, "something else", None, "claude"));
    assert!(!live.prompt_landed(&w.proj.join("none.jsonl"), "x", None, "claude"));
    let last = live.last_turn(&file).unwrap().expect("a turn");
    assert!(last.limit && !last.overloaded);
    assert_eq!(last.uuid, "a-1");
    assert_eq!(last.at.map(|t| t.timestamp()), Some(1_792_033_220));
    // what the auto streak takes of it
    let s = chatq_core::autostreak::Last::from(&last);
    assert_eq!((s.limit, s.uuid.as_str(), s.at), (true, "a-1", last.at));
    assert!(
        live.last_turn(&w.proj.join("none.jsonl"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_task_notification_line_after_the_limit_leaves_the_chat_cut_off() {
    // what the pre-run reads to skip a "continue" as already continued: a
    // line Claude Code writes when a tab opens is not the chat going on
    let w = world("turn-task-note");
    let live = w.live();
    let file = transcript_of(
        &w,
        &[
            r#"{"type":"user","timestamp":"2026-10-15T03:00:10.000Z","cwd":"D:\\work","message":{"role":"user","content":"fix the build"}}"#,
            r#"{"type":"assistant","uuid":"a-1","timestamp":"2026-10-15T03:00:20.000Z","isApiErrorMessage":true,"error":"rate_limit","message":{"role":"assistant","content":[{"type":"text","text":"You've hit your limit"}]}}"#,
            r#"{"type":"user","uuid":"tn-1","timestamp":"2026-10-15T03:05:00.000Z","origin":{"kind":"task-notification"},"cwd":"D:\\work","message":{"role":"user","content":"<task-notification>"}}"#,
        ],
    );
    let last = live.last_turn(&file).unwrap().expect("a turn");
    assert!(last.limit, "the limit record is still the last turn");
    assert_eq!(last.uuid, "a-1");
}

// ------------------------------------------------- the pre-run's leaves

fn at(s: &str) -> Instant {
    chrono::DateTime::parse_from_rfc3339(s)
        .unwrap()
        .with_timezone(&Utc)
}

fn put(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn a_window_showing_the_chat_holds_the_next_run_30_seconds_from_its_request() {
    let w = world("showhold");
    let live = w.live();
    let data = PathBuf::from(&w.p.data);
    let now = at("2026-10-15T03:00:00Z");
    assert_eq!(live.show_hold(SID, now), None, "no request, no hold");
    put(
        data.join("reload-request"),
        &format!(
            r#"{{"id":"r1","kind":"ran","sessionId":"{SID}","at":"2026-10-15T02:59:50.000Z"}}"#
        ),
    );
    assert_eq!(live.show_hold(SID, now), Some(at("2026-10-15T03:00:20Z")));
    assert_eq!(live.show_hold("another-chat", now), None);
    assert_eq!(
        live.show_hold(SID, at("2026-10-15T03:00:20Z")),
        None,
        "the instant it ends it holds nothing"
    );
    // a handed-over run's end (run-state) counts, the later of the two wins
    put(
        data.join("run-state"),
        &format!(
            r#"{{"phase":"ended","handoverId":"h1","sessionId":"{SID}","at":"2026-10-15T02:59:55.000Z"}}"#
        ),
    );
    assert_eq!(live.show_hold(SID, now), Some(at("2026-10-15T03:00:25Z")));
    // the end of a handover that closed no tab holds nothing
    put(
        data.join("run-state"),
        &format!(r#"{{"phase":"ended","sessionId":"{SID}","at":"2026-10-15T02:59:55.000Z"}}"#),
    );
    assert_eq!(live.show_hold(SID, now), Some(at("2026-10-15T03:00:20Z")));
    // another job's write has replaced the slot since: the end in the first
    // job's own file still holds
    put(
        data.join("run-state"),
        r#"{"jobId":"job-b","phase":"running","sessionId":"x","at":"2026-10-15T02:59:58.000Z"}"#,
    );
    put(
        data.join("run-states/job-a.json"),
        &format!(
            r#"{{"jobId":"job-a","phase":"ended","handoverId":"h1","sessionId":"{SID}","at":"2026-10-15T02:59:56.000Z"}}"#
        ),
    );
    assert_eq!(live.show_hold(SID, now), Some(at("2026-10-15T03:00:26Z")));
}

#[test]
fn an_auto_job_waits_for_a_panel_and_leaves_a_terminal_s_chat_alone() {
    let w = world("autohold");
    w.session(10, "idle", "claude-vscode");
    let live = w.live().with_seams(alive(true));
    let panel = live.live_sessions(&w.home()).unwrap();
    let job = json!({ "auto": true, "sessionId": SID, "cutUuid": "cut-1" });
    let now = at("2026-10-15T03:00:00Z");
    // no marker: nothing to wait for
    assert_eq!(live.auto_hold(&job, &panel, now), None);
    put(
        PathBuf::from(&w.p.data).join(format!("auto/{SID}_cut-1.json")),
        r#"{"resetsAt":"2026-10-15T03:10:00Z"}"#,
    );
    // the reset and 5 minutes
    assert_eq!(
        live.auto_hold(&job, &panel, now),
        Some(at("2026-10-15T03:15:00Z"))
    );
    assert!(!live.auto_terminal(&job, &panel), "a panel's own");
    // a terminal's claude holds the chat: no panel to wait for, and left alone
    w.session(10, "idle", "cli");
    let term = live.live_sessions(&w.home()).unwrap();
    assert_eq!(live.auto_hold(&job, &term, now), None);
    assert!(live.auto_terminal(&job, &term));
    // not an auto job: neither
    let plain = json!({ "auto": false, "sessionId": SID });
    assert_eq!(live.auto_hold(&plain, &panel, now), None);
    assert!(!live.auto_terminal(&plain, &term));
}

#[test]
fn shells_under_a_chat_are_counted_by_the_seam_else_from_the_table() {
    let w = world("shells");
    let seamed = w.live().with_seams(LiveSeams {
        shell_child: Some(Box::new(|p| match p {
            10 => Some(2),
            11 => Some(1),
            _ => None,
        })),
        ..LiveSeams::default()
    });
    assert_eq!(seamed.shell_children(&[10]), Some(2));
    assert_eq!(seamed.shell_children(&[10, 11]), Some(3));
    assert_eq!(seamed.shell_children(&[10, 12]), None, "one it cannot tell");
    assert_eq!(seamed.shell_children(&[0, -1]), None, "no pid asked");
    let table = w.live().with_seams(LiveSeams {
        table: Some(Box::new(|| {
            Some(vec![
                proc(10, 1, "claude"),
                proc(20, 10, "bash"),
                proc(21, 10, "BASH"),
                proc(22, 10, "node"),
                proc(23, 99, "bash"),
            ])
        })),
        ..LiveSeams::default()
    });
    // only Windows reads a table: elsewhere a shell holds nothing
    let want = if cfg!(windows) { Some(2) } else { None };
    assert_eq!(table.shell_children(&[10]), want);
}

/// A queued job waits for a chat whose status word this version does not
/// know, as for a busy one.
#[test]
fn a_status_word_not_known_defers_the_job() {
    let w = world("statusword");
    w.session(10, "compacting", "claude-vscode");
    let seams = LiveSeams {
        alive_entry: Some(Box::new(|_| true)),
        ..LiveSeams::default()
    };
    let live = w.live().with_seams(seams);
    let entries = live.live_sessions(&w.home()).unwrap();
    assert_eq!(
        (entries[0].status.as_str(), entries[0].status_word.as_str()),
        ("busy", "compacting")
    );
    let job = json!({ "provider": "claude", "sessionId": SID, "path": "" });
    let now = at("2026-01-01T01:00:00Z");
    assert_eq!(
        live.live_action(&job, &entries, now).action,
        prelive::Act::Defer
    );
}

#[test]
fn what_a_chat_is_to_do_follows_who_holds_it_and_what_it_has_out() {
    let w = world("action");
    w.session(10, "idle", "claude-vscode");
    let agent = r#"{"type":"user","timestamp":"2026-01-01T00:00:00.000Z","toolUseResult":{"status":"async_launched","agentId":"a1","description":"look"}}"#;
    let shell = r#"{"type":"user","timestamp":"2026-01-01T00:00:00.000Z","toolUseResult":{"backgroundTaskId":"b1","command":"npm run dev"}}"#;
    let file = transcript_of(&w, &[agent]);
    let seams = || LiveSeams {
        alive_entry: Some(Box::new(|_| true)),
        alive_pid: Some(Box::new(|_| true)),
        table: Some(Box::new(|| Some(Vec::new()))),
        shell_child: Some(Box::new(|p| (p == 10).then_some(1))),
        ..LiveSeams::default()
    };
    let live = w.live().with_seams(seams());
    let entries = live.live_sessions(&w.home()).unwrap();
    let job = json!({ "provider": "claude", "sessionId": SID, "path": file.to_string_lossy() });
    let now = at("2026-01-01T01:00:00Z");
    // an agent out: the chat is held, and says since when and what for
    let got = live.live_action(&job, &entries, now);
    assert_eq!(got.action, prelive::Act::Defer);
    let waits = got.background.expect("background");
    assert_eq!(waits.since, at("2026-01-01T00:00:00Z"));
    assert_eq!(waits.note.as_deref(), Some("look"));
    assert!(!waits.shell_only && !got.beside);
    // another tool's job, or nobody holding the chat: run
    let codex = json!({ "provider": "codex", "sessionId": SID, "path": file.to_string_lossy() });
    assert_eq!(
        live.live_action(&codex, &entries, now).action,
        prelive::Act::Run
    );
    assert_eq!(live.live_action(&job, &[], now).action, prelive::Act::Run);
    // nothing out: idle, by the config's liveIdle
    let bare = json!({ "provider": "claude", "sessionId": SID, "path": "" });
    assert_eq!(
        live.live_action(&bare, &entries, now).action,
        prelive::Act::Warn
    );
    put(
        PathBuf::from(&w.p.data).join("config.json"),
        r#"{"liveIdle":"stop"}"#,
    );
    assert_eq!(
        live.live_action(&bare, &entries, now).action,
        prelive::Act::Stop
    );
    // a shell alone is waited on for 20 minutes, then the idle action goes
    // in beside it
    fs::write(&file, format!("{shell}\n")).unwrap();
    let got = live.live_action(&job, &entries, at("2026-01-01T00:19:00Z"));
    assert_eq!(got.action, prelive::Act::Defer);
    assert!(got.background.as_ref().unwrap().shell_only && !got.beside);
    let got = live.live_action(&job, &entries, at("2026-01-01T00:20:00Z"));
    assert_eq!(got.action, prelive::Act::Stop);
    assert!(got.beside);
    // a prompt from the phone does not wait for it
    let mut phone = job.clone();
    phone["rule"] = json!("phone");
    let got = live.live_action(&phone, &entries, at("2026-01-01T00:01:00Z"));
    assert!(got.action == prelive::Act::Stop && got.beside);
    // and with no shell under the process, nothing is out
    let none = w.live().with_seams(LiveSeams {
        shell_child: Some(Box::new(|_| Some(0))),
        ..seams()
    });
    assert_eq!(
        none.live_action(&job, &entries, at("2026-01-01T00:10:00Z"))
            .action,
        prelive::Act::Stop
    );
}

#[test]
fn a_busy_chat_is_held_a_terminal_s_is_another_s_and_an_idle_window_s_is_stopped() {
    let w = world("judgestop");
    w.session(10, "idle", "claude-vscode");
    let reg = w.user.join(".claude/sessions");
    let seams = || LiveSeams {
        lookup: Some(Box::new(|_| Lookup {
            gone: false,
            child_start: None,
            parent: Some(Parent {
                pid: 9,
                name: "Code".into(),
                start: None,
            }),
        })),
        alive_entry: Some(Box::new(|_| true)),
        ..chain("Code")
    };
    let live = w.live().with_seams(seams());
    let judge = |live: &RunLive<'_>| {
        let entries = live.live_sessions(&w.home()).unwrap();
        live.stop_idle(
            &entries,
            &StopAsk {
                sid: SID,
                transcript: None,
                registry_dir: &reg,
                judge_only: true,
                grace_seconds: 0,
                host_pid: 0,
                started_before: None,
            },
            &mut || {},
        )
        .unwrap()
        .old
    };
    assert_eq!(judge(&live), Old::Live);
    w.session(10, "busy", "claude-vscode");
    assert_eq!(judge(&live), Old::Held);
    w.session(10, "waiting", "claude-vscode");
    assert_eq!(judge(&live), Old::Held);
    w.session(10, "idle", "cli");
    assert_eq!(
        judge(&live),
        Old::Other,
        "a terminal's claude is left alone"
    );
}

// ------------------------------------------------------------ the handover

/// The handover over the real leaves: a scratch registry, a table that
/// stops listing the chat's `claude` once its window answers `closing`, the
/// real run-state and ack files and watcher.log. Only the waits are shorter.
#[test]
fn a_handover_closes_the_tab_over_the_real_leaves() {
    use chatq_core::handover::Handed;
    use chatq_core::runstate::Run;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let w = world("handover-closes");
    w.session(10, "idle", "claude-vscode");
    let gone = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&gone);
    let mut seams = chain("Code");
    seams.table = Some(Box::new(move || {
        let mut t = vec![proc(9, 1, "Code"), proc(1, 0, "System")];
        if !seen.load(Ordering::SeqCst) {
            t.push(proc(10, 9, "claude"));
        }
        Some(t)
    }));
    seams.handover_waits = Some(chatq_core::handover::Waits {
        poll_ms: 20,
        ..Default::default()
    });
    let live = w.live().with_seams(seams);
    let job = json!({"id": "j1", "provider": "claude", "sessionId": SID, "home": w.home(), "state": "queued"});
    let entries = live.live_sessions(&w.home()).unwrap();
    assert_eq!(entries.len(), 1);
    // the window: answers what run-state asks, then its tab and process go
    let (state, ack) = (w.p.run_state(), w.p.run_ack_dir());
    let window = std::thread::spawn(move || {
        for _ in 0..250 {
            let id = fs::read_to_string(&state)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v["id"].as_str().map(str::to_string));
            if let Some(id) = id {
                fs::create_dir_all(&ack).unwrap();
                let a = json!({"id": id, "answer": "closing", "at": "2026-10-15T03:00:00Z"});
                fs::write(ack.join("9.json"), a.to_string()).unwrap();
                std::thread::sleep(Duration::from_millis(100));
                gone.store(true, Ordering::SeqCst);
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let mut run = Run {
        host_pids: vec![9],
        ..Run::default()
    };
    let mut io = RunHandover::new(&live, "");
    let got = io.run(&job, &entries, &mut run).unwrap();
    window.join().unwrap();
    assert_eq!(
        got,
        Handed::Left {
            live: None,
            closed: true
        }
    );
    assert!(run.tab_closed);
    // the id the window answered is the one run-state was written with
    let id = run.handover_id.clone().expect("the handover's id");
    let written: Value =
        serde_json::from_str(&fs::read_to_string(w.p.run_state()).unwrap()).unwrap();
    assert_eq!(
        (written["id"].as_str(), written["phase"].as_str()),
        (Some(id.as_str()), Some("handover"))
    );
    assert_eq!(written["hostPids"], json!([9]));
    let log = fs::read_to_string(w.p.log_dir().join("watcher.log")).unwrap();
    assert!(log.contains("handover 0f1e2d3c: 9 closing"), "{log}");
    assert!(
        log.contains("handover 0f1e2d3c: tab closed after "),
        "{log}"
    );
    // the window that closed its tab is noted, as Show notes one it ended
    assert!(Path::new(&w.p.data).join("idle-ended.json").exists());
}

#[test]
fn a_handover_no_window_answers_judges_the_chat_again() {
    use chatq_core::handover::{Handed, Waits};
    use chatq_core::runstate::Run;
    let w = world("handover-silent");
    w.session(10, "busy", "claude-vscode");
    let mut seams = chain("Code");
    seams.handover_waits = Some(Waits {
        ack: 0.1,
        poll_ms: 20,
        ..Default::default()
    });
    let live = w.live().with_seams(seams);
    let job = json!({"id": "j1", "provider": "claude", "sessionId": SID, "home": w.home(), "state": "queued"});
    let entries = live.live_sessions(&w.home()).unwrap();
    let mut run = Run {
        host_pids: vec![9],
        ..Run::default()
    };
    let started = std::time::Instant::now();
    let got = RunHandover::new(&live, "")
        .run(&job, &entries, &mut run)
        .unwrap();
    assert!(started.elapsed() >= Duration::from_millis(100));
    // busy: the run waits for the chat
    let Handed::Defer {
        act,
        live: now,
        closed,
    } = got
    else {
        panic!("{got:?}")
    };
    assert_eq!(act.action, chatq_core::prelive::Act::Defer);
    assert_eq!(now.len(), 1);
    assert!(!closed && !run.tab_closed);
    assert!(run.handover_id.is_some());
    let log = fs::read_to_string(w.p.log_dir().join("watcher.log")).unwrap();
    assert!(log.contains("handover 0f1e2d3c: 9 no answer"), "{log}");
    assert!(
        log.contains("the chat is in use now - the run waits"),
        "{log}"
    );
}

/// Two tabs of one window handed over for two jobs, one after the other:
/// each handover writes its own
/// id to run-state and deletes the window's stale ack before it waits, so the
/// answer to the second is not the first's left over. The fake window
/// answers each id it finds in run-state once, in the one ack file it keeps,
/// then drops that chat's process.
#[test]
fn two_handovers_one_after_the_other_each_get_their_own_answer() {
    use chatq_core::handover::Handed;
    use chatq_core::runstate::Run;
    use std::sync::{Arc, Mutex};
    const SID2: &str = "1a2b3c4d-5e6f-4789-8abc-def012345678";
    let w = world("handover-two");
    w.session(10, "idle", "claude-vscode");
    let body = format!(
        r#"{{"pid":11,"sessionId":"{SID2}","status":"idle","kind":"interactive","entrypoint":"claude-vscode"}}"#
    );
    fs::write(w.user.join(".claude/sessions/11.json"), body).unwrap();
    let gone: Arc<Mutex<Vec<u32>>> = Arc::default();
    let seen = Arc::clone(&gone);
    let seams = LiveSeams {
        table: Some(Box::new(move || {
            let mut t = vec![proc(9, 1, "Code"), proc(1, 0, "System")];
            let gone = seen.lock().unwrap();
            for pid in [10, 11] {
                if !gone.contains(&pid) {
                    t.push(proc(pid, 9, "claude"));
                }
            }
            Some(t)
        })),
        handover_waits: Some(chatq_core::handover::Waits {
            poll_ms: 20,
            ..Default::default()
        }),
        ..Default::default()
    };
    let live = w.live().with_seams(seams);
    let entries = live.live_sessions(&w.home()).unwrap();
    assert_eq!(entries.len(), 2);
    let of = |sid: &str| -> Vec<_> {
        let mine = entries.iter().filter(|e| e.session_id == sid);
        mine.cloned().collect()
    };
    let job = |id: &str, sid: &str| json!({"id": id, "provider": "claude", "sessionId": sid, "home": w.home(), "state": "queued"});

    // the window: one answer per id run-state shows, then that tab's process goes
    let (state, ack) = (w.p.run_state(), w.p.run_ack_dir());
    let (pids, answered) = (
        Arc::clone(&gone),
        Arc::new(Mutex::new(Vec::<String>::new())),
    );
    let said = Arc::clone(&answered);
    let window = std::thread::spawn(move || {
        for _ in 0..500 {
            let now: Option<Value> = fs::read_to_string(&state)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            let id = now.as_ref().and_then(|v| v["id"].as_str());
            if let Some(id) = id.filter(|id| !said.lock().unwrap().iter().any(|s| s == id)) {
                let pid = if now.as_ref().unwrap()["sessionId"] == SID {
                    10
                } else {
                    11
                };
                fs::create_dir_all(&ack).unwrap();
                let a = json!({"id": id, "answer": "closing", "at": "2026-10-15T03:00:00Z"});
                fs::write(ack.join("9.json"), a.to_string()).unwrap();
                said.lock().unwrap().push(id.to_string());
                std::thread::sleep(Duration::from_millis(100));
                pids.lock().unwrap().push(pid);
                if said.lock().unwrap().len() == 2 {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let (mut a, mut b) = (Run::default(), Run::default());
    for r in [&mut a, &mut b] {
        r.host_pids = vec![9];
    }
    let first = RunHandover::new(&live, "")
        .run(&job("j1", SID), &of(SID), &mut a)
        .unwrap();
    let second = RunHandover::new(&live, "")
        .run(&job("j2", SID2), &of(SID2), &mut b)
        .unwrap();
    window.join().unwrap();
    for got in [first, second] {
        assert_eq!(
            got,
            Handed::Left {
                live: None,
                closed: true
            }
        );
    }
    assert!(a.tab_closed && b.tab_closed);
    // two ids, answered in the order they were asked, each by its own run
    let (ida, idb) = (
        a.handover_id.clone().unwrap(),
        b.handover_id.clone().unwrap(),
    );
    assert_ne!(ida, idb);
    assert_eq!(*answered.lock().unwrap(), [ida, idb.clone()]);
    // the file the window keeps holds the last answer, not the first's
    let kept: Value =
        serde_json::from_str(&fs::read_to_string(w.p.run_ack_dir().join("9.json")).unwrap())
            .unwrap();
    assert_eq!(kept["id"], idb.as_str());
    // each job's own run-state file says the handover it was asked
    for (id, sid) in [("j1", SID), ("j2", SID2)] {
        let f = w.p.run_states_dir().join(format!("{id}.json"));
        let v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(
            (v["sessionId"].as_str(), v["phase"].as_str()),
            (Some(sid), Some("handover")),
            "{id}"
        );
    }
    let log = fs::read_to_string(w.p.log_dir().join("watcher.log")).unwrap();
    for sid in ["0f1e2d3c", "1a2b3c4d"] {
        assert!(log.contains(&format!("handover {sid}: 9 closing")), "{log}");
        assert!(
            log.contains(&format!("handover {sid}: tab closed after ")),
            "{log}"
        );
    }
}

#[test]
fn the_handover_seams_reach_it() {
    use chatq_core::handover::Waits;
    let w = world("handover-seams");
    let none = w.live();
    let io = RunHandover::new(&none, "");
    assert_eq!(io.waits(), Waits::default());
    assert!(io.on(&json!({})));
    assert!(!io.on(&json!({"handover": false})));
    let seams = LiveSeams {
        handover_off: true,
        handover_waits: Some(Waits {
            ack: 1.0,
            poll_ms: 100,
            ..Default::default()
        }),
        ..LiveSeams::default()
    };
    let off = w.live().with_seams(seams);
    let io = RunHandover::new(&off, "");
    assert!(
        !io.on(&json!({})),
        "the seam turns it off whatever the config says"
    );
    assert_eq!((io.waits().ack, io.waits().poll_ms), (1.0, 100));
    assert_eq!(io.waits().leave, chatq_core::handover::LEAVE_WAIT);
}

/// Every `RunLive` method the design named resolves, and every public method
/// of it is named: a method added or dropped without the list here is a
/// seam nobody decided on.
#[test]
fn every_run_live_method_is_in_the_spec_and_the_spec_names_only_those() {
    // the methods the spec names, kept here so the test needs no doc
    // file
    const NAMED: [&str; 35] = [
        "auto_hold",
        "auto_terminal",
        "background_open",
        "config",
        "entry_start",
        "find_transcript",
        "held_title",
        "idle_ended",
        "idle_seconds",
        "last_turn",
        "late_window",
        "live_action",
        "live_sessions",
        "new_chat_path",
        "parent_of",
        "process_alive",
        "process_table",
        "prompt_landed",
        "read_chunk",
        "read_range",
        "read_tail",
        "registry",
        "relist",
        "reload_request",
        "requests",
        "run_state",
        "select_open",
        "sessions_dir",
        "shell_children",
        "show_args",
        "show_fresh_run",
        "show_hold",
        "still_there",
        "stop_idle",
        "user_away",
    ];
    let src = include_str!("../runio.rs");
    let body = src.split("#[cfg(test)]").next().unwrap();
    let imp = body
        .split("impl<'a> RunLive<'a> {")
        .nth(1)
        .expect("the impl");
    let mut methods: Vec<&str> = imp
        .lines()
        .filter_map(|l| l.strip_prefix("    pub fn "))
        .filter_map(|l| l.split(['(', '<']).next())
        // the constructors make a RunLive; the rest are its live:: calls
        .filter(|m| !["new", "from_ctx", "with_seams"].contains(m))
        .collect();
    methods.sort_unstable();
    for m in &methods {
        assert!(NAMED.contains(m), "RunLive::{m} is not in the named list");
    }
    for c in &NAMED {
        assert!(
            methods.contains(c),
            "the list names RunLive::{c}: no such method"
        );
    }
}

#[test]
fn a_run_state_still_running_holds_the_chat_for_nothing() {
    let w = world("showhold-running");
    let live = w.live();
    put(
        PathBuf::from(&w.p.data).join("run-state"),
        &format!(
            r#"{{"phase":"running","handoverId":"h1","sessionId":"{SID}","at":"2026-10-15T02:59:55.000Z"}}"#
        ),
    );
    assert_eq!(live.show_hold(SID, at("2026-10-15T03:00:00Z")), None);
}
