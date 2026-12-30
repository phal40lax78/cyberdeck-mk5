//! chatq: a prompt queued for a chat, new or there already
//! ([chatq](src/thin.ps1); what each line says and in which order is
//! PowerShell's). Everything is decided and checked before the first write,
//! and the prompt's text is in no log and no error. The switches that set a
//! setting are [crate::cmd::chatqset].

use crate::cmd::queue::Ctx;
use crate::cmd::resolve::{self, Pick};
use crate::cmd::{chatqset, prompts, qlist, qrun, rows};
use crate::out::{self, Colour};
use crate::req::Request;
use crate::target::find_job;
use chatq_core::attachsync::{self, Attach};
use chatq_core::jobstore::{self, Info, Kind, NewChatErr, NewJob, NewRow, Slot};
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::repeat::Every;
use chatq_core::time::stamp_utc;
use chatq_core::{
    attach, autoscan, board, clifind, codexinfo, config, fsx, jobedit, jobs, log, permitrun,
    reserve, spare, transcript, worktree,
};
use regex::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

/// `$script:ChatqAttachWarnCount` and `$script:ChatqAttachWarnBytes`
const WARN_COUNT: usize = 10;
const WARN_BYTES: u64 = 20 * 1024 * 1024;

const DOT: char = '\u{b7}';

const NOT_WATCHING: &str =
    "  the watcher did not start - chatqrun to try again, chatqrun -Foreground to see why";

/// `^#?\d{1,4}$`: a queued job's number
pub fn is_number(t: &str) -> bool {
    let n = t.strip_prefix('#').unwrap_or(t);
    (1..=4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())
}

/// A refusal or a failure, said, and the exit code it ends with.
pub fn no(text: &str) -> i32 {
    out::error(text);
    1
}

fn dim(text: &str) {
    out::say(text, Colour::DarkGray);
}

fn warn(text: &str) {
    out::say(text, Colour::Yellow);
}

pub fn run(r: &Request) -> i32 {
    let c = Ctx::new(r);
    if r.args.contains_key("Reserve") {
        return chatqset::reserve(&c, r);
    }
    if r.args.contains_key("Checkpoint") {
        return chatqset::checkpoint(&c, r);
    }
    if r.args.contains_key("LiveIn") {
        return chatqset::live_in(&c, r);
    }
    if r.args.contains_key("AutoContinue") {
        return chatqset::auto_continue(&c, r);
    }
    match queue(&c, r) {
        Ok(code) | Err(code) => code,
    }
}

/// What the switches of a job being queued came to.
struct Asked {
    prompt: Option<String>,
    use_name: Option<String>,
    every: Option<Every>,
    spare: Option<i64>,
    typed: String,
}

fn queue(c: &Ctx, r: &Request) -> Result<i32, i32> {
    let model = r.text("Model");
    if let Some(why) = jobedit::model_refusal(model) {
        return Err(no(&format!("  {why} - nothing queued")));
    }
    let mut prompt = r
        .args
        .contains_key("Prompt")
        .then(|| r.text("Prompt").to_string());
    // -Use: the saved text is -Prompt, for everything below
    let mut use_name = None;
    if r.args.contains_key("Use") {
        if prompt.is_some() {
            return Err(no(
                "  -Use is the prompt - not with -Prompt; nothing queued",
            ));
        }
        let name = r.text("Use");
        static NAME: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^[A-Za-z0-9._-]{1,40}$").expect("the name pattern is valid")
        });
        let saved = NAME
            .is_match(name)
            .then(|| prompts::read(&Path::new(&c.p.data).join("prompts.json"), c.fl))
            .and_then(|all| all.into_iter().find(|s| rows::same(&s.name, name)));
        let Some(saved) = saved else {
            return Err(no(&format!(
                "  no saved prompt '{name}' - chatprompts lists them; nothing queued"
            )));
        };
        prompt = Some(saved.text);
        use_name = Some(saved.name);
    }
    let new = r.args.contains_key("New");
    let mut every = None;
    if r.args.contains_key("Every") {
        if new || r.flag("Continue") || !r.list("Attach").is_empty() || r.flag("Paste") {
            return Err(no(
                "  -Every repeats a prompt for an existing chat - not with -New, -Continue, -Attach or -Paste; nothing queued",
            ));
        }
        every = Some(
            Every::parse(r.text("Every"))
                .map_err(|why| no(&format!("  {why} - nothing queued")))?,
        );
    }
    // the shell read the minutes from the line as it was typed
    let mut spare_minutes = None;
    if r.flag("WhenSpare") {
        if !r.text("SpareError").is_empty() {
            return Err(no(&format!("  {} - nothing queued", r.text("SpareError"))));
        }
        if !r.text("SpareNote").is_empty() {
            dim(&format!("     {}", r.text("SpareNote")));
        }
        spare_minutes = r.args.get("SpareMinutes").and_then(Value::as_i64);
        spare_minutes = spare_minutes.filter(|n| *n > 0);
    }
    let asked = Asked {
        prompt,
        use_name,
        every,
        spare: spare_minutes,
        typed: r.list("Target").join(" ").trim().to_string(),
    };
    if new {
        return new_chat(c, r, asked);
    }
    if r.flag("Worktree") {
        return Err(no(
            "  -Worktree is for a new chat - chatq -New <folder> -Worktree. An existing chat is filed under the folder it runs in, so it cannot move to a worktree and stay the same chat; nothing queued",
        ));
    }
    if asked.typed.is_empty() {
        return Ok(qlist::run(r));
    }
    // chatq 3 - open queued prompt 3
    if is_number(&asked.typed) && asked.prompt.is_none() && !r.flag("Continue") {
        let jobs = c.jobs();
        if let Some(job) = find_job(&jobs, &asked.typed) {
            return open_job(c, r, job, &asked);
        }
    }
    existing(c, r, asked)
}

/// `chatq N`: the queued prompt opened, or files added to it.
fn open_job(c: &Ctx, r: &Request, job: &Value, asked: &Asked) -> Result<i32, i32> {
    let field = |name: &str| to_ps_string(get(Some(job), name));
    let (seq, state, kind, title) = (field("seq"), field("state"), field("kind"), field("title"));
    if asked.spare.is_some() {
        return Err(no(&format!(
            "  -WhenSpare is for a job being queued - chatq {seq} only opens one; nothing changed"
        )));
    }
    if asked.every.is_some() {
        return Err(no(&format!(
            "  -Every is for a job being queued - chatq {seq} only opens one; nothing changed"
        )));
    }
    let id = field("id");
    let dir = c.p.queue_dir().join(&id);
    let summary = |files: &[attach::Attachment]| attach::summary(files, c.culture(), ".", c.fl);
    if !r.list("Attach").is_empty() || r.flag("Paste") {
        // only while it waits, and only files: text belongs in the prompt
        if state != "queued" {
            return Err(no(&format!(
                "  #{seq} is {state} - files added now would go nowhere"
            )));
        }
        if kind == "continue" {
            return Err(no(&format!(
                "  #{seq} sends \"continue\" and nothing else - files would go nowhere"
            )));
        }
        let got = read_sources(&r.cwd, &r.list("Attach"), r.flag("Paste"));
        got.say_skipped();
        if let Some(why) = &got.error {
            return Err(no(&format!("  {why} - nothing added")));
        }
        if got.text.is_some() {
            return Err(no(&format!(
                "  the clipboard holds text, not files - chatq {seq} opens the prompt to paste it in"
            )));
        }
        let taken = attachsync::save_sources(&dir, &got.attach()).map_err(|stop| {
            let why = match stop {
                attachsync::Stop::Said(m) => m,
                attachsync::Stop::Step(why) => why.to_string(),
            };
            no(&format!(
                "  a file could not be copied - nothing added: {why}"
            ))
        })?;
        let n = taken.len();
        let s = if n == 1 { "" } else { "s" };
        let _ = log::add_log_line_in(
            &c.p.log_dir(),
            "jobs.log",
            &format!("#{seq} +{n} file{s} {DOT} {title}"),
            c.now,
            c.zone,
        );
        out::say(
            &format!(
                "  #{seq} '{title}' now has {}",
                summary(&attach::list_for(&c.p, &id))
            ),
            Colour::Green,
        );
        c.write_board();
        return Ok(0);
    }
    let prompt = c.p.queue_dir().join(field("promptFile"));
    dim(&format!(
        "  #{seq} '{title}' {DOT} {state} {DOT} {}",
        prompt.display()
    ));
    if state != "queued" {
        dim("  already sent - editing it changes nothing now");
    } else if kind == "continue" {
        dim("  a -Continue job always sends \"continue\" - the file is only for show");
    }
    let files = attach::list_for(&c.p, &id);
    if !files.is_empty() {
        dim(&format!("  {} {DOT} {}", summary(&files), dir.display()));
    }
    if prompt.is_file()
        && let Err(why) = qlist::open_editor(&prompt)
    {
        return Err(no(&format!("  the editor did not start: {why}")));
    }
    Ok(0)
}

/// What -Attach and -Paste read, checked, with nothing copied yet.
#[derive(Default)]
struct Sources {
    files: Vec<String>,
    image: Option<Vec<u8>>,
    text: Option<String>,
    /// folders the clipboard held
    skipped: Vec<String>,
    /// why nothing is to be queued
    error: Option<String>,
}

impl Sources {
    fn say_skipped(&self) {
        for s in &self.skipped {
            dim(&format!("     skipped {s} - only files go, not folders"));
        }
    }

    fn attach(&self) -> Attach<'_> {
        Attach {
            files: &self.files,
            image: self.image.as_deref().unwrap_or_default(),
            moved: false,
            step: false,
        }
    }

    /// The same file twice is sent once.
    fn take(&mut self, file: String) {
        let low = file.to_lowercase();
        if !self.files.iter().any(|f| f.to_lowercase() == low) {
            self.files.push(file);
        }
    }
}

/// The attached files checked now - one found missing at 3 a.m. could only
/// fail the job - and the clipboard read now, since by then it holds whatever
/// was copied last.
fn read_sources(cwd: &str, named: &[&str], paste: bool) -> Sources {
    let mut got = Sources::default();
    for name in named.iter().filter(|a| !a.is_empty()) {
        let joined = Path::new(cwd).join(name);
        let full = std::path::absolute(&joined).unwrap_or(joined);
        let hits = if full.is_file() {
            vec![full]
        } else {
            matching(&full)
        };
        if hits.is_empty() {
            got.error = Some(format!("no such file: {name}"));
            return got;
        }
        for h in hits {
            got.take(h.to_string_lossy().into_owned());
        }
    }
    if paste {
        let Some(clip) = crate::clip::read() else {
            got.error = Some(
                "the clipboard cannot be read here - give the file with -Attach instead".into(),
            );
            return got;
        };
        let held = !clip.files.is_empty();
        for f in clip.files {
            if Path::new(&f).is_file() {
                got.take(f);
            } else {
                got.skipped.push(f);
            }
        }
        got.image = clip.image.filter(|i| !i.is_empty());
        // text only when nothing else came: a copied image often brings its
        // caption or HTML along, and that is not what was meant
        if got.image.is_none() && !held {
            got.text = clip.text.filter(|t| !t.trim().is_empty());
        }
        if got.image.is_none() && got.files.is_empty() && got.text.is_none() {
            got.error = Some(
                "nothing on the clipboard to paste - copy a screenshot, some files or text first"
                    .into(),
            );
            return got;
        }
    }
    for f in &got.files {
        if let Some(why) = unreadable(Path::new(f)) {
            got.error = Some(format!("{f} could not be copied: {why}"));
            break;
        }
    }
    got
}

/// Why a file cannot be taken, found before anything is written.
fn unreadable(file: &Path) -> Option<String> {
    let meta = match std::fs::metadata(file) {
        Ok(m) => m,
        Err(e) => return Some(e.to_string()),
    };
    #[cfg(windows)]
    let hidden = {
        use std::os::windows::fs::MetadataExt as _;
        meta.file_attributes() & 2 != 0
    };
    // hidden by name off Windows
    #[cfg(not(windows))]
    let hidden = {
        let _ = &meta;
        file.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'))
    };
    if hidden {
        return Some("it is a hidden file".into());
    }
    std::fs::File::open(file)
        .err()
        .map(|e| e.kind().to_string())
}

/// The files a wildcard names, by name; none for a name with no wildcard.
fn matching(full: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(name)) = (full.parent(), full.file_name()) else {
        return Vec::new();
    };
    let name = name.to_string_lossy();
    if !name.contains(['*', '?', '[']) {
        return Vec::new();
    }
    let Some(pattern) = wildcard(&name) else {
        return Vec::new();
    };
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut hits: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| pattern.is_match(&n.to_string_lossy()))
                && p.is_file()
                && unreadable(p).is_none()
        })
        .collect();
    hits.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    hits
}

/// A PowerShell wildcard (`*`, `?`, `[a-z]`) as a regex, case-blind.
fn wildcard(pattern: &str) -> Option<Regex> {
    let mut re = String::from("(?is)^");
    let mut set = false;
    for c in pattern.chars() {
        match c {
            '*' if !set => re.push_str(".*"),
            '?' if !set => re.push('.'),
            '[' if !set => {
                set = true;
                re.push('[');
            }
            ']' if set => {
                set = false;
                re.push(']');
            }
            '-' if set => re.push('-'),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).ok()
}

/// The prompt's sources, and the clipboard's text made the prompt or put under
/// the one given. The third is the word about that.
fn prompt_sources(
    r: &Request,
    prompt: Option<String>,
) -> Result<(Sources, Option<String>, Option<&'static str>), i32> {
    let got = if !r.list("Attach").is_empty() || r.flag("Paste") {
        read_sources(&r.cwd, &r.list("Attach"), r.flag("Paste"))
    } else {
        Sources::default()
    };
    got.say_skipped();
    if let Some(why) = &got.error {
        return Err(no(&format!("  {why} - nothing queued")));
    }
    Ok(match (&got.text, prompt) {
        (Some(text), Some(p)) => {
            let both = format!("{}\n\n{text}", p.trim_end());
            (
                got,
                Some(both),
                Some("the clipboard's text goes under the prompt"),
            )
        }
        (Some(text), None) => {
            let text = text.clone();
            (got, Some(text), Some("the clipboard's text is the prompt"))
        }
        (None, prompt) => (got, prompt, None),
    })
}

/// The pending files said.
fn pending_files(c: &Ctx, got: &Sources) {
    let now = SystemTime::now();
    let item = |name: String, length: u64| attach::Attachment {
        name,
        length,
        created: now,
    };
    let mut all: Vec<attach::Attachment> = got
        .files
        .iter()
        .map(|f| item(rows::leaf(f), std::fs::metadata(f).map_or(0, |m| m.len())))
        .collect();
    if let Some(i) = &got.image {
        all.push(item("clip.png".into(), i.len() as u64));
    }
    if all.is_empty() {
        return;
    }
    dim(&format!(
        "     with {}",
        attach::summary(&all, c.culture(), ".", c.fl)
    ));
    if all.len() > WARN_COUNT || all.iter().map(|a| a.length).sum::<u64>() > WARN_BYTES {
        warn("     that is a lot for one run - every file costs context, and usage");
    }
}

/// The pick, printed.
pub fn print_pick(rc: &rows::Ctx, p: &Pick, lead: &str) {
    let r = &p.row;
    let age = |row: &chatq_core::live::index::IndexRow| {
        rc.when(row)
            .map_or_else(String::new, |w| format!(" ({})", rc.age(w)))
    };
    let why = if p.rule.ends_with("/newest") {
        format!("{} - newest of {}", p.tier, p.candidates)
    } else if p.rule.ends_with("/relevance") {
        format!(
            "{} - relevance {}, {} active within 5h",
            p.tier,
            p.score.unwrap_or(0.0),
            p.cluster
        )
    } else {
        match p.rule.as_str() {
            "exact" => "exact title".into(),
            "contains" => "title contains it".into(),
            "words" => "title has every word".into(),
            other => other.to_string(),
        }
    };
    out::part(&format!("{lead} "), Colour::Plain);
    out::part(&format!("'{}'", r.title), Colour::Cyan);
    dim(&format!("{}  {} {DOT} {why}", age(r), r.provider));
    if p.tier == "nomatch" {
        let from = if p.no_project {
            "recent chats in every project"
        } else {
            "this project's recent chats"
        };
        warn(&format!(
            "     no title matched - this is a guess from {from}"
        ));
    }
    if let Some(run) = &p.runner {
        let score = p.runner_score.map_or_else(String::new, |s| format!(" {s}"));
        dim(&format!(
            "     runner-up '{}'{}{score}",
            run.title,
            age(run)
        ));
    }
    let at = r
        .cwd
        .as_deref()
        .filter(|c| !c.is_empty())
        .unwrap_or(&r.group);
    if p.wide {
        dim(&format!("     not in this project: {at}"));
    } else if p.no_project {
        dim(&format!("     project: {at}"));
    }
}

/// The hint for a sentence that matched no title: it was likely meant as a
/// prompt.
fn prompt_hint(typed: &str, pick: &Pick) {
    static PATHISH: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[\\/]|https?:").expect("the path pattern is valid"));
    if pick.tier != "nomatch" || (typed.split_whitespace().count() < 6 && !PATHISH.is_match(typed))
    {
        return;
    }
    warn("     every word of that is the title - a prompt is never read from it");
    dim("     did you mean:  chatq '<title>' -Prompt '<the rest>'");
}

/// The chats of the providers asked, synced, and the one meant.
pub fn pick_chat(rc: &rows::Ctx, r: &Request, target: &str, prompt: &str) -> Result<Pick, String> {
    let rows = rows::sync_said(rc, &r.list("Provider"), false).rows;
    resolve::pick(rc, rows, target, prompt, r.flag("AllProjects"))
}

fn new_row(rc: &rows::Ctx, row: &chatq_core::live::index::IndexRow) -> NewRow {
    NewRow {
        provider: row.provider.clone(),
        id: row.id.clone(),
        title: row.title.clone(),
        titled: row.titled.clone(),
        group: row.group.clone(),
        path: row.path.clone(),
        when: rc.when(row),
    }
}

/// The job's facts of a chat picked.
fn job_info(
    c: &Ctx,
    rc: &rows::Ctx,
    row: &chatq_core::live::index::IndexRow,
) -> Result<Info, String> {
    let nr = new_row(rc, row);
    let env = autoscan::Env {
        fl: c.fl,
        zone: c.zone,
        claude_home: rc.homes.claude.clone(),
    };
    match codexinfo::chat_info(&c.p, &nr, &env) {
        Some(info) => info,
        None if rows::same(&row.provider, "codex") => Err(
            "chatq cannot make sure of this Codex chat's folder and sandbox as codex recorded them"
                .into(),
        ),
        None => codexinfo::row_folder_info(&nr, row.cwd.as_deref().unwrap_or(""), c.fl),
    }
}

/// Whether a request of a Claude run goes to the phone, as the job being
/// described would have it.
fn ask_word(c: &Ctx, rc: &rows::Ctx, mode: &str) -> String {
    let cfg = config::read_config(&c.p.config(), c.fl);
    if !permitrun::config(&cfg, c.fl).on {
        return "is denied unattended".into();
    }
    let job = json!({"provider": "claude", "mode": mode});
    let find = || {
        // a test never runs a claude of the machine's
        if crate::req::test_root().is_some()
            && std::env::var_os("CHATQ_CLAUDE").is_none_or(|v| v.is_empty())
        {
            return Ok(chatq_core::runlaunch::ExeFound {
                exe: None,
                version: None,
            });
        }
        let env =
            clifind::Env::process(&chatq_overlay_collect::paths::user_home(), &rc.homes.claude);
        let exe = clifind::exe_pick("claude", &env).map(|p| p.path);
        let version = exe.as_deref().and_then(|e| {
            chatq_overlay_collect::usage_fetch::proc::cli_version(Path::new(e), false)
        });
        Ok(chatq_core::runlaunch::ExeFound { exe, version })
    };
    match permitrun::ready(&cfg, &job, c.now, c.fl, find) {
        Ok(r) if r.ok => "goes to your phone (permissions from the phone on)".into(),
        Ok(r) => format!(
            "is denied unattended (permissions from the phone: {})",
            r.why.unwrap_or_default()
        ),
        Err(why) => format!("is denied unattended (permissions from the phone: {why})"),
    }
}

/// The job's facts printed. `given`: -Mode, or a Codex chat's
/// -Sandbox. `path`: the chat's transcript, for -Continue.
#[allow(clippy::too_many_arguments)]
fn print_info(
    c: &Ctx,
    rc: &rows::Ctx,
    info: &Info,
    given: &str,
    provider: &str,
    new: bool,
    continues: bool,
    path: &str,
) {
    let own = info.mode.as_deref().unwrap_or("");
    let m = if given.is_empty() { own } else { given };
    let src = if !given.is_empty() {
        "given"
    } else if new {
        "as a new chat starts"
    } else if provider == "antigravity" {
        "agy's own"
    } else if provider == "copilotcli" {
        "copilot's own"
    } else {
        "as the chat last ran"
    };
    dim(&format!("     {m} ({src}) {DOT} {}", info.cwd));
    let model = info.model.as_deref().filter(|m| !m.is_empty());
    let as_last = || {
        if let Some(model) = model {
            dim(&format!("     {model} (as the chat last ran)"));
        }
    };
    let low = m.to_ascii_lowercase();
    match provider {
        "claude" => match low.as_str() {
            "plan" => warn("     plan mode: it will stop at a plan - -Mode auto lets it act"),
            "bypasspermissions" => {
                warn("     bypassPermissions: it runs everything without asking");
            }
            "default" | "manual" => dim(&format!(
                "     anything that would ask {} - -Mode auto or acceptEdits lets it edit",
                ask_word(c, rc, m)
            )),
            _ => {}
        },
        "antigravity" => {
            match low.as_str() {
                "plan" => {
                    warn("     plan mode: it will stop at a plan - -Mode default lets it act")
                }
                "acceptedits" => warn("     acceptEdits: it edits files without asking"),
                _ => dim(
                    "     no --mode: your agy preset decides what it does unasked - -Mode plan holds it to a plan",
                ),
            }
            as_last();
        }
        "copilotcli" => {
            match low.as_str() {
                "plan" => {
                    warn("     plan mode: it will stop at a plan - -Mode default lets it act")
                }
                "bypasspermissions" => {
                    warn("     bypassPermissions: every tool runs without asking");
                }
                _ => dim(
                    "     a tool that would ask is denied unattended - -Mode bypassPermissions allows every tool",
                ),
            }
            as_last();
        }
        "codex" => {
            let mut on: Vec<String> = model.map(str::to_string).into_iter().collect();
            if let Some(e) = info.effort.as_deref().filter(|e| !e.is_empty()) {
                on.push(format!("at effort {e}"));
            }
            if !on.is_empty() {
                dim(&format!("     {} (as the chat last ran)", on.join(" ")));
            }
            if let Some(word) = info.sandbox_unknown.as_deref().filter(|w| !w.is_empty())
                && given.is_empty()
            {
                warn(&format!(
                    "     its sandbox reads '{word}', which codex does not take - it runs in workspace-write; -Sandbox picks another"
                ));
            }
            match low.as_str() {
                "read-only" => dim(
                    "     read-only: it can read, not edit - -Sandbox workspace-write lets it edit",
                ),
                "danger-full-access" => warn(
                    "     danger-full-access: it runs everything with no sandbox, and nobody is there to stop it",
                ),
                _ => {}
            }
            let chat = info.sandbox.as_deref().unwrap_or("");
            if codexinfo::sandbox_sticks(chat, given) {
                warn(&format!(
                    "     a sandbox picked sticks: the chat keeps {given} after this run, not its {chat}, so later jobs for it run in {given} too unless given -Sandbox"
                ));
            }
        }
        _ => {}
    }
    if continues {
        let cut = provider == "claude"
            && matches!(
                transcript::last_turn(Path::new(path), c.fl, c.zone),
                Ok(Some(t)) if t.limit || t.overloaded
            );
        if !cut {
            warn(
                "     this chat was not cut off by the limit or a 529 - \"continue\" is sent anyway",
            );
        }
    }
    if provider == "claude" && std::env::var_os("ANTHROPIC_API_KEY").is_some_and(|v| !v.is_empty())
    {
        dim(
            "     ANTHROPIC_API_KEY is set here - chatq leaves it out, so runs use your subscription",
        );
    }
}

/// -At and -In, else a repeating job's next time.
fn not_before(c: &Ctx, r: &Request, every: Option<&Every>) -> Result<Option<String>, i32> {
    let now = c.zone.wall(c.now);
    let given = chatq_core::when::convert_from_when(r.text("At"), r.text("In"), now).map_err(
        |e| match e {
            chatq_core::when::WhenError::Use(why) => no(&format!("  {why}")),
            chatq_core::when::WhenError::Net => {
                no("  -At or -In gives a time that cannot be read - nothing queued")
            }
        },
    )?;
    Ok(given
        .or_else(|| every.map(|e| e.next(now)))
        .map(|n| stamp_utc(c.zone.instant_of(&n))))
}

/// The job's `home`: the chat's config dir as the shell's environment has it.
fn home_of(provider: &str) -> Option<String> {
    let var = match provider {
        "codex" => "CODEX_HOME",
        "copilotcli" => "COPILOT_HOME",
        "antigravity" => return None,
        _ => "CLAUDE_CONFIG_DIR",
    };
    std::env::var(var).ok().filter(|v| !v.is_empty())
}

/// A job to be made: what both ways of getting its prompt share.
struct Making<'a> {
    row: NewRow,
    info: Info,
    kind: Kind,
    rule: String,
    set: Vec<(String, Value)>,
    mode: &'a str,
    model: &'a str,
}

impl Making<'_> {
    fn job<'a>(&'a self, prompt: &'a str, home: Option<&'a str>) -> NewJob<'a> {
        NewJob {
            row: &self.row,
            info: &self.info,
            kind: self.kind,
            prompt,
            rule: &self.rule,
            no_links: false,
            set: self.set.clone(),
            log_note: None,
            home,
            mode: Some(self.mode).filter(|m| !m.is_empty()),
            model: Some(self.model.trim()).filter(|m| !m.is_empty()),
        }
    }
}

/// The record's fields the shell's request used to carry, in its order.
fn fields(
    r: &Request,
    c: &Ctx,
    chat_when: Option<&str>,
    typed: Option<&str>,
    pick: Option<&Pick>,
    not_before: Option<&str>,
) -> Vec<(String, Value)> {
    let mut set: Vec<(String, Value)> = Vec::new();
    let mut put = |k: &str, v: Value| set.push((k.to_string(), v));
    if let Some(w) = chat_when {
        put("chatWhen", Some(w).filter(|w| !w.is_empty()).into());
    }
    put("typed", typed.into());
    put("score", pick.and_then(|p| p.score).into());
    put(
        "runnerUp",
        pick.and_then(|p| p.runner.as_ref())
            .map(|r| r.title.as_str())
            .into(),
    );
    put("first", r.flag("First").then(|| stamp_utc(c.now)).into());
    put("notBefore", not_before.into());
    set
}

/// The job written whole, in one call.
fn create(c: &Ctx, making: &Making, prompt: &str, got: &Sources) -> Result<jobstore::Created, i32> {
    let home = home_of(&making.row.provider);
    let job = making.job(prompt, home.as_deref());
    let made = jobstore::create_job_with(&c.p, &job, &got.attach(), c.fl, c.zone, c.now).map_err(
        |stop| {
            let why = match stop {
                attachsync::Stop::Said(m) => m,
                attachsync::Stop::Step(why) => why.to_string(),
            };
            no(&format!("  {why}"))
        },
    )?;
    if making.kind == Kind::Prompt {
        let dir = c.p.queue_dir().join(&made.id);
        links_left(attachsync::leave_to_step(
            &c.p,
            &dir,
            prompt,
            &got.attach(),
            false,
        ));
    }
    Ok(made)
}

/// The prompt's links go as they are typed where `why` tells of a path that
/// is not surely the one PowerShell read: said, since the files they name do
/// not go with the prompt.
fn links_left(why: Option<&str>) {
    if let Some(why) = why {
        warn(&format!(
            "     {why}: the prompt's links go as written, and no file they name goes with it"
        ));
    }
}

/// The prompt typed in the editor tab: the slot and its files first, so a
/// copy that fails stops the job before a word of it is typed.
fn take_slot(c: &Ctx, making: &Making, name: &str, got: &Sources) -> Result<Slot, i32> {
    let slot = jobstore::take_slot(&c.p, &making.row, name, c.fl, c.zone, c.now)
        .map_err(|e| no(&format!("  {e} - nothing queued")))?;
    let att = got.attach();
    if att.any()
        && let Err(stop) = attachsync::save_sources(&c.p.queue_dir().join(&slot.id), &att)
    {
        let _ = std::fs::remove_file(&slot.path);
        let why = match stop {
            attachsync::Stop::Said(m) => m,
            attachsync::Stop::Step(why) => why.to_string(),
        };
        return Err(no(&format!(
            "  a file could not be copied - nothing queued: {why}"
        )));
    }
    dim("     write the prompt in the editor tab, then save and close it (empty = cancel)");
    dim("     Ctrl+V there pastes a screenshot into it, and it goes with the prompt");
    Ok(slot)
}

/// The text of the slot's file once its tab is closed, header left out. Left
/// empty, the slot goes and nothing is queued. A file that cannot be read as
/// text stays, named: never a `?` in a prompt.
fn read_slot(c: &Ctx, rc: &rows::Ctx, slot: &Slot) -> Result<String, i32> {
    let edited = prompts::edit(&slot.path, rc);
    if let Err(why) = &edited {
        out::error(&format!("  the editor did not start: {why}"));
    }
    let kept = || {
        format!(
            "nothing queued; the text is in {}",
            slot.path.to_string_lossy()
        )
    };
    let bytes = std::fs::read(&slot.path).map_err(|e| {
        no(&format!(
            "  the prompt file cannot be read ({}) - {}",
            e.kind(),
            kept()
        ))
    })?;
    let Some(all) = decode(&bytes) else {
        return Err(no(&format!(
            "  the prompt file is not text chatq can read (save it as UTF-8) - {}",
            kept()
        )));
    };
    let text = board::remove_prompt_header(&all);
    if text.is_empty() {
        let _ = std::fs::remove_file(&slot.path);
        let _ = std::fs::remove_dir_all(c.p.queue_dir().join(&slot.id));
        dim("  cancelled - nothing queued");
        return Err(1);
    }
    if edited.is_err() {
        return Err(no(&format!("  {}", kept())));
    }
    // the watcher reads the file again as UTF-8
    if std::str::from_utf8(&bytes).is_err() {
        fsx::save_text(&slot.path, &all).map_err(|e| {
            no(&format!(
                "  the prompt file could not be written as UTF-8 ({}) - {}",
                e.kind(),
                kept()
            ))
        })?;
    }
    Ok(text)
}

/// A prompt file's text: by its mark (UTF-8, UTF-16, UTF-32), else UTF-8,
/// else on Windows the system's code page, each read strictly. None where it
/// is none of those, or holds a NUL.
fn decode(bytes: &[u8]) -> Option<String> {
    let utf16 = |rest: &[u8], big: bool| {
        if !rest.len().is_multiple_of(2) {
            return None;
        }
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if big {
                    u16::from_be_bytes(pair)
                } else {
                    u16::from_le_bytes(pair)
                }
            })
            .collect();
        String::from_utf16(&units).ok()
    };
    let utf32 = |rest: &[u8], big: bool| {
        if !rest.len().is_multiple_of(4) {
            return None;
        }
        rest.as_chunks::<4>()
            .0
            .iter()
            .map(|&word| {
                char::from_u32(if big {
                    u32::from_be_bytes(word)
                } else {
                    u32::from_le_bytes(word)
                })
            })
            .collect::<Option<String>>()
    };
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xFF, 0xFE, 0, 0, rest @ ..] => utf32(rest, false),
        [0, 0, 0xFE, 0xFF, rest @ ..] => utf32(rest, true),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, false),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, true),
        _ => String::from_utf8(bytes.to_vec())
            .ok()
            .or_else(|| code_page(bytes)),
    };
    text.filter(|t| !t.contains('\0'))
}

#[cfg(windows)]
fn code_page(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Globalization::{CP_ACP, MB_ERR_INVALID_CHARS, MultiByteToWideChar};
    let mut wide = vec![0u16; bytes.len()];
    // SAFETY: both slices live for the call, which writes no past the second
    let n = unsafe { MultiByteToWideChar(CP_ACP, MB_ERR_INVALID_CHARS, bytes, Some(&mut wide)) };
    let n = usize::try_from(n).ok().filter(|n| *n > 0)?;
    String::from_utf16(&wide[..n]).ok()
}

#[cfg(not(windows))]
fn code_page(_: &[u8]) -> Option<String> {
    None
}

/// The command's context as the tab closes: it may have been open for an
/// hour, and the job is made, and put first, now.
fn after_tab(r: &Request, making: &mut Making) -> Ctx {
    let c = Ctx::new(r);
    for (k, v) in &mut making.set {
        if k == "first" && !v.is_null() {
            *v = stamp_utc(c.now).into();
        }
    }
    c
}

/// The slot's prompt file renamed to the chat or title it is now for.
fn rename_slot(c: &Ctx, slot: &mut Slot, title: &str) -> Result<(), i32> {
    let queue = c.p.queue_dir();
    let file = jobstore::prompt_file_name(&queue, slot.seq, title);
    // its own name counts as taken: the same name again is kept
    if slot.file == format!("#{} {}.md", slot.seq, jobstore::safe_name(title)) {
        return Ok(());
    }
    let to = queue.join(&file);
    std::fs::rename(&slot.path, &to).map_err(|e| {
        no(&format!(
            "  the prompt file could not be renamed ({}) - nothing queued; the text is in {}",
            e.kind(),
            slot.path.to_string_lossy()
        ))
    })?;
    slot.file = file;
    slot.path = to;
    Ok(())
}

/// The slot's job written: its record and the links of its prompt.
fn register(c: &Ctx, making: &Making, prompt: &str, slot: Slot) -> Result<jobstore::Created, i32> {
    let home = home_of(&making.row.provider);
    let job = making.job(prompt, home.as_deref());
    let dir = c.p.queue_dir().join(&slot.id);
    let written = std::fs::read_to_string(&slot.path).unwrap_or_default();
    // a link Rust cannot be sure to read as PowerShell did stays a link
    let unsure = attachsync::leave_to_step(&c.p, &dir, &written, &Attach::default(), false);
    let sync = unsure.is_none();
    links_left(unsure);
    let file = slot.path.clone();
    jobstore::register_job(
        &c.p,
        &job,
        slot,
        &making.row.title,
        false,
        sync,
        c.zone,
        c.now,
    )
    .map_err(|e| {
        no(&format!(
            "  the job could not be written ({}) - nothing queued; the text is in {}",
            e.kind(),
            file.to_string_lossy()
        ))
    })
}

/// What a queued job says: its number, when it sends and why,
/// its files; then the watcher started and the board written.
fn queued(c: &Ctx, r: &Request, made: &jobstore::Created) {
    for x in made.missed.iter().filter(|x| !x.is_empty()) {
        warn(&format!("     could not take in {x} - it goes without it"));
    }
    let job = &made.job;
    let field = |name: &str| to_ps_string(get(Some(job), name));
    let (seq, id, provider) = (made.seq, &made.id, field("provider"));
    let all = c.jobs();
    let blocks = c.blocks();
    let waiting: Vec<Value> = all
        .iter()
        .filter(|j| jobs::state_in(j, &["queued"]))
        .cloned()
        .collect();
    let eta = board::eta(
        &all,
        &blocks,
        &reserve::holds(&c.p, &waiting, c.now, c.fl),
        &spare::holds(&c.p, &waiting, c.now, c.fl),
        c.slots(),
        c.now,
        c.fl,
        c.zone,
        c.culture(),
    )
    .into_iter()
    .find(|(k, _)| k == id)
    .map(|(_, v)| v)
    .unwrap_or_default();
    let lane = jobs::lane(job);
    let why = match blocks.iter().find(|(k, _)| *k == lane).map(|(_, b)| b) {
        Some(b) if to_ps_string(Some(&b.kind)) == "overloaded" => {
            if provider == "claude" {
                " (Claude is overloaded - watching status.claude.com)".to_string()
            } else {
                format!(
                    " ({} is overloaded - tried again after 1, 2, 5, 10, then every 15 min)",
                    c.culture().provider_name(&provider, c.fl)
                )
            }
        }
        Some(b) if b.until.is_some() => format!(
            " ({} limit resets {})",
            to_ps_string(Some(&b.kind)),
            board::clock_time(b.until.unwrap_or(c.now), c.now, c.zone)
        ),
        _ => " (not limited right now)".to_string(),
    };
    out::say(&format!("  queued #{seq}  sends {eta}{why}"), Colour::Green);
    let files = attach::list_for(&c.p, id);
    if !files.is_empty() {
        dim(&format!(
            "     {}",
            attach::summary(&files, c.culture(), ".", c.fl)
        ));
    }
    let every = field("every");
    if !every.is_empty() {
        let each = if every.starts_with(|ch: char| ch.is_ascii_digit()) {
            "every "
        } else {
            ""
        };
        dim(&format!(
            "     repeats {each}{every} - chatqrm {seq} or chatqrun -Stop ends the series"
        ));
    }
    if field("kind") == "new" {
        let sid = field("sessionId");
        let sid8: String = sid.chars().take(8).collect();
        match provider.as_str() {
            "antigravity" => dim(
                "     its first run makes the chat; agy --conversation <id> opens it once chatq has the id (chatqlog shows it; chatfind <words> -Provider antigravity finds the chat from its folder)",
            ),
            "copilotcli" => dim(&format!(
                "     its first run makes the chat; then chatq {sid8} writes to it, and copilot --resume={sid} opens it in a terminal"
            )),
            _ => dim(&format!(
                "     its first run makes the chat; then chatq {sid8} writes to it, and claude --resume {sid} opens it in a terminal"
            )),
        }
        if truthy(get(Some(job), "worktree")) {
            dim(
                "     it runs in a worktree of its own - chatqlist names the branch once it is made",
            );
        }
    }
    // the tests end the process here: the job is whole, and nobody was woken
    if crate::req::test_root().is_some() && std::env::var_os("CHATQ_CLI_TEST_STOP").is_some() {
        std::process::exit(99);
    }
    if !qrun::ensure_watcher(c, r.text("Ps")) {
        warn(NOT_WATCHING);
    }
    c.write_board();
}

/// A prompt for a chat there already.
fn existing(c: &Ctx, r: &Request, asked: Asked) -> Result<i32, i32> {
    let not_before = not_before(c, r, asked.every.as_ref())?;
    let continues = r.flag("Continue");
    if (!r.list("Attach").is_empty() || r.flag("Paste")) && continues {
        return Err(no(
            "  -Continue sends \"continue\" and nothing else - give the files with -Prompt instead",
        ));
    }
    let (got, prompt, note) = prompt_sources(r, asked.prompt.clone())?;
    let rc = rows::Ctx::of(r).ok_or(1)?;
    let t = asked.typed.as_str();
    let pick = pick_chat(&rc, r, t, prompt.as_deref().unwrap_or(""))
        .map_err(|why| no(&format!("  {why}")))?;
    print_pick(&rc, &pick, "  ->");
    let provider = pick.row.provider.to_ascii_lowercase();
    let codex = provider == "codex";
    let (mode, sandbox) = (r.text("Mode"), r.text("Sandbox"));
    if codex && !mode.is_empty() {
        return Err(no(
            "  a Codex chat runs in a sandbox, not a mode - -Sandbox read-only, workspace-write or danger-full-access; nothing queued",
        ));
    }
    if !codex && !sandbox.is_empty() {
        let a = match provider.as_str() {
            "antigravity" => "an Antigravity",
            "copilotcli" => "a Copilot CLI",
            _ => "a Claude",
        };
        return Err(no(&format!(
            "  -Sandbox is for a Codex chat - {a} chat takes -Mode; nothing queued"
        )));
    }
    let run_as = if codex { sandbox } else { mode };
    // Deferred: DEFERRED.md "Spare quota for an Antigravity job"
    if asked.spare.is_some() && provider != "claude" {
        return Err(no(&format!(
            "  -WhenSpare is for a Claude chat - {} has its own limit; nothing queued",
            c.culture().provider_name(&provider, c.fl)
        )));
    }
    if prompt.is_none() && !continues {
        prompt_hint(t, &pick);
    }
    let info = job_info(c, &rc, &pick.row).map_err(|why| no(&format!("     {why}")))?;
    print_info(
        c,
        &rc,
        &info,
        run_as,
        &provider,
        false,
        continues,
        &pick.row.path,
    );
    let model = r.text("Model");
    if !model.is_empty() {
        let own = info.model.as_deref().filter(|m| !m.is_empty());
        dim(&format!(
            "     model {model} for this run (the chat's own: {})",
            own.unwrap_or("unknown")
        ));
    }
    if let Some(note) = note {
        dim(&format!("     {note}"));
    }
    pending_files(c, &got);
    if let Some(n) = asked.spare {
        dim(&format!(
            "     runs only in the last {n} min of the 5h window, while it has quota left"
        ));
    }
    if r.flag("WhatIf") {
        dim("     -WhatIf: nothing queued");
        return Ok(0);
    }

    let mut making = Making {
        row: new_row(&rc, &pick.row),
        info,
        kind: if continues {
            Kind::Continue
        } else {
            Kind::Prompt
        },
        rule: pick.rule.clone(),
        set: fields(
            r,
            c,
            Some(&pick.row.when),
            Some(t),
            Some(&pick),
            not_before.as_deref(),
        ),
        mode: run_as,
        model,
    };
    if let Some(e) = &asked.every {
        making.set.push(("every".into(), e.text.clone().into()));
    }
    let typed_here = continues || prompt.is_some();
    let mut now = Ctx::new(r);
    if typed_here && asked.every.is_some() && asked.use_name.is_some() {
        let name = asked.use_name.clone().into();
        making.set.push(("use".into(), name));
    }
    if let Some(n) = asked.spare {
        making.set.push(("whenSpare".into(), n.into()));
    }
    let made = if typed_here {
        create(c, &making, prompt.as_deref().unwrap_or(""), &got)?
    } else {
        let mut slot = take_slot(c, &making, &making.row.title, &got)?;
        let text = read_slot(c, &rc, &slot)?;
        now = after_tab(r, &mut making);
        let c = &now;
        // relevance was scored on the title alone - now the prompt can weigh
        // in. Not over to the other provider's chat with -Mode or -Sandbox
        // given: that one would not fit it. Nor off Claude with -WhenSpare,
        // which holds back no other provider's job.
        if pick.rule.ends_with("/relevance")
            && let Ok(again) = pick_chat(&rc, r, t, &text)
            && !rows::same(&again.row.path, &pick.row.path)
            && ((run_as.is_empty() && asked.spare.is_none())
                || rows::same(&again.row.provider, &provider))
            && let Ok(info) = job_info(c, &rc, &again.row)
        {
            print_pick(&rc, &again, "  re-picked with the prompt ->");
            print_info(
                c,
                &rc,
                &info,
                run_as,
                &again.row.provider.to_ascii_lowercase(),
                false,
                false,
                &again.row.path,
            );
            rename_slot(c, &mut slot, &again.row.title)?;
            let mut set = fields(
                r,
                c,
                Some(&again.row.when),
                Some(t),
                Some(&again),
                not_before.as_deref(),
            );
            set.extend(
                making
                    .set
                    .iter()
                    .filter(|(k, _)| k == "every" || k == "whenSpare")
                    .cloned(),
            );
            making.row = new_row(&rc, &again.row);
            making.info = info;
            making.rule = again.rule.clone();
            making.set = set;
        }
        register(c, &making, &text, slot)?
    };
    queued(&now, r, &made);
    Ok(0)
}

/// `chatq -New <folder>`.
fn new_chat(c: &Ctx, r: &Request, asked: Asked) -> Result<i32, i32> {
    let mut providers: Vec<String> = r
        .list("Provider")
        .iter()
        .filter(|p| !p.is_empty())
        .map(|p| p.to_ascii_lowercase())
        .collect();
    providers.sort();
    providers.dedup();
    if !r.text("Sandbox").is_empty() {
        let what = if providers.iter().any(|p| p == "antigravity") {
            "a new Antigravity chat takes -Mode"
        } else if providers.iter().any(|p| p == "copilotcli") {
            "a new Copilot CLI chat takes -Mode"
        } else {
            "a new chat is a Claude chat, which takes -Mode"
        };
        return Err(no(&format!("  -Sandbox is for a Codex chat - {what}")));
    }
    if r.flag("Continue") {
        return Err(no(
            "  a new chat has nothing to continue - give it a prompt, or leave -Prompt off for the editor",
        ));
    }
    if providers.len() > 1 {
        return Err(no(
            "  a new chat is one provider's - give -Provider claude, antigravity or copilotcli, not both",
        ));
    }
    let provider = providers.pop().unwrap_or_else(|| "claude".into());
    if !["claude", "antigravity", "copilotcli"].contains(&provider.as_str()) {
        return Err(no(
            "  a new chat is a Claude chat - start a Codex one in Codex",
        ));
    }
    if r.flag("Worktree") && provider != "claude" {
        return Err(no("  -Worktree is for a Claude chat - nothing queued"));
    }
    // Deferred: DEFERRED.md "Spare quota for an Antigravity job"
    if asked.spare.is_some() && provider != "claude" {
        return Err(no(&format!(
            "  -WhenSpare is for a Claude chat - {} has its own limit; nothing queued",
            c.culture().provider_name(&provider, c.fl)
        )));
    }
    let mode = r.text("Mode");
    if let Some(why) = jobedit::mode_refusal(&provider, mode) {
        return Err(no(&format!("  {why} - nothing queued")));
    }
    let folder = r.text("New");
    if folder.trim().is_empty() {
        return Err(no(
            "  -New takes the new chat's folder - chatq -New . for the one you are in",
        ));
    }
    let not_before = not_before(c, r, None)?;
    let (got, prompt, note) = prompt_sources(r, asked.prompt.clone())?;
    if prompt.as_deref().is_some_and(|p| p.trim().is_empty()) {
        return Err(no("  empty prompt - nothing queued"));
    }
    // nothing that would break a line or a file name
    static CONTROL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{Cc}\p{Cf}]").expect("the control pattern is valid"));
    let title = CONTROL.replace_all(&asked.typed, " ").trim().to_string();
    let rc = rows::Ctx::of(r).ok_or(1)?;
    let target = jobstore::new_chat_target(
        folder,
        &title,
        prompt.as_deref().unwrap_or(""),
        Path::new(&r.cwd),
        &rc.homes.claude.to_string_lossy(),
        c.fl,
    );
    let (mut row, mut info) = target.map_err(|e| match e {
        NewChatErr::Refused(why) => no(&format!("  {why} - nothing queued")),
        NewChatErr::Step(why) => no(&format!(
            "  {why} - nothing queued; give the chat a name, or another folder"
        )),
    })?;
    if provider != "claude" {
        row.provider = provider.clone();
        row.group = rows::leaf(&info.cwd);
        info.mode = Some("default".into());
        if provider == "antigravity" {
            row.id = String::new();
            row.path = String::new();
        } else {
            row.path = rc
                .homes
                .copilot
                .join("session-state")
                .join(&row.id)
                .join("events.jsonl")
                .to_string_lossy()
                .into_owned();
        }
    }
    let base = if r.flag("Worktree") {
        let base = worktree::base(&mut worktree::SysGit, &info.cwd, true);
        if let Some(why) = &base.error {
            return Err(no(&format!("  {why}; nothing queued")));
        }
        Some(base)
    } else {
        None
    };
    let named = if !title.is_empty() {
        format!("'{title}'")
    } else if prompt.is_some() {
        format!("'{}' (its first line)", row.title)
    } else {
        "- named by the prompt's first line".into()
    };
    out::say(
        &format!("  -> a new chat {named}  {provider}"),
        Colour::Cyan,
    );
    print_info(c, &rc, &info, mode, &provider, true, false, "");
    let mut tree = None;
    if let Some(b) = &base {
        let head = b.head.as_deref().unwrap_or("");
        let h7: String = head.chars().take(7).collect();
        let of = if b.head_name.is_empty() {
            "a detached HEAD".into()
        } else {
            format!("HEAD of {}", b.head_name)
        };
        dim(&format!(
            "     in a worktree of its own: a new branch chatq/<n>-<name> from {of} ({h7} now), beside the repo in {}",
            b.home.as_deref().unwrap_or("")
        ));
        if b.dirty > 0 {
            let (s, stay) = if b.dirty == 1 {
                ("", "stays")
            } else {
                ("s", "stay")
            };
            warn(&format!(
                "     its {} uncommitted change{s} here {stay} out of it - it starts from HEAD",
                b.dirty
            ));
        }
        tree = Some(json!({"from": info.cwd, "repo": b.main, "sub": b.sub}));
    }
    let model = r.text("Model");
    if !model.is_empty() {
        dim(&format!("     model {model} for this run"));
    }
    if let Some(note) = note {
        dim(&format!("     {note}"));
    }
    pending_files(c, &got);
    if let Some(n) = asked.spare {
        dim(&format!(
            "     runs only in the last {n} min of the 5h window, while it has quota left"
        ));
    }
    if r.flag("WhatIf") {
        dim("     -WhatIf: nothing queued");
        return Ok(0);
    }

    let mut set = fields(r, c, None, None, None, not_before.as_deref());
    if let Some(n) = asked.spare {
        set.push(("whenSpare".into(), n.into()));
    }
    if let Some(tree) = tree {
        set.push(("worktree".into(), tree));
    }
    set.insert(0, ("kind".into(), "new".into()));
    let mut making = Making {
        row,
        info,
        kind: Kind::Prompt,
        rule: "new".into(),
        set,
        mode,
        model,
    };
    let mut now = Ctx::new(r);
    let made = match &prompt {
        Some(p) => create(c, &making, p, &got)?,
        None => {
            let leaf = rows::leaf(&making.info.cwd);
            let name = if !title.is_empty() {
                title.clone()
            } else if !leaf.is_empty() {
                format!("a new chat in {leaf}")
            } else {
                format!("a new chat in {}", making.info.cwd)
            };
            let mut slot = take_slot(c, &making, &name, &got)?;
            let text = read_slot(c, &rc, &slot)?;
            now = after_tab(r, &mut making);
            let c = &now;
            if title.is_empty() {
                making.row.title = jobstore::new_chat_title(&text, c.fl)
                    .or_else(|_| jobstore::new_chat_title(&text, chatq_core::time::Flavour::Core))
                    .unwrap_or(name);
                rename_slot(c, &mut slot, &making.row.title)?;
                dim(&format!(
                    "     named '{}', its first line",
                    making.row.title
                ));
            }
            register(c, &making, &text, slot)?
        }
    };
    queued(&now, r, &made);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// native/vectors/cli-queue.json: the prompt an editor tab's file holds,
    /// in each encoding a mark names, its header left out.
    #[test]
    fn a_tabs_prompt_is_read_as_powershell_reads_it() {
        crate::cmd::rows::test::replay("cli-queue", |_, _, input, _| {
            let bytes: Vec<u8> = input["bytes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b.as_u64().unwrap() as u8)
                .collect();
            let text = board::remove_prompt_header(&decode(&bytes).unwrap());
            if text.is_empty() {
                Value::Null
            } else {
                Value::from(text)
            }
        });
    }

    #[test]
    fn a_job_number_is_up_to_four_digits() {
        assert!(is_number("3") && is_number("#0042"));
        assert!(!is_number("12345") && !is_number("#") && !is_number("3a"));
    }

    #[test]
    fn a_prompt_file_is_read_strictly() {
        assert_eq!(decode(b"\xEF\xBB\xBFhi").as_deref(), Some("hi"));
        assert_eq!(decode(b"\xFF\xFEh\x00i\x00").as_deref(), Some("hi"));
        assert_eq!(decode(b"\xFE\xFF\x00h\x00i").as_deref(), Some("hi"));
        assert_eq!(
            decode(b"\xFF\xFE\x00\x00h\x00\x00\x00").as_deref(),
            Some("h")
        );
        assert_eq!(decode(b"\xFF\xFEh"), None);
        assert_eq!(decode(b"a\x00b"), None);
    }

    #[test]
    fn a_wildcard_is_powershells() {
        let re = wildcard("shot[0-9]*.PNG").expect("a pattern");
        assert!(re.is_match("Shot1 (2).png"));
        assert!(!re.is_match("shot.png"));
    }
}
