//! chatfind, chatproviders and chatindex. The first two print one line of
//! ASCII JSON per object, which [src/thin.ps1](src/thin.ps1) turns into the
//! objects scripts read; what is no object goes to stderr.

use super::rows::{self, Ctx};
use crate::complete::ascii;
use crate::out;
use crate::req::Request;
use chatq_core::clifind;
use chatq_core::describe::read_all_text;
use chatq_core::live::index::IndexRow;
use chatq_core::permitbridge::wildcard::like;
use chatq_overlay_collect::index::{self, Homes, Provider};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// What chatfind was asked.
#[derive(Default)]
pub struct Find<'a> {
    pub needle: &'a str,
    pub providers: Vec<&'a str>,
    pub deep: bool,
    /// hidden chats too
    pub all: bool,
    pub all_projects: bool,
}

/// A line of the file holds the text, in any case.
fn holds(path: &str, needle: &str, ctx: &Ctx) -> bool {
    let needle = needle.to_lowercase();
    read_all_text(Path::new(path), ctx.fl)
        .is_some_and(|t| t.lines().any(|l| l.to_lowercase().contains(&needle)))
}

/// The title, or a prompt the index keeps, `-like "*$Needle*"`.
fn matches(row: &IndexRow, pattern: &str) -> Result<bool, String> {
    for text in std::iter::once(&row.title)
        .chain(&row.first)
        .chain(&row.last)
    {
        if like(text, pattern)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The matches as chatfind's objects, in the index's order. Err is a needle
/// `-like` takes for a broken pattern.
pub fn find(ctx: &Ctx, ask: &Find, rows: Vec<IndexRow>) -> Result<Vec<Value>, String> {
    let pattern = format!("*{}*", ask.needle);
    let mut found = Vec::new();
    for row in rows::select_in_project(ctx, rows, ask.all_projects) {
        if row.hidden && !ask.all {
            continue;
        }
        let hit = if ask.deep {
            holds(&row.path, ask.needle, ctx)
        } else {
            matches(&row, &pattern)?
        };
        if !hit {
            continue;
        }
        let Some((len, touched)) = rows::stat(&row.path) else {
            continue;
        };
        let Some(when) = ctx.when(&row) else { continue };
        let recent = if rows::same(&row.first.join("\n"), &row.last.join("\n")) {
            "(same)".to_string()
        } else {
            rows::messages(&row.last)
        };
        let mb = (len as f64 / 1_048_576.0 * 100.0).round_ties_even() / 100.0;
        found.push(json!({
            "Title": row.title,
            "Titled": row.titled,
            "Provider": row.provider,
            "Id": row.id,
            "Group": row.group,
            "Age": ctx.age(when),
            "LastAt": ctx.clock(when, "%Y-%m-%d %H:%M"),
            "Touched": ctx.age(touched),
            "MB": mb,
            "First": rows::messages(&row.first),
            "Recent": recent,
        }));
    }
    Ok(found)
}

pub fn run_find(r: &Request) -> i32 {
    let needle = r.list("Text").join(" ");
    if needle.is_empty() {
        out::error(
            "chatfind: usage: chatfind \"text\" [-Provider claude,copilot,codex,gemini,antigravity,copilotcli] [-Deep] [-All] [-AllProjects]",
        );
        return 1;
    }
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let ask = Find {
        needle: &needle,
        providers: r.list("Provider"),
        deep: r.flag("Deep"),
        all: r.flag("All"),
        all_projects: r.flag("AllProjects"),
    };
    let done = rows::sync_said(&ctx, &ask.providers, false);
    match find(&ctx, &ask, done.rows) {
        Ok(found) => {
            for v in &found {
                out::line(&ascii(v));
            }
            0
        }
        Err(why) => {
            out::error(&format!("chatfind: {why}"));
            1
        }
    }
}

pub fn run_index(r: &Request) -> i32 {
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let asked = r.list("Provider");
    let done = rows::sync_said(&ctx, &asked, r.flag("Force"));
    let names: &[&str] = if asked.is_empty() {
        &rows::PROVIDERS
    } else {
        &asked
    };
    out::line(&format!(
        "indexed {} chats from: {}",
        done.rows.len(),
        names.join(", ")
    ));
    0
}

/// Where a provider keeps its chats (its `Root`).
fn root(name: &str, h: &Homes) -> PathBuf {
    match name {
        "claude" => h.claude.join("projects"),
        "copilot" => h.code_user.join("workspaceStorage"),
        "codex" => h.codex.join("sessions"),
        "gemini" => h.gemini.join("tmp"),
        "antigravity" => h.gemini.join("antigravity-cli").join("brain"),
        _ => h.copilot.join("session-state"),
    }
}

/// A CLI's version: the first line of `--version`, its first x.y.z. A CLI
/// that says nothing for 30 s is stopped.
fn version(exe: &str) -> Option<String> {
    let mut child = Command::new(exe)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    let (send, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut pipe, &mut text);
        let _ = send.send(text);
    });
    let text = said.recv_timeout(Duration::from_secs(30));
    if text.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    first_version(text.ok()?.lines().next()?)
}

fn first_version(line: &str) -> Option<String> {
    let digits = |s: &str| s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    for (at, _) in line.char_indices() {
        let mut rest = &line[at..];
        let mut len = 0;
        for part in 0..3 {
            let n = digits(rest);
            if n == 0 {
                break;
            }
            len += n;
            rest = &rest[n..];
            if part == 2 {
                return Some(line[at..at + len].to_string());
            }
            let Some(after) = rest.strip_prefix('.') else {
                break;
            };
            len += 1;
            rest = after;
        }
    }
    None
}

/// What chatq runs of a provider: [Cli, CliVersion, CliFrom, Warning].
pub(super) fn cli_report(name: &str, env: &clifind::Env) -> [Value; 4] {
    let none = [Value::Null, Value::Null, Value::Null, Value::Null];
    // VS Code's Copilot Chat has no CLI chatq resumes a chat with, and
    // Gemini CLI's chats none it queues into
    if !["claude", "codex", "antigravity", "copilotcli"].contains(&name) {
        return none;
    }
    let Some(pick) = clifind::exe_pick(name, env) else {
        return none;
    };
    let ver = version(&pick.path);
    let from = match pick.from {
        "PATH" => "on PATH".to_string(),
        "bundled" => "the VS Code extension's copy".to_string(),
        "local" if name == "antigravity" => "agy's own install".to_string(),
        "local" => "Claude Code's own install".to_string(),
        other => format!("from {other}"),
    };
    let mut warn = Value::Null;
    if pick.from == "PATH"
        && (name == "claude" || name == "codex")
        && let Some(b) = clifind::bundled(name, env)
        && !rows::same(&b.to_string_lossy(), &pick.path)
    {
        let theirs = version(&b.to_string_lossy());
        if let (Some(mine), Some(theirs)) = (&ver, &theirs)
            && let (Some(a), Some(b)) =
                (clifind::parse_version(mine), clifind::parse_version(theirs))
            && clifind::cmp_version(&a, &b).is_lt()
        {
            warn = json!(format!(
                "the {name} on PATH ({mine}) is older than the VS Code extension's ({theirs}), and chatq runs the one on PATH - update it, or remove it to use the extension's"
            ));
        }
    }
    [json!(pick.path), json!(ver), json!(from), warn]
}

/// chatproviders' objects, one per provider.
pub fn providers(homes: &Homes, env: &clifind::Env) -> Vec<Value> {
    rows::PROVIDERS
        .iter()
        .map(|&name| {
            let which = match name {
                "copilot" => Some(Provider::Copilot),
                other => Provider::parse(other),
            };
            let files = which.map(|p| index::files(p, homes)).unwrap_or_default();
            let bytes: u64 = files.iter().map(|(_, len)| len).sum();
            let mb = (bytes as f64 / 1_048_576.0 * 10.0).round_ties_even() / 10.0;
            let at = root(name, homes);
            let [cli, ver, from, warn] = cli_report(name, env);
            json!({
                "Provider": name,
                "Present": at.exists(),
                "Chats": files.len(),
                "MB": mb,
                "Root": at.to_string_lossy(),
                "Cli": cli,
                "CliVersion": ver,
                "CliFrom": from,
                "Warning": warn,
            })
        })
        .collect()
}

pub fn run_providers(r: &Request) -> i32 {
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let env = clifind::Env::process(
        &chatq_overlay_collect::paths::user_home(),
        &ctx.homes.claude,
    );
    for v in providers(&ctx.homes, &env) {
        out::line(&ascii(&v));
    }
    0
}

/// Made-up CLIs under a scratch home, for [cli_report] and what prints it.
#[cfg(test)]
pub(super) mod fake {
    use super::*;

    /// A folder of the case's own, emptied first.
    pub fn home(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target")
            .join("test-data")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Nothing overridden, and PATH is `home/onpath` alone.
    pub fn env(home: &Path) -> clifind::Env {
        clifind::Env {
            chatq_claude: String::new(),
            chatq_codex: String::new(),
            chatq_antigravity: String::new(),
            chatq_copilotcli: String::new(),
            home: home.to_path_buf(),
            claude_home: home.join(".claude"),
            path: home.join("onpath").into_os_string(),
            pathext: ".CMD".into(),
            windows: cfg!(windows),
        }
    }

    /// A CLI in `dir` whose `--version` says `says`.
    pub fn cli(dir: &Path, name: &str, says: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        #[cfg(windows)]
        {
            let p = dir.join(format!("{name}.cmd"));
            std::fs::write(&p, format!("@echo off\r\necho {says}\r\n")).unwrap();
            p
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        }
    }

    /// The Codex extension's copy, newer than 0.x and older than 999: on
    /// Windows it has to be a codex.exe, so curl stands in.
    pub fn bundled_codex(home: &Path) -> PathBuf {
        let mut dir = home.join(".vscode");
        dir.extend(["extensions", "openai.chatgpt-0.159.2-x", "bin", "x"]);
        #[cfg(windows)]
        {
            std::fs::create_dir_all(&dir).unwrap();
            let root = std::env::var_os("SystemRoot").unwrap();
            let curl = Path::new(&root).join("System32").join("curl.exe");
            let p = dir.join("codex.exe");
            std::fs::copy(curl, &p).unwrap();
            p
        }
        #[cfg(not(windows))]
        {
            cli(&dir, "codex", "codex-cli 9.9.9")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::Flavour;

    #[test]
    fn a_version_is_the_first_three_runs_of_digits() {
        assert_eq!(
            first_version("2.1.4 (Claude Code)").as_deref(),
            Some("2.1.4")
        );
        assert_eq!(first_version("codex-cli 0.30.0").as_deref(), Some("0.30.0"));
        assert_eq!(
            first_version("v1.2 build 10.20.30.4").as_deref(),
            Some("10.20.30")
        );
        assert_eq!(first_version("none"), None);
    }

    /// native/vectors/cli-find.json: the rows the search finds and the
    /// object made of each, under both PowerShells.
    #[test]
    fn the_matches_and_their_objects_are_the_powershells() {
        let file: Value = serde_json::from_slice(
            &std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/cli-find.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let now = rows::test::instant("2026-11-02T03:00:00Z");
        let base = std::env::temp_dir().join(format!("chatq-cli-find-{}", std::process::id()));
        let cases = file["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for (n, case) in cases.iter().enumerate() {
            let input = &case["input"];
            for (fl, edition) in [(Flavour::Desktop, "Desktop"), (Flavour::Core, "Core")] {
                let dir = base.join(format!("{n}-{edition}"));
                let rows = rows::test::rows(&dir, &input["chats"], now);
                let ctx = rows::test::ctx(&dir, fl, input["cwd"].as_str().unwrap(), now);
                let ask = Find {
                    needle: input["needle"].as_str().unwrap(),
                    providers: Vec::new(),
                    deep: input["deep"] == true,
                    all: input["all"] == true,
                    all_projects: input["allProjects"] == true,
                };
                let got: Vec<Value> = find(&ctx, &ask, rows)
                    .unwrap()
                    .iter()
                    .map(|o| {
                        let mut v: Vec<Value> = o.as_object().unwrap().values().cloned().collect();
                        // the file writes a whole number without a fraction
                        if let Some(mb) = v[8].as_f64().filter(|m| m.fract() == 0.0) {
                            v[8] = json!(mb as i64);
                        }
                        Value::Array(v)
                    })
                    .collect();
                let want = case
                    .get("expect")
                    .unwrap_or(&case["expectByEdition"][edition]);
                assert_eq!(&Value::Array(got), want, "{} ({edition})", case["name"]);
            }
        }
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn an_older_codex_on_path_is_warned_about_a_newer_one_is_not() {
        let home = fake::home("cli-report-path");
        let env = fake::env(&home);
        fake::bundled_codex(&home);
        let on = fake::cli(&home.join("onpath"), "codex", "codex-cli 0.150.0");
        let [path, ver, from, warn] = cli_report("codex", &env);
        assert!(rows::same(path.as_str().unwrap(), &on.to_string_lossy()));
        assert_eq!(ver, "0.150.0");
        assert_eq!(from, "on PATH");
        let warn = warn.as_str().expect("a warning");
        assert!(
            warn.starts_with("the codex on PATH (0.150.0) is older than the VS Code extension's ("),
            "{warn}"
        );

        let now = rows::test::instant("2026-11-02T03:00:00Z");
        let homes = rows::test::ctx(&home, Flavour::Core, "", now).homes;
        let all = providers(&homes, &env);
        let row = all.iter().find(|v| v["Provider"] == "codex").unwrap();
        assert_eq!(row["Cli"], path);
        assert_eq!(row["CliVersion"], "0.150.0");
        assert_eq!(row["CliFrom"], "on PATH");
        assert_eq!(row["Warning"], warn);

        fake::cli(&home.join("onpath"), "codex", "codex-cli 999.0.0");
        let [_, ver, from, warn] = cli_report("codex", &env);
        assert_eq!((ver, from), (json!("999.0.0"), json!("on PATH")));
        assert_eq!(warn, Value::Null);
    }

    #[test]
    fn an_override_is_said_as_that_and_compared_with_nothing() {
        let home = fake::home("cli-report-override");
        let mut env = fake::env(&home);
        fake::bundled_codex(&home);
        fake::cli(&home.join("onpath"), "codex", "codex-cli 0.150.0");
        for (name, var) in [
            ("codex", "CHATQ_CODEX"),
            ("antigravity", "CHATQ_ANTIGRAVITY"),
        ] {
            let own = fake::cli(&home.join("own"), name, "1.5.32");
            let own = own.to_string_lossy().into_owned();
            if name == "codex" {
                env.chatq_codex = own.clone();
            } else {
                env.chatq_antigravity = own.clone();
            }
            let [path, ver, from, warn] = cli_report(name, &env);
            assert_eq!(path, json!(own));
            assert_eq!(ver, "1.5.32");
            assert_eq!(from, json!(format!("from {var}")));
            assert_eq!(warn, Value::Null);
        }
    }

    #[test]
    fn the_extensions_copy_and_claudes_own_install_are_said_as_such() {
        let home = fake::home("cli-report-copies");
        let mut env = fake::env(&home);
        // no .exe and no PATHEXT, on any machine: nothing here has to run
        env.windows = false;
        let put = |parts: &[&str]| {
            let mut p = home.clone();
            p.extend(parts);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "").unwrap();
        };
        put(&[
            ".vscode",
            "extensions",
            "openai.chatgpt-0.159.2-x",
            "bin",
            "codex",
        ]);
        let [_, _, from, warn] = cli_report("codex", &env);
        assert_eq!(from, "the VS Code extension's copy");
        assert_eq!(warn, Value::Null);

        put(&[
            ".vscode",
            "extensions",
            "anthropic.claude-code-2.1.0",
            "resources",
            "native-binary",
            "claude",
        ]);
        put(&[".local", "bin", "claude"]);
        env.path = home.join(".local").join("bin").into_os_string();
        let [_, _, from, warn] = cli_report("claude", &env);
        assert_eq!(from, "Claude Code's own install");
        assert_eq!(warn, Value::Null);
    }

    #[test]
    fn gemini_and_antigravity_chats_are_found_by_project_provider_and_depth() {
        let dir = fake::home("find-gemini-agy");
        let cwd = |leaf: &str| dir.join("work").join(leaf).to_string_lossy().into_owned();
        let put = |p: PathBuf, lines: &[Value]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
            std::fs::write(p, body).unwrap();
        };
        let gemini = dir.join(".gemini");
        for (n, (slug, prompt)) in [
            ("proja", "gem alpha"),
            ("proja-mobile", "gem mobile"),
            ("0123abcd", "gem hash"),
        ]
        .into_iter()
        .enumerate()
        {
            put(
                gemini
                    .join("tmp")
                    .join(slug)
                    .join("chats")
                    .join("session-1.jsonl"),
                &[
                    json!({"sessionId": format!("0000000{n}-0000-0000-0000-000000000000")}),
                    json!({"id": "m1", "type": "user", "content": prompt}),
                ],
            );
        }
        let named = json!({"projects": {
            cwd("proja"): "proja",
            cwd("proja-mobile"): "proja-mobile",
        }});
        put(gemini.join("projects.json"), &[named]);
        let asked = |text: &str| json!({"type": "USER_INPUT", "content": text});
        for (store, n, lines) in [
            (
                "antigravity-cli",
                1,
                vec![
                    asked("agy alpha first"),
                    json!({"type": "PLANNER_RESPONSE", "content": "agy alpha last reply"}),
                    asked("agy alpha later"),
                ],
            ),
            ("antigravity", 2, vec![asked("agy beta")]),
        ] {
            let mut p = gemini.join(store);
            p.push("brain");
            p.push(format!("11111111-0000-0000-0000-00000000000{n}"));
            p.extend([".system_generated", "logs", "transcript.jsonl"]);
            put(p, &lines);
        }

        let now = rows::test::instant("2026-11-02T03:00:00Z");
        let ctx = rows::test::ctx(&dir, Flavour::Core, &cwd("proja"), now);
        let found = |provider: &str, needle: &str, deep: bool, all_projects: bool| {
            let rows = rows::sync(&ctx, &[provider], false).rows;
            let ask = Find {
                needle,
                deep,
                all_projects,
                ..Find::default()
            };
            let got = find(&ctx, &ask, rows).unwrap();
            assert!(got.iter().all(|v| v["Provider"] == provider), "{got:?}");
            got.len()
        };
        assert_eq!(found("gemini", "gem ", false, false), 1);
        assert_eq!(found("gemini", "gem ", false, true), 3);
        assert_eq!(found("antigravity", "agy ", false, true), 2);
        assert_eq!(found("antigravity", "agy alpha later", false, false), 1);
        assert_eq!(
            found("antigravity", "agy alpha last reply", false, false),
            0
        );
        assert_eq!(found("antigravity", "agy alpha last reply", true, false), 1);

        let mut env = fake::env(&dir);
        let agy = fake::cli(&dir.join("own"), "agy", "1.5.32");
        env.chatq_antigravity = agy.to_string_lossy().into_owned();
        let all = providers(&ctx.homes, &env);
        let row = |name: &str| all.iter().find(|v| v["Provider"] == name).unwrap();
        let at = |p: PathBuf| json!(p.to_string_lossy());
        assert_eq!(row("gemini")["Chats"], 3);
        assert_eq!(row("gemini")["Root"], at(ctx.homes.gemini.join("tmp")));
        assert_eq!(row("gemini")["Cli"], Value::Null);
        assert_eq!(row("antigravity")["Chats"], 2);
        let brain = ctx.homes.gemini.join("antigravity-cli").join("brain");
        assert_eq!(row("antigravity")["Root"], at(brain));
        assert_eq!(row("antigravity")["Cli"], json!(env.chatq_antigravity));
    }
}
