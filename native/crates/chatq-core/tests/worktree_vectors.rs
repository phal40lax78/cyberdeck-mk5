//! native/vectors/worktree.json: [worktree] against src/queue.ps1's worktree
//! functions, under both PowerShells, over real git repositories.
//!
//! Every case builds the repositories its `setup` lists under a folder of its
//! own (the generator's own steps, tests/vectors/worktree.ps1), runs the
//! function, and answers as the generator does: the case's folder is `<D>` and
//! a named commit's sha its name in angle brackets. The registry and the
//! job's changes are compared as values, with the keys in the order they were
//! written. Needs git on PATH (the generator is skipped where there is none,
//! and so is this).
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::fsx;
use chatq_core::jobs::ps_int;
use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use chatq_core::worktree::{self, Git, SysGit};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// The commits a case named, in the order it made them: name and sha.
type Shas = Vec<(String, String)>;

/// The case's folder, made empty, with the data folder in it.
fn fresh(dir: &Path) -> (String, Paths) {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let d = std::path::absolute(dir)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let p = Paths::new(&d);
    fs::create_dir_all(&p.data).unwrap();
    (d, p)
}

fn git(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The generator's `Invoke-NvWtSetup`.
fn setup(ops: &Value, d: &str) -> Shas {
    let mut shas = Shas::new();
    for op in ops.as_array().into_iter().flatten() {
        let s = |k: &str| op[k].as_str().unwrap_or_default();
        let dir = if s("dir").is_empty() {
            Path::new(d).to_path_buf()
        } else {
            Path::new(d).join(s("dir"))
        };
        match s("op") {
            "init" => {
                fs::create_dir_all(&dir).unwrap();
                git(&dir, &["init", "-q", "-b", s("branch")], &[]);
                for (k, v) in [
                    ("core.autocrlf", "false"),
                    ("commit.gpgsign", "false"),
                    ("user.name", "vector"),
                    ("user.email", "vector@example.com"),
                ] {
                    git(&dir, &["config", k, v], &[]);
                }
            }
            "write" => {
                let f = Path::new(d).join(s("file"));
                fs::create_dir_all(f.parent().unwrap()).unwrap();
                fs::write(f, s("text").replace("\r\n", "\n")).unwrap();
            }
            "commit" => {
                let date = ("2026-01-02T03:04:05+00:00", "x");
                let envs = [("GIT_AUTHOR_DATE", date.0), ("GIT_COMMITTER_DATE", date.0)];
                git(&dir, &["-c", "core.autocrlf=false", "add", "-A"], &envs);
                git(
                    &dir,
                    &[
                        "-c",
                        "core.autocrlf=false",
                        "commit",
                        "-q",
                        "--allow-empty",
                        "-m",
                        s("name"),
                    ],
                    &envs,
                );
                shas.push((
                    s("name").to_string(),
                    git(&dir, &["rev-parse", "HEAD"], &[]),
                ));
            }
            "git" => {
                let args: Vec<String> = op["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| a.as_str().unwrap().replace("<D>", d))
                    .collect();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                git(&dir, &args, &[]);
            }
            "mkdir" => fs::create_dir_all(&dir).unwrap(),
            "rm" => fs::remove_dir_all(&dir).unwrap(),
            "junction" => {
                let made = Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(&dir)
                    .arg(Path::new(d).join(s("target")))
                    .stdout(Stdio::null())
                    .status()
                    .unwrap();
                assert!(made.success(), "mklink /J");
            }
            o => panic!("worktree vector: no setup step '{o}'"),
        }
    }
    shas
}

/// `<D>` the case's folder and `<name>` a named commit's sha; `json`: the
/// folder as a JSON string holds it.
fn expand_text(t: &str, d: &str, shas: &Shas, json: bool) -> String {
    let mut t = t.replace(
        "<D>",
        &if json {
            d.replace('\\', "\\\\")
        } else {
            d.to_string()
        },
    );
    for (n, sha) in shas {
        t = t.replace(&format!("<{n}>"), sha);
    }
    t
}

fn expand(v: &Value, d: &str, shas: &Shas) -> Value {
    match v {
        Value::String(s) => Value::String(expand_text(s, d, shas, false)),
        Value::Array(a) => Value::Array(a.iter().map(|x| expand(x, d, shas)).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), expand(x, d, shas)))
                .collect(),
        ),
        v => v.clone(),
    }
}

/// `needle` out of `text`, whatever its case, as `[regex]::Replace(..,
/// 'IgnoreCase')` does for a path (ASCII).
fn replace_ci(text: &str, needle: &str, with: &str) -> String {
    let (lt, ln) = (text.to_ascii_lowercase(), needle.to_ascii_lowercase());
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = lt[at..].find(&ln) {
        out.push_str(&text[at..at + i]);
        out.push_str(with);
        at += i + needle.len();
    }
    out.push_str(&text[at..]);
    out
}

/// The generator's `Hide-NvWtText`.
fn hide(text: &str, d: &str, shas: &Shas) -> String {
    let mut t = text.to_string();
    for (n, sha) in shas {
        t = t.replace(sha.as_str(), &format!("<{n}>"));
        t = t.replace(&sha[..7], &format!("<{n}:7>"));
    }
    t = replace_ci(&t, d, "<D>");
    t = replace_ci(&t, &d.replace('\\', "/"), "<D>");
    // and as a chat's folder name spells it (every other character a dash)
    let slug: String = d
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    replace_ci(&t, &slug, "<Dslug>")
}

/// The generator's `ConvertTo-NvWtNorm`.
fn norm(v: &Value, d: &str, shas: &Shas) -> Value {
    match v {
        Value::String(s) => Value::String(hide(s, d, shas)),
        Value::Array(a) => Value::Array(a.iter().map(|x| norm(x, d, shas)).collect()),
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (hide(k, d, shas), norm(x, d, shas)))
                .collect(),
        ),
        v => v.clone(),
    }
}

fn sorted(mut v: Vec<String>) -> Value {
    v.sort();
    json!(v)
}

/// The repository after: its branches and its worktrees (`Get-NvWtRepoView`).
fn repo_view(input: &Value, d: &str, a: &mut Map<String, Value>) {
    let repo = Path::new(d).join(input["repo"].as_str().unwrap_or_default());
    let lines = |t: String| -> Vec<String> {
        t.split('\n')
            .map(|l| l.trim_end_matches('\r').to_string())
            .filter(|l| !l.is_empty())
            .collect()
    };
    let branches = git(
        &repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
        &[],
    );
    a.insert("branches".into(), sorted(lines(branches)));
    let list = git(&repo, &["worktree", "list", "--porcelain"], &[]);
    let wts: Vec<String> = lines(list)
        .into_iter()
        .filter_map(|l| l.strip_prefix("worktree ").map(str::to_string))
        .collect();
    a.insert("worktrees".into(), json!(wts));
}

/// The registry, read back as the generator's `Read-NvWtRegistry` does.
fn registry(p: &Paths) -> Value {
    match fs::read_to_string(p.worktrees()) {
        Ok(t) => {
            serde_json::from_str(t.trim_start_matches('\u{feff}')).expect("registry reads back")
        }
        Err(_) => Value::Null,
    }
}

fn put_registry(input: &Value, p: &Paths, d: &str, shas: &Shas) {
    if let Some(t) = input["registry"].as_str() {
        fs::write(p.worktrees(), expand_text(t, d, shas, true)).unwrap();
    }
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let (d, p) = fresh(dir);
    // git looks no higher than the case's folder, as the generator has it: this
    // tree's own repository would answer for a folder that is no worktree.
    // SAFETY: the binary's one test is the only thread, and it is this one.
    unsafe { std::env::set_var("GIT_CEILING_DIRECTORIES", &d) };
    let shas = setup(&input["setup"], &d);
    put_registry(input, &p, &d, &shas);
    let claude = format!("{d}\\claude");
    let mut g = SysGit;
    // held until the function is over, so it waits its 3 s out
    let _held = (input["hold"] == true).then(|| fsx::try_lock(&p.worktrees_lock()).unwrap());
    let got: Value = match input["kind"].as_str().unwrap() {
        "slug" => {
            json!({ "value": worktree::branch_slug(input["title"].as_str().unwrap_or_default(), fl) })
        }
        "base" => {
            let b = worktree::base(
                &mut g,
                expand(&input["folder"], &d, &shas).as_str().unwrap(),
                input["dirty"] == true,
            );
            norm(
                &json!({
                    "error": b.error, "top": b.top, "main": b.main, "sub": b.sub, "home": b.home,
                    "head": b.head, "headName": b.head_name, "dirty": b.dirty,
                }),
                &d,
                &shas,
            )
        }
        "init" => {
            let mut job = expand(&input["job"], &d, &shas);
            let now = chrono::DateTime::parse_from_rfc3339(input["stamp"].as_str().unwrap())
                .unwrap()
                .to_utc();
            let got = match worktree::init(&mut g, &p, fl, &mut job, now, &claude) {
                Ok(g) => g,
                Err(e) => return report.fail(case, fl, format!("init threw: {e}")),
            };
            let mut calls = Vec::new();
            if got.saved {
                calls.push(json!({"call": "Save-ChatqJob", "existing": true}));
            }
            for l in got.line.iter().chain(&got.notes) {
                calls.push(json!({"call": "Write-ChatqJobLog", "text": l}));
            }
            let mut a = Map::new();
            a.insert(
                "result".into(),
                json!({
                    "error": got.error, "made": got.made, "reused": got.reused,
                    "branch": got.branch, "path": got.path,
                }),
            );
            a.insert("job".into(), job);
            a.insert("calls".into(), json!(calls));
            a.insert("registry".into(), registry(&p));
            repo_view(input, &d, &mut a);
            let home = Path::new(&d).join(input["homeDir"].as_str().unwrap_or_default());
            a.insert(
                "home".into(),
                fs::read_dir(&home).map_or(Value::Null, |r| {
                    sorted(
                        r.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                            .collect(),
                    )
                }),
            );
            norm(&Value::Object(a), &d, &shas)
        }
        "reset" => {
            let mut job = expand(&input["job"], &d, &shas);
            let did = worktree::reset_lost(&mut g, &p, fl, &mut job, &claude);
            let mut a = Map::new();
            a.insert("value".into(), json!(did));
            a.insert("job".into(), job);
            a.insert(
                "calls".into(),
                json!(if did {
                    vec![json!({"call": "Save-ChatqJob", "existing": true})]
                } else {
                    vec![]
                }),
            );
            a.insert("registry".into(), registry(&p));
            repo_view(input, &d, &mut a);
            norm(&Value::Object(a), &d, &shas)
        }
        "status" => {
            let s = worktree::status(&mut g, &expand(&input["entry"], &d, &shas));
            norm(
                &json!({
                    "exists": s.exists, "changes": s.changes, "ignored": s.ignored,
                    "commits": s.commits, "tip": s.tip, "error": s.error,
                }),
                &d,
                &shas,
            )
        }
        "work" => {
            let n = |k: &str| i64::from(ps_int(input["status"].get(k), fl).unwrap());
            json!({ "value": worktree::work(n("commits"), n("changes")) })
        }
        "entry" => {
            let path = expand(&input["path"], &d, &shas);
            let entry = (!input["entry"].is_null()).then(|| expand(&input["entry"], &d, &shas));
            worktree::set_entry(&p, fl, path.as_str().unwrap(), entry);
            norm(&json!({ "registry": registry(&p) }), &d, &shas)
        }
        k => return report.fail(case, fl, format!("no kind '{k}'")),
    };
    report.check_ordered(case, fl, &got);
}

#[test]
fn every_worktree_as_powershell_makes_and_reads_it() {
    if !SysGit.present() {
        eprintln!("worktree.json: skipped, git is not on PATH");
        return;
    }
    let cases = load("worktree");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/worktree_vectors");
    let mut report = Report::new("worktree.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            run(
                &mut report,
                case,
                fl,
                &root.join(format!("{i:03}-{}", common::edition(fl))),
            );
        }
    }
    report.finish();
}
