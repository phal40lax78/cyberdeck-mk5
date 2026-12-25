//! A job in a worktree of its own, as
//! [src/queue.ps1](src/queue.ps1)'s "a job in its own worktree" holds it:
//! `chatq -New <folder> -Worktree` makes the new chat's first run start in a
//! git worktree on a branch of its own, `<main>.chatq-worktrees\<seq>-<slug>`
//! beside the repository.
//!
//! [branch_slug] is `ConvertTo-ChatqBranchSlug`, [base] `Get-ChatqWorktreeBase`,
//! [init] `Initialize-ChatqWorktree`, [reset_lost] `Reset-ChatqLostWorktree`,
//! [status] `Get-ChatqWorktreeStatus`, [work] `Format-ChatqWorktreeWork` and
//! [set_entry] `Set-ChatqWorktreeEntry`, over data/worktrees.json.
//! [copy_includes] is `Copy-ChatqWorktreeIncludes`, [link_below]
//! `Test-ChatqLinkBelow` and [file_digest] `Get-ChatqFileDigest`.
//!
//! Git goes through [Git], one method for `Invoke-ChatqGit` and one for
//! `Get-Command git`: [SysGit] is the real one, and the tests give a scripted
//! one. The files and folders the functions look at are read as they are.
//!
//! [init] and [reset_lost] change the job they are given in memory, as
//! PowerShell changes `$Job`, and answer what the caller then does with it:
//! the one Update-only job save (`Save-ChatqJob -Existing`) and, for [init],
//! the jobs.log line. Neither writes the job, as the leaves of
//! [crate::runstate] do not: the pre-run's write is `jobs`' (5.2). A throw of PowerShell's (a
//! folder that cannot be made, a `seq` that will not cast) is an `Err`.
//!
//! What differs from PowerShell, on purpose:
//! - `Invoke-ChatqGit` runs in the process's own folder where `dir` is empty,
//!   as PowerShell's does; a caller never gives one;
//! - a git that cannot be started says why in the system's words, where .NET
//!   says its own, and so does a .worktreeinclude file that cannot be copied;
//! - a link is what [std::fs::FileType::is_symlink] says one is: a junction, a
//!   symlink, and any other reparse point that stands for another name;
//! - data/worktrees.json is read as an object of entries; a file that is a
//!   list or a text reads as none, where PowerShell walks the value's .NET
//!   properties, and the other entries come back as they read, so pwsh 7's
//!   re-spelling of a date inside one is not followed.
//!
//! Deferred: DEFERRED.md "The worktree registry read as PowerShell's .NET
//! properties". Vector: native/vectors/worktree.json.

use crate::fsx;
use crate::jobs::{ps_int, set_prop};
use crate::json::{get, to_pretty, to_ps_string, truthy};
use crate::live::transcript::slug_in;
use crate::paths::{Paths, join};
use crate::runenv::ENV_DROP;
use crate::time::{Flavour, Instant, stamp_utc};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant as Clock};

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// `Invoke-ChatqGit`'s `-TimeoutSec` default
const TIMEOUT: u64 = 60;

/// `git worktree add`'s: a big checkout
const ADD_TIMEOUT: u64 = 600;

/// `Invoke-ChatqGit`'s answer: `@{ Code; Out; Err }`. Code -1: git not found,
/// not started or past its time. Out and Err lose their trailing line breaks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GitOut {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl GitOut {
    fn failed(why: impl Into<String>) -> GitOut {
        GitOut {
            code: -1,
            out: String::new(),
            err: why.into(),
        }
    }
}

/// Git, as [Invoke-ChatqGit](src/queue.ps1) and `Get-Command git` give it.
pub trait Git {
    /// Whether git is on PATH.
    fn present(&mut self) -> bool;
    /// `git -C dir args` to its end, or `timeout_secs` (no `-C` where `dir` is
    /// empty). Never a prompt, never an optional lock.
    fn run(&mut self, dir: &str, args: &[&str], timeout_secs: u64) -> GitOut;
}

/// The git on this PC's PATH.
#[derive(Clone, Copy, Debug, Default)]
pub struct SysGit;

/// `Get-Command git -CommandType Application`: the first git in PATH order.
fn find_git() -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["git.exe", "git.cmd", "git.bat", "git.com"]
    } else {
        &["git"]
    };
    std::env::split_paths(&paths)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn read_all(pipe: Option<impl std::io::Read>) -> String {
    let mut bytes = Vec::new();
    if let Some(mut p) = pipe {
        let _ = std::io::Read::read_to_end(&mut p, &mut bytes);
    }
    String::from_utf8_lossy(&bytes)
        .trim_end_matches(['\r', '\n'])
        .to_string()
}

impl Git for SysGit {
    fn present(&mut self) -> bool {
        find_git().is_some()
    }

    fn run(&mut self, dir: &str, args: &[&str], timeout_secs: u64) -> GitOut {
        let Some(exe) = find_git() else {
            return GitOut::failed("git is not on PATH");
        };
        let mut cmd = Command::new(exe);
        if !dir.is_empty() {
            cmd.arg("-C").arg(dir);
        }
        cmd.args(args);
        for k in ENV_DROP {
            cmd.env_remove(k);
        }
        cmd.env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return GitOut::failed(e.to_string()),
        };
        let out = thread::spawn({
            let p = child.stdout.take();
            move || read_all(p)
        });
        let err = thread::spawn({
            let p = child.stderr.take();
            move || read_all(p)
        });
        let until = Clock::now() + Duration::from_secs(timeout_secs);
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if Clock::now() >= until => {
                    // Stop-ChatqTree: git's own children go too
                    crate::live::procs::kill_tree(child.id());
                    let _ = child.kill();
                    let _ = child.wait();
                    return GitOut::failed(format!("git took more than {timeout_secs} s"));
                }
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Err(e) => return GitOut::failed(e.to_string()),
            }
        };
        GitOut {
            code: status.code().unwrap_or(-1),
            out: out.join().unwrap_or_default(),
            err: err.join().unwrap_or_default(),
        }
    }
}

/// [Get-ChatqGitLine](src/queue.ps1): git's first word of why it failed, its
/// first stderr line that is not blank.
fn git_line(r: &GitOut) -> String {
    lines(&r.err)
        .into_iter()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map_or_else(|| format!("exit code {}", r.code), str::to_string)
}

/// `$text -split "\r?\n"`
fn lines(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// `[string](Get-ChatField $o $name)`
fn text(o: Option<&Value>, name: &str) -> String {
    to_ps_string(get(o, name))
}

/// `[IO.Path]::GetFullPath($s)`; the text itself where the system will not.
fn full_path(s: &str) -> String {
    std::path::absolute(s)
        .ok()
        .and_then(|p| p.to_str().map(str::to_string))
        .unwrap_or_else(|| s.to_string())
}

/// `Test-Path -LiteralPath $p -PathType Container`
fn is_dir(p: &str) -> bool {
    !p.is_empty() && Path::new(p).is_dir()
}

/// `Test-Path -LiteralPath $p`
fn exists(p: &str) -> bool {
    !p.is_empty() && Path::new(p).exists()
}

/// [ConvertTo-ChatqBranchSlug](src/queue.ps1): a job's title as a branch's
/// last part: lower-case letters and digits, every other run one dash,
/// trimmed, 30 characters at most; a title with none (Korean) is `chat`.
pub fn branch_slug(title: &str, fl: Flavour) -> String {
    let mut s = String::new();
    let mut gap = false;
    for c in title.chars().flat_map(|c| lower_invariant(c, fl)) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if gap && !s.is_empty() {
                s.push('-');
            }
            gap = false;
            s.push(c);
        } else {
            gap = true;
        }
    }
    s.truncate(30);
    let s = s.trim_end_matches('-');
    if s.is_empty() {
        "chat".to_string()
    } else {
        s.to_string()
    }
}

/// `ToLowerInvariant` of one character: its simple mapping, which keeps the
/// capital I with a dot above as it is and, under pwsh 7 only, takes the Kelvin
/// sign to a `k` (5.1 leaves it, so it is a dash in a slug).
fn lower_invariant(c: char, fl: Flavour) -> impl Iterator<Item = char> {
    if fl == Flavour::Desktop && c == '\u{212A}' {
        return std::iter::once(c);
    }
    let mut it = c.to_lowercase();
    let one = match (it.next(), it.next()) {
        (Some(a), None) => a,
        _ => c,
    };
    std::iter::once(one)
}

/// [Get-ChatqWorktreeBase](src/queue.ps1)'s answer: where a worktree for a
/// chat in a folder would start, or why it cannot. `error` is a clause
/// without its ending: "; nothing queued" at queue time, "could not make its
/// worktree: " before it at a run. The fields PowerShell leaves `$null` are
/// None; `sub` and `head_name` are text there too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Base {
    pub error: Option<String>,
    /// the top of the checkout the folder is in
    pub top: Option<String>,
    /// the main checkout (git's first worktree): the folder `home` sits
    /// beside, even when the folder is in a worktree of its own
    pub main: Option<String>,
    /// the folder under `top`, empty at the top
    pub sub: String,
    /// where the worktrees go: `<main>.chatq-worktrees`
    pub home: Option<String>,
    /// HEAD's full sha
    pub head: Option<String>,
    /// HEAD's branch, empty when detached
    pub head_name: String,
    /// with `with_dirty`: how many changes the checkout has, the ones a
    /// worktree, which holds HEAD's files only, leaves out
    pub dirty: usize,
}

/// [Get-ChatqWorktreeBase](src/queue.ps1) of `folder`.
pub fn base(git: &mut dyn Git, folder: &str, with_dirty: bool) -> Base {
    let mut r = Base::default();
    if !git.present() {
        r.error = Some("-Worktree needs git, and git is not on PATH".into());
        return r;
    }
    let t = git.run(
        folder,
        &["rev-parse", "--show-toplevel", "--show-prefix"],
        TIMEOUT,
    );
    if t.code != 0 {
        r.error = Some(if t.err.to_lowercase().contains("not a git repository") {
            format!("{folder} is not in a git repository - -Worktree needs one")
        } else {
            format!("git: {}", git_line(&t))
        });
        return r;
    }
    let ls = lines(&t.out);
    r.top = Some(full_path(ls[0]).trim_end_matches(['\\', '/']).to_string());
    if let Some(sub) = ls.get(1) {
        r.sub = sub.trim().trim_end_matches('/').replace('/', "\\");
    }
    let h = git.run(
        folder,
        &["rev-parse", "--verify", "-q", "HEAD^{commit}"],
        TIMEOUT,
    );
    if h.code != 0 || h.out.is_empty() {
        r.error = Some(format!(
            "the repository at {} has no commit yet - a worktree starts from one",
            r.top.as_deref().unwrap_or_default()
        ));
        return r;
    }
    r.head = Some(h.out.trim().to_string());
    let b = git.run(folder, &["symbolic-ref", "--short", "-q", "HEAD"], TIMEOUT);
    if b.code == 0 {
        r.head_name = b.out.trim().to_string();
    }
    r.main = r.top.clone();
    let w = git.run(folder, &["worktree", "list", "--porcelain"], TIMEOUT);
    if w.code == 0
        && let Some(first) = w
            .out
            .split('\n')
            .find_map(|l| l.strip_prefix("worktree ").filter(|rest| !rest.is_empty()))
    {
        r.main = Some(
            full_path(first.trim())
                .trim_end_matches(['\\', '/'])
                .to_string(),
        );
    }
    let main = r.main.clone().unwrap_or_default();
    let Some(parent) = Path::new(&main).parent().and_then(Path::to_str) else {
        r.error = Some(format!(
            "the repository is a drive's root ({main}) - there is no folder beside it for worktrees"
        ));
        return r;
    };
    let leaf = Path::new(&main)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    r.home = Some(join(parent, &format!("{leaf}.chatq-worktrees")));
    if !r.sub.is_empty() {
        let at = format!("HEAD:{}", r.sub.replace('\\', "/"));
        let i = git.run(folder, &["rev-parse", "--verify", "-q", &at], TIMEOUT);
        if i.code != 0 {
            r.error = Some(format!(
                "{} is not in HEAD (untracked or ignored here) - a worktree holds HEAD's files only",
                r.sub
            ));
            return r;
        }
    }
    if with_dirty {
        let s = git.run(folder, &["status", "--porcelain"], TIMEOUT);
        if s.code == 0 && !s.out.is_empty() {
            r.dirty = lines(&s.out).iter().filter(|l| !l.is_empty()).count();
        }
    }
    r
}

/// [Set-ChatqWorktreeEntry](src/queue.ps1): `entry` is the worktree's line in
/// data/worktrees.json, None drops it. Best effort, as held-titles.json: a
/// lost entry only means `chatqrm -Worktrees` does not know that worktree, git
/// still does. Read, changed and written back under data/worktrees.lock (up
/// to 3 s of tries; without it, as unlocked): the watcher making a worktree
/// and `chatqrm -Worktrees` removing one would else undo each other.
pub fn set_entry(p: &Paths, fl: Flavour, path: &str, entry: Option<Value>) {
    let _held = fsx::lock_for(&p.worktrees_lock(), Duration::from_secs(3));
    let mut map = Map::new();
    if let Some(Value::Object(o)) = fsx::read_json(&p.worktrees(), fl) {
        for (k, v) in o {
            if truthy(Some(&v)) {
                put_ci(&mut map, k, v);
            }
        }
    }
    match entry {
        None => {
            let Some(at) = position_ci(&map, path) else {
                return;
            };
            let key = map.keys().nth(at).cloned().unwrap_or_default();
            map.shift_remove(&key);
        }
        Some(e) => put_ci(&mut map, path.to_string(), e),
    }
    if map.is_empty() {
        let _ = std::fs::remove_file(p.worktrees());
        return;
    }
    let _ = std::fs::create_dir_all(&p.data);
    let _ = fsx::save_text(&p.worktrees(), &to_pretty(&Value::Object(map)));
}

/// Where `key` is in `map`, its case ignored: the `[ordered]@{}` PowerShell
/// keeps the registry in does not tell `C:\A` from `C:\a`.
fn position_ci(map: &Map<String, Value>, key: &str) -> Option<usize> {
    let key = key.to_lowercase();
    map.keys().position(|k| k.to_lowercase() == key)
}

/// `$map[$key] = $value` over [position_ci]: a key already there keeps its
/// place and takes the new spelling, as an `OrderedDictionary` writes it.
fn put_ci(map: &mut Map<String, Value>, key: String, value: Value) {
    let Some(at) = position_ci(map, &key) else {
        map.insert(key, value);
        return;
    };
    let mut entries: Vec<(String, Value)> = std::mem::take(map).into_iter().collect();
    entries[at] = (key, value);
    map.extend(entries);
}

/// `Join-Path (Join-Path (Join-Path $cfgHome 'projects') $slugDir)
/// "<session>.jsonl"`, and the job's `group`: the folder's slug.
fn put_chat_in(job: &mut Value, fl: Flavour, cwd: &str, claude_home: &str) {
    let slug = slug_in(cwd, fl);
    let home = if truthy(get(Some(job), "home")) {
        text(Some(job), "home")
    } else {
        claude_home.to_string()
    };
    let transcript = join(
        &join(&join(&home, "projects"), &slug),
        &format!("{}.jsonl", text(Some(job), "sessionId")),
    );
    set_prop(job, "path", Value::String(transcript));
    set_prop(job, "group", Value::String(slug));
}

/// [Test-ChatqLinkBelow](src/queue.ps1): whether any part of `rel` under
/// `root` is a junction or a symlink. Git for Windows walks into a junction as
/// into a folder, so what it lists can lie outside the repository. A cloud
/// folder's placeholder files are no link.
fn link_below(root: &str, rel: &str) -> bool {
    let mut p = root.to_string();
    for part in rel.split(std::path::MAIN_SEPARATOR) {
        p = join(&p, part);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_symlink() => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
    false
}

/// [Get-ChatqFileDigest](src/queue.ps1): a file's SHA-256, base64.
fn file_digest(path: &str) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(STANDARD.encode(h.finalize()))
}

/// `src` to `dst`, a file already there never written over: `dst` is claimed
/// first, empty, which the copy then fills. Nothing is left of a failed one.
fn copy_new(src: &str, dst: &str) -> std::io::Result<()> {
    if let Some(dir) = Path::new(dst).parent() {
        std::fs::create_dir_all(dir)?;
    }
    drop(std::fs::File::create_new(dst)?);
    std::fs::copy(src, dst).map(drop).inspect_err(|_| {
        let _ = std::fs::remove_file(dst);
    })
}

/// `Remove-Item -Force`: a read-only file too.
fn remove_forced(path: &str) {
    if let Ok(m) = std::fs::symlink_metadata(path) {
        let mut perms = m.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
    let _ = std::fs::remove_file(path);
}

/// git's `a/b` as this system spells a path.
fn native_rel(n: &str) -> String {
    n.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// What [copy_includes] did.
#[derive(Debug, Default)]
struct Included {
    /// each file copied, its path under the worktree and its digest
    copied: Vec<(String, String)>,
    /// `<file>: <why>`
    failed: Vec<String>,
}

/// [Copy-ChatqWorktreeIncludes](src/queue.ps1): the files the checkout `from`'s
/// .worktreeinclude names (gitignore syntax) and git ignores there, copied to
/// the same path under `to`. A file already there is never written over, no
/// link is followed, and a copy git would not ignore in the worktree is taken
/// back.
fn copy_includes(git: &mut dyn Git, from: &str, to: &str) -> Included {
    let mut r = Included::default();
    let list = join(from, ".worktreeinclude");
    if !Path::new(&list).is_file() {
        return r;
    }
    // git matches both, so its own pattern rules apply; -z gives the names as
    // they are. "Ignored" is what the list matches less what git leaves
    // untracked and not ignored: both are short, where every ignored file
    // (node_modules) would not be
    let exclude = format!("--exclude-from={list}");
    let want = git.run(from, &["ls-files", "-z", "-o", "-i", &exclude], ADD_TIMEOUT);
    let plain = git.run(
        from,
        &["ls-files", "-z", "-o", "--exclude-standard"],
        ADD_TIMEOUT,
    );
    if let Some(g) = [&want, &plain].into_iter().find(|g| g.code != 0) {
        r.failed
            .push(format!(".worktreeinclude: git: {}", git_line(g)));
        return r;
    }
    let not_ignored: HashSet<&str> = plain.out.split('\0').collect();
    for n in want.out.split('\0') {
        // 'dir/' is a repository of its own inside this one: not its files
        if n.is_empty() || n.ends_with('/') || not_ignored.contains(n) {
            continue;
        }
        let rel = native_rel(n);
        if link_below(from, &rel) || link_below(to, &rel) {
            r.failed
                .push(format!("{rel}: through a link, not followed"));
            continue;
        }
        let dst = join(to, &rel);
        if std::fs::symlink_metadata(&dst).is_ok() {
            continue;
        }
        match copy_new(&join(from, &rel), &dst).and_then(|()| file_digest(&dst)) {
            Ok(digest) => r.copied.push((rel, digest)),
            Err(e) => r.failed.push(format!("{rel}: {e}")),
        }
    }
    // The worktree's ignore rules are HEAD's: a .gitignore line not committed
    // yet would leave the copy untracked there - the job could commit a
    // secret, and chatqrm -Worktrees would count it as a change for ever. Such
    // a copy is taken back, as is every copy when git cannot say.
    if !r.copied.is_empty() {
        let u = git.run(
            to,
            &["ls-files", "-z", "-o", "--exclude-standard"],
            ADD_TIMEOUT,
        );
        let loose: HashSet<String> = u
            .out
            .split('\0')
            .map(|n| native_rel(n).to_lowercase())
            .collect();
        r.copied.retain(|(file, _)| {
            if u.code == 0 && !loose.contains(&file.to_lowercase()) {
                return true;
            }
            remove_forced(&join(to, file));
            r.failed.push(format!(
                "{file}: git does not ignore it in the worktree - commit its .gitignore line"
            ));
            false
        });
    }
    r
}

/// What [init] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Init {
    /// why there is no worktree, to follow "could not make its worktree: "
    pub error: Option<String>,
    pub made: bool,
    pub reused: bool,
    pub branch: Option<String>,
    pub path: Option<String>,
    /// the job changed: the caller saves it (`Save-ChatqJob -Existing`), then
    /// logs `line` and `notes`
    pub saved: bool,
    /// the jobs.log text of a worktree made
    pub line: Option<String>,
    /// the jobs.log texts after it: what .worktreeinclude copied in, and what
    /// it could not
    pub notes: Vec<String>,
}

/// [Initialize-ChatqWorktree](src/queue.ps1): the job's worktree, made now -
/// the first run of a job queued with `-Worktree`, before anything is sent -
/// or found again: a retry before the chat exists finds the one it made.
/// Starts from HEAD of the folder's own checkout as it is now, on
/// `chatq/<seq>-<slug>`, with `-2` to `-9` after it when that branch or folder
/// is taken. Then the job's `cwd` is the worktree (and its folder under it),
/// and its transcript's path and group are that folder's. A new one gets what
/// the repo's .worktreeinclude names ([copy_includes]); a file that could not be
/// copied does not fail the job. Never leaves a folder or a branch of a failed
/// try. Err where PowerShell throws.
pub fn init(
    git: &mut dyn Git,
    p: &Paths,
    fl: Flavour,
    job: &mut Value,
    now: Instant,
    claude_home: &str,
) -> Result<Init, String> {
    let mut none = Init::default();
    let wt = get(Some(job), "worktree")
        .filter(|v| truthy(Some(v)))
        .cloned();
    let Some(wt) = wt else {
        return Ok(none);
    };
    let have = text(Some(&wt), "path");
    if !have.is_empty() {
        if is_dir(&have) {
            none.reused = true;
            none.branch = Some(text(Some(&wt), "branch"));
            none.path = Some(have);
        } else {
            none.error = Some(format!("its worktree folder is gone: {have}"));
        }
        return Ok(none);
    }
    let from = text(Some(&wt), "from");
    let b = base(git, &from, false);
    if b.error.is_some() {
        none.error = b.error;
        return Ok(none);
    }
    let (home, head, main) = (
        b.home.clone().unwrap_or_default(),
        b.head.clone().unwrap_or_default(),
        b.main.clone().unwrap_or_default(),
    );
    let seq = text(Some(job), "seq");
    let slug = branch_slug(&text(Some(job), "title"), fl);
    let mut name = None;
    for n in 1..=9 {
        let cand = if n > 1 {
            format!("{seq}-{slug}-{n}")
        } else {
            format!("{seq}-{slug}")
        };
        let r = git.run(
            &from,
            &[
                "show-ref",
                "--verify",
                "-q",
                &format!("refs/heads/chatq/{cand}"),
            ],
            TIMEOUT,
        );
        if r.code != 0 && !exists(&join(&home, &cand)) {
            name = Some(cand);
            break;
        }
    }
    let Some(name) = name else {
        none.error = Some(format!("chatq/{seq}-{slug} and its -2 to -9 are all taken"));
        return Ok(none);
    };
    let branch = format!("chatq/{name}");
    let path = join(&home, &name);
    let home_new = !exists(&home);
    if home_new {
        std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    }
    // Directory.Delete(p, $false): an empty folder only
    let drop_home = |made: bool| {
        if made {
            let _ = std::fs::remove_dir(&home);
        }
    };
    let add = git.run(
        &from,
        &["worktree", "add", "-b", &branch, &path, &head],
        ADD_TIMEOUT,
    );
    if add.code != 0 {
        drop_home(home_new);
        none.error = Some(git_line(&add));
        return Ok(none);
    }
    let cwd = if b.sub.is_empty() {
        path.clone()
    } else {
        join(&path, &b.sub)
    };
    if !is_dir(&cwd) {
        // HEAD moved to a commit without the folder between the check and the add
        git.run(&from, &["worktree", "remove", "--force", &path], TIMEOUT);
        git.run(&from, &["branch", "-D", &branch], TIMEOUT);
        drop_home(home_new);
        none.error = Some(format!("{} is not in HEAD", b.sub));
        return Ok(none);
    }
    let made_at = stamp_utc(now);
    let seq_n = ps_int(get(Some(job), "seq"), fl).ok_or("seq will not cast to an int")?;
    // the registry first: a crash or a failed save below leaves a worktree
    // chatqrm -Worktrees knows, not one only git does
    let mut entry = json!({
        "repo": main, "branch": branch, "base": head, "jobId": text(Some(job), "id"),
        "seq": seq_n, "title": text(Some(job), "title"),
        "sessionId": text(Some(job), "sessionId"), "madeAt": made_at,
    });
    set_entry(p, fl, &path, Some(entry.clone()));
    // the copies' digests go in the registry: chatqrm -Worktrees keeps a
    // worktree where one has changed
    let inc = copy_includes(git, b.top.as_deref().unwrap_or_default(), &path);
    if !inc.copied.is_empty() {
        entry["copied"] = inc
            .copied
            .iter()
            .map(|(file, sha)| json!({ "file": file, "sha256": sha }))
            .collect();
        set_entry(p, fl, &path, Some(entry));
    }
    let info = json!({
        "from": from, "repo": main, "sub": b.sub, "branch": branch, "path": path,
        "base": head,
        "baseRef": if b.head_name.is_empty() { "detached" } else { &b.head_name },
        "madeAt": made_at,
    });
    set_prop(job, "worktree", info);
    set_prop(job, "cwd", Value::String(cwd.clone()));
    put_chat_in(job, fl, &cwd, claude_home);
    let from7: String = head.chars().take(7).collect();
    let of = if b.head_name.is_empty() {
        format!("from a detached HEAD {from7}")
    } else {
        format!("from {} {from7}", b.head_name)
    };
    let line = format!(
        "#{seq} worktree: branch {branch} {of} {DOT} {}",
        text(Some(job), "title")
    );
    let mut notes = Vec::new();
    let n = inc.copied.len();
    if n > 0 {
        let s = if n == 1 { "" } else { "s" };
        notes.push(format!(
            "#{seq} worktree: {n} file{s} copied in, as .worktreeinclude names"
        ));
    }
    if !inc.failed.is_empty() {
        let shown = &inc.failed[..inc.failed.len().min(5)];
        let more = match inc.failed.len() - shown.len() {
            0 => String::new(),
            n => format!("; and {n} more"),
        };
        notes.push(format!(
            "#{seq} worktree: not copied - {}{more}",
            shown.join("; ")
        ));
    }
    Ok(Init {
        error: None,
        made: true,
        reused: false,
        branch: Some(branch),
        path: Some(path),
        saved: true,
        line: Some(line),
        notes,
    })
}

/// [Reset-ChatqLostWorktree](src/queue.ps1): a job queued with `-Worktree`
/// whose chat is not made yet, and whose worktree folder is gone - removed by
/// hand, `git worktree prune`, a clean-up - would fail "the chat's folder is
/// gone" on every run, as its cwd is that folder. Nothing was made in it (no
/// chat), so it is taken back to as queued: git prune, the branch deleted when
/// it is still where it started, the registry entry dropped, the cwd,
/// transcript path and group the folder's it was queued with. True when it
/// did, and then the caller saves the job (`Save-ChatqJob -Existing`).
pub fn reset_lost(
    git: &mut dyn Git,
    p: &Paths,
    fl: Flavour,
    job: &mut Value,
    claude_home: &str,
) -> bool {
    let wt = get(Some(job), "worktree").cloned();
    let have = text(wt.as_ref(), "path");
    if have.is_empty() || exists(&have) {
        return false;
    }
    let from = text(wt.as_ref(), "from");
    if !is_dir(&from) {
        return false;
    }
    let repo = text(wt.as_ref(), "repo");
    let dir = if is_dir(&repo) {
        repo.clone()
    } else {
        from.clone()
    };
    git.run(&dir, &["worktree", "prune"], TIMEOUT);
    let branch = text(wt.as_ref(), "branch");
    let base = text(wt.as_ref(), "base");
    if !branch.is_empty() && !base.is_empty() {
        let tip = git.run(
            &dir,
            &[
                "rev-parse",
                "--verify",
                "-q",
                &format!("refs/heads/{branch}"),
            ],
            TIMEOUT,
        );
        if tip.code == 0 && tip.out.trim() == base {
            git.run(&dir, &["branch", "-D", &branch], TIMEOUT);
        }
    }
    set_entry(p, fl, &have, None);
    let keep = json!({ "from": from, "repo": repo, "sub": text(wt.as_ref(), "sub") });
    set_prop(job, "worktree", keep);
    set_prop(job, "cwd", Value::String(from.clone()));
    put_chat_in(job, fl, &from, claude_home);
    true
}

/// [Get-ChatqWorktreeStatus](src/queue.ps1)'s answer: what a worktree holds
/// now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// its folder is there
    pub exists: bool,
    /// its uncommitted changes (`status --porcelain` in it)
    pub changes: usize,
    /// the ignored paths it holds (build output, a `.env`: not changes, but
    /// they go with the folder when it is removed)
    pub ignored: usize,
    /// the commits its branch has past where it started, counted in the repo
    pub commits: i64,
    pub tip: Option<String>,
    pub error: Option<String>,
}

/// [Get-ChatqWorktreeStatus](src/queue.ps1) of `entry`: a registry entry
/// (`Path`, `repo`, `branch`, `base`) or a job's `worktree` field (`path`,
/// `repo`, ...).
pub fn status(git: &mut dyn Git, entry: &Value) -> Status {
    let path = text(Some(entry), "path");
    let mut r = Status {
        exists: is_dir(&path),
        ..Status::default()
    };
    if r.exists {
        let s = git.run(&path, &["status", "--porcelain", "--ignored"], TIMEOUT);
        if s.code != 0 {
            r.error = Some(git_line(&s));
            return r;
        }
        if !s.out.is_empty() {
            let ls: Vec<&str> = lines(&s.out)
                .into_iter()
                .filter(|l| !l.is_empty())
                .collect();
            r.ignored = ls.iter().filter(|l| l.starts_with("!! ")).count();
            r.changes = ls.len() - r.ignored;
        }
    }
    let repo = text(Some(entry), "repo");
    let branch = text(Some(entry), "branch");
    let tip = git.run(
        &repo,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("refs/heads/{branch}"),
        ],
        TIMEOUT,
    );
    if tip.code != 0 {
        r.error = Some(format!("branch {branch} is gone"));
        return r;
    }
    r.tip = Some(tip.out.trim().to_string());
    let range = format!("{}..refs/heads/{branch}", text(Some(entry), "base"));
    let c = git.run(&repo, &["rev-list", "--count", &range], TIMEOUT);
    if c.code != 0 {
        r.error = Some(git_line(&c));
        return r;
    }
    r.commits = c.out.trim().parse().unwrap_or(0);
    r
}

/// [Format-ChatqWorktreeWork](src/queue.ps1): a worktree's state in words,
/// `2 commits, 1 uncommitted change` or `no commits, clean`.
pub fn work(commits: i64, changes: i64) -> String {
    let c = if commits == 0 {
        "no commits".to_string()
    } else {
        format!("{commits} commit{}", if commits == 1 { "" } else { "s" })
    };
    let m = if changes == 0 {
        "clean".to_string()
    } else {
        format!(
            "{changes} uncommitted change{}",
            if changes == 1 { "" } else { "s" }
        )
    };
    format!("{c}, {m}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A git that answers what it is told, in order, and says what it was asked.
    struct Script {
        answers: VecDeque<GitOut>,
        calls: Vec<String>,
    }

    impl Script {
        fn new(answers: Vec<GitOut>) -> Script {
            Script {
                answers: answers.into(),
                calls: Vec::new(),
            }
        }
    }

    impl Git for Script {
        fn present(&mut self) -> bool {
            true
        }
        fn run(&mut self, dir: &str, args: &[&str], _t: u64) -> GitOut {
            self.calls.push(format!("{dir}|{}", args.join(" ")));
            let a = self.answers.pop_front().expect("git asked more than told");
            if a.code == 0 && args.starts_with(&["worktree", "add"]) {
                std::fs::create_dir_all(args[4]).unwrap();
            }
            // git's `worktree remove --force <path>` takes the folder with it
            if a.code == 0 && args.starts_with(&["worktree", "remove"]) {
                let _ = std::fs::remove_dir_all(args[3]);
            }
            a
        }
    }

    fn ok(out: &str) -> GitOut {
        GitOut {
            code: 0,
            out: out.into(),
            err: String::new(),
        }
    }

    fn bad(err: &str) -> GitOut {
        GitOut {
            code: 128,
            out: String::new(),
            err: err.into(),
        }
    }

    #[test]
    fn a_slug_is_lower_case_words_cut_at_30() {
        assert_eq!(branch_slug("Fix the build", Flavour::Core), "fix-the-build");
        assert_eq!(branch_slug("  --Fix it--  ", Flavour::Core), "fix-it");
        assert_eq!(branch_slug("", Flavour::Core), "chat");
        assert_eq!(branch_slug("\u{d55c}\u{ae00}", Flavour::Core), "chat");
        assert_eq!(branch_slug("K\u{212a}elvin", Flavour::Core), "kkelvin");
        assert_eq!(branch_slug("K\u{212a}elvin", Flavour::Desktop), "k-elvin");
        assert_eq!(branch_slug(&"a".repeat(40), Flavour::Core), "a".repeat(30));
        assert_eq!(
            branch_slug(&format!("{}-bcdef", "a".repeat(29)), Flavour::Core),
            "a".repeat(29)
        );
    }

    #[test]
    fn the_work_in_words() {
        assert_eq!(work(0, 0), "no commits, clean");
        assert_eq!(work(1, 1), "1 commit, 1 uncommitted change");
        assert_eq!(work(2, 3), "2 commits, 3 uncommitted changes");
    }

    #[test]
    fn a_git_that_is_missing_is_the_first_refusal() {
        struct None_;
        impl Git for None_ {
            fn present(&mut self) -> bool {
                false
            }
            fn run(&mut self, _: &str, _: &[&str], _: u64) -> GitOut {
                unreachable!()
            }
        }
        let b = base(&mut None_, "C:\\x", false);
        assert_eq!(
            b.error.as_deref(),
            Some("-Worktree needs git, and git is not on PATH")
        );
        assert_eq!(b.top, None);
    }

    #[test]
    fn the_base_says_what_git_said() {
        let mut g = Script::new(vec![bad(
            "fatal: Not a git repository (or any of the parent",
        )]);
        assert_eq!(
            base(&mut g, "C:\\x", false).error.as_deref(),
            Some("C:\\x is not in a git repository - -Worktree needs one")
        );
        let mut g = Script::new(vec![bad("\n  fatal: boom\nmore")]);
        assert_eq!(
            base(&mut g, "C:\\x", false).error.as_deref(),
            Some("git: fatal: boom")
        );
        let mut g = Script::new(vec![GitOut {
            code: 3,
            ..GitOut::default()
        }]);
        assert_eq!(
            base(&mut g, "C:\\x", false).error.as_deref(),
            Some("git: exit code 3")
        );
    }

    // Windows only: `full_path` is `std::path::absolute`, which on Unix reads
    // `C:/` as a relative name and puts the working directory in front of it;
    // a drive path is never what git prints on a Mac. The Unix twin below
    // covers the same rule with that platform's root.
    #[cfg(windows)]
    #[test]
    fn a_drive_root_has_no_folder_beside_it() {
        let mut g = Script::new(vec![
            ok("C:/\n"),
            ok("abc123"),
            bad(""),
            ok("worktree C:/\nHEAD abc123\n"),
        ]);
        let b = base(&mut g, "C:\\", false);
        assert_eq!(b.top.as_deref(), Some("C:"));
        assert!(
            b.error
                .unwrap()
                .starts_with("the repository is a drive's root")
        );
        assert_eq!(b.home, None);
    }

    #[cfg(unix)]
    #[test]
    fn the_filesystem_root_has_no_folder_beside_it() {
        let mut g = Script::new(vec![
            ok("/\n"),
            ok("abc123"),
            bad(""),
            ok("worktree /\nHEAD abc123\n"),
        ]);
        let b = base(&mut g, "/", false);
        // the trailing slash is trimmed, so the root reads as an empty path
        assert_eq!(b.top.as_deref(), Some(""));
        assert!(
            b.error
                .unwrap()
                .starts_with("the repository is a drive's root")
        );
        assert_eq!(b.home, None);
    }

    #[test]
    fn a_failed_add_takes_back_the_home_it_made() {
        let root = std::env::temp_dir().join(format!("chatq-wt-add-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let r = root.join("repo").to_str().unwrap().to_string();
        let mut g = Script::new(vec![
            ok(&format!("{}\n", r.replace('\\', "/"))),
            ok("0123456789abcdef0123456789abcdef01234567"),
            ok("main"),
            ok(&format!("worktree {}\n", r.replace('\\', "/"))),
            bad("fatal: nothing"),
            bad("fatal: add went wrong\nmore"),
        ]);
        let p = Paths::new(root.to_str().unwrap());
        let mut job = json!({"id": "i", "seq": 7, "title": "T", "sessionId": "s",
            "worktree": {"from": r, "repo": r, "sub": ""}});
        let got = init(
            &mut g,
            &p,
            Flavour::Core,
            &mut job,
            chrono::Utc::now(),
            "C:\\h",
        )
        .unwrap();
        assert_eq!(got.error.as_deref(), Some("fatal: add went wrong"));
        assert!(!got.made && !got.saved);
        assert!(!root.join("repo.chatq-worktrees").exists());
        assert!(job["worktree"].get("path").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_that_is_not_in_the_new_worktree_is_taken_back() {
        let root = std::env::temp_dir().join(format!("chatq-wt-sub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("repo").join("src")).unwrap();
        let r = root.join("repo").to_str().unwrap().to_string();
        let top = r.replace('\\', "/");
        let mut g = Script::new(vec![
            ok(&format!("{top}\nsrc/\n")),
            ok("0123456789abcdef0123456789abcdef01234567"),
            ok("main"),
            ok(&format!("worktree {top}\n")),
            ok("tree"),
            bad(""),
            ok(""),
            ok(""),
            ok(""),
        ]);
        let p = Paths::new(root.to_str().unwrap());
        let mut job = json!({"id": "i", "seq": 7, "title": "T", "sessionId": "s",
            "worktree": {"from": r, "repo": r, "sub": "src"}});
        let got = init(
            &mut g,
            &p,
            Flavour::Core,
            &mut job,
            chrono::Utc::now(),
            "C:\\h",
        )
        .unwrap();
        assert_eq!(got.error.as_deref(), Some("src is not in HEAD"));
        let tail: Vec<&str> = g.calls.iter().rev().take(2).map(String::as_str).collect();
        assert!(tail[0].ends_with("branch -D chatq/7-t"));
        assert!(tail[1].contains("worktree remove --force"));
        assert!(!root.join("repo.chatq-worktrees").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_seq_that_will_not_cast_is_a_throw() {
        let root = std::env::temp_dir().join(format!("chatq-wt-seq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("repo")).unwrap();
        let r = root.join("repo").to_str().unwrap().to_string();
        let top = r.replace('\\', "/");
        let mut g = Script::new(vec![
            ok(&format!("{top}\n")),
            ok("0123456789abcdef0123456789abcdef01234567"),
            ok("main"),
            ok(&format!("worktree {top}\n")),
            bad(""),
            ok(""),
        ]);
        let p = Paths::new(root.to_str().unwrap());
        let mut job = json!({"id": "i", "seq": "x", "title": "T", "sessionId": "s",
            "worktree": {"from": r, "repo": r, "sub": ""}});
        assert!(
            init(
                &mut g,
                &p,
                Flavour::Core,
                &mut job,
                chrono::Utc::now(),
                "C:\\h"
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A repository with `.env`, `locked.env` and `a.cfg` ignored and listed,
    /// and a worktree folder `to` beside it.
    fn include_repo(name: &str) -> (PathBuf, String, String) {
        let root = std::env::temp_dir().join(format!("chatq-wt-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (from, to) = (root.join("repo"), root.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(from.join(".gitignore"), "*.env\nlinked/\n").unwrap();
        std::fs::write(from.join(".worktreeinclude"), "*.env\nlinked/\n").unwrap();
        let s = |p: &Path| p.to_str().unwrap().to_string();
        let (from, to) = (s(&from), s(&to));
        for dir in [&from, &to] {
            assert_eq!(SysGit.run(dir, &["init", "-q"], TIMEOUT).code, 0);
        }
        std::fs::write(Path::new(&to).join(".gitignore"), "*.env\nlinked/\n").unwrap();
        (root, from, to)
    }

    #[cfg(windows)]
    #[test]
    fn an_include_that_cannot_be_read_is_said_and_leaves_nothing() {
        use std::os::windows::fs::OpenOptionsExt;
        let (root, from, to) = include_repo("locked");
        std::fs::write(Path::new(&from).join(".env"), "abc").unwrap();
        std::fs::write(Path::new(&from).join("locked.env"), "x").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(Path::new(&from).join("locked.env"))
            .unwrap();
        let got = copy_includes(&mut SysGit, &from, &to);
        drop(held);
        // SHA-256 of "abc", as [Convert]::ToBase64String gives it
        assert_eq!(
            got.copied,
            [(
                ".env".to_string(),
                "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=".to_string()
            )]
        );
        assert_eq!(got.failed.len(), 1);
        assert!(
            got.failed[0].starts_with("locked.env: "),
            "{:?}",
            got.failed
        );
        assert!(!Path::new(&to).join("locked.env").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn no_include_goes_through_a_junction_on_either_side() {
        let (root, from, to) = include_repo("junction");
        let junction = |at: PathBuf, target: &Path| {
            std::fs::create_dir_all(target).unwrap();
            let made = Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&at)
                .arg(target)
                .stdout(Stdio::null())
                .status()
                .unwrap();
            assert!(made.success(), "mklink /J");
        };
        let (out, past) = (root.join("out"), root.join("past"));
        junction(Path::new(&from).join("linked"), &out);
        std::fs::write(out.join("o.env"), "o").unwrap();
        std::fs::create_dir_all(Path::new(&from).join("sub")).unwrap();
        std::fs::write(Path::new(&from).join("sub").join("s.env"), "s").unwrap();
        junction(Path::new(&to).join("sub"), &past);
        let got = copy_includes(&mut SysGit, &from, &to);
        assert!(got.copied.is_empty(), "{:?}", got.copied);
        assert_eq!(
            got.failed,
            [
                "linked\\o.env: through a link, not followed",
                "sub\\s.env: through a link, not followed"
            ]
        );
        assert!(!past.join("s.env").exists());
        std::fs::remove_dir(Path::new(&from).join("linked")).unwrap();
        std::fs::remove_dir(Path::new(&to).join("sub")).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_include_already_there_is_not_written_over() {
        let (root, from, to) = include_repo("there");
        std::fs::write(Path::new(&from).join(".env"), "new").unwrap();
        std::fs::write(Path::new(&to).join(".env"), "kept").unwrap();
        let got = copy_includes(&mut SysGit, &from, &to);
        assert!(got.copied.is_empty() && got.failed.is_empty());
        let there = Path::new(&to).join(".env");
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "kept");
        let src = Path::new(&from).join(".env");
        assert!(copy_new(src.to_str().unwrap(), there.to_str().unwrap()).is_err());
        assert_eq!(std::fs::read_to_string(&there).unwrap(), "kept");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_include_is_asked_of_git_as_powershell_asks_and_its_failure_said() {
        let (root, from, to) = include_repo("asks");
        let mut g = Script::new(vec![ok(""), bad("fatal: boom")]);
        let got = copy_includes(&mut g, &from, &to);
        assert_eq!(got.failed, [".worktreeinclude: git: fatal: boom"]);
        let list = join(&from, ".worktreeinclude");
        assert_eq!(
            g.calls,
            [
                format!("{from}|ls-files -z -o -i --exclude-from={list}"),
                format!("{from}|ls-files -z -o --exclude-standard"),
            ]
        );
        // git cannot say what the worktree ignores: the copy goes back
        std::fs::write(Path::new(&from).join(".env"), "abc").unwrap();
        let mut g = Script::new(vec![ok(".env\0"), ok(""), bad("fatal: no")]);
        let got = copy_includes(&mut g, &from, &to);
        assert!(got.copied.is_empty());
        assert_eq!(
            got.failed,
            [".env: git does not ignore it in the worktree - commit its .gitignore line"]
        );
        assert!(!Path::new(&to).join(".env").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_worktree_that_git_cannot_read_is_an_error_not_a_count() {
        let mut g = Script::new(vec![bad("fatal: not a repo\nx")]);
        let s = status(
            &mut g,
            &json!({"path": "", "repo": "C:\\r", "branch": "b", "base": "x"}),
        );
        assert_eq!(s.error.as_deref(), Some("branch b is gone"));
        let mut g = Script::new(vec![ok("abc"), bad("fatal: bad range")]);
        let s = status(
            &mut g,
            &json!({"path": "", "repo": "C:\\r", "branch": "b", "base": "x"}),
        );
        assert_eq!(s.error.as_deref(), Some("fatal: bad range"));
        assert_eq!(s.tip.as_deref(), Some("abc"));
    }
}
