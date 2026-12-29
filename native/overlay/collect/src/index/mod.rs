//! The chat index's writer in Rust, for the claude, codex, antigravity,
//! copilotcli and gemini providers, byte for byte what Windows PowerShell 5.1
//! leaves in data/chat-index.csv. An [Ask] names which of them, their order,
//! and -Force; its default is claude and codex. The shell reaches it through
//! `--index-sync` (native/overlay/src/indexcli.rs).
//!
//! [sync]: Discover each provider's transcripts, keep the row of one whose
//! size and write time did not move ([plan]), Describe the rest ([claude],
//! [codex], [antigravity], [copilotcli], [gemini]; [scan] is what they read
//! with), keep
//! every other provider's rows as they lie, clear the tombstones ([tomb]) and
//! save the file whole ([csv]; the swap is [chatq_core::fsx::save_text]'s). A
//! failed save is the [Outcome]'s to say, not an error: the index stays as it
//! was and the next sync rebuilds.
//!
//! data/index.lock is held from a second read of the index to the write, as
//! the shell's index writes always did: what another writer saved during the
//! scan is not written over.

mod antigravity;
mod claude;
mod codex;
mod copilot;
mod copilotcli;
mod csv;
#[cfg(test)]
mod describe_vectors;
mod gemini;
mod plan;
mod scan;
mod tomb;

use crate::types::Env;
use chatq_core::culture::Culture;
use chatq_core::fsx;
use chatq_core::live::index::{IndexRow, read_index};
use chatq_core::live::signals::LOCK_FOR;
use chatq_core::time::{Flavour, Instant, Zone, stamp_in};
pub(crate) use codex::{
    read_prompt as read_codex_prompt, rollouts as codex_rollouts, thread_names as codex_names,
};
use scan::Found;
use std::path::{Path, PathBuf};

/// The index's file, and the tombstones'.
const INDEX: &str = "chat-index.csv";
const TOMB: &str = "rewritten.txt";
/// The lock every writer of the index takes, PowerShell's two among them.
pub(crate) const LOCK: &str = "index.lock";

/// The folders the providers keep their chats under.
#[derive(Clone, Debug)]
pub struct Homes {
    /// `$script:ChatClaudeHome`: `projects/<slug>/<uuid>.jsonl` is under it
    pub claude: PathBuf,
    /// `$script:ChatCodexHome`: `sessions/**/*.jsonl` and `session_index.jsonl`
    pub codex: PathBuf,
    /// `$script:ChatGeminiHome`, the `.gemini` folder:
    /// `tmp/<project>/chats/session-*.jsonl` and `projects.json`, and
    /// Antigravity's two stores, `antigravity-cli` and `antigravity`
    pub gemini: PathBuf,
    /// `$script:ChatCopilotCliHome`, Copilot CLI's:
    /// `session-state/<id>/events.jsonl` and `workspace.yaml`
    pub copilot: PathBuf,
    /// `$script:ChatCodeUser`, VS Code's User folder:
    /// `workspaceStorage/<hash>/chatSessions/<id>.json` is Copilot Chat's
    pub code_user: PathBuf,
}

/// A provider this writer reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Antigravity,
    Claude,
    Codex,
    /// VS Code's Copilot Chat, which [Provider::parse] does not take:
    /// `--index-sync` leaves its rows to whoever asked for them
    Copilot,
    CopilotCli,
    Gemini,
}

impl Provider {
    /// Its name in `$script:ChatProviders` and in a row's Provider.
    fn name(self) -> &'static str {
        match self {
            Provider::Antigravity => "antigravity",
            Provider::Claude => "claude",
            Provider::Codex => "codex",
            Provider::Copilot => "copilot",
            Provider::CopilotCli => "copilotcli",
            Provider::Gemini => "gemini",
        }
    }

    /// The one of that name, as `$script:ChatProviders` spells it: what
    /// `--index-sync` takes.
    pub fn parse(name: &str) -> Option<Provider> {
        match name {
            "antigravity" => Some(Provider::Antigravity),
            "claude" => Some(Provider::Claude),
            "codex" => Some(Provider::Codex),
            "copilotcli" => Some(Provider::CopilotCli),
            "gemini" => Some(Provider::Gemini),
            _ => None,
        }
    }
}

/// A sync's -Provider and -Force.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// what to sync, each once: their rows are saved, and were read, in
    /// this order, after the other providers' rows
    pub names: Vec<Provider>,
    /// every chat of those read again, whatever the index holds of it
    pub force: bool,
}

impl Default for Ask {
    /// claude and codex, unforced: the console's sync and the restore's.
    fn default() -> Ask {
        Ask {
            names: vec![Provider::Claude, Provider::Codex],
            force: false,
        }
    }
}

/// What a [sync] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// transcripts read this time (new, or changed since the index held them)
    pub fresh: usize,
    /// whether the index was rewritten (and the write held)
    pub wrote: bool,
    /// chats the window had written back that were deleted again
    pub took: usize,
    /// the rows of the providers asked, as the index now has them: what the
    /// shell holds its read of the file to
    pub rows: usize,
    /// why the save failed, where it did: "the chat index was not saved: ..."
    pub save_error: Option<String>,
}

/// What Describe gives of one transcript.
pub(crate) struct Rec {
    pub id: String,
    pub title: String,
    /// `TitleSource`
    pub titled: &'static str,
    pub group: String,
    pub cwd: Option<String>,
    pub hidden: bool,
    pub when: Instant,
    pub first: Vec<String>,
    pub last: Vec<String>,
}

/// The sync for [Ask::default]'s providers, as `fl` (the PowerShell edition
/// whose reads of JSON and of bad bytes to follow) runs it, in this machine's
/// time zone; `data` is the folder holding chat-index.csv and rewritten.txt.
pub fn sync(data: &Path, homes: &Homes, fl: Flavour) -> Outcome {
    sync_named(data, homes, fl, &Ask::default())
}

/// [sync] for the providers `ask` names.
pub fn sync_named(data: &Path, homes: &Homes, fl: Flavour, ask: &Ask) -> Outcome {
    sync_ask(data, homes, &env_of(homes, fl), chrono::Utc::now(), ask)
}

/// [sync_named] with the rows of the providers asked, in `ask`'s order: what
/// the shell's index sync hands its caller, a failed save or not.
pub fn sync_rows(data: &Path, homes: &Homes, fl: Flavour, ask: &Ask) -> (Outcome, Vec<IndexRow>) {
    let mut rows = Vec::new();
    let env = env_of(homes, fl);
    let now = chrono::Utc::now();
    let out = sync_hooked(data, homes, &env, now, ask, Some(&mut rows), || {});
    (out, rows)
}

fn env_of(homes: &Homes, fl: Flavour) -> Env {
    Env {
        fl,
        zone: Zone::Local,
        culture: Culture::invariant(),
        claude_home: homes.claude.clone(),
        codex_home: homes.codex.clone(),
        copilot_home: homes.copilot.clone(),
        user_home: crate::paths::user_home(),
    }
}

/// A provider's `Discover`: each transcript's path and size.
pub fn files(provider: Provider, homes: &Homes) -> Vec<(PathBuf, u64)> {
    let found = match provider {
        Provider::Antigravity => antigravity::discover(&full(&homes.gemini)),
        Provider::Claude => claude::discover(&full(&homes.claude)),
        Provider::Codex => codex::discover(&full(&homes.codex)),
        Provider::Copilot => copilot::discover(&full(&homes.code_user)),
        Provider::CopilotCli => copilotcli::discover(&full(&homes.copilot)),
        Provider::Gemini => gemini::discover(&full(&homes.gemini)),
    };
    found
        .into_iter()
        .map(|f| (f.path, u64::try_from(f.size).unwrap_or(0)))
        .collect()
}

/// `When` of `row`'s chat as its file now says, None where the file is as the
/// index has it, is gone or says nothing. `data` is as [sync]'s.
pub fn moved(
    data: &Path,
    provider: Provider,
    row: &IndexRow,
    homes: &Homes,
    fl: Flavour,
) -> Option<String> {
    let gemini_home = full(&homes.gemini);
    let codex_home = full(&homes.codex);
    let found = match provider {
        Provider::Antigravity => antigravity::discover(&gemini_home),
        Provider::Claude => claude::discover(&full(&homes.claude)),
        Provider::Codex => codex::discover(&codex_home),
        Provider::Copilot => copilot::discover(&full(&homes.code_user)),
        Provider::CopilotCli => copilotcli::discover(&full(&homes.copilot)),
        Provider::Gemini => gemini::discover(&gemini_home),
    };
    let f = found
        .into_iter()
        .find(|f| f.path.to_string_lossy() == row.path)?;
    if f.size == row.size && f.ticks == row.mtime {
        return None;
    }
    let env = env_of(homes, fl);
    let mut sums = antigravity::Sums::new(data, &gemini_home);
    let rec = match provider {
        Provider::Antigravity => antigravity::describe(&f, &env, &mut sums),
        Provider::Claude => claude::describe(&f, &env),
        Provider::Codex => codex::describe(&f, &env, &codex::thread_names(&codex_home, fl)),
        Provider::Copilot => copilot::describe(&f, &env),
        Provider::CopilotCli => copilotcli::describe(&f, &env),
        Provider::Gemini => gemini::describe(&f, &env, &gemini::project_roots(&gemini_home, fl)),
    }?;
    Some(stamp_in(rec.when, env.zone))
}

/// The tombstone removed: the lines of `data`'s tombstone file that name
/// `path` are taken out, the rest left as they lay. A chat restored from a
/// backup calls it before its file goes back, or a ghost watch in some open
/// shell takes the file for a stub. Returns how many lines went.
pub fn forget_tomb(data: &Path, path: &Path) -> usize {
    tomb::forget(&data.join(TOMB), path)
}

/// A stub the window wrote back: no message in it.
pub(crate) fn claude_is_stub(path: &Path, len: i64, fl: Flavour) -> bool {
    claude::is_empty(path, len, fl)
}

/// A VS Code Copilot Chat session no prompt was ever sent in.
pub fn copilot_is_empty(path: &Path, len: u64, fl: Flavour) -> bool {
    copilot::is_empty(path, i64::try_from(len).unwrap_or(i64::MAX), fl)
}

/// Whether a chat of `provider` holds no message at all, as chatclean asks
/// it: Claude's and Codex's alone are ever judged so.
pub fn is_ghost(provider: &str, path: &Path, fl: Flavour) -> bool {
    let Ok(len) = std::fs::metadata(path).map(|m| m.len()) else {
        return false;
    };
    let len = i64::try_from(len).unwrap_or(i64::MAX);
    match provider {
        "claude" => claude::is_empty(path, len, fl),
        "codex" => codex::is_empty(path, len, fl),
        _ => false,
    }
}

/// The files of a provider that cannot be opened now: a part of an id must
/// not skip them.
pub fn unreadable(homes: &Homes, provider: &str) -> Vec<PathBuf> {
    Provider::parse(provider)
        .map(|p| files(p, homes))
        .unwrap_or_default()
        .into_iter()
        .map(|(path, _)| path)
        .filter(|p| std::fs::File::open(p).is_err() && p.exists())
        .collect()
}

/// `FullName`'s home: made absolute and normalised (`/` to `\`, `.` and `..`
/// resolved), its case as given, so that a row's `Path` is the string
/// PowerShell's `Get-ChildItem` gives.
fn full(home: &Path) -> PathBuf {
    let full = std::path::absolute(home).unwrap_or_else(|_| home.to_path_buf());
    #[cfg(not(windows))]
    let full = fsx::drop_dots(&full);
    full
}

/// The rows of the index's bytes as the index reader takes them: none for no
/// file or one that does not read (which includes a Size or an Mtime that is
/// no number).
fn rows_in(bytes: Option<&[u8]>, fl: Flavour) -> Vec<IndexRow> {
    bytes.and_then(|b| read_index(b, fl)).unwrap_or_default()
}

/// The row a fresh Describe makes.
fn row_of(provider: &str, f: &Found, r: Rec, zone: Zone) -> IndexRow {
    IndexRow {
        provider: provider.to_string(),
        path: f.path.to_string_lossy().into_owned(),
        size: f.size,
        mtime: f.ticks,
        id: r.id,
        title: r.title,
        titled: r.titled.to_string(),
        group: r.group,
        // only a rollout with no cwd has nothing more to give
        no_cwd: provider == "codex" && r.cwd.as_deref().is_none_or(str::is_empty),
        // a Codex record has a Cwd member, null where the rollout names none,
        // and Export-Csv writes that as `""`; a Claude record has none, and
        // its null is the bare field, as is that of a Gemini or Copilot CLI
        // chat no folder is named for, or of an Antigravity one
        // (native/vectors/index-sync.json)
        cwd: if provider == "codex" {
            Some(r.cwd.unwrap_or_default())
        } else {
            r.cwd
        },
        hidden: r.hidden,
        when: stamp_in(r.when, zone),
        first: r.first,
        last: r.last,
    }
}

/// [sync] with its clock and what it reads the world by given (the vectors'
/// zone, clock and homes: native/vectors/index-sync.json).
///
/// Deferred: DEFERRED.md "The chat index's lock is a best effort"
pub fn sync_in(data: &Path, homes: &Homes, env: &Env, now: Instant) -> Outcome {
    sync_ask(data, homes, env, now, &Ask::default())
}

/// [sync_in] for the providers `ask` names.
pub fn sync_ask(data: &Path, homes: &Homes, env: &Env, now: Instant, ask: &Ask) -> Outcome {
    sync_hooked(data, homes, env, now, ask, None, || {})
}

/// [sync_ask] with `scanned` run where another writer can come in: the scan
/// done, the save due and not begun (the tests').
fn sync_hooked(
    data: &Path,
    homes: &Homes,
    env: &Env,
    now: Instant,
    ask: &Ask,
    mine: Option<&mut Vec<IndexRow>>,
    scanned: impl FnOnce(),
) -> Outcome {
    let (fl, zone) = (env.fl, env.zone);
    let (claude_home, codex_home) = (full(&homes.claude), full(&homes.codex));
    let (gemini_home, copilot_home) = (full(&homes.gemini), full(&homes.copilot));
    let code_user = full(&homes.code_user);
    let index = data.join(INDEX);
    // before indexing, so a chat the window wrote back never gets indexed
    let [agy_cli, agy] = antigravity::STORES.map(|s| gemini_home.join(s).join("brain"));
    let took = tomb::clear(
        &data.join(TOMB),
        &claude_home.join("projects"),
        &codex_home.join("sessions"),
        &[
            &gemini_home.join("tmp"),
            &copilot_home.join("session-state"),
            &agy_cli,
            &agy,
        ],
        // VS Code Copilot's lines are decided only by a sync that reads them:
        // the others keep them for one that does
        ask.names
            .contains(&Provider::Copilot)
            .then(|| code_user.join("workspaceStorage"))
            .as_deref(),
        now,
        zone,
        fl,
    );
    // the bytes are kept, to tell at the save whether another writer came in
    let seen = std::fs::read(&index).ok();
    let cached = rows_in(seen.as_deref(), fl);
    let names: Vec<&str> = ask.names.iter().map(|p| p.name()).collect();
    // -Force leaves the named providers' rows out of what may be reused;
    // `cached` counts them all the same for the stale test
    let old = plan::Old::new(
        cached
            .iter()
            .filter(|r| !(ask.force && plan::named(&r.provider, &names))),
    );
    let mut thread_names: Option<codex::Names> = None;
    let mut gemini_roots: Option<gemini::Roots> = None;
    let mut sums = antigravity::Sums::new(data, &gemini_home);
    // each row with whether this pass described it
    let mut rows: Vec<(bool, IndexRow)> = Vec::new();
    let (mut fresh, mut reused) = (0, 0);
    for &provider in &ask.names {
        let files = match provider {
            Provider::Antigravity => antigravity::discover(&gemini_home),
            Provider::Claude => claude::discover(&claude_home),
            Provider::Codex => codex::discover(&codex_home),
            Provider::Copilot => copilot::discover(&code_user),
            Provider::CopilotCli => copilotcli::discover(&copilot_home),
            Provider::Gemini => gemini::discover(&gemini_home),
        };
        for f in files {
            if let Some(hit) = old.reuse(&f, &gemini_home, &mut sums, fl) {
                // unchanged since last time, its row as it was, its path too
                rows.push((false, hit.clone()));
                reused += 1;
                continue;
            }
            let rec = match provider {
                Provider::Antigravity => antigravity::describe(&f, env, &mut sums),
                Provider::Claude => claude::describe(&f, env),
                Provider::Codex => {
                    let threads =
                        thread_names.get_or_insert_with(|| codex::thread_names(&codex_home, fl));
                    codex::describe(&f, env, threads)
                }
                Provider::Copilot => copilot::describe(&f, env),
                Provider::CopilotCli => copilotcli::describe(&f, env),
                Provider::Gemini => {
                    let roots =
                        gemini_roots.get_or_insert_with(|| gemini::project_roots(&gemini_home, fl));
                    gemini::describe(&f, env, roots)
                }
            };
            let Some(rec) = rec else { continue };
            fresh += 1;
            rows.push((true, row_of(provider.name(), &f, rec, zone)));
        }
    }
    // only rewrite when something actually moved: the write is the costly part
    let mut all = plan::others(&cached, &names);
    let mut out = Outcome {
        fresh,
        took,
        rows: rows.len(),
        ..Outcome::default()
    };
    if fresh > 0 || plan::stale(reused, all.len(), cached.len()) {
        scanned();
        // not taken while describing: a scan can outlast the 3 s the other
        // writers wait. Not had in 3 s, the save goes on without it
        let _lock = fsx::lock_for(&data.join(LOCK), LOCK_FOR);
        let now_there = std::fs::read(&index).ok();
        let changed = now_there != seen;
        if changed {
            let again = rows_in(now_there.as_deref(), fl);
            // nothing read of a file that is there is a read that failed:
            // the first read's rows of the other providers stand
            if !again.is_empty() || !index.exists() {
                all = plan::others(&again, &names);
            }
        }
        // a chat deleted during the scan has had its row taken out, or had
        // none yet: neither may be written. A row of these providers that
        // another sync added after this scan listed the files is dropped
        // here; the next sync finds it again
        rows.retain(|(made, r)| !(changed || *made) || Path::new(&r.path).is_file());
        out.rows = rows.len();
        all.extend(rows.iter().map(|(_, r)| r.clone()));
        match fsx::save_text(&index, &csv::to_csv(&all)) {
            Ok(()) => out.wrote = true,
            Err(e) => out.save_error = Some(e.to_string()),
        }
    }
    if let Some(mine) = mine {
        mine.extend(rows.into_iter().map(|(_, r)| r));
    }
    out
}

/// What the tests of this module and its children build on: a folder of
/// their own with a claude home and a codex home in it, removed after. Its
/// gemini and copilot homes are not made.
#[cfg(test)]
pub(crate) mod testkit {
    use super::*;
    use std::fs;

    pub struct Sandbox {
        pub root: PathBuf,
        pub claude: PathBuf,
        pub codex: PathBuf,
    }

    impl Sandbox {
        /// `index-<name>` in the test binary's `test-data/<pid>`.
        pub fn new(name: &str) -> Sandbox {
            let root = crate::host::test_data().join(format!("index-{name}"));
            let _ = fs::remove_dir_all(&root);
            let (claude, codex) = (root.join("claude"), root.join("codex"));
            fs::create_dir_all(&claude).expect("a claude home");
            fs::create_dir_all(&codex).expect("a codex home");
            Sandbox {
                root,
                claude,
                codex,
            }
        }

        pub fn put(&self, path: &Path, text: &str) {
            self.put_bytes(path, text.as_bytes());
        }

        pub fn put_bytes(&self, path: &Path, bytes: &[u8]) {
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, bytes).expect("a file");
        }

        pub fn homes(&self) -> Homes {
            Homes {
                claude: self.claude.clone(),
                codex: self.codex.clone(),
                gemini: self.root.join("gemini"),
                copilot: self.root.join("copilot"),
                code_user: self.root.join("code-user"),
            }
        }

        pub fn data(&self) -> PathBuf {
            self.root.join("data")
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    /// 5.1 in +09:00, over the sandbox's homes.
    pub fn env(sb: &Sandbox) -> Env {
        Env {
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).expect("offset")),
            claude_home: sb.claude.clone(),
            codex_home: sb.codex.clone(),
            copilot_home: PathBuf::new(),
            ..Env::real(Flavour::Desktop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::{Sandbox, env};
    use super::*;
    use crate::cutoff::ticks_of_instant;
    use crate::remove::store::drop_index_row;
    use chrono::{TimeZone, Utc};

    const ID: &str = "11111111-2222-3333-4444-555555555555";
    const ID2: &str = "99999999-2222-3333-4444-555555555555";

    fn now() -> Instant {
        Utc.with_ymd_and_hms(2026, 12, 1, 3, 0, 0)
            .single()
            .expect("time")
    }

    fn claude_chat(sb: &Sandbox, id: &str, text: &str) -> PathBuf {
        let p = sb
            .claude
            .join("projects")
            .join("slug")
            .join(format!("{id}.jsonl"));
        sb.put(
            &p,
            &format!(
                "{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"{text}\"}},\"timestamp\":\"2026-11-01T01:00:00Z\"}}\n"
            ),
        );
        p
    }

    fn rollout(sb: &Sandbox, cwd: &str) -> PathBuf {
        let p = sb
            .codex
            .join("sessions")
            .join("2026")
            .join("r-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.jsonl");
        sb.put(
            &p,
            &format!(
                "{{\"timestamp\":\"2026-11-01T00:59:00Z\",\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{cwd}\"}}}}\n{{\"timestamp\":\"2026-11-01T01:00:00Z\",\"payload\":{{\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"codex ask\"}}]}}}}\n"
            ),
        );
        p
    }

    fn sync_it(sb: &Sandbox) -> Outcome {
        sync_in(&sb.data(), &sb.homes(), &env(sb), now())
    }

    fn rows_of(sb: &Sandbox) -> Vec<IndexRow> {
        let bytes = std::fs::read(sb.data().join(INDEX)).expect("the index");
        read_index(&bytes, Flavour::Desktop).expect("rows")
    }

    #[test]
    fn a_small_folder_is_indexed_once_and_then_left_alone() {
        let sb = Sandbox::new("sync-small");
        let c = claude_chat(&sb, ID, "hello claude");
        let x = rollout(&sb, "D:\\\\work\\\\app");
        let out = sync_it(&sb);
        assert_eq!(
            out,
            Outcome {
                fresh: 2,
                wrote: true,
                took: 0,
                rows: 2,
                save_error: None
            }
        );
        let bytes = std::fs::read(sb.data().join(INDEX)).expect("the index");
        assert!(bytes.starts_with(b"\xEF\xBB\xBF\"Provider\",\"Path\""));
        assert!(bytes.ends_with(b"\r\n"));
        let rows = rows_of(&sb);
        assert_eq!(rows.len(), 2);
        let (a, b) = (&rows[0], &rows[1]);
        assert_eq!(
            (a.provider.as_str(), b.provider.as_str()),
            ("claude", "codex")
        );
        assert_eq!(a.path, c.to_string_lossy());
        assert_eq!(
            (a.id.as_str(), a.title.as_str(), a.group.as_str()),
            (ID, "hello claude", "slug")
        );
        assert_eq!(a.titled, "first message");
        assert_eq!(a.cwd.as_deref(), Some(""));
        assert!(!a.no_cwd && !a.hidden);
        assert_eq!(a.when, "2026-11-01T10:00:00.0000000+09:00");
        assert_eq!(a.first, ["hello claude"]);
        let md = c.metadata().expect("md");
        assert_eq!(a.size, i64::try_from(md.len()).expect("len"));
        assert_eq!(
            a.mtime,
            ticks_of_instant(Instant::from(md.modified().expect("time")))
        );
        assert_eq!(b.path, x.to_string_lossy());
        assert_eq!(b.id, "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
        assert_eq!(b.cwd.as_deref(), Some("D:\\work\\app"));
        assert_eq!((b.group.as_str(), b.title.as_str()), ("app", "codex ask"));
        assert!(!b.no_cwd);
        // nothing moved: nothing read, nothing written
        let before = std::fs::read(sb.data().join(INDEX)).expect("the index");
        assert_eq!(
            sync_it(&sb),
            Outcome {
                rows: 2,
                ..Outcome::default()
            }
        );
        assert_eq!(
            std::fs::read(sb.data().join(INDEX)).expect("the index"),
            before
        );
        // a change is read again, the other row reused
        claude_chat(&sb, ID, "hello again, longer");
        let out = sync_it(&sb);
        assert_eq!((out.fresh, out.wrote), (1, true));
        assert_eq!(rows_of(&sb)[0].title, "hello again, longer");
    }

    #[test]
    fn other_providers_stay_in_place_and_a_gone_file_leaves() {
        let sb = Sandbox::new("sync-others");
        claude_chat(&sb, ID, "kept");
        let gone = sb
            .claude
            .join("projects")
            .join("slug")
            .join(format!("{ID2}.jsonl"));
        let seed = [
            IndexRow {
                provider: "gemini".into(),
                path: r"C:\g\a.jsonl".into(),
                title: "Gemini one".into(),
                no_cwd: true,
                cwd: Some("x".into()),
                ..IndexRow::default()
            },
            IndexRow {
                provider: "claude".into(),
                path: gone.to_string_lossy().into_owned(),
                size: 5,
                mtime: 5,
                ..IndexRow::default()
            },
            IndexRow {
                provider: "copilot".into(),
                path: r"C:\c\b.json".into(),
                title: "Copilot".into(),
                ..IndexRow::default()
            },
            IndexRow {
                provider: "antigravity".into(),
                path: r"C:\a\brain\u\.system_generated\logs\transcript.jsonl".into(),
                title: "Antigravity".into(),
                ..IndexRow::default()
            },
        ];
        sb.put(&sb.data().join(INDEX), &csv::to_csv(&seed));
        let out = sync_it(&sb);
        assert_eq!((out.fresh, out.wrote), (1, true));
        let rows = rows_of(&sb);
        let got: Vec<(&str, &str)> = rows
            .iter()
            .map(|r| (r.provider.as_str(), r.title.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("gemini", "Gemini one"),
                ("copilot", "Copilot"),
                ("antigravity", "Antigravity"),
                ("claude", "kept")
            ]
        );
        assert_eq!(rows[0], seed[0]);
        // the row of a file that is gone makes the index stale though nothing
        // was read: written once, then quiet
        std::fs::remove_file(
            sb.claude
                .join("projects")
                .join("slug")
                .join(format!("{ID}.jsonl")),
        )
        .expect("rm");
        let out = sync_it(&sb);
        assert_eq!((out.fresh, out.wrote), (0, true));
        assert_eq!(rows_of(&sb).len(), 3);
        assert_eq!(sync_it(&sb), Outcome::default());
    }

    #[test]
    fn a_row_kept_keeps_its_own_path_and_everything_else() {
        let sb = Sandbox::new("sync-reuse");
        let c = claude_chat(&sb, ID, "from the file");
        let md = c.metadata().expect("md");
        let upper = c.to_string_lossy().to_uppercase();
        let seed = IndexRow {
            provider: "claude".into(),
            path: upper.clone(),
            size: i64::try_from(md.len()).expect("len"),
            mtime: ticks_of_instant(Instant::from(md.modified().expect("time"))),
            id: "old-id".into(),
            title: "Kept title".into(),
            titled: "renamed".into(),
            group: "g".into(),
            when: "2020-01-01T00:00:00.0000000+09:00".into(),
            first: vec!["a".into()],
            ..IndexRow::default()
        };
        sb.put(
            &sb.data().join(INDEX),
            &csv::to_csv(std::slice::from_ref(&seed)),
        );
        let before = std::fs::read(sb.data().join(INDEX)).expect("the index");
        // the cached path in another case: the same file where paths are
        // case-blind, as on Windows
        if !Path::new(&upper).exists() {
            return;
        }
        assert_eq!(
            sync_it(&sb),
            Outcome {
                rows: 1,
                ..Outcome::default()
            }
        );
        assert_eq!(
            std::fs::read(sb.data().join(INDEX)).expect("the index"),
            before
        );
        // a second chat makes a write, and the first row goes through as it was
        claude_chat(&sb, ID2, "second");
        let out = sync_it(&sb);
        assert_eq!((out.fresh, out.wrote), (1, true));
        let rows = rows_of(&sb);
        assert_eq!(
            rows[0],
            IndexRow {
                cwd: Some(String::new()),
                ..seed
            }
        );
        assert_eq!(rows[1].title, "second");
    }

    #[test]
    fn a_home_is_made_absolute() {
        let sb = Sandbox::new("sync-absolute");
        let c = claude_chat(&sb, ID, "x");
        // `..` and `/` in the home: the row's path is FullName's
        let homes = Homes {
            claude: sb.claude.join("..").join("claude"),
            ..sb.homes()
        };
        let out = sync_in(&sb.data(), &homes, &env(&sb), now());
        assert_eq!(out.fresh, 1);
        let rows = rows_of(&sb);
        assert_eq!(rows[0].path, full(&c).to_string_lossy());
        assert!(!rows[0].path.contains(".."));
    }

    #[test]
    fn a_tombstoned_stub_is_taken_before_it_is_indexed() {
        let sb = Sandbox::new("sync-tomb");
        let ghost = sb
            .claude
            .join("projects")
            .join("slug")
            .join(format!("{ID}.jsonl"));
        sb.put(&ghost, "{\"type\":\"mode\"}\n");
        sb.put(
            &sb.data().join(TOMB),
            &format!(
                "{}\t{}\r\n",
                stamp_in(now(), env(&sb).zone),
                ghost.display()
            ),
        );
        let out = sync_it(&sb);
        assert_eq!(out.took, 1);
        assert!(!ghost.exists());
        assert_eq!(out.fresh, 0);
        assert!(!sb.data().join(INDEX).exists());
        assert!(sb.data().join(TOMB).exists());
    }

    /// [sync_it] with another writer's work done between the scan and the save.
    fn sync_between(sb: &Sandbox, between: impl FnOnce()) -> Outcome {
        let ask = Ask::default();
        sync_hooked(
            &sb.data(),
            &sb.homes(),
            &env(sb),
            now(),
            &ask,
            None,
            between,
        )
    }

    #[test]
    fn a_vs_code_copilot_chat_is_indexed_only_when_asked_and_its_stub_taken() {
        let sb = Sandbox::new("copilot-rows");
        let chats = sb
            .homes()
            .code_user
            .join("workspaceStorage")
            .join("h1")
            .join("chatSessions");
        let (chat, ghost) = (chats.join("a.json"), chats.join("b.json"));
        sb.put(
            &chat,
            "{\"requests\":[{\"message\":{\"text\":\"hi copilot\"}}]}",
        );
        sb.put(&ghost, "{\"requests\":[]}");
        let tomb = sb.data().join("rewritten.txt");
        let stamp = chatq_core::time::stamp_in(chrono::Utc::now(), Zone::Local);
        sb.put(&tomb, &format!("{stamp}\t{}\r\n", ghost.display()));
        // a sync that does not ask for Copilot neither reads nor takes it
        let claude = Ask {
            names: vec![Provider::Claude],
            force: false,
        };
        let (done, rows) = sync_rows(&sb.data(), &sb.homes(), Flavour::Desktop, &claude);
        assert_eq!((done.took, rows.len()), (0, 0));
        assert!(ghost.exists());
        let ask = Ask {
            names: vec![Provider::Copilot],
            force: false,
        };
        let (done, rows) = sync_rows(&sb.data(), &sb.homes(), Flavour::Desktop, &ask);
        assert_eq!(done.took, 1);
        assert!(!ghost.exists() && chat.exists());
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].provider.as_str(), rows[0].title.as_str()),
            ("copilot", "hi copilot")
        );
        // read back, an empty cwd is text where the scan had none
        let saved = rows_of(&sb);
        assert_eq!(saved.len(), 1);
        assert_eq!(
            (&saved[0].path, &saved[0].when),
            (&rows[0].path, &rows[0].when)
        );
    }

    fn gemini_row() -> IndexRow {
        IndexRow {
            provider: "gemini".into(),
            path: r"C:\g\a.jsonl".into(),
            title: "Gemini one".into(),
            no_cwd: true,
            ..IndexRow::default()
        }
    }

    fn titles(sb: &Sandbox) -> Vec<String> {
        rows_of(sb).into_iter().map(|r| r.title).collect()
    }

    #[test]
    fn lock_a_row_removed_during_the_scan_stays_removed() {
        let sb = Sandbox::new("lock-removed");
        let a = claude_chat(&sb, ID, "to be deleted");
        sync_it(&sb);
        // a second chat makes a save due
        claude_chat(&sb, ID2, "the new one");
        let out = sync_between(&sb, || {
            std::fs::remove_file(&a).expect("rm");
            drop_index_row(&sb.data().join(INDEX), &a);
        });
        assert!(out.wrote);
        assert_eq!(titles(&sb), ["the new one"]);
    }

    #[test]
    fn lock_a_chat_deleted_before_its_first_save_gets_no_row() {
        let sb = Sandbox::new("lock-fresh-gone");
        claude_chat(&sb, ID, "stays");
        let b = claude_chat(&sb, ID2, "gone before the save");
        // in no index yet, so its deleter writes nothing
        let out = sync_between(&sb, || std::fs::remove_file(&b).expect("rm"));
        assert!(out.wrote);
        assert_eq!(titles(&sb), ["stays"]);
    }

    #[test]
    fn lock_another_providers_row_added_during_the_scan_is_kept() {
        let sb = Sandbox::new("lock-added");
        claude_chat(&sb, ID, "mine");
        let out = sync_between(&sb, || {
            sb.put(&sb.data().join(INDEX), &csv::to_csv(&[gemini_row()]));
        });
        assert!(out.wrote);
        assert_eq!(titles(&sb), ["Gemini one", "mine"]);
    }

    #[test]
    fn lock_a_read_again_that_fails_keeps_the_other_providers_rows() {
        let sb = Sandbox::new("lock-unread");
        sb.put(&sb.data().join(INDEX), &csv::to_csv(&[gemini_row()]));
        claude_chat(&sb, ID, "mine");
        // a Size that is no number: the whole index reads as nothing
        let out = sync_between(&sb, || {
            sb.put(
                &sb.data().join(INDEX),
                "\"Provider\",\"Path\",\"Size\",\"Mtime\"\r\n\"gemini\",\"x\",\"x\",\"1\"\r\n",
            );
        });
        assert!(out.wrote);
        assert_eq!(titles(&sb), ["Gemini one", "mine"]);
    }

    #[test]
    fn lock_one_held_elsewhere_delays_the_save_and_does_not_stop_it() {
        let sb = Sandbox::new("lock-held");
        claude_chat(&sb, ID, "mine");
        std::fs::create_dir_all(sb.data()).expect("data");
        let lock = sb.data().join("index.lock");
        let held = fsx::try_lock(&lock).expect("the lock");
        let t = std::time::Instant::now();
        assert!(sync_it(&sb).wrote);
        assert!(t.elapsed() >= std::time::Duration::from_secs(3));
        assert_eq!(titles(&sb), ["mine"]);
        drop(held);
        // and the next sync leaves it free
        claude_chat(&sb, ID2, "second");
        assert!(sync_it(&sb).wrote);
        assert!(fsx::try_lock(&lock).is_ok());
    }

    #[test]
    fn lock_the_index_is_read_again_only_once_the_lock_is_had() {
        let sb = Sandbox::new("lock-reread");
        claude_chat(&sb, ID, "mine");
        std::fs::create_dir_all(sb.data()).expect("data");
        let held = fsx::try_lock(&sb.data().join("index.lock")).expect("the lock");
        let index = sb.data().join(INDEX);
        let (scanned, heard) = std::sync::mpsc::channel();
        let other = std::thread::spawn(move || {
            heard.recv().expect("the scan");
            // time enough for a read made ahead of the lock to have been made
            std::thread::sleep(std::time::Duration::from_millis(500));
            std::fs::write(index, csv::to_csv(&[gemini_row()])).expect("its save");
            drop(held);
        });
        let out = sync_between(&sb, || scanned.send(()).expect("the writer"));
        other.join().expect("the writer");
        assert!(out.wrote);
        assert_eq!(titles(&sb), ["Gemini one", "mine"]);
    }

    #[test]
    fn a_save_that_fails_is_told_and_the_index_stays() {
        let sb = Sandbox::new("sync-fail");
        claude_chat(&sb, ID, "x");
        // a folder where the index file should be
        std::fs::create_dir_all(sb.data().join(INDEX)).expect("dir");
        let out = sync_it(&sb);
        assert_eq!((out.fresh, out.wrote), (1, false));
        assert!(out.save_error.is_some());
    }
}
