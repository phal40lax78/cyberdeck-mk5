//! native/vectors/overlay-actions.json:
//! the panel's settings, the chip's reload answer, the crash and
//! auto-continue switches and the answered-jobs close, as the PowerShell step
//! does them and the host does them itself ([chatq_overlay_collect::actions]).
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR;
//! its `data/` is the data folder. The clock is pinned (unless the case holds
//! a lock, whose 3 s of tries need a clock that moves) and the zone UTC. An
//! answer names a path as <D>/x, its slashes forward; a job file's stamps are
//! instants, <t:ms>, as the generator makes them.
//!
//! A case with a `spawn` list is a watcher started again: the launches are
//! recorded by the env's seam ([chatq_overlay_collect::respawn::Respawn]), which
//! answers by the list as the generator's `$script:ChatqSpawn` does. The tool's
//! root is the case folder (<R>), its data folder <D>; `moves` has the clock
//! move by the naps.
//!
//! After the vectors, the tests of what differs on purpose (see the module
//! doc of actions.rs): a config.json left as it is, a NaN opacity, a reload
//! answer that is neither word, a job file that holds a list; and a native
//! launch's pending.json, written before the child runs.
//!
//! Off Windows the made files and binaries have this system's separators and
//! names, and a launch's binary is read back as the vectors spell it.

mod common;

use chatq_core::culture::Culture;
use chatq_core::fsx::try_lock;
use chatq_core::launch::{self, Identity};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::actions::{self, ActEnv, Out};
use chatq_overlay_collect::host::act::Acted;
use chatq_overlay_collect::respawn::{Launch, Respawn};
use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The generator's pinned clock.
fn pinned() -> Instant {
    Utc.with_ymd_and_hms(2026, 10, 15, 5, 0, 0).unwrap()
}

fn utc() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(0).unwrap())
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

/// A case's folder, empty, and its name without a `\\?\` prefix.
fn fresh(group: &str, i: usize, fl: Flavour) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(group)
        .join(format!("{i}-{}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    let c = fs::canonicalize(&d).unwrap();
    PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))
}

fn put(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// The data folder of a case folder.
fn data(root: &Path) -> PathBuf {
    root.join("data")
}

fn env_of(root: &Path, fl: Flavour, real: bool) -> ActEnv {
    let mut e = ActEnv::new(Paths::new(&root.to_string_lossy()), fl, utc());
    if !real {
        e.now = Arc::new(pinned);
    }
    e
}

/// The clock moves only as `nap` moves it.
fn moving(e: &mut ActEnv) {
    let at = Arc::new(Mutex::new(pinned()));
    let a = at.clone();
    e.now = Arc::new(move || *a.lock().unwrap());
    e.nap = Arc::new(move |d| {
        let mut t = at.lock().unwrap();
        *t += chrono::Duration::from_std(d).unwrap();
    });
}

/// Set-NvActFiles: what a case's input names, under the data folder.
fn make(inp: &Value, root: &Path) {
    let d = data(root);
    fs::create_dir_all(&d).unwrap();
    if let Some(t) = inp.get("config").and_then(Value::as_str) {
        put(&d.join("config.json"), t.as_bytes());
    }
    if let Some(t) = inp.get("auto").and_then(Value::as_str) {
        put(&d.join("auto-continue.json"), t.as_bytes());
    }
    for j in inp["jobs"].as_array().into_iter().flatten() {
        let text = j
            .to_string()
            .replace("{D}", &d.to_string_lossy().replace('\\', "\\\\"));
        put(
            &d.join("queue").join(format!("{}.json", s(&j["id"]))),
            text.as_bytes(),
        );
    }
    for f in inp["files"].as_array().into_iter().flatten() {
        put(
            &d.join(common::native(s(&f["path"]))),
            s(&f["text"]).as_bytes(),
        );
    }
}

// --- a watcher started again ---------------------------------------------------

const LOADER: &str = "Chat-Session-Agent-Mk5.ps1";

/// What the seam saw and holds.
struct Seen {
    spawns: Arc<Mutex<Vec<Launch>>>,
    held: Arc<Mutex<Vec<File>>>,
}

/// Invoke-NvActRespawn's fixture: the loader (9.9.9), a chatqd that has
/// passed preflight where `native`, and a seam that records each launch and
/// answers by the `spawn` list: `ok` takes the lock as a watcher would,
/// `false` and `throw` do not start.
fn rig(inp: &Value, root: &Path, env: &mut ActEnv) -> Seen {
    let text = inp["loader"]
        .as_str()
        .unwrap_or("$script:ChatVersion = '9.9.9'\n");
    put(&root.join(LOADER), text.as_bytes());
    if inp["native"].as_bool() == Some(true) {
        let bin = root
            .join("bin")
            .join("9.9.9")
            .join(launch::TARGET)
            .join(if cfg!(windows) {
                "chatqd.exe"
            } else {
                "chatqd"
            });
        put(&bin, &[1, 2, 3]);
        // off Windows a file with no exec bit is not run
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let id = Identity::of(&bin).unwrap();
        launch::add_verified(&env.paths, &id, "9.9.9", pinned()).unwrap();
    }
    let vars: Vec<(String, String)> = inp["env"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| (k.clone(), s(v).to_string()))
        .collect();
    let culture = inp
        .get("cultureBlock")
        .and_then(Culture::from_json)
        .unwrap_or_else(Culture::invariant);
    let outcomes: Vec<String> = inp["spawn"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|o| s(o).to_string())
        .collect();
    let seen = Seen {
        spawns: Arc::default(),
        held: Arc::default(),
    };
    let (spawns, held) = (seen.spawns.clone(), seen.held.clone());
    let lock = env.paths.lock();
    env.respawn = Respawn {
        ps: s(&inp["ps"]).to_string(),
        env: Arc::new(move |n| vars.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone())),
        culture: Arc::new(move || culture.clone()),
        spawn: Arc::new(move |l, _before| {
            let mut v = spawns.lock().unwrap();
            let i = v.len();
            v.push(l.clone());
            match outcomes.get(i).map_or("ok", String::as_str) {
                "throw" => Err("boom".into()),
                "false" => Err(String::new()),
                _ => {
                    let f = try_lock(&lock).map_err(|e| e.to_string())?;
                    held.lock().unwrap().push(f);
                    Ok(())
                }
            }
        }),
    };
    seen
}

/// ConvertTo-NvActSpawn: the paths <R> and <D> (the longer first), slashes
/// forward, in the step's shape.
fn spawn_norm(l: &Launch, root: &Path, d: &Path) -> Value {
    let mut paths = vec![
        (root.to_string_lossy().into_owned(), "<R>"),
        (d.to_string_lossy().into_owned(), "<D>"),
    ];
    paths.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
    let fix = |t: &str| -> String {
        let mut t = t.to_string();
        for (p, tag) in &paths {
            let mut out = String::new();
            let mut rest = t.as_str();
            while let Some(i) = rest.to_lowercase().find(&p.to_lowercase()) {
                out.push_str(&rest[..i]);
                out.push_str(tag);
                rest = &rest[i + p.len()..];
            }
            out.push_str(rest);
            t = out;
        }
        let t = t.replace('\\', "/");
        if cfg!(windows) {
            t
        } else {
            // the vectors' chatqd is Windows': this system's, spelled so
            t.replace(
                &format!("/{}/chatqd", launch::TARGET),
                "/x86_64-pc-windows-msvc/chatqd.exe",
            )
        }
    };
    let mut args = l.args.clone();
    // a launch's id is random: `<launch id>`
    if let [.., flag, id] = args.as_mut_slice()
        && flag == "--launch-id"
    {
        *id = "<launch id>".into();
    }
    json!({
        "engine": "native",
        "exe": fix(&l.exe),
        "args": args.iter().map(|a| fix(a)).collect::<Vec<_>>(),
        "command": Value::Null,
    })
}

/// Get-NvActNative: the strikes in data/native/fuse.json and chatqd.log's
/// lines, each only where there is one.
fn native_left(d: &Path, got: &mut Value) {
    if let Ok(t) = fs::read_to_string(d.join("native").join("fuse.json")) {
        let j: Value = serde_json::from_str(&t).unwrap();
        got["strikes"] = j["strikes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| json!({ "why": k["why"], "pid": k["pid"] }))
            .collect();
    }
    if let Ok(t) = fs::read_to_string(d.join("logs").join("chatqd.log")) {
        got["chatqdLog"] = t
            .split('\n')
            .filter(|l| !l.is_empty())
            .filter_map(|l| l.split_once("  ").map(|(_, r)| json!(r)))
            .collect();
    }
}

// --- the answer ---------------------------------------------------------------

/// Get-NvActStanding: data/replies.json, `since` said as `<now-60>` where it
/// is the env's now less a minute, and the wake.
fn standing_left(d: &Path, env: &ActEnv, got: &mut Value) {
    if let Ok(t) = fs::read_to_string(d.join("replies.json")) {
        got["replies"] = match serde_json::from_str::<Value>(t.trim_start_matches('\u{FEFF}')) {
            Ok(mut v) => {
                let want = (env.now)().timestamp() - 60;
                if v["since"].as_i64().is_some_and(|n| (n - want).abs() < 30) {
                    v["since"] = json!("<now-60>");
                }
                norm(&v, d, true)
            }
            Err(_) => json!(t),
        };
    }
    if let Ok(t) = fs::read_to_string(d.join("wake")) {
        got["wake"] = json!(t.trim());
    }
}

/// A stamp of a job file, as an instant: `<t:ms>`.
fn instant_text(t: &str) -> Option<String> {
    let b = t.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[10] != b'T' {
        return None;
    }
    DateTime::parse_from_rfc3339(t)
        .ok()
        .map(|d| format!("<t:{}>", d.timestamp_millis()))
}

/// ConvertTo-NvActNorm: every path <D>/x, slashes forward; with `dates`, a
/// stamp an instant.
fn norm(v: &Value, dir: &Path, dates: bool) -> Value {
    match v {
        Value::String(t) => {
            if dates && let Some(i) = instant_text(t) {
                return json!(i);
            }
            let d = dir.to_string_lossy();
            let t = if t.len() >= d.len()
                && t.get(..d.len()).is_some_and(|h| h.eq_ignore_ascii_case(&d))
            {
                format!("<D>{}", &t[d.len()..])
            } else {
                t.clone()
            };
            json!(t.replace('\\', "/"))
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| norm(x, dir, dates)).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), norm(x, dir, dates)))
                .collect(),
        ),
        x => x.clone(),
    }
}

fn read_json(p: &Path, dir: &Path, dates: bool) -> Value {
    match fs::read(p) {
        Err(_) => Value::Null,
        Ok(b) => {
            let t = String::from_utf8_lossy(&b).into_owned();
            let v: Value = serde_json::from_str(t.trim_start_matches('\u{FEFF}'))
                .unwrap_or_else(|e| panic!("{}: {e}: {t}", p.display()));
            norm(&v, dir, dates)
        }
    }
}

/// Every file of a folder as name -> its JSON, in name order.
fn folder(d: &Path, root: &Path, dates: bool) -> Value {
    let mut names: Vec<_> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    let m: Map<String, Value> = names
        .into_iter()
        .filter(|n| !n.ends_with(".lock"))
        .map(|n| {
            let v = read_json(&d.join(&n), root, dates);
            (n, v)
        })
        .collect();
    Value::Object(m)
}

fn jobs_log(d: &Path) -> Value {
    let t = fs::read_to_string(d.join("logs").join("jobs.log")).unwrap_or_default();
    json!(
        t.split('\n')
            .map(|l| l.trim_end_matches('\r'))
            .filter(|l| !l.is_empty())
            .filter_map(|l| l.split_once("  ").map(|(_, r)| r.to_string()))
            .collect::<Vec<_>>()
    )
}

/// A lock another process has, taken as the product takes its own.
fn hold(inp: &Value, d: &Path) -> Option<File> {
    let name = inp.get("lock")?.as_str()?;
    Some(try_lock(&d.join(name)).unwrap())
}

/// The verb, and the log it wrote: `(text, always)` in the order written.
type Log = RefCell<Vec<(String, bool)>>;

fn call(env: &ActEnv, inp: &Value, log: &Log) -> Result<Acted, String> {
    let verb = inp["verb"].as_str().unwrap_or("");
    let mut always = |t: String| log.borrow_mut().push((t, true));
    let mut quiet = |t: String| log.borrow_mut().push((t, false));
    // the same order for both: one log
    let mut out = Out {
        always: &mut always,
        quiet: &mut quiet,
    };
    match s(&inp["op"]) {
        "config" => actions::config(env, verb, &mut out),
        "crash-on" | "crash-off" => actions::crash(env, verb, &mut out),
        "reload-answer" => actions::reload_answer(env, verb, &inp["reloads"], &mut out),
        "auto-on" | "auto-ask" | "auto-off" => {
            actions::auto_verb(env, verb, inp["closing"].as_bool().unwrap(), &mut out)
        }
        "auto-notice" => actions::auto_notice(env, &mut out),
        "answered-jobs" => {
            let ids: Vec<String> = inp["ids"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| s(i).to_string())
                .collect();
            actions::answered(env, &ids, &mut out)
        }
        "ask-answer" => {
            let keys: Vec<String> = inp["cuts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| s(k).to_string())
                .collect();
            if s(&inp["answer"]) != "leave" {
                return Err("a continue is ask_answer_step.rs's".into());
            }
            actions::ask_leave(env, &keys, s(&inp["source"]), &inp["ask"], &mut out)
        }
        "ask-watch" => actions::ask_watch(env, inp["alive"].as_bool().unwrap()),
        "startup" => actions::startup(env, &mut out),
        o => panic!("an op '{o}'"),
    }
}

/// The generator cuts the .NET text of a failed parse from a log line
/// (`<detail>`): the host words it its own way.
fn cut_net(t: &str) -> String {
    const P: &str = "panel config: Exception calling \"Parse\" with \"2\" argument(s): ";
    if t.starts_with(P) {
        return format!("{P}<detail>");
    }
    t.to_string()
}

fn run(case: &Case, i: usize, fl: Flavour, rep: &mut Report) {
    let inp = &case.input;
    let real = inp["real"].as_bool() == Some(true);
    let root = fresh("overlay-actions", i, fl);
    let d = data(&root);
    make(inp, &root);
    if case.name.contains("over the answer there already") {
        put(
            &d.join("reload-answer").join("4100.json"),
            br#"{"id":"old","answer":"reload","at":"2020-01-01T00:00:00.000Z"}"#,
        );
    }
    let mut env = env_of(&root, fl, real);
    let ps = starts_powershell(case.expect(fl));
    // with no PowerShell watcher to take the lock, `ask-watch` waits its 10 s
    // out, on a clock that moves
    let waits = ps && s(&inp["op"]) == "ask-watch";
    if inp["moves"].as_bool() == Some(true) || waits {
        moving(&mut env);
    }
    let seen = inp.get("spawn").map(|_| rig(inp, &root, &mut env));
    let log: Log = RefCell::new(Vec::new());
    let _hold = hold(inp, &d);
    let a = match call(&env, inp, &log) {
        Ok(a) => a,
        Err(e) => {
            rep.fail(case, fl, format!("an error: {e}"));
            return;
        }
    };
    let say: Vec<Value> = a.say.into_iter().map(Value::Object).collect();
    let mut got = json!({
        "done": a.done,
        "say": norm(&Value::Array(say), &d, false),
        "request": norm(&a.request, &d, false),
        "config": read_json(&d.join("config.json"), &d, false),
        "auto": read_json(&d.join("auto-continue.json"), &d, false),
        "reload": folder(&d.join("reload-answer"), &d, false),
        "jobs": folder(&d.join("queue"), &d, true),
        "jobsLog": jobs_log(&d),
        "log": log.borrow().iter().map(|(t, a)| json!({ "text": cut_net(t), "always": a })).collect::<Vec<_>>(),
    });
    if s(&inp["op"]) == "startup" {
        standing_left(&d, &env, &mut got);
    }
    // data/auto, where the ask's answers are marked: only where there is one
    if d.join("auto").is_dir() {
        got["markers"] = folder(&d.join("auto"), &d, false);
    }
    if let Some(seen) = &seen {
        let spawns = seen.spawns.lock().unwrap();
        got["spawns"] = spawns.iter().map(|l| spawn_norm(l, &root, &d)).collect();
        native_left(&d, &mut got);
    }
    if !ps {
        rep.check(&case.edited(&reworded), fl, &got);
        return;
    }
    // Rust starts no PowerShell watcher. Where the step started one, what
    // Rust does instead is checked here and then left out of the comparison
    let starts_chatqd =
        case.name.contains("says ps") || case.name.contains("a launch never acked is a strike");
    // chatqd.log: that no chatqd could be started is Rust's own line
    if let Some(Value::Array(lines)) = got.get_mut("chatqdLog") {
        lines.retain(|l| !s(l).starts_with("the watcher was not started: "));
        if lines.is_empty() {
            got.as_object_mut().unwrap().remove("chatqdLog");
        }
    }
    // under `CHATQ_ENGINE=ps` or `watcher: ps`, and after a strike this very
    // start found, chatqd is started instead
    if starts_chatqd {
        let l = got["spawns"].as_array().cloned().unwrap_or_default();
        if l.len() != 1 || !s(&l[0]["exe"]).contains("chatqd") {
            rep.fail(case, fl, format!("chatqd was to be started once: {l:?}"));
            return;
        }
    }
    // with none to start, `ask-watch` waits out its 10 s and says so
    let failed = waits && !starts_chatqd && got["request"] == json!({ "watcher": "failed" });
    if failed && got["say"][0]["text"] != NOT_STARTED {
        rep.fail(case, fl, format!("not said: {}", got["say"]));
        return;
    }
    let spawned = got.get("spawns").cloned();
    let said = got.get("say").cloned();
    let edit = move |v: &mut Value| {
        let Some(v) = v.as_object_mut() else { return };
        if failed {
            v.insert("say".into(), said.clone().unwrap_or_default());
            v.insert("request".into(), json!({ "watcher": "failed" }));
        }
        if starts_chatqd {
            v.insert("spawns".into(), spawned.clone().unwrap_or_default());
        } else if let Some(Value::Array(a)) = v.get_mut("spawns") {
            a.retain(|l| l["engine"] != "ps");
        }
    };
    rep.check(&case.edited(&edit), fl, &got);
}

/// The balloon of a watcher that did not start, the step's pointing at the
/// PowerShell watcher.
const NOT_STARTED: &str = "the watcher did not start - data/logs/chatqd.log may say why";

/// The step's balloon text for it, said as Rust says it.
fn reworded(v: &mut Value) {
    if let Some(Value::Array(a)) = v.get_mut("say") {
        for e in a {
            if e["text"] == "the watcher did not start - chatqrun -Foreground shows why" {
                e["text"] = json!(NOT_STARTED);
            }
        }
    }
}

/// Whether the step started a PowerShell watcher in this answer.
fn starts_powershell(expect: &Value) -> bool {
    expect["spawns"]
        .as_array()
        .is_some_and(|a| a.iter().any(|l| l["engine"] == "ps"))
}

#[test]
fn overlay_actions_match_powershell() {
    let mut rep = Report::new("overlay-actions");
    for (i, case) in load("overlay-actions").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}

// --- what differs on purpose --------------------------------------------------

fn quiet_run(
    group: &str,
    config: Option<&str>,
    f: impl FnOnce(&ActEnv, &mut Out) -> Result<Acted, String>,
) -> (PathBuf, Result<Acted, String>, Vec<(String, bool)>) {
    let root = fresh(group, 0, Flavour::Core);
    if let Some(c) = config {
        put(&data(&root).join("config.json"), c.as_bytes());
    }
    let env = env_of(&root, Flavour::Core, false);
    let log: Log = RefCell::new(Vec::new());
    let mut always = |t: String| log.borrow_mut().push((t, true));
    let mut quiet = |t: String| log.borrow_mut().push((t, false));
    let r = f(
        &env,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    );
    let l = log.borrow().clone();
    (root, r, l)
}

/// A config.json that will not read or is no object is left as it is: the
/// verb fails and says so, where the step writes `{}` over the first.
#[test]
fn a_config_that_will_not_be_trusted_is_left_as_it_is() {
    for (i, text) in ["{bad", "[1,2]", "7"].into_iter().enumerate() {
        for verb in ["config maxRows 5", "crash-off", "auto-on"] {
            let (root, r, log) = quiet_run(
                &format!("overlay-actions-keep-{i}"),
                Some(text),
                |e, o| match verb {
                    "config maxRows 5" => actions::config(e, verb, o),
                    "crash-off" => actions::crash(e, verb, o),
                    _ => actions::auto_verb(e, verb, false, o),
                },
            );
            let a = r.unwrap_or_else(|e| panic!("{verb} over {text}: {e}"));
            assert!(!a.done, "{verb} over {text}");
            assert_eq!(
                fs::read_to_string(data(&root).join("config.json")).unwrap(),
                text,
                "{verb}: the file stays"
            );
            assert!(
                log.iter().all(|(_, always)| !always),
                "{verb} over {text}: {log:?}"
            );
            assert_eq!(log.len(), 1, "{verb} over {text}: one line, {log:?}");
        }
    }
}

/// A paired phone's `reply.pairedAt` no longer stops a setting: the verb
/// writes, and the date stays the string it was.
#[test]
fn a_config_that_holds_a_date_is_written_with_the_date_kept() {
    let stamp = "2026-11-29T17:57:43.3927977Z";
    let text = format!("{{\"reply\":{{\"on\":true,\"pairedAt\":\"{stamp}\"}}}}");
    let (root, r, _) = quiet_run("overlay-actions-dated", Some(&text), |e, o| {
        actions::config(e, "config theme light", o)
    });
    assert!(r.unwrap().done);
    let after: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(data(&root).join("config.json")).unwrap())
            .unwrap();
    assert_eq!(after["reply"]["pairedAt"], stamp, "{after}");
    assert_eq!(after["overlay"]["theme"], "light", "{after}");
}

/// An opacity of NaN is refused (the step would write NaN into config.json).
#[test]
fn a_nan_opacity_is_refused() {
    let (root, r, log) = quiet_run("overlay-actions-nan", None, |e, o| {
        actions::config(e, "config opacity NaN", o)
    });
    assert!(!r.unwrap().done);
    assert!(!data(&root).join("config.json").exists(), "nothing written");
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(!log[0].1, "{log:?}");
}

/// A reload answer that is neither word writes nothing and is logged.
#[test]
fn a_reload_answer_that_is_neither_word_writes_nothing() {
    let reloads = json!([{ "pid": 4100, "id": "r1", "window": "w" }]);
    let (root, r, log) = quiet_run("overlay-actions-badword", None, |e, o| {
        actions::reload_answer(e, "reload-answer 4100:r1 maybe", &reloads, o)
    });
    let a = r.unwrap();
    assert!(!a.done && a.say.is_empty());
    assert!(
        !data(&root).join("reload-answer").exists(),
        "nothing written"
    );
    assert!(log[0].0.starts_with("panel reload-answer: "), "{log:?}");
}

/// A job file that holds a list of one is that job (Windows PowerShell
/// unrolls it), and is written as the job.
#[test]
fn a_job_file_that_holds_a_list_of_one_is_that_job() {
    let root = fresh("overlay-actions-list", 0, Flavour::Desktop);
    let f = data(&root).join("queue").join("j1.json");
    let text = r#"[{"id":"j1","seq":7,"kind":"prompt","state":"needs-input","title":"t","createdAt":"2026-10-15T04:00:00.000Z","history":[]}]"#;
    put(&f, text.as_bytes());
    let env = env_of(&root, Flavour::Desktop, false);
    let mut always = |_: String| {};
    let mut quiet = |_: String| {};
    let r = actions::answered(
        &env,
        &["j1".to_string()],
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    );
    assert!(r.is_ok(), "{r:?}");
    let job: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
    assert_eq!(job["id"], "j1");
    assert_ne!(job["state"], "needs-input", "{job}");
}

// --- the ask's watcher --------------------------------------------------------

/// A jobs folder that cannot be listed is not read as "nothing queued": it is
/// said, and no watcher is started.
#[test]
fn a_queue_that_cannot_be_listed_is_said_and_starts_no_watcher() {
    let root = fresh("overlay-actions-watch", 3, Flavour::Core);
    put(&data(&root).join("queue"), b"a file where the folder is");
    let mut e = napping(&root);
    let seen = counting(&mut e);
    let a = actions::ask_watch(&e, true).unwrap();
    assert_eq!(a.request, json!({ "watcher": "failed" }));
    assert_eq!(a.say.len(), 1);
    assert_eq!(
        a.say[0]["text"],
        "the queue folder cannot be listed - the watcher was not checked."
    );
    assert!(seen.lock().unwrap().is_empty(), "nothing was started");
}

fn queued_job(root: &Path) {
    put(
        &data(root).join("queue").join("j1.json"),
        br#"{"id":"j1","seq":1,"kind":"prompt","state":"queued","title":"t","createdAt":"2026-10-15T04:00:00.000Z"}"#,
    );
}

/// An env whose clock moves only as `nap` moves it.
fn napping(root: &Path) -> ActEnv {
    let mut e = env_of(root, Flavour::Core, false);
    moving(&mut e);
    e
}

/// A seam that counts the launches it is asked for and starts none.
fn counting(e: &mut ActEnv) -> Arc<Mutex<Vec<Launch>>> {
    let seen: Arc<Mutex<Vec<Launch>>> = Arc::default();
    let s = seen.clone();
    e.respawn.spawn = Arc::new(move |l, _| {
        s.lock().unwrap().push(l.clone());
        Err("not started".into())
    });
    seen
}

/// No watcher after 10 s with a job queued is failed, said in a balloon, and
/// a request that never had a watcher starts none.
#[test]
fn a_watcher_that_never_comes_is_failed_after_ten_seconds() {
    let root = fresh("overlay-actions-watch", 0, Flavour::Core);
    queued_job(&root);
    let mut e = napping(&root);
    let seen = counting(&mut e);
    let a = actions::ask_watch(&e, false).unwrap();
    assert!(a.done);
    assert_eq!(a.request, json!({ "watcher": "failed" }));
    assert_eq!(a.say.len(), 1);
    assert_eq!(
        a.say[0]["text"],
        "the watcher did not start - data/logs/chatqd.log may say why"
    );
    assert!(seen.lock().unwrap().is_empty(), "nothing was started");
}

/// A watcher that was up, gone with a job queued, with no chatqd to start:
/// nothing is started, chatqd.log says why once, the job stays queued, and it
/// is failed 10 s on.
#[test]
fn a_watcher_gone_with_no_chatqd_to_use_is_not_started_and_says_why() {
    let root = fresh("overlay-actions-watch", 1, Flavour::Core);
    queued_job(&root);
    put(&root.join(LOADER), b"$script:ChatVersion = '9.9.9'\n");
    let mut e = napping(&root);
    let seen = counting(&mut e);
    let a = actions::ask_watch(&e, true).unwrap();
    assert_eq!(a.request, json!({ "watcher": "failed" }));
    assert!(seen.lock().unwrap().is_empty(), "nothing was started");
    let log = fs::read_to_string(data(&root).join("logs").join("chatqd.log")).unwrap();
    assert_eq!(
        log.matches("  the watcher was not started: no runnable chatqd at ")
            .count(),
        1,
        "{log}"
    );
    assert!(
        fs::read_dir(data(&root).join("queue")).unwrap().count() > 0,
        "the job stays"
    );
}

/// `CHATQ_ENGINE=ps` and config.json's `watcher: ps` are read as absent:
/// chatqd is started.
#[test]
fn the_words_that_picked_powershell_are_read_as_absent() {
    for (i, (env_word, config)) in [(Some("ps"), "{}"), (None, r#"{"watcher":"ps"}"#)]
        .into_iter()
        .enumerate()
    {
        let root = fresh("overlay-actions-engine", i, Flavour::Core);
        queued_job(&root);
        put(&data(&root).join("config.json"), config.as_bytes());
        let mut e = napping(&root);
        let input = json!({
            "native": true,
            "spawn": [],
            "ps": r"C:\fake\ps\powershell.exe",
            "env": env_word.map(|w| json!({ "CHATQ_ENGINE": w })),
        });
        let _ = rig(&input, &root, &mut e);
        let seen = counting(&mut e);
        let _ = actions::ask_watch(&e, true).unwrap();
        let v = seen.lock().unwrap();
        assert_eq!(v.len(), 1, "{env_word:?} {config}: {v:?}");
        assert!(v[0].exe.contains("chatqd"), "{v:?}");
    }
}

/// A strike this very start finds does not stop it, there being nothing else
/// to start; the one that blows the fuse does.
#[test]
fn a_strike_just_found_stops_only_the_third_start() {
    for before in [0, 2] {
        let root = fresh("overlay-actions-struck", before, Flavour::Core);
        queued_job(&root);
        let mut e = napping(&root);
        let input = json!({ "native": true, "spawn": [], "ps": r"C:\fake\ps\powershell.exe" });
        let _ = rig(&input, &root, &mut e);
        let seen = counting(&mut e);
        for _ in 0..before {
            let now = (e.now)();
            chatq_core::launch::record_strike(&e.paths, "9.9.9", "crash", None, now).unwrap();
        }
        // a launch long ago that no watcher acked
        put(
            &e.paths.pending(),
            br#"{"version":"9.9.9","at":"2001-01-01T00:00:00.0000000Z"}"#,
        );
        let _ = actions::ask_watch(&e, true).unwrap();
        let log = fs::read_to_string(data(&root).join("logs").join("chatqd.log")).unwrap();
        assert!(
            log.contains("fuse strike: a launch was never acked"),
            "{log}"
        );
        let started = seen.lock().unwrap().len();
        assert_eq!(started, usize::from(before == 0), "{before} before: {log}");
    }
}

/// A host with no loader beside it has nothing to start a watcher with: no
/// launch, and the wait is the request's own.
#[test]
fn no_loader_no_launch() {
    let root = fresh("overlay-actions-watch", 2, Flavour::Core);
    queued_job(&root);
    let mut e = napping(&root);
    let seen = counting(&mut e);
    let a = actions::ask_watch(&e, true).unwrap();
    assert_eq!(a.request, json!({ "watcher": "failed" }));
    assert!(seen.lock().unwrap().is_empty());
}

/// A native launch leaves pending.json before the child can run (chatqd's
/// respawn does the same), where the step writes it after; a child that then
/// does not start takes its record back and leaves a strike.
#[test]
fn a_native_launch_writes_pending_before_the_child_runs() {
    for fail in [false, true] {
        let root = fresh("overlay-actions-pending", usize::from(fail), Flavour::Core);
        queued_job(&root);
        let mut e = napping(&root);
        let input = json!({ "native": true, "spawn": [], "ps": r"C:\fake\ps\powershell.exe" });
        let _ = rig(&input, &root, &mut e);
        let pending = e.paths.pending();
        let at_run = Arc::new(Mutex::new(None));
        let seen = at_run.clone();
        let line_id = Arc::new(Mutex::new(None));
        let on_line = line_id.clone();
        e.respawn.spawn = Arc::new(move |l, before| {
            let n = l.args.len();
            assert_eq!(l.args[n - 2], "--launch-id");
            *on_line.lock().unwrap() = Some(l.args[n - 1].clone());
            before(4_242_421);
            *seen.lock().unwrap() = fs::read_to_string(&pending).ok();
            if fail { Err("denied".into()) } else { Ok(()) }
        });
        let _ = actions::ask_watch(&e, true).unwrap();
        let text = at_run
            .lock()
            .unwrap()
            .clone()
            .expect("pending before the run");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["pid"], 4_242_421);
        assert_eq!(v["version"], "9.9.9");
        let on_line = line_id.lock().unwrap().clone().expect("an id on the line");
        assert!(!on_line.is_empty());
        assert_eq!(
            v["id"],
            on_line.as_str(),
            "the record is the one the child acks by"
        );
        let left = e.paths.pending().exists();
        assert_eq!(left, !fail, "a failed start takes its record back");
        assert_eq!(e.paths.fuse().exists(), fail, "and leaves a strike");
    }
}

/// A replies.json or a reply.hours that will not read where a standing is
/// wanted is said, the start fails, and nothing is written.
#[test]
fn a_standing_that_will_not_read_is_not_started_and_nothing_is_written() {
    const ON: &str = r#"{"reply":{"on":true,"topic":"t","key":"k","listen":"ALWAYS"}}"#;
    let root = fresh("overlay-actions-standing", 0, Flavour::Core);
    put(&data(&root).join("config.json"), ON.as_bytes());
    let e = env_of(&root, Flavour::Core, false);
    assert!(!actions::startup_unreadable(&e).is_some());
    // a list where replies.json is an object
    put(&data(&root).join("replies.json"), b"[1]");
    assert!(actions::startup_unreadable(&e).is_some());
    fs::remove_file(data(&root).join("replies.json")).unwrap();
    put(
        &data(&root).join("config.json"),
        br#"{"reply":{"on":true,"topic":"t","key":"k","listen":"always","hours":"0x10"}}"#,
    );
    assert!(actions::startup_unreadable(&e).is_some());
    let mut a = |_: String| {};
    let mut q = |_: String| {};
    assert!(
        actions::startup(
            &e,
            &mut Out {
                always: &mut a,
                quiet: &mut q
            }
        )
        .is_err()
    );
    assert!(
        !data(&root).join("replies.json").exists(),
        "nothing written"
    );
    assert!(!data(&root).join("wake").exists(), "nothing written");
}
