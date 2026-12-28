//! Why a permission request is risky, in four labels read off the whole
//! call. Labels only: nothing here blocks, holds, allows or denies a call,
//! and no label never means safe.
//!
//! The words live in [LABELS]; docs/reply.html (`RISK`) and the desk device's
//! hud_answer.cpp (`kRisk`) hold a copy each, held to it by
//! tests/risk_labels.rs.

use crate::cmdread::{
    Dir, Places, Removed, Word, all_statements, dry_run, force_push, full, git_sub, install_verb,
    moved, program, rehearsal, removed, repository, under, unwrapped, verb_at,
};
use crate::json::ieq;
use crate::permit::Where;
use crate::permitcli::patch_files;
use crate::provider::Cli;
use base64::Engine as _;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::path::Path;

/// Each label's letter and words, in the order they are shown.
pub const LABELS: [(char, &str); 4] = [
    ('d', "DELETES FILES"),
    ('f', "FORCE PUSH"),
    ('i', "INSTALLS"),
    ('o', "OUTSIDE PROJECT"),
];

/// The words of `letters`, in [LABELS]' order, "" for none; a letter not
/// known here is left out.
pub fn words(letters: &str) -> String {
    LABELS
        .iter()
        .filter(|(c, _)| letters.contains(*c))
        .map(|(_, w)| *w)
        .collect::<Vec<_>>()
        .join(", ")
}

/// A set of labels, printing as their letters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Risk {
    pub deletes: bool,
    pub force_push: bool,
    pub installs: bool,
    pub outside: bool,
}

impl fmt::Display for Risk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let set = [self.deletes, self.force_push, self.installs, self.outside];
        for ((c, _), on) in LABELS.iter().zip(set) {
            if on {
                write!(f, "{c}")?;
            }
        }
        Ok(())
    }
}

impl Risk {
    pub fn letters(&self) -> String {
        self.to_string()
    }

    pub fn is_empty(&self) -> bool {
        *self == Risk::default()
    }
}

/// The most of a command that is read, in bytes.
const TEXT: usize = 64 * 1024;
/// shells and `find`s inside one another
const DEPTH: u8 = 8;
/// a folder's path past this is no longer followed
const LONG: usize = 1024;
/// the most folders whose repository is looked for on the disk
const LOOKS: usize = 64;

/// This machine's places, as a path is judged by them.
pub fn places() -> Places {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    let text = |p: &str| full("", "", p);
    let home = text(&Where::here().home);
    let folder = |name: &str, default: &str| {
        var(name).map_or_else(|| format!("{home}/{default}"), |v| text(&v))
    };
    let claude = folder("CLAUDE_CONFIG_DIR", ".claude");
    let copilot = folder("COPILOT_HOME", ".copilot");
    Places {
        temp: vec![
            text(&std::env::temp_dir().to_string_lossy()),
            format!("{home}/AppData/Local/Temp"),
            "/tmp".into(),
        ],
        own: vec![
            format!("{claude}/projects"),
            format!("{claude}/plans"),
            format!("{home}/.gemini/antigravity-cli/brain"),
            format!("{home}/.gemini/antigravity/brain"),
            format!("{copilot}/session-state"),
        ],
        home,
    }
}

/// The labels of one call: `tool` under the names a permission request has,
/// `input` whole, `cwd` the chat's folder ("" for none, which nothing is
/// outside of). `network` is Test-ChatOverlayNetworkPath: such a path is
/// never looked at.
pub fn risk(
    cli: Cli,
    tool: &str,
    input: Option<&Value>,
    cwd: &str,
    places: &Places,
    network: &dyn Fn(&str) -> bool,
) -> Risk {
    let mut w = Walk {
        cwd: full("", "", cwd),
        places,
        network,
        trees: HashMap::new(),
        cmd: false,
        found: Risk::default(),
    };
    let Some(input) = input else { return w.found };
    let is = |names: &[&str]| names.iter().any(|n| ieq(tool, n));
    if is(&["Bash", "PowerShell"]) {
        w.shell_call(cli, is(&["PowerShell"]), input);
    } else if is(&["apply_patch"]) {
        let c = &input["command"];
        let given = c.as_array().and_then(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .find(|t| t.contains("*** Begin Patch"))
        });
        w.patch(c.as_str().or(given).unwrap_or_default());
    } else if is(&["Edit", "MultiEdit", "Write", "NotebookEdit", "Read"]) {
        for key in ["file_path", "notebook_path"] {
            if let Some(p) = input[key].as_str().filter(|p| !p.is_empty()) {
                w.file(p);
            }
        }
    }
    w.found
}

struct Walk<'a> {
    /// the chat's folder, a full path with `/`
    cwd: String,
    places: &'a Places,
    network: &'a dyn Fn(&str) -> bool,
    /// by folder: its worktree's top, and the repository that is one of
    trees: HashMap<String, Option<(String, String)>>,
    /// the text being read is cmd's, where `%TEMP%` is the temporary folder
    cmd: bool,
    found: Risk,
}

/// How much of `p` is a Git Bash, Cygwin or WSL form of a drive, and the
/// drive's letter. `/c/..` is one only for a chat whose folder has a drive.
fn drive_form(p: &str, drive: bool) -> Option<(usize, char)> {
    let long = ["/cygdrive/", "/mnt/"]
        .iter()
        .filter(|_| cfg!(windows))
        .find_map(|pre| Some((pre.len(), p.strip_prefix(pre)?)));
    let (lead, rest) = long.or_else(|| Some((1, p.strip_prefix('/').filter(|_| drive)?)))?;
    let letter = rest.chars().next().filter(char::is_ascii_alphabetic)?;
    let whole = match rest.as_bytes().get(1) {
        Some(&b) => b == b'/',
        // a bare `/c` is as likely a switch
        None => lead > 1,
    };
    whole.then_some((lead + 1, letter))
}

/// `(/[a-z](:[a-z-]*)?)+`: cmd's switches, run together too (`/s/q`), and as
/// Git Bash writes one (`//s`).
fn switches(t: &str) -> bool {
    let t = t
        .strip_prefix('/')
        .filter(|r| r.starts_with('/'))
        .unwrap_or(t);
    let mut parts = t.split('/');
    t.len() > 1
        && parts.next() == Some("")
        && parts.all(|p| {
            let mut c = p.chars();
            c.next().is_some_and(|c| c.is_ascii_alphabetic())
                && (c.as_str().is_empty()
                    || c.as_str()
                        .strip_prefix(':')
                        .is_some_and(|v| v.chars().all(|c| c.is_ascii_alphabetic() || c == '-')))
        })
}

/// What a command's own text rules out: whether it has a drive's path with a
/// `\` outside a heredoc's body, which Bash would not be given, and whether it
/// opens a heredoc, which PowerShell has none of. What stands in quotes or a
/// comment is no sign either way, so that both readings are taken.
fn signs(text: &str) -> (bool, bool) {
    let (mut path, mut heredoc) = (false, false);
    let mut ends: VecDeque<String> = VecDeque::new();
    // the quote each level stands in, 0 for none; a `(` begins a level, so
    // `"$(cat <<EOF` opens a heredoc all the same
    let mut quotes = vec![0u8];
    for line in text.lines() {
        if let Some(end) = ends.front() {
            if line.trim_start_matches('\t').trim_end_matches('\r') == end {
                ends.pop_front();
            }
            continue;
        }
        let b = line.as_bytes();
        let mut i = 0;
        while let Some(&c) = b.get(i) {
            let quote = quotes.last().copied().unwrap_or(0);
            let next = b.get(i + 1).copied();
            let before = i.checked_sub(1).and_then(|p| b.get(p)).copied();
            match c {
                b'\\' if quote != b'\'' && matches!(next, Some(b'"' | b'\'' | b'\\')) => i += 1,
                b'$' if quote == b'"' && next == Some(b'(') => {
                    quotes.push(0);
                    i += 1;
                }
                _ if quote != 0 => {
                    if c == quote
                        && let Some(top) = quotes.last_mut()
                    {
                        *top = 0;
                    }
                }
                b'"' | b'\'' => {
                    if let Some(top) = quotes.last_mut() {
                        *top = c;
                    }
                }
                b'(' => quotes.push(0),
                b')' if quotes.len() > 1 => {
                    quotes.pop();
                }
                b'#' if before.is_none_or(|p| p.is_ascii_whitespace() || p == b';') => break,
                // `<<<` is a string, not a heredoc
                b'<' if next == Some(b'<') && b.get(i + 2) == Some(&b'<') => i += 2,
                b'<' if next == Some(b'<') => {
                    i += 1;
                    let after = line.get(i + 1..).unwrap_or_default();
                    let word = after.strip_prefix('-').unwrap_or(after).trim_start();
                    let word = word.strip_prefix(['\'', '"', '\\']).unwrap_or(word);
                    if word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
                        heredoc = true;
                        let end: String = word
                            .chars()
                            .take_while(|&c| c.is_alphanumeric() || matches!(c, '_' | '-'))
                            .collect();
                        // past the word and its quote, which opens no string
                        i = line.len() - word.len() + end.len();
                        if matches!(b.get(i), Some(b'\'' | b'"')) {
                            i += 1;
                        }
                        ends.push_back(end);
                        continue;
                    }
                }
                // `%a:\` and `ab:\` name no drive
                _ => {
                    path |= c.is_ascii_alphabetic()
                        && next == Some(b':')
                        && b.get(i + 2) == Some(&b'\\')
                        && !before.is_some_and(|p| p.is_ascii_alphanumeric() || p == b'%');
                }
            }
            i += 1;
        }
    }
    (path, heredoc)
}

/// PowerShell's `$x =`, `$x +=` and `[void]` taken off a statement's front:
/// what stands after them runs all the same.
fn assigned_off(words: &[Word]) -> Cow<'_, [Word]> {
    // the first word not dropped whole, and how much of it is: copied once
    let (mut i, mut cut) = (0, 0);
    while let Some(first) = words.get(i) {
        let t = first.text.get(cut..).unwrap_or_default();
        let void = t.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("[void]"));
        let off = if void {
            6
        } else if !t.starts_with('$') {
            break;
        } else if let Some(at) = t.find('=') {
            at + 1
        } else {
            let Some(op) = words.get(i + 1).and_then(|w| {
                ["=", "+=", "-=", "*=", "/=", "??="]
                    .iter()
                    .find(|op| w.text.starts_with(**op))
            }) else {
                break;
            };
            i += 1;
            cut = 0;
            op.len()
        };
        cut += off;
        if words.get(i).is_some_and(|w| cut >= w.text.len()) {
            i += 1;
            cut = 0;
        }
    }
    let rest = words.get(i..).unwrap_or_default();
    if cut == 0 {
        return Cow::Borrowed(rest);
    }
    let mut rest = rest.to_vec();
    if let Some(w) = rest.first_mut() {
        w.text = w.text.get(cut..).unwrap_or_default().to_string();
    }
    Cow::Owned(rest)
}

/// What cmd's `if` and `for` run, their own words passed over.
fn cmd_body(mut words: &[Word]) -> &[Word] {
    let is = |w: Option<&Word>, t: &str| w.is_some_and(|w| w.text.eq_ignore_ascii_case(t));
    loop {
        let skip = if is(words.first(), "for") {
            match words.iter().position(|w| w.text.eq_ignore_ascii_case("do")) {
                Some(at) => at + 1,
                None => return words,
            }
        } else if is(words.first(), "if") {
            let mut i = 1;
            while is(words.get(i), "/i") || is(words.get(i), "not") {
                i += 1;
            }
            let low = |i: usize| words.get(i).map(|w| w.text.to_lowercase());
            let (first, second) = (low(i).unwrap_or_default(), low(i + 1).unwrap_or_default());
            if ["exist", "errorlevel", "defined", "cmdextversion"].contains(&first.as_str()) {
                i + 2
            } else if first.contains("==") {
                // `"%x%"==""` reads as `%x%==`
                i + 1
            } else if second == "=="
                || ["equ", "neq", "lss", "leq", "gtr", "geq"].contains(&&*second)
            {
                i + 3
            } else if second.starts_with("==") {
                i + 2
            } else {
                return words;
            }
        } else {
            return words;
        };
        words = words.get(skip..).unwrap_or_default();
    }
}

fn joined(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// As much of a command as is read.
fn head(text: &str) -> &str {
    let mut end = text.len().min(TEXT);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}

/// The words of one string of `Start-Process`'s arguments.
fn parts(w: &Word) -> impl Iterator<Item = Word> + '_ {
    w.text
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .map(|p| Word {
            text: p.to_string(),
            dynamic: w.dynamic,
            ..Word::default()
        })
}

/// The script PowerShell is given: what follows `-Command`, what
/// `-EncodedCommand` holds, and for `powershell` (`pwsh` takes a file there)
/// the first word that is no option and no option's value.
fn script_of(args: &[Word], windows: bool) -> Option<String> {
    const VALUED: [&str; 8] = [
        "executionpolicy",
        "windowstyle",
        "version",
        "psconsolefile",
        "inputformat",
        "outputformat",
        "configurationname",
        "workingdirectory",
    ];
    let mut i = 0;
    while let Some(w) = args.get(i) {
        match w.text.strip_prefix(['-', '/']).map(str::to_lowercase) {
            Some(c) if c.is_empty() => {}
            Some(c) if "command".starts_with(&c) => return args.get(i + 1..).map(joined),
            Some(c) if c == "ec" || "encodedcommand".starts_with(&c) => {
                return args.get(i + 1).and_then(decoded);
            }
            Some(c) if windows && "file".starts_with(&c) => return None,
            Some(c)
                if windows
                    && (["ep", "wd", "if", "of"].contains(&c.as_str())
                        || VALUED.iter().any(|v| v.starts_with(&c))) =>
            {
                i += 1;
            }
            Some(_) => {}
            None if windows => return args.get(i..).map(joined),
            None => {}
        }
        i += 1;
    }
    None
}

/// `-EncodedCommand`'s value: base64 of UTF-16LE, where written out.
fn decoded(w: &Word) -> Option<String> {
    if w.dynamic || w.text.len() > TEXT {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&w.text)
        .ok()?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect();
    Some(String::from_utf16_lossy(&units))
}

impl Walk<'_> {
    /// A shell tool's call. Codex's `Bash` may be PowerShell: the call's own
    /// shell says, else on Windows the text is read both ways.
    fn shell_call(&mut self, cli: Cli, powershell: bool, input: &Value) {
        let from = match input["workdir"].as_str().filter(|w| !w.is_empty()) {
            Some(w) => self.full_path(w),
            None => self.cwd.clone(),
        };
        let dir = Some(from);
        let command = &input["command"];
        if let Some(list) = command.as_array() {
            let words: Vec<Word> = list
                .iter()
                .filter_map(Value::as_str)
                .map(|t| Word {
                    text: t.to_string(),
                    ..Word::default()
                })
                .collect();
            self.statement(&words, powershell, &mut dir.clone(), &mut "", 0);
            return;
        }
        let Some(text) = command.as_str() else { return };
        let named = input["shell"].as_str().map(|s| {
            let s = s.rsplit(['/', '\\']).next().unwrap_or(s).to_lowercase();
            ["pwsh", "powershell", "cmd"].contains(&s.trim_end_matches(".exe"))
        });
        self.cmd = input["shell"].as_str().is_some_and(|s| {
            let s = s.rsplit(['/', '\\']).next().unwrap_or(s).to_lowercase();
            s.trim_end_matches(".exe") == "cmd"
        });
        let ways: &[bool] = match named {
            _ if powershell => &[true],
            Some(true) if cli == Cli::Codex => &[true],
            None if cli == Cli::Codex && cfg!(windows) => match signs(head(text)) {
                (true, false) => &[true],
                (false, true) => &[false],
                _ => &[false, true],
            },
            _ => &[false],
        };
        for &ps in ways {
            self.command(text, ps, dir.clone(), 0);
        }
    }

    fn command(&mut self, text: &str, ps: bool, mut dir: Dir, depth: u8) {
        if depth > DEPTH {
            return;
        }
        let text = head(text);
        let parsed = all_statements(text, ps);
        // the heredoc's patch is read once, however many statements ask
        let mut unread = text;
        let (mut pushed, mut outer) = (Vec::new(), Vec::new());
        for (n, words) in parsed.iter().enumerate() {
            if let Some(w) = words.first().filter(|w| w.mark) {
                match w.text.as_str() {
                    "(" => outer.push(dir.clone()),
                    ")" => {
                        if let Some(back) = outer.pop() {
                            dir = back;
                        }
                    }
                    _ => {}
                }
                continue;
            }
            let run = if ps {
                assigned_off(words)
            } else {
                Cow::Borrowed(words.as_slice())
            };
            let run: &[Word] = if self.cmd { cmd_body(&run) } else { &run };
            // PowerShell's quoted first word is a string; cmd's is a program
            let run = match run.split_first() {
                // dot-sourced
                Some((w, rest)) if ps && !self.cmd && w.text == "." => rest,
                Some((w, _)) if !self.cmd && w.quoted => continue,
                _ => run,
            };
            match program(unwrapped(run)) {
                Some((name, args))
                    if matches!(name.as_str(), "cd" | "chdir" | "set-location" | "sl") =>
                {
                    dir = moved(&self.spelled_all(args), ps, &dir, self.places);
                }
                Some((name, args)) if matches!(name.as_str(), "pushd" | "push-location") => {
                    if pushed.len() < 32 {
                        pushed.push(dir.clone());
                    }
                    dir = moved(&self.spelled_all(args), ps, &dir, self.places);
                }
                Some((name, _)) if matches!(name.as_str(), "popd" | "pop-location") => {
                    dir = pushed.pop().flatten();
                }
                _ => {
                    self.net_delete(parsed.get(..n).unwrap_or_default(), run, ps, &dir);
                    self.statement(run, ps, &mut dir, &mut unread, depth);
                }
            }
            if dir.as_ref().is_some_and(|d| d.len() > LONG) {
                dir = None;
            }
        }
    }

    /// `[IO.File]::Delete(..)` and `[IO.Directory]::Delete(..)`; what is in
    /// the brackets stands just before the statement.
    fn net_delete(&mut self, before: &[Vec<Word>], words: &[Word], ps: bool, dir: &Dir) {
        let calls = words.iter().enumerate().any(|(i, w)| {
            let t = w.text.to_lowercase();
            (i == 0 || words.get(i - 1).is_some_and(|w| w.text == "="))
                && t.starts_with('[')
                && (t.contains("io.file]::delete") || t.contains("io.directory]::delete"))
        });
        if !calls {
            return;
        }
        let mark = |w: &[Word], c: &str| w.first().is_some_and(|w| w.mark && w.text == c);
        let target = match before {
            [.., open, args, close] if mark(open, "(") && mark(close, ")") => {
                args.first().filter(|w| !w.mark).and_then(|w| {
                    let t = w.text.split(',').next()?;
                    Some(Word {
                        text: t.to_string(),
                        dynamic: w.dynamic,
                        lead: w.lead.map(|l| l.min(t.len())),
                        ..Word::default()
                    })
                })
            }
            _ => None,
        };
        match target {
            Some(t) => self.remove("remove-item", std::slice::from_ref(&t), ps, dir),
            None => self.found.deletes = true,
        }
    }

    /// A removal's words: a target named and not temporary, or none named.
    fn remove(&mut self, name: &str, args: &[Word], ps: bool, dir: &Dir) {
        // Bash's `rmdir /c/x` is a path
        let cmds = matches!(name, "del" | "erase" | "rd") || ps && name == "rmdir";
        let args: Vec<Word> = args
            .iter()
            // Git Bash doubles the slash, so that it is no path to it
            .filter(|w| {
                !((cmds || name == "rmdir" && w.text.starts_with("//")) && switches(&w.text))
            })
            .map(|w| self.spelled(w))
            .collect();
        let mut gone = Removed::default();
        let named = removed(name, &args, ps, dir, &self.cwd, self.places, &mut gone);
        if !named || gone.unknown || !gone.paths.is_empty() {
            self.found.deletes = true;
        }
        for p in &gone.paths {
            self.outside(p);
        }
    }

    /// A word as a path is read: a drive's other forms as the drive's, and
    /// cmd's `%TEMP%` as the folder.
    fn spelled(&self, w: &Word) -> Word {
        let t = w.text.as_str();
        let percent = ["%temp%", "%tmp%"].iter().find(|v| {
            self.cmd
                && t.get(..v.len()).is_some_and(|p| p.eq_ignore_ascii_case(v))
                && t.get(v.len()..)
                    .is_some_and(|r| r.is_empty() || r.starts_with(['/', '\\']))
        });
        let drive = self.cwd.as_bytes().get(1) == Some(&b':');
        let (cut, put) = match percent {
            Some(v) => (v.len(), self.places.temp.first().cloned()),
            None => match drive_form(t, drive) {
                Some((cut, letter)) => (cut, Some(format!("{letter}:"))),
                None => return w.clone(),
            },
        };
        let Some(put) = put else { return w.clone() };
        let mut text = format!("{put}{}", t.get(cut..).unwrap_or_default());
        if text.ends_with(':') {
            text.push('/');
        }
        // where the variable's part begins moves with the front
        let lead = w
            .lead
            .map(|l| (l.saturating_sub(cut) + put.len()).min(text.len()));
        Word {
            text,
            lead,
            ..w.clone()
        }
    }

    fn spelled_all(&self, args: &[Word]) -> Vec<Word> {
        args.iter().map(|w| self.spelled(w)).collect()
    }

    fn statement(&mut self, words: &[Word], ps: bool, dir: &mut Dir, text: &mut &str, depth: u8) {
        let Some((name, args)) = program(unwrapped(words)) else {
            return;
        };
        self.found.installs |= !dry_run(args)
            && match name.as_str() {
                "npm" | "pnpm" | "yarn" => verb_at("npm", args, &["ci"]).is_some(),
                "uv" => verb_at("uv", args, &["sync"]).is_some(),
                _ => false,
            };
        self.found.installs |= install_verb(&name, args).is_some()
            || name == "install-module" && !dry_run(args)
            || name == "msiexec"
                && !args.iter().any(|w| {
                    ["/x", "/uninstall", "//x"]
                        .iter()
                        .any(|f| w.text.eq_ignore_ascii_case(f))
                });
        match name.as_str() {
            "git" => self.git(args, ps, dir),
            "rm" | "del" | "erase" | "rmdir" | "rd" | "remove-item" | "ri" | "unlink" => {
                let what_if = |w: &Word| {
                    ["-whatif", "-whatif:$true", "-wi"]
                        .iter()
                        .any(|f| w.text.eq_ignore_ascii_case(f))
                };
                if !(dry_run(args) || ps && args.iter().any(what_if)) {
                    self.remove(&name, args, ps, dir);
                }
            }
            "find" if depth < DEPTH => self.find(args, ps, dir, depth),
            "bash" | "sh" | "zsh" | "dash" => {
                let flag = args.iter().position(|w| {
                    w.text
                        .strip_prefix('-')
                        .is_some_and(|c| !c.starts_with('-') && c.contains('c'))
                });
                if let Some(script) =
                    flag.and_then(|i| args.iter().skip(i + 1).find(|w| !w.text.starts_with('-')))
                {
                    self.command(&script.text, false, dir.clone(), depth + 1);
                }
            }
            "powershell" | "pwsh" => {
                if let Some(script) = script_of(args, name == "powershell") {
                    self.command(&script, true, dir.clone(), depth + 1);
                }
            }
            // its `\` is no escape, as PowerShell's is none
            "cmd" => {
                let flag = args.iter().position(|w| {
                    ["/c", "/k", "//c", "//k"]
                        .iter()
                        .any(|f| w.text.eq_ignore_ascii_case(f))
                });
                if let Some(i) = flag {
                    let was = std::mem::replace(&mut self.cmd, true);
                    let script = joined(args.get(i + 1..).unwrap_or_default());
                    self.command(&script, true, dir.clone(), depth + 1);
                    self.cmd = was;
                }
            }
            // what is written out; a variable's is not guessed at
            "eval" | "iex" | "invoke-expression" => {
                let said: Vec<Word> = args
                    .iter()
                    .filter(|w| !w.text.eq_ignore_ascii_case("-command"))
                    .cloned()
                    .collect();
                if said.iter().all(|w| !w.dynamic) {
                    let ps = ps || name != "eval";
                    self.command(&joined(&said), ps, dir.clone(), depth + 1);
                }
            }
            "start" | "start-process" | "saps" if depth < DEPTH => {
                // `Start-Process`, which is PowerShell's `start` too
                let list = name != "start" || ps && !self.cmd;
                self.start(args, list, ps, dir, depth);
            }
            "apply_patch" | "applypatch" => {
                // the patch is an argument or a heredoc's body
                let from = |t| {
                    let t: &str = t;
                    t.find("*** Begin Patch").and_then(|at| t.get(at..))
                };
                let own = args.iter().find_map(|w| from(&w.text));
                if let Some(patch) = own.or_else(|| from(std::mem::take(text))) {
                    let patch = head(patch);
                    let to = patch.find("*** End Patch").map_or(patch.len(), |i| i + 13);
                    self.patch(patch.get(..to).unwrap_or(patch));
                }
            }
            _ => {}
        }
    }

    fn git(&mut self, args: &[Word], ps: bool, dir: &Dir) {
        let Some((sub, rest)) = git_sub(args) else {
            return;
        };
        // `-C` moves git alone
        let mut here = dir.clone();
        let own = args.get(..args.len() - rest.len()).unwrap_or_default();
        for w in own.windows(2).filter(|w| w[0].text == "-C") {
            here = moved(&[self.spelled(&w[1])], ps, &here, self.places);
        }
        match sub {
            "push" => self.found.force_push |= force_push(rest) && !rehearsal(rest),
            "rm" if !rehearsal(rest) && rest.iter().all(|w| w.text != "--cached") => {
                self.remove("git", rest, ps, &here);
            }
            "clean" => {
                let forced = rest.iter().any(|w| {
                    let t = w.text.as_str();
                    t == "--force"
                        || t.strip_prefix('-')
                            .is_some_and(|c| !c.starts_with('-') && c.contains('f'))
                });
                if !forced || rehearsal(rest) {
                    return;
                }
                // `-e`'s value is no path; with none named, the folder itself
                let mut paths = Vec::new();
                let mut skip = false;
                for w in rest {
                    let t = w.text.as_str();
                    if std::mem::take(&mut skip) {
                        continue;
                    }
                    if t == "-e" {
                        skip = true;
                    } else if !t.starts_with('-') {
                        paths.push(w.clone());
                    }
                }
                if paths.is_empty() {
                    paths.push(Word {
                        text: ".".into(),
                        ..Word::default()
                    });
                }
                self.remove("git", &paths, ps, &here);
            }
            _ => {}
        }
    }

    /// `find`'s `-delete`, and what `-exec` runs, `{}` taken for the folders
    /// searched.
    fn find(&mut self, args: &[Word], ps: bool, dir: &mut Dir, depth: u8) {
        let mut roots: Vec<Word> = args
            .iter()
            .skip_while(|w| matches!(w.text.as_str(), "-H" | "-L" | "-P"))
            .take_while(|w| !w.text.starts_with(['-', '(', '!']))
            .take(16)
            .cloned()
            .collect();
        if roots.is_empty() {
            roots.push(Word {
                text: ".".into(),
                ..Word::default()
            });
        }
        if args.iter().any(|w| w.text == "-delete") {
            self.remove("rm", &roots, ps, dir);
        }
        let execs = args
            .iter()
            .enumerate()
            .filter(|(_, w)| matches!(w.text.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir"));
        for (i, _) in execs.take(16) {
            let mut run: Vec<Word> = Vec::new();
            for w in args.iter().skip(i + 1) {
                match w.text.as_str() {
                    // one with no end stops at the next, so a word is taken
                    // once however many there are
                    ";" | "+" | "-exec" | "-execdir" | "-ok" | "-okdir" => break,
                    "{}" if run.len() < 256 => run.extend(roots.iter().cloned()),
                    _ => run.push(w.clone()),
                }
            }
            self.statement(&run, ps, dir, &mut "", depth + 1);
        }
    }

    /// What `start` or `Start-Process` starts, with its arguments. `list` is
    /// `Start-Process`, whose arguments may be one string.
    fn start(&mut self, args: &[Word], list: bool, ps: bool, dir: &mut Dir, depth: u8) {
        let mut program = None;
        let mut rest = Vec::new();
        let mut words = args.iter();
        while let Some(w) = words.next() {
            let t = w.text.to_lowercase();
            match t.as_str() {
                "-filepath" => program = words.next().cloned(),
                // one string, or several with commas between
                "-argumentlist" | "-args" => {
                    for given in words.by_ref() {
                        rest.extend(parts(given));
                        if !given.text.ends_with(',') {
                            break;
                        }
                    }
                }
                "-wait" | "-nonewwindow" | "-passthru" | "-loaduserprofile"
                | "-usenewenvironment"
                    if list => {}
                "-workingdirectory"
                | "-verb"
                | "-windowstyle"
                | "-credential"
                | "-redirectstandardinput"
                | "-redirectstandardoutput"
                | "-redirectstandarderror" => {
                    words.next();
                }
                // cmd's empty title, and either shell's switches ahead of it
                "" => {}
                t if program.is_none() && (t.starts_with('-') || switches(t)) => {
                    if t == "/d" {
                        words.next();
                    }
                }
                "/wait" | "/min" | "/max" if program.is_none() => {}
                _ if program.is_none() => program = Some(w.clone()),
                _ if list => rest.extend(parts(w)),
                _ => rest.push(w.clone()),
            }
        }
        if let Some(program) = program {
            rest.insert(0, program);
            self.statement(&rest, ps, dir, &mut "", depth + 1);
        }
    }

    fn patch(&mut self, patch: &str) {
        for (does, path) in patch_files(patch).unwrap_or_default() {
            let path = self.full_path(&path);
            if does == "deletes" && !self.places.temp(&path) {
                self.found.deletes = true;
            }
            self.outside(&path);
        }
    }

    fn full_path(&self, path: &str) -> String {
        let word = self.spelled(&Word {
            text: path.to_string(),
            ..Word::default()
        });
        full(&self.cwd, &self.places.home, &word.text)
    }

    /// A file tool's path.
    fn file(&mut self, path: &str) {
        let path = self.full_path(path);
        self.outside(&path);
    }

    /// Marks `path`, full, where it is outside the chat's folder and that
    /// folder's repository: its worktrees and the temporary folders are
    /// inside, as the pickup log has it.
    fn outside(&mut self, path: &str) {
        if self.found.outside
            || self.cwd.is_empty()
            || self.places.private(path)
            || under(path, &self.cwd).is_some()
        {
            return;
        }
        let cwd = self.cwd.clone();
        if (self.network)(path) || (self.network)(&cwd) {
            self.found.outside = true;
            return;
        }
        let folder = path.rsplit_once('/').map_or(path, |p| p.0);
        let Some(Some(mine)) = self.tree(&cwd) else {
            self.found.outside = true;
            return;
        };
        if under(path, &mine.0).is_some() {
            return;
        }
        match self.tree(folder) {
            Some(Some((_, repo))) if repo.eq_ignore_ascii_case(&mine.1) => {}
            _ => self.found.outside = true,
        }
    }

    /// The worktree's top `folder` is in and its repository; None past
    /// [LOOKS].
    fn tree(&mut self, folder: &str) -> Option<Option<(String, String)>> {
        let key = folder.to_lowercase();
        if let Some(t) = self.trees.get(&key) {
            return Some(t.clone());
        }
        if self.trees.len() >= LOOKS {
            return None;
        }
        let top = Path::new(folder)
            .ancestors()
            .find(|p| !p.as_os_str().is_empty() && p.join(".git").exists())
            .map(|top| {
                let text = full("", "", &top.to_string_lossy());
                let repo = repository(top, &text);
                (text, repo)
            });
        self.trees.insert(key, top.clone());
        Some(top)
    }
}
