//! chatqrm: jobs dropped by number or id, a running one cancelled with
//! -Force, and the worktrees of finished jobs removed.

use crate::cmd::queue::Ctx;
use crate::out::{self, Colour};
use crate::req::Request;
use crate::target::find_job;
use chatq_core::jobedit::{self, Stopped};
use chatq_core::jobstore::{self, Removed};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::live::procs;
use chatq_core::live::registry::{RegistryCache, live_sessions, read_registry, registry_dir};
use chatq_core::live::types::{Entry, Proc};
use chatq_core::worktree::{self, Git, SysGit};
use chatq_core::{fsx, runcarry};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

pub fn run(r: &Request) -> i32 {
    let c = Ctx::new(r);
    let refs: Vec<&str> = r.list("Ref");
    if r.flag("Worktrees") {
        if refs.iter().any(|x| !x.is_empty()) || r.flag("Force") || r.flag("Finished") {
            out::error("  -Worktrees removes worktrees and nothing else - run it on its own");
            return 1;
        }
        let open = open_chats(&c);
        return remove_worktrees(&c, &mut SysGit, open);
    }
    jobs(&c, &refs, r.flag("Force"), r.flag("Finished"))
}

fn jobs(c: &Ctx, refs: &[&str], force: bool, finished: bool) -> i32 {
    let all = c.jobs();
    let mut code = 0;
    let targets: Vec<&Value> = if finished {
        all.iter()
            .filter(|j| {
                chatq_core::jobs::state_in(j, &["done", "skipped", "failed", "needs-input"])
            })
            .collect()
    } else {
        refs.iter()
            .filter_map(|x| {
                let j = find_job(&all, x);
                if j.is_none() {
                    out::error(&format!("  no job {x}"));
                    code = 1;
                }
                j
            })
            .collect()
    };
    if targets.is_empty() {
        if refs.is_empty() && !finished {
            out::say(
                "  usage: chatqrm <n> [-Force] | chatqrm -Finished",
                Colour::DarkGray,
            );
            return 1;
        }
        return code;
    }
    for j in targets {
        if !one(c, j, force) {
            code = 1;
        }
    }
    c.write_board();
    code
}

/// One job dropped, or cancelled where it runs; false where it was not.
fn one(c: &Ctx, j: &Value, force: bool) -> bool {
    let seq = to_ps_string(get(Some(j), "seq"));
    if chatq_core::jobs::state_in(j, &["running"]) {
        if !force {
            out::error(&format!(
                "  #{seq} is running - chatqrm {seq} -Force cancels it"
            ));
            return false;
        }
        match jobedit::stop_run(&c.p, j, (c.fl, c.zone, c.now), c.alive()) {
            Ok(Stopped::Cancelling) => out::say(
                &format!("  #{seq} cancelling - stopped within a few seconds"),
                Colour::DarkGray,
            ),
            Ok(Stopped::NotRunning) => out::say(
                &format!("  #{seq} had already ended - chatqrm {seq} removes it"),
                Colour::DarkGray,
            ),
            Ok(Stopped::Failed) => {
                out::say(
                    &format!("  #{seq} was left running by a watcher that stopped - marked failed"),
                    Colour::DarkGray,
                );
                out::say(
                    &format!("    chatqrm {seq} removes it, chatqrun {seq} sends it again"),
                    Colour::DarkGray,
                );
            }
            Ok(Stopped::Step) | Err(_) => {
                out::error(&format!(
                    "  #{seq} could not be stopped - look at chatqlist"
                ));
                return false;
            }
        }
        return true;
    }
    match jobstore::remove_job(&c.p, j, "chatqrm", c.fl, c.zone, c.now) {
        Removed::Ok => {}
        _ => {
            out::error(&format!(
                "  #{seq} could not be removed - it started running, or its file is in use"
            ));
            return false;
        }
    }
    let title = to_ps_string(get(Some(j), "title"));
    out::say(&format!("  removed #{seq} '{title}'"), Colour::DarkGray);
    // its worktree is the work's: it stays, with its branch, until clean
    let w = get(Some(j), "worktree");
    let branch = to_ps_string(get(w, "branch"));
    let path = to_ps_string(get(w, "path"));
    if !branch.is_empty() && !path.is_empty() && Path::new(&path).exists() {
        out::say(
            &format!(
                "     its worktree stays: branch {branch} in {path} - chatqrm -Worktrees removes it once clean"
            ),
            Colour::DarkGray,
        );
    }
    true
}

/// data/worktrees.json as a list, each with its folder as `path`, in the order
/// of `seq`.
pub fn worktree_entries(c: &Ctx) -> Vec<Value> {
    let read = fsx::read_json(&c.p.worktrees(), c.fl);
    let mut all: Vec<Value> = read
        .as_ref()
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, v)| truthy(Some(v)))
        .filter_map(|(path, v)| {
            let mut e = v.as_object()?.clone();
            e.retain(|k, _| !ieq(k, "path"));
            e.insert("path".into(), json!(path));
            Some(Value::Object(e))
        })
        .collect();
    all.sort_by_key(|e| {
        to_ps_string(get(Some(e), "seq"))
            .parse::<i64>()
            .unwrap_or(0)
    });
    all
}

/// The session ids of the chats open now; None where it cannot be told.
fn open_chats(c: &Ctx) -> Option<Vec<String>> {
    Some(live(c)?.into_iter().map(|e| e.session_id).collect())
}

/// The chats open now, by the registry alone. None where it cannot be read.
pub fn live(c: &Ctx) -> Option<Vec<Entry>> {
    let table: HashMap<u32, Proc> = procs::table()?.into_iter().map(|p| (p.pid, p)).collect();
    let dir = registry_dir(&c.env.claude_home.to_string_lossy(), &c.env.user_home);
    let reg = read_registry(&dir, &mut RegistryCache::default(), c.fl).ok()?;
    let var = if cfg!(windows) {
        "COMPUTERNAME"
    } else {
        "HOSTNAME"
    };
    let machine = std::env::var(var).unwrap_or_default();
    Some(live_sessions(reg, &table, c.zone, None, &machine, c.fl))
}

/// The worktrees that are done with, removed; `open` is [open_chats]'s. One
/// is kept while its job or a later one of its chat is queued, running or
/// needs input, or failed before its chat was made; while its chat is open,
/// or that cannot be told; while it holds an uncommitted change or a changed
/// .worktreeinclude copy. Never --force: git's own refusal keeps it. A
/// branch is deleted only when it has no commit of its own.
pub fn remove_worktrees(c: &Ctx, git: &mut dyn Git, open: Option<Vec<String>>) -> i32 {
    let entries = worktree_entries(c);
    if entries.is_empty() {
        out::say("  no worktrees of chatq's", Colour::DarkGray);
        return 0;
    }
    let jobs = c.jobs();
    for e in &entries {
        let field = |name: &str| to_ps_string(get(Some(e), name));
        let (seq, branch, path, repo) =
            (field("seq"), field("branch"), field("path"), field("repo"));
        let session = field("sessionId");
        let tag = format!("#{seq} {branch}");
        if let Some(why) = held_by(&jobs, &field("jobId"), &session, &path) {
            out::say(&format!("  kept {tag}: {why}"), Colour::DarkGray);
            continue;
        }
        if !session.is_empty() {
            match &open {
                Some(ids) if ids.iter().any(|i| ieq(i, &session)) => {
                    out::say(&format!("  kept {tag}: its chat is open"), Colour::DarkGray);
                    continue;
                }
                Some(_) => {}
                None => {
                    out::error(&format!(
                        "  kept {tag}: whether its chat is open could not be read"
                    ));
                    continue;
                }
            }
        }
        let st = worktree::status(git, e);
        let gone = !st.exists;
        if let Some(why) = st.error.as_ref().filter(|_| !gone) {
            out::error(&format!("  kept {tag}: git: {why}"));
            continue;
        }
        let s = |n: usize| if n == 1 { "" } else { "s" };
        if st.changes > 0 {
            let n = st.changes;
            out::error(&format!(
                "  kept {tag}: {n} uncommitted change{} - commit or discard them in {path}",
                s(n)
            ));
            continue;
        }
        // a .worktreeinclude copy is ignored, so not a change to git - but
        // one edited here would go with the folder
        let edited = if gone {
            Vec::new()
        } else {
            worktree::edited_copies(e)
        };
        if let Some(one) = edited.first() {
            let n = edited.len();
            out::error(&format!(
                "  kept {tag}: {n} file{} .worktreeinclude copied in {} changed ({one}{}) - save what you need, then delete {} in {path}",
                s(n),
                if n == 1 { "has" } else { "have" },
                if n > 1 { ", ..." } else { "" },
                if n == 1 { "it" } else { "them" },
            ));
            continue;
        }
        let done = if gone {
            git.run(&repo, &["worktree", "prune"], 60)
        } else {
            git.run(&repo, &["worktree", "remove", &path], 60)
        };
        if done.code != 0 {
            out::error(&format!("  kept {tag}: git: {}", git_line(&done)));
            continue;
        }
        // the branch: gone with the worktree only if it never got a commit
        let after = worktree::status(git, e);
        let said = if let Some(why) = &after.error {
            format!("branch {branch} kept: {why}")
        } else if after.commits > 0 {
            let n = after.commits;
            format!(
                "branch {branch} kept: {n} commit{}",
                if n == 1 { "" } else { "s" }
            )
        } else if after.tip.as_deref() != Some(field("base").as_str()) {
            format!("branch {branch} kept: its tip is not the commit it started from")
        } else {
            let del = git.run(&repo, &["branch", "-D", &branch], 60);
            if del.code == 0 {
                "branch deleted, it had no commits".to_string()
            } else {
                format!("branch {branch} kept: git: {}", git_line(&del))
            }
        };
        worktree::set_entry(&c.p, c.fl, &path, None);
        // the folder beside the repo goes once it holds no worktree
        if let Some(parent) = Path::new(&path).parent() {
            let _ = std::fs::remove_dir(parent);
        }
        if gone {
            out::say(
                &format!(
                    "  #{seq} {branch}: its folder was gone - pruned, dropped from chatqlist -Worktrees; {said}"
                ),
                Colour::DarkGray,
            );
        } else {
            // ignored files (build output, a .env) are not changes but go
            // with the folder
            let n = st.ignored;
            let ignored = if n > 0 {
                format!("; {n} ignored path{} went with it", s(n))
            } else {
                String::new()
            };
            out::say(
                &format!("  removed worktree {tag} - {said}{ignored}"),
                Colour::DarkGray,
            );
        }
    }
    0
}

/// git's first word of why it failed.
fn git_line(o: &worktree::GitOut) -> String {
    o.err
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map_or_else(|| format!("exit code {}", o.code), String::from)
}

/// Why a job keeps the worktree at `path`: the job that made it, or a later
/// one of its chat or in its folder, still to run or to be sent again.
fn held_by(jobs: &[Value], job_id: &str, session: &str, path: &str) -> Option<String> {
    // either separator, in either: a Mac's paths, and a cwd written with /
    let folder =
        |p: &str| format!("{}\\", p.replace('/', "\\").trim_end_matches('\\')).to_lowercase();
    let under = folder(path);
    for m in jobs {
        let field = |name: &str| to_ps_string(get(Some(m), name));
        let mine = ieq(&field("id"), job_id)
            || (!session.is_empty() && ieq(&field("sessionId"), session))
            || folder(&field("cwd")).starts_with(&under);
        if !mine {
            continue;
        }
        let who = if ieq(&field("id"), job_id) {
            "its job".to_string()
        } else {
            format!("job #{} of its chat", field("seq"))
        };
        match field("state").to_lowercase().as_str() {
            s @ ("queued" | "running") => return Some(format!("{who} is still {s}")),
            "needs-input" => return Some(format!("{who} needs input")),
            "failed" if runcarry::fresh_chat(m) => {
                return Some(format!(
                    "{who} failed before its chat was made - chatqrun {} sends it again there",
                    field("seq")
                ));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::queue::scratch;
    use crate::out::capture;
    use chatq_core::worktree::GitOut;

    fn said(run: impl FnOnce() -> i32) -> (i32, String) {
        capture::start();
        let code = run();
        (code, capture::take())
    }

    #[test]
    fn a_queued_job_goes_with_its_prompt_and_a_running_one_needs_force() {
        let s = scratch::new("qrm-jobs");
        let queued = s.job(1, "queued", json!({}));
        let running = s.job(2, "running", json!({}));
        let r = s.request("chatqrm", json!({}));
        let c = s.ctx(&r);
        let (code, text) = said(|| jobs(&c, &["1", "2", "9"], false, false));
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("! \u{20}\u{20}no job 9"), "{text}");
        assert!(text.contains("removed #1 'chat 1'"), "{text}");
        assert!(text.contains("#2 is running - chatqrm 2 -Force"), "{text}");
        assert!(s.read(&queued).is_none());
        assert!(
            !s.root
                .join("data/queue")
                .join(format!("{queued}.md"))
                .exists()
        );
        assert_eq!(s.read(&running).unwrap()["state"], "running");
        assert!(s.text("data/queue.md").contains("chat 2"));
    }

    #[test]
    fn a_job_that_started_after_it_was_listed_stays() {
        let s = scratch::new("qrm-race");
        let id = s.job(1, "queued", json!({}));
        let r = s.request("chatqrm", json!({}));
        let c = s.ctx(&r);
        let listed = c.jobs();
        // the watcher takes it between the list and the removal
        s.job(1, "running", json!({}));
        let (ok, text) = {
            capture::start();
            let ok = one(&c, &listed[0], false);
            (ok, capture::take())
        };
        assert!(!ok, "{text}");
        assert!(text.contains("could not be removed"), "{text}");
        assert_eq!(s.read(&id).unwrap()["state"], "running");
        assert!(s.root.join("data/queue").join(format!("{id}.md")).exists());
    }

    #[test]
    fn force_with_no_watcher_ends_a_job_left_running_and_keeps_it() {
        let s = scratch::new("qrm-force");
        let id = s.job(1, "running", json!({}));
        let r = s.request("chatqrm", json!({}));
        let c = s.ctx(&r);
        let (code, text) = said(|| jobs(&c, &["1"], true, false));
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("marked failed"), "{text}");
        assert_eq!(s.read(&id).unwrap()["state"], "failed");
    }

    #[test]
    fn finished_drops_what_is_over_and_nothing_waiting() {
        let s = scratch::new("qrm-finished");
        let done = s.job(1, "done", json!({}));
        let queued = s.job(2, "queued", json!({}));
        let input = s.job(3, "needs-input", json!({}));
        let r = s.request("chatqrm", json!({}));
        let c = s.ctx(&r);
        let (code, _) = said(|| jobs(&c, &[], false, true));
        assert_eq!(code, 0);
        assert!(s.read(&done).is_none() && s.read(&input).is_none());
        assert!(s.read(&queued).is_some());
    }

    /// git that answers from its arguments and writes down what it was asked
    struct Fake {
        changes: &'static str,
        commits: &'static str,
        asked: Vec<String>,
    }

    impl Git for Fake {
        fn present(&mut self) -> bool {
            true
        }
        fn run(&mut self, _: &str, args: &[&str], _: u64) -> GitOut {
            self.asked.push(args.join(" "));
            let out = match args[0] {
                "status" => self.changes,
                "rev-parse" => "base1",
                "rev-list" => self.commits,
                _ => "",
            };
            GitOut {
                code: 0,
                out: out.into(),
                err: String::new(),
            }
        }
    }

    /// A worktree of job 1's, in the registry, its folder there.
    fn worktree_of(s: &scratch::Scratch) -> String {
        let path = s.root.join("repo.chatq").join("w1");
        std::fs::create_dir_all(&path).unwrap();
        let path = path.display().to_string();
        let mut all = serde_json::Map::new();
        all.insert(
            path.clone(),
            json!({"seq": 1, "branch": "chatq/1-x", "repo": "R", "base": "base1",
                   "jobId": "20260101-000001-abcd",
                   "sessionId": "11111111-0000-0000-0000-000000000001"}),
        );
        std::fs::write(
            s.root.join("data").join("worktrees.json"),
            Value::Object(all).to_string(),
        )
        .unwrap();
        path
    }

    #[test]
    fn a_clean_finished_worktree_goes_and_its_empty_branch_with_it() {
        let s = scratch::new("qrm-wt");
        s.job(1, "done", json!({}));
        worktree_of(&s);
        let r = s.request("chatqrm", json!({}));
        let c = s.ctx(&r);
        let mut git = Fake {
            changes: "",
            commits: "0",
            asked: Vec::new(),
        };
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(text.contains("removed worktree #1 chatq/1-x"), "{text}");
        assert!(git.asked.iter().any(|a| a.starts_with("worktree remove ")));
        assert!(git.asked.iter().any(|a| a == "branch -D chatq/1-x"));
        assert!(!git.asked.iter().any(|a| a.contains("--force")));
        assert!(worktree_entries(&c).is_empty());
    }

    #[test]
    fn a_worktree_in_use_is_kept() {
        type Case = (
            &'static str,
            &'static str,
            Option<Vec<String>>,
            &'static str,
        );
        let open = "11111111-0000-0000-0000-000000000001".to_string();
        let cases: [Case; 4] = [
            ("queued", "", Some(vec![]), "its job is still queued"),
            ("done", "", Some(vec![open]), "its chat is open"),
            ("done", "", None, "could not be read"),
            ("done", " M a.rs", Some(vec![]), "1 uncommitted change -"),
        ];
        for (i, (state, changes, open, want)) in cases.into_iter().enumerate() {
            let s = scratch::new(&format!("qrm-kept{i}"));
            s.job(1, state, json!({}));
            worktree_of(&s);
            let r = s.request("chatqrm", json!({}));
            let c = s.ctx(&r);
            let mut git = Fake {
                changes,
                commits: "0",
                asked: Vec::new(),
            };
            let (_, text) = said(|| remove_worktrees(&c, &mut git, open));
            assert!(text.contains(want), "{want}: {text}");
            assert!(
                !git.asked.iter().any(|a| a.starts_with("worktree")),
                "{want}"
            );
            assert_eq!(worktree_entries(&c).len(), 1, "{want}");
        }
    }

    #[test]
    fn a_job_in_a_folder_of_the_worktree_holds_it_whichever_the_separator() {
        for (path, cwd, held) in [
            ("/r.chatq/w1", "/r.chatq/w1/sub", true),
            ("/r.chatq/w1/", "/r.chatq/w1", true),
            (r"R:\r.chatq\w1", "R:/r.chatq/w1/sub", true),
            ("R:/r.chatq/w1", r"r:\r.chatq\W1\sub", true),
            ("/r.chatq/w1", "/r.chatq/w10", false),
            (r"R:\r.chatq\w1", "R:/r.chatq/w10/sub", false),
        ] {
            let jobs = [json!({"id": "j2", "seq": 2, "state": "queued", "cwd": cwd})];
            let got = held_by(&jobs, "j1", "", path);
            assert_eq!(got.is_some(), held, "{path} {cwd}: {got:?}");
        }
    }

    #[test]
    fn a_later_job_of_the_chat_holds_the_worktree_while_it_waits_runs_or_asks() {
        for (state, why) in [
            ("queued", "job #2 of its chat is still queued"),
            ("running", "job #2 of its chat is still running"),
            ("needs-input", "job #2 of its chat needs input"),
        ] {
            let jobs = [json!({"id": "j2", "seq": 2, "state": state, "sessionId": "S1"})];
            let got = held_by(&jobs, "gone", "s1", "/r.chatq/w1");
            assert_eq!(got.as_deref(), Some(why));
        }
        let done = [json!({"id": "j2", "seq": 2, "state": "done", "sessionId": "s1"})];
        assert_eq!(held_by(&done, "gone", "s1", "/r.chatq/w1"), None);
    }

    #[test]
    fn a_branch_with_commits_stays() {
        let s = scratch::new("qrm-commits");
        worktree_of(&s);
        let r = s.request("chatqrm", json!({}));
        let c = s.ctx(&r);
        let mut git = Fake {
            changes: "",
            commits: "2",
            asked: Vec::new(),
        };
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(text.contains("kept: 2 commits"), "{text}");
        assert!(!git.asked.iter().any(|a| a.starts_with("branch")));
    }

    fn clean() -> Fake {
        Fake {
            changes: "",
            commits: "0",
            asked: Vec::new(),
        }
    }

    #[test]
    fn the_job_removed_says_its_worktree_stays() {
        let s = scratch::new("qrm-stays");
        let path = s.root.display().to_string();
        s.job(
            1,
            "done",
            json!({"worktree": {"branch": "chatq/1-x", "path": path}}),
        );
        let c = s.ctx(&s.request("chatqrm", json!({})));
        let (_, text) = said(|| jobs(&c, &["1"], false, false));
        assert!(
            text.contains(&format!(
                "its worktree stays: branch chatq/1-x in {path} - chatqrm -Worktrees removes it once clean"
            )),
            "{text}"
        );
    }

    /// [Fake], its `worktree remove` taking the folder as git does
    struct Removing(Fake);

    impl Git for Removing {
        fn present(&mut self) -> bool {
            true
        }
        fn run(&mut self, at: &str, args: &[&str], secs: u64) -> GitOut {
            if let ["worktree", "remove", path] = args {
                std::fs::remove_dir_all(path).unwrap();
            }
            self.0.run(at, args, secs)
        }
    }

    #[test]
    fn a_gone_folder_is_pruned_the_rest_removed_and_none_is_left() {
        let s = scratch::new("qrm-all");
        let beside = s.root.join("repo.chatq");
        std::fs::create_dir_all(beside.join("w1")).unwrap();
        let mut all = serde_json::Map::new();
        for seq in [1, 2] {
            let id = s.job(seq, "done", json!({}));
            all.insert(
                beside.join(format!("w{seq}")).display().to_string(),
                json!({"seq": seq, "branch": format!("chatq/{seq}-x"), "repo": "R",
                       "base": "base1", "jobId": id}),
            );
        }
        let registry = s.root.join("data").join("worktrees.json");
        std::fs::write(&registry, Value::Object(all).to_string()).unwrap();
        let c = s.ctx(&s.request("chatqrm", json!({})));
        let mut git = Removing(clean());
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(
            text.contains("removed worktree #1 chatq/1-x - branch deleted, it had no commits"),
            "{text}"
        );
        assert!(
            text.contains("#2 chatq/2-x: its folder was gone - pruned, dropped from chatqlist -Worktrees; branch deleted, it had no commits"),
            "{text}"
        );
        assert!(git.0.asked.iter().any(|a| a == "worktree prune"));
        assert!(!registry.exists() && !beside.exists());
        let (code, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert_eq!(code, 0);
        assert!(text.contains("no worktrees of chatq's"), "{text}");
    }

    #[test]
    fn a_job_that_failed_before_its_chat_was_made_keeps_its_worktree() {
        let s = scratch::new("qrm-unmade");
        s.job(1, "failed", json!({"kind": "new"}));
        worktree_of(&s);
        let c = s.ctx(&s.request("chatqrm", json!({})));
        let mut git = clean();
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(
            text.contains(
                "its job failed before its chat was made - chatqrun 1 sends it again there"
            ),
            "{text}"
        );
        assert_eq!(worktree_entries(&c).len(), 1);
    }

    #[test]
    fn an_ignored_file_goes_with_the_worktree_and_is_said() {
        let s = scratch::new("qrm-ignored");
        s.job(1, "done", json!({}));
        worktree_of(&s);
        let c = s.ctx(&s.request("chatqrm", json!({})));
        let mut git = Fake {
            changes: "!! scratch.log",
            ..clean()
        };
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(text.contains("1 ignored path went with it"), "{text}");
        assert!(worktree_entries(&c).is_empty());
    }

    #[test]
    fn a_changed_copy_keeps_the_worktree_unchanged_or_deleted_ones_do_not() {
        let s = scratch::new("qrm-copies");
        s.job(1, "done", json!({}));
        let path = worktree_of(&s);
        let registry = s.root.join("data").join("worktrees.json");
        let mut all: Value = serde_json::from_str(&s.text("data/worktrees.json")).unwrap();
        // the SHA-256 of "secret\n"
        let sha = "s35QztzT4/H/ZPSvwEIghK5pQlPPOZMmho4Ho19KRfs=";
        all[&path]["copied"] = json!([
            {"file": ".env", "sha256": sha},
            {"file": "gone.env", "sha256": sha},
        ]);
        std::fs::write(&registry, all.to_string()).unwrap();
        let copy = Path::new(&path).join(".env");
        std::fs::write(&copy, "edited\n").unwrap();
        let c = s.ctx(&s.request("chatqrm", json!({})));
        let mut git = clean();
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(
            text.contains(&format!(
                "1 file .worktreeinclude copied in has changed (.env) - save what you need, then delete it in {path}"
            )),
            "{text}"
        );
        assert!(!git.asked.iter().any(|a| a.starts_with("worktree")));
        assert!(copy.exists());

        std::fs::write(&copy, "secret\n").unwrap();
        let (_, text) = said(|| remove_worktrees(&c, &mut git, Some(Vec::new())));
        assert!(text.contains("removed worktree #1 chatq/1-x"), "{text}");
        assert!(worktree_entries(&c).is_empty());
    }

    #[test]
    fn worktrees_is_run_on_its_own() {
        let s = scratch::new("qrm-alone");
        for args in [
            json!({"Worktrees": true, "Ref": ["3"]}),
            json!({"Worktrees": true, "Force": true}),
            json!({"Worktrees": true, "Finished": true}),
        ] {
            let (code, text) = said(|| run(&s.request("chatqrm", args.clone())));
            assert_eq!(code, 1, "{args}: {text}");
            assert!(
                text.contains("-Worktrees removes worktrees and nothing else"),
                "{text}"
            );
        }
        let (code, text) = said(|| run(&s.request("chatqrm", json!({"Worktrees": true}))));
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("no worktrees of chatq's"), "{text}");
    }
}
