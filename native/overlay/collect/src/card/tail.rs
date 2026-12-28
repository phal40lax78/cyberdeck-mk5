//! Read-ChatOverlayCardTail: what a hover card says of one Claude chat, out
//! of the last bytes of its transcript, read back from the end a line at a
//! time. The window is decoded to a `String` and a position in it is a byte
//! offset; every search is for an ASCII needle or a line feed, which order
//! the same as PowerShell's UTF-16 indexes do. Only a limit PowerShell counts
//! in units goes through [super::units] (SPEC 2.1 of the card port).

use super::cli::{self, Item};
use super::units::{cut_from, end16, len16};
use super::words::{card_prompt, card_stamp, tool_arg, tool_label};
use crate::recent::unescape_json;
use crate::tail::{
    Rec, get_string, is_noise_in, member, net_trim, open_read, read_slash_command_in, squash, step,
};
use chatq_core::json::{ieq, truthy};
use chatq_core::time::{Flavour, Zone};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

/// `$ChatOverlayCardTalk`: the turns before the newest prompt and reply.
pub const TALK: usize = 8;

/// `$ChatOverlayCardCalls`: the most tool calls a tail keeps for the chat's
/// stream, the newest of them. The model leaves out the call at work, which
/// the foot shows, so a busy chat's stream has 39 of them at most.
pub const CALLS: usize = 40;

/// The window a tail starts at, and the most it grows to.
const FIRST: usize = 262_144;
const MOST: usize = 4_194_304;
/// What a window holds at most, blob lines and all, once they are most of it.
const HARD: usize = 4 * MOST;

/// How many talk entries one older page holds.
pub const OLDER: usize = 10;
/// The most an older page's window grows to: one line longer than this is
/// left out, unread.
const OLDEST: usize = 16_777_216;
/// The note of a page whose line was too long to read (docs/older-turns-spec.md).
pub const TOO_LONG: &str = "a line too long to read was left out";
/// How many older pages [TailCache] keeps.
const KEPT_PAGES: usize = 256;

/// Where a read's talk stopped: `at` the file offset of the oldest line it
/// read (0: the start of the file), `said` whether that turn's reply was
/// taken already, `turn` whether it is still the chat's newest turn, its
/// prompt not met: the page before it goes on with both. Offsets come from
/// the raw bytes, never from decoded lengths: a transcript only grows at its
/// end, so an offset stays what it was.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edge {
    pub at: u64,
    pub said: bool,
    pub turn: bool,
}

/// A compaction's note: the boundary line's own `content`, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Compact {
    pub at: Option<i64>,
    pub text: String,
}

/// What [read_older] gives: the talk and the compactions of the window
/// before an [Edge], oldest first, and the edge it stopped at. The prompt,
/// the reply and the answers are the newest turn's, as [CardTail] has them,
/// and only a page that goes on with that turn ([Edge]'s `turn`) has any.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub talk: Vec<Said>,
    pub compacts: Vec<Compact>,
    pub edge: Edge,
    pub prompt: Option<String>,
    pub prompt_at: Option<i64>,
    pub reply: Option<String>,
    pub reply_at: Option<i64>,
    pub answers: Vec<Said>,
}

impl Page {
    /// This page set before `t`: its talk and notes first, and what `t` had
    /// not reached of the newest turn.
    pub fn join(mut self, t: &mut CardTail) {
        self.talk.append(&mut t.talk);
        t.talk = self.talk;
        self.compacts.append(&mut t.compacts);
        t.compacts = self.compacts;
        self.answers.append(&mut t.answers);
        t.answers = self.answers;
        if self.prompt_at.is_some() || self.prompt.is_some() {
            t.prompt = self.prompt;
            t.prompt_at = self.prompt_at;
        }
        if self.reply.is_some() {
            t.reply = self.reply;
            t.reply_at = self.reply_at;
        }
        t.edge = self.edge;
    }
}

/// One tool call: `@{ Id; Name; Arg; At }`, and `label` (Rust only, the
/// PowerShell twin is being retired): the call's own `description`, if it
/// gave one, with secrets hidden.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub id: String,
    pub name: String,
    pub arg: String,
    pub label: String,
    pub at: Option<i64>,
    /// the call's own time limit, ms: Claude's `timeout` input
    pub timeout: Option<i64>,
}

/// The newest todo list: `@{ Done; Count; Active; Items }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Todo {
    pub done: usize,
    pub count: usize,
    pub active: Option<String>,
    pub items: Vec<(String, &'static str)>,
}

/// One entry of `Talk`: `@{ Who; Text; At }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub who: &'static str,
    pub text: String,
    pub at: Option<i64>,
}

/// What Read-ChatOverlayCardTail returns, field for field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardTail {
    pub length: u64,
    pub steps: Vec<Step>,
    pub calls: Vec<Step>,
    pub open: Option<Step>,
    /// every call still open, the newest first, so [Self::open] is its last
    /// (Rust only, for [crate::quiet]; no card says it)
    pub opens: Vec<Step>,
    /// the lines read hold the bound of the open batch: all of it is in
    /// [Self::opens] (Rust only, for [crate::quiet])
    pub bounded: bool,
    pub reply: Option<String>,
    pub reply_at: Option<i64>,
    pub prompt: Option<String>,
    pub prompt_at: Option<i64>,
    pub last_prompt: Option<String>,
    pub stopped: bool,
    pub stopped_at: Option<i64>,
    pub todo: Option<Todo>,
    pub talk: Vec<Said>,
    /// what the user answered to AskUserQuestion in the newest turn, or sent
    /// while it ran (Rust only), as
    /// `YOU` entries, oldest first: newer than the newest prompt, which the
    /// talk never is, so the model sets them among that turn's items by time.
    /// Those of earlier turns are in `talk`
    pub answers: Vec<Said>,
    /// where the talk stopped, for the page before it (Rust only)
    pub edge: Edge,
    /// the compactions the lines read hold, oldest first (Rust only)
    pub compacts: Vec<Compact>,
}

static TOOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""id":"([^"]+)","name":"([^"]+)","input":"#).expect("tool regex")
});
static TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""text":"([^"\\]*(?:\\.[^"\\]*)*)""#).expect("text regex"));
static LAST_PROMPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""lastPrompt":"([^"\\]*(?:\\.[^"\\]*)*)""#).expect("last prompt regex")
});

/// What [window] read: the text, its byte count, where its first whole line
/// starts (0 when it holds the file), the size it ended at, and the file
/// offset of each line start in it - found in the raw bytes, line one first.
struct Window {
    t: String,
    n: u64,
    stop: usize,
    size: usize,
    starts: Vec<u64>,
}

/// `n` bytes of `f` from `at`, and the file offset of each line start in
/// them: `at` itself, then each byte after a line feed. Short only where the
/// file was cut under the read.
fn read_at(f: &mut std::fs::File, at: u64, n: u64) -> io::Result<(Vec<u8>, Vec<u64>)> {
    let mut b = vec![0u8; n as usize];
    if n > 0 {
        f.seek(SeekFrom::Start(at))?;
        let mut got = 0;
        while got < b.len() {
            let r = f.read(&mut b[got..])?;
            if r == 0 {
                break;
            }
            got += r;
        }
        b.truncate(got);
    }
    let mut starts = vec![at];
    starts.extend(
        b.iter()
            .enumerate()
            .filter(|(_, c)| **c == b'\n')
            .map(|(i, _)| at + i as u64 + 1),
    );
    Ok((b, starts))
}

/// The file offset of the line that starts at byte `at` of the decoded `t`:
/// its number is the line feeds before it, which decoding never changes
/// (it may change a length: U+FFFD, a BOM), so it names the same line in
/// `starts`.
fn offset_of(starts: &[u64], t: &str, at: usize) -> u64 {
    let j = t.as_bytes()[..at].iter().filter(|&&c| c == b'\n').count();
    starts.get(j).or(starts.first()).copied().unwrap_or(0)
}

/// `$Size` bytes from the end, four times as much up to 4 MB until a whole
/// line is in them. The file's length is taken once, from `f`, and the bytes
/// read from `length - n` on: a chat that grows meanwhile does not shift them.
fn window(f: &mut std::fs::File, length: u64, mut size: usize, fl: Flavour) -> io::Result<Window> {
    loop {
        let n = (size as u64).min(length);
        let (b, starts) = read_at(f, length - n, n)?;
        let t = get_string(&b, fl);
        let stop = if n < length {
            t.find('\n').map_or(0, |i| i + 1)
        } else {
            0
        };
        let whole = stop > 0 && t.rfind('\n').is_some_and(|i| i >= stop);
        if n >= length || whole || size >= MOST {
            return Ok(Window {
                t,
                n,
                stop,
                size,
                starts,
            });
        }
        size = (size * 4).min(MOST);
    }
}

/// Read-ChatOverlayCardTail. `size` None is the default 256 KB window, which
/// grows four times at a time while the talk is short of [TALK]; Some is the
/// window asked for, kept (but for a whole line). A file that will not open
/// is the empty tail; a read error after it is Err.
pub fn read_card_tail(
    path: &Path,
    size: Option<usize>,
    fl: Flavour,
    zone: Zone,
) -> io::Result<CardTail> {
    read_tail(path, size, false, fl, zone)
}

/// [read_card_tail] of a window of `size` bytes, for [crate::quiet]'s open
/// calls. `sidechain`: the file is a sub-agent's, whose every line is one.
pub fn read_open_calls(
    path: &Path,
    size: usize,
    sidechain: bool,
    fl: Flavour,
    zone: Zone,
) -> io::Result<CardTail> {
    read_tail(path, Some(size), sidechain, fl, zone)
}

fn read_tail(
    path: &Path,
    size: Option<usize>,
    sidechain: bool,
    fl: Flavour,
    zone: Zone,
) -> io::Result<CardTail> {
    // -Grown, or no -Size given: once a pass grew, the next ones do
    let mut grown = size.is_none();
    let mut size = size.unwrap_or(FIRST);
    loop {
        let Ok(mut f) = open_read(path) else {
            return Ok(CardTail::default());
        };
        let length = f.metadata()?.len();
        let Window {
            t,
            n,
            stop,
            size: sz,
            starts,
        } = window(&mut f, length, size, fl)?;
        drop(f);
        size = sz;
        let mut out = CardTail {
            length,
            ..CardTail::default()
        };
        if n < length && stop == 0 {
            // the last line is longer than any window and has no line feed:
            // its talk stays empty, but the edge is the line's start, not
            // the default 0 that would tell the card it is at the chat's
            // start with the whole chat still before it (`line_before`
            // reads back from `at - 1`, so `length + 1` finds the last line
            // feed in the file)
            if let Ok(mut f) = open_read(path) {
                out.edge = Edge {
                    at: line_before(&mut f, length + 1)?,
                    said: false,
                    turn: true,
                };
            }
            return Ok(out);
        }
        let talk = scan(&t, stop, &starts, sidechain, fl, zone, &mut out);
        if grown && talk < TALK && n < length && size < MOST {
            size = (size * 4).min(MOST);
            grown = true;
            continue;
        }
        // at the cap with the talk and the calls both short: a blob line
        // replays a whole request and can be most of the window, so the cap
        // is of what is left of it once they are taken out
        if grown && talk < TALK && out.calls.len() < CALLS && n < length && size >= MOST {
            let kept = t.len() - blob_bytes(&t, stop);
            let more = if kept == 0 {
                HARD
            } else {
                (t.len() as u128 * MOST as u128 / kept as u128).min(HARD as u128) as usize
            };
            if kept < MOST && more > size {
                size = more;
                continue;
            }
        }
        return Ok(out);
    }
}

/// The bytes of `t` from `stop` that are api-request-blob lines.
fn blob_bytes(t: &str, stop: usize) -> usize {
    t[stop..]
        .split('\n')
        .filter(|l| l.starts_with("{\"type\":\"api-request-blob\""))
        .map(|l| l.len() + 1)
        .sum()
}

/// The page of talk before `edge`: the window `[edge.at - n, edge.at)` of
/// the file, from [FIRST] bytes growing four times at a time up to [OLDEST]
/// until it holds [OLDER] talk entries or the file's start. It is scanned
/// as the tail is, from `edge.said` and `edge.turn`, with no tool calls
/// kept: a turn longer than the tail's window has its prompt here, and it is
/// that turn's, not one more message of the talk. A window is
/// read by offset from one handle, so a chat that grows meanwhile shifts
/// nothing. A line too long for the cap is left out, unread: the page is
/// empty but for a note ([TOO_LONG]) and its edge is the start of that line,
/// so the next page goes on from there and nothing is retried for ever. Err
/// where the file is shorter than `edge.at` or has no line start there (it
/// was rewritten).
// Deferred: DEFERRED.md "Earlier talk: the risks it accepts"
pub fn read_older(path: &Path, edge: Edge, fl: Flavour, zone: Zone) -> io::Result<Page> {
    if edge.at == 0 {
        return Ok(Page {
            edge,
            ..Page::default()
        });
    }
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let mut f = open_read(path)?;
    if f.metadata()?.len() < edge.at {
        return Err(bad("the transcript is shorter than the page asked for"));
    }
    let mut size = FIRST;
    loop {
        let n = (size as u64).min(edge.at);
        let base = edge.at - n;
        let (b, starts) = read_at(&mut f, base, n)?;
        if b.len() as u64 != n || b.last() != Some(&b'\n') {
            return Err(bad("the page's end is not at a line start"));
        }
        let t = get_string(&b, fl);
        drop(b);
        // the first piece of a window not at the file's start is a part line
        let stop = if base > 0 {
            t.find('\n').map_or(t.len(), |i| i + 1)
        } else {
            0
        };
        let more = size < OLDEST;
        if base > 0 && stop >= t.len() {
            if more {
                size = (size * 4).min(OLDEST);
                continue;
            }
            // the page's note, as a compaction's: it has no time yet, and
            // [pin_notes] gives it its place among the talk once the talk
            // after it is known
            return Ok(Page {
                compacts: vec![Compact {
                    at: None,
                    text: TOO_LONG.to_string(),
                }],
                edge: Edge {
                    at: line_before(&mut f, edge.at)?,
                    said: edge.said,
                    // the line may have been the prompt: the one before it
                    // is not to be taken for the newest
                    turn: false,
                },
                ..Page::default()
            });
        }
        let mut out = CardTail::default();
        let mut s = Scan::older(&t, fl, zone, &mut out, edge);
        let last = lines_back(&mut s, stop, OLDER);
        let Scan {
            out,
            mut talk,
            mut answers,
            mut compacts,
            said,
            turn,
            cli,
            ..
        } = s;
        if base > 0 && talk.len() < OLDER && more {
            size = (size * 4).min(OLDEST);
            continue;
        }
        talk.reverse();
        answers.reverse();
        compacts.reverse();
        // [Scan::older]'s mark of a reply taken already
        out.reply = out.reply.take().filter(|r| !r.is_empty());
        if cli {
            settle_reply(out, &mut talk);
        }
        return Ok(Page {
            talk,
            compacts,
            edge: Edge {
                at: offset_of(&starts, &t, last.unwrap_or(stop)),
                said,
                turn,
            },
            prompt: out.prompt.take(),
            prompt_at: out.prompt_at,
            reply: out.reply.take(),
            reply_at: out.reply_at,
            answers,
        });
    }
}

/// The start of the line that ends with the line feed at `at - 1`, found by
/// reading back for the one before it, bytes only.
fn line_before(f: &mut std::fs::File, at: u64) -> io::Result<u64> {
    let mut hi = at - 1;
    while hi > 0 {
        let lo = hi.saturating_sub(65_536);
        let (b, _) = read_at(f, lo, hi - lo)?;
        if let Some(i) = b.iter().rposition(|&c| c == b'\n') {
            return Ok(lo + i as u64 + 1);
        }
        hi = lo;
    }
    Ok(0)
}

/// Gives each [TOO_LONG] note still without a time its place: the instant
/// before the first timed talk of `after`, the talk newer than the note, so
/// the model sets it after all older talk and before that. Its `at` is then
/// an ordering key only: the model shows no time for it.
pub fn pin_notes(notes: &mut [Compact], after: &[Said]) {
    if let Some(t) = after.iter().find_map(|s| s.at.filter(|&a| a != 0)) {
        for c in notes
            .iter_mut()
            .filter(|c| c.at.is_none() && c.text == TOO_LONG)
        {
            c.at = Some(t - 1);
        }
    }
}

/// `more` pages back from `from`, oldest first as one [Page] whose edge is
/// where the last stopped. Each page is `page` of the edge before it; the
/// chain ends at the file's start.
pub fn older_pages(
    from: Edge,
    more: usize,
    mut page: impl FnMut(Edge) -> io::Result<Page>,
) -> io::Result<Page> {
    let mut out = Page {
        edge: from,
        ..Page::default()
    };
    for _ in 0..more {
        if out.edge.at == 0 {
            break;
        }
        let mut p = page(out.edge)?;
        pin_notes(&mut p.compacts, &out.talk);
        p.talk.append(&mut out.talk);
        p.compacts.append(&mut out.compacts);
        p.answers.append(&mut out.answers);
        // the newest turn's, from the page that met them
        if out.prompt_at.is_some() || out.prompt.is_some() {
            p.prompt = out.prompt;
            p.prompt_at = out.prompt_at;
        }
        if out.reply.is_some() {
            p.reply = out.reply;
            p.reply_at = out.reply_at;
        }
        out = p;
    }
    Ok(out)
}

/// How many tails [TailCache] keeps: a pointer over the rows asks one card
/// a row, and the panel shows far fewer than this at a time.
const KEPT: usize = 16;

/// The tails [read_card_tail] last gave, by path, window asked for, length
/// and write time. An open card is asked again every 2 s (the panel's
/// `CARD_AGAIN`), and the hover goes back and forth over the same rows;
/// a chat at rest has the same transcript each time, and its read is 8 to
/// 17 ms of 1 to 30 MB transcripts (2026-11-28, release build), a stat
/// here. One cache serves one [Flavour] and [Zone]: the card thread's.
/// The lock is never held over a read: a read left behind past its time
/// (super::worker) must not hold the next one.
#[derive(Default)]
pub struct TailCache {
    kept: Mutex<VecDeque<Kept>>,
    /// older pages by (path, edge): a page is the bytes before its edge,
    /// which a transcript never changes, so only the file's length is asked
    pages: Mutex<VecDeque<KeptPage>>,
    /// the last answer's chain of pages, by the edge it started from and
    /// how many: the 2 s re-ask of a growing chat costs its tail alone
    chain: Mutex<Option<KeptChain>>,
}

struct KeptPage {
    path: PathBuf,
    edge: Edge,
    page: Page,
}

struct KeptChain {
    path: PathBuf,
    from: Edge,
    more: usize,
    page: Page,
}

struct Kept {
    path: PathBuf,
    size: Option<usize>,
    length: u64,
    written: SystemTime,
    tail: CardTail,
}

impl TailCache {
    /// [read_card_tail], or what it gave last for the same file unchanged.
    /// A file that will not stat is read as before, and not kept.
    pub fn read(
        &self,
        path: &Path,
        size: Option<usize>,
        fl: Flavour,
        zone: Zone,
    ) -> io::Result<CardTail> {
        let Some((length, written)) = std::fs::metadata(path)
            .ok()
            .and_then(|m| Some((m.len(), m.modified().ok()?)))
        else {
            return read_card_tail(path, size, fl, zone);
        };
        let same = |k: &Kept| k.path == path && k.size == size;
        {
            let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = kept.iter().find(|k| same(k))
                && k.length == length
                && k.written == written
            {
                return Ok(k.tail.clone());
            }
        }
        let tail = read_card_tail(path, size, fl, zone)?;
        // grown while read: kept under its old stamp, it would never match
        if tail.length == length {
            let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            kept.retain(|k| !same(k));
            if kept.len() >= KEPT {
                kept.pop_front();
            }
            kept.push_back(Kept {
                path: path.to_path_buf(),
                size,
                length,
                written,
                tail: tail.clone(),
            });
        }
        Ok(tail)
    }
}

impl TailCache {
    /// Whether `path` is at least `at` long, so what comes before `at` is
    /// what it was.
    fn holds(path: &Path, at: u64) -> bool {
        std::fs::metadata(path).is_ok_and(|m| m.len() >= at)
    }

    /// [read_older], or what it gave for the same page of the same file.
    /// A file shorter than the page's end is read again (it fails) and
    /// nothing is kept.
    pub fn page(&self, path: &Path, edge: Edge, fl: Flavour, zone: Zone) -> io::Result<Page> {
        let same = |k: &KeptPage| k.path == path && k.edge == edge;
        let holds = Self::holds(path, edge.at);
        if holds {
            let mut kept = self.pages.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(i) = kept.iter().position(same) {
                let k = kept.remove(i).expect("position found it");
                let page = k.page.clone();
                kept.push_back(k);
                return Ok(page);
            }
        }
        let page = read_older(path, edge, fl, zone)?;
        if holds {
            let mut kept = self.pages.lock().unwrap_or_else(|e| e.into_inner());
            kept.retain(|k| !same(k));
            if kept.len() >= KEPT_PAGES {
                kept.pop_front();
            }
            kept.push_back(KeptPage {
                path: path.to_path_buf(),
                edge,
                page: page.clone(),
            });
        }
        Ok(page)
    }

    /// [older_pages] through [Self::page], the last chain kept.
    pub fn older(
        &self,
        path: &Path,
        from: Edge,
        more: usize,
        fl: Flavour,
        zone: Zone,
    ) -> io::Result<Page> {
        let holds = Self::holds(path, from.at);
        if holds {
            let kept = self.chain.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(k) = kept
                .as_ref()
                .filter(|k| k.path == path && k.from == from && k.more == more)
            {
                return Ok(k.page.clone());
            }
        }
        let page = older_pages(from, more, |e| self.page(path, e, fl, zone))?;
        if holds {
            *self.chain.lock().unwrap_or_else(|e| e.into_inner()) = Some(KeptChain {
                path: path.to_path_buf(),
                from,
                more,
                page: page.clone(),
            });
        }
        Ok(page)
    }
}

/// The lines of the window `t` from its end back to `stop`, into `out`.
/// Returns how many talk entries were met. `starts` are the window's line
/// starts in the file ([Window]), which `out.edge` is taken from.
fn scan(
    t: &str,
    stop: usize,
    starts: &[u64],
    sidechain: bool,
    fl: Flavour,
    zone: Zone,
    out: &mut CardTail,
) -> usize {
    // the newest last-prompt record, cut at 4096 units: matched on a cut,
    // never on the window with a start (pwsh 7.4 hands a long string to
    // Regex.Match(s, i, n) slowly)
    if let Some(k) = t.rfind("\"type\":\"last-prompt\"")
        && k >= stop
    {
        let cut = cut_from(t, k, t.len(), 4096);
        if let Some(m) = LAST_PROMPT.captures(&cut) {
            let lp = net_trim(&squash(&unescape_json(&m[1], fl))).to_string();
            if !lp.is_empty() && !is_noise_in(&lp, fl) {
                out.last_prompt = Some(lp);
            }
        }
    }
    // Claude Code writes the whole list at every change
    if let Some(k) = t.rfind("\"name\":\"TodoWrite\",\"input\":")
        && k >= stop
    {
        let ls = t[..k].rfind('\n').map_or(0, |i| i + 1);
        if let Some(le) = t[k..].find('\n').map(|i| k + i)
            && le > ls
            && len16(&t[ls..le]) <= 65536
        {
            out.todo = todo_of(&t[ls..le], fl, zone);
        }
    }
    let mut s = Scan::new(t, fl, zone, out);
    s.sidechain = sidechain;
    let last = lines_back(&mut s, stop, TALK);
    let Scan {
        out,
        steps,
        mut calls,
        mut talk,
        mut answers,
        mut compacts,
        said,
        turn,
        cli,
        front,
        turn_started,
        ..
    } = s;
    out.bounded = !front || turn_started || stop == 0;
    out.edge = Edge {
        at: offset_of(starts, t, last.unwrap_or(stop)),
        said,
        turn,
    };
    answers.reverse();
    out.answers = answers;
    out.steps = steps;
    calls.reverse();
    out.calls = calls;
    compacts.reverse();
    out.compacts = compacts;
    let met = talk.len();
    talk.reverse();
    if cli {
        settle_reply(out, &mut talk);
    }
    out.talk = talk;
    met
}

/// A Codex or Antigravity message sent before the one ahead of it got an
/// answer: the reply found is older than both, and belongs in the talk
/// before them.
fn settle_reply(out: &mut CardTail, talk: &mut Vec<Said>) {
    if let Some(at) = out.reply_at
        && let Some(i) = talk.iter().position(|s| s.at.is_some_and(|x| x > at))
        && let Some(text) = out.reply.take()
    {
        out.reply_at = None;
        talk.insert(
            i,
            Said {
                who: "CLAUDE",
                text,
                at: Some(at),
            },
        );
    }
}

/// The lines of `s.t` from its end back to `stop`, the newest first, until
/// a turn past the newest has `most` talk entries. The start of the oldest
/// line read, None when there was none.
fn lines_back(s: &mut Scan, stop: usize, most: usize) -> Option<usize> {
    let t = s.t;
    let mut last = None;
    let mut e = t.rfind('\n');
    while let Some(end) = e {
        if end < stop {
            break;
        }
        let start = if end > 0 {
            t[..end].rfind('\n').map_or(0, |i| i + 1)
        } else {
            0
        };
        last = Some(start);
        e = if start > 0 { Some(start - 1) } else { None };
        if s.line(start, end) && s.out.reply.is_some() && !s.turn && s.talk.len() >= most {
            break;
        }
    }
    last
}

struct Scan<'a> {
    t: &'a str,
    fl: Flavour,
    zone: Zone,
    out: &'a mut CardTail,
    seen: HashSet<String>,
    steps: Vec<Step>,
    /// every turn's tool calls met, the newest first, at most [CALLS]
    calls: Vec<Step>,
    /// nothing met yet but tool calls and their results
    front: bool,
    /// no record met yet that says anything
    newest: bool,
    /// still in the newest turn: no prompt met
    turn: bool,
    /// this turn's last text met already
    said: bool,
    talk: Vec<Said>,
    /// the answers to AskUserQuestion met in the newest turn, the newest first
    answers: Vec<Said>,
    /// the compactions met, the newest first
    compacts: Vec<Compact>,
    /// the tool calls are kept for the stream: not by an older page
    keep_calls: bool,
    /// a line of another CLI's was met ([cli::read])
    cli: bool,
    /// a line that says a turn started was met (Codex, Copilot CLI)
    turn_started: bool,
    /// the sidechain's lines are the chat read: a sub-agent's file
    sidechain: bool,
}

impl<'a> Scan<'a> {
    fn new(t: &'a str, fl: Flavour, zone: Zone, out: &'a mut CardTail) -> Self {
        Scan {
            t,
            fl,
            zone,
            out,
            seen: HashSet::new(),
            steps: Vec::new(),
            calls: Vec::new(),
            front: true,
            newest: true,
            turn: true,
            said: false,
            talk: Vec::new(),
            answers: Vec::new(),
            compacts: Vec::new(),
            keep_calls: true,
            cli: false,
            turn_started: false,
            sidechain: false,
        }
    }

    /// A scan of the window before an [Edge], with nothing newer to say and
    /// no calls. In the newest turn it goes on as the tail did, its reply
    /// still to be met if `said` is not set; in any other the reply is taken
    /// and the words go to the talk.
    fn older(t: &'a str, fl: Flavour, zone: Zone, out: &'a mut CardTail, edge: Edge) -> Self {
        if !edge.turn || edge.said {
            out.reply = Some(String::new());
        }
        Scan {
            front: false,
            newest: false,
            turn: edge.turn,
            said: edge.said,
            keep_calls: false,
            ..Scan::new(t, fl, zone, out)
        }
    }
}

impl Scan<'_> {
    fn keep_call(&mut self, st: Step, step: bool, call: bool, open: bool) {
        if call {
            self.calls.push(st.clone());
        }
        if step {
            if self.steps.len() < 4 {
                self.steps.push(st.clone());
            }
            // read from the end, the batch's oldest unanswered
            // is met last and kept, the first one started; the
            // rest still unanswered stay calls in the stream
            if open {
                self.out.opens.push(st.clone());
                self.out.open = Some(st);
            }
        }
    }

    /// What another CLI's line says ([cli::read]), its last thing
    /// first. Every message of the user's starts a turn here, one sent while
    /// the agent worked too: the words before it then stay in the talk.
    fn cli_line(&mut self, l: cli::Line) {
        self.cli = true;
        let at = l.at;
        for item in l.items.into_iter().rev() {
            match item {
                Item::You(text) => {
                    self.front = false;
                    self.said = false;
                    if self.turn {
                        self.turn = false;
                        self.out.prompt = Some(text);
                        self.out.prompt_at = at;
                    } else {
                        self.talk.push(Said {
                            who: "YOU",
                            text,
                            at,
                        });
                    }
                }
                Item::Agent(text) => {
                    self.front = false;
                    if self.said {
                        continue;
                    }
                    self.said = true;
                    if self.out.reply.is_none() {
                        self.out.reply = Some(text);
                        self.out.reply_at = at;
                    } else {
                        self.talk.push(Said {
                            who: "CLAUDE",
                            text,
                            at,
                        });
                    }
                }
                Item::Call(id, name, arg) => {
                    let open = self.front && !self.seen.contains(&id);
                    let step = self.turn && (self.steps.len() < 4 || open);
                    let call = self.keep_calls && self.calls.len() < CALLS;
                    let st = Step {
                        id,
                        name,
                        arg,
                        label: String::new(),
                        at,
                        timeout: None,
                    };
                    self.keep_call(st, step, call, open);
                }
                Item::Done(id) => {
                    self.seen.insert(id);
                }
                Item::Result => self.front = false,
            }
        }
    }

    /// One line `[s, end)`. False where PowerShell `continue`s, so the
    /// check after the branches is not reached.
    fn line(&mut self, s: usize, end: usize) -> bool {
        let t = self.t;
        let fl = self.fl;
        if end == s
            || (!self.sidechain && t[s..end16(t, s, end, 200)].contains("\"isSidechain\":true"))
        {
            return false;
        }
        let head = end16(t, s, end, 600);
        let h = &t[s..head];
        self.turn_started |= h.starts_with("{\"type\":\"assistant.turn_start\"")
            || (h.starts_with("{\"timestamp\":")
                && (h.contains("\"type\":\"task_started\"")
                    || h.contains("\"type\":\"turn_context\"")));
        if let Some(l) = cli::read(h, &t[s..end], fl, self.zone) {
            self.cli_line(l);
            return true;
        }
        // a record that names its kind first and is no message: Claude Code's
        // api-request-blob replays a request's messages, roles and all, after
        // their results, so a finished call would read as open. Measured on 21
        // real chats cut at 831 points: 90 false open calls without this
        // check, none with it (the oldest, past the talk, can still differ)
        let other = h.starts_with("{\"type\":\"")
            && !h.starts_with("{\"type\":\"assistant\"")
            && !h.starts_with("{\"type\":\"user\"");
        // a compaction's boundary: a note in the stream, no turn
        if !other && h.contains("\"subtype\":\"compact_boundary\"") {
            if len16(&t[s..end]) <= 65536
                && let Ok(Value::Object(o)) = serde_json::from_str::<Value>(&t[s..end])
                && o.get("subtype").and_then(Value::as_str) == Some("compact_boundary")
                && let Some(Value::String(text)) = o.get("content")
            {
                self.compacts.push(Compact {
                    at: card_stamp(t, s, end, true, fl),
                    text: text.clone(),
                });
            }
            return true;
        }
        if !other && h.contains("\"role\":\"assistant\"") {
            self.newest = false;
            // one block a line: thinking, text or a tool call - or the words
            // of a limit or an error, which Claude Code writes itself
            let c = match h.find("\"content\":[{\"type\":\"") {
                Some(c) if !h.contains("\"model\":\"<synthetic>\"") => s + c + 20,
                _ => {
                    self.front = false;
                    return false;
                }
            };
            if t[c..end].starts_with("tool_use\"") {
                let cut = cut_from(t, c, end, 1024);
                let Some(m) = TOOL.captures(&cut) else {
                    return false;
                };
                let id = m[1].to_string();
                // a batch's calls each get a line, its results after them all
                let open = self.front && !self.seen.contains(&id);
                let step = self.turn && (self.steps.len() < 4 || open);
                // a todo list's call says nothing TASKS does not
                let call = self.keep_calls
                    && self.calls.len() < CALLS
                    && !m[2].eq_ignore_ascii_case("TodoWrite");
                if step || call {
                    let j = c + m.get(0).map_or(0, |x| x.end());
                    let input = cut_from(t, j, end, 6000);
                    // the description comes after the command: a command
                    // past the cut keeps its label from further on
                    let mut label = tool_label(&input, fl);
                    if label.is_empty() && input.len() < end - j {
                        label = tool_label(&cut_from(t, j, end, 65_536), fl);
                    }
                    // an input's own key: one inside a string is escaped
                    let timeout = open.then(|| {
                        let whole = cut_from(t, j, end, 65_536);
                        let v = &whole[whole.find("\"timeout\":")? + 10..];
                        v[..v.find(|c: char| !c.is_ascii_digit())?].parse().ok()
                    });
                    let st = Step {
                        timeout: timeout.flatten(),
                        arg: tool_arg(&m[2], &input, fl),
                        label,
                        name: m[2].to_string(),
                        at: card_stamp(t, s, end, true, fl),
                        id,
                    };
                    self.keep_call(st, step, call, open);
                }
                return false;
            }
            self.front = false;
            // a turn's last text is its reply; the ones before it in the
            // turn were said on the way
            if !self.said
                && t[c..end].starts_with("text\"")
                && let Some(m) = TEXT.captures(&t[c..end])
            {
                let r = net_trim(&unescape_json(&m[1], fl)).to_string();
                if !r.is_empty() {
                    self.said = true;
                    let at = card_stamp(t, s, end, true, fl);
                    if self.out.reply.is_none() {
                        self.out.reply = Some(r);
                        self.out.reply_at = at;
                    } else {
                        self.talk.push(Said {
                            who: "CLAUDE",
                            text: r,
                            at,
                        });
                    }
                }
            }
            return true;
        }
        // a message sent while Claude worked: the running turn takes it in, and
        // Claude Code writes it as an attachment, never as a user line
        if !other && h.contains("\"attachment\":{\"type\":\"queued_command\"") {
            if let Some(text) = queued_of(&t[s..end], fl) {
                self.newest = false;
                let you = Said {
                    who: "YOU",
                    text,
                    at: card_stamp(t, s, end, false, fl),
                };
                // it starts no turn: placed as an answer is
                if self.turn {
                    self.answers.push(you);
                } else {
                    self.talk.push(you);
                }
            }
            return true;
        }
        if !t[s..end16(t, s, end, 400)].contains("\"type\":\"user\"") {
            return true;
        }
        let line = &t[s..end];
        if t[s..end16(t, s, end, 1000)].contains("\"tool_result\"") {
            self.newest = false;
            // an id quoted in a result's text is escaped, and never matches
            const KEY: &str = "\"tool_use_id\":\"";
            let mut k = line.find(KEY).map(|i| s + i);
            while let Some(at) = k {
                let v = at + KEY.len();
                let Some(q) = t[v..end].find('"').map(|i| v + i) else {
                    break;
                };
                self.seen.insert(t[v..q].to_string());
                k = t[q..end].find(KEY).map(|i| q + i);
            }
            // the user's answers to AskUserQuestion: words they said, often a
            // prompt typed under Other. Quoted in a result's text the key is
            // escaped, and never matches
            if line.contains("\"answers\":{")
                && len16(line) <= 65536
                && let Some(text) = answers_of(line, fl, self.zone)
            {
                let you = Said {
                    who: "YOU",
                    text,
                    at: card_stamp(t, s, end, false, fl),
                };
                // in the newest turn, newer than the prompt the talk follows
                if self.turn {
                    self.answers.push(you);
                } else {
                    self.talk.push(you);
                }
            }
            return false;
        }
        // Claude Code's own: a skill's text, a compaction's summary
        if line.contains("\"isMeta\":true") || line.contains("\"isCompactSummary\":true") {
            return false;
        }
        let first = self.newest;
        self.newest = false;
        if h.contains("\"text\":\"[Request interrupted")
            || h.contains("\"content\":\"[Request interrupted")
        {
            if first {
                self.out.stopped = true;
                self.out.stopped_at = card_stamp(t, s, end, false, fl);
            }
            self.front = false;
            return false;
        }
        // not typed: a background task's news, a command's own output.
        // Typed, Claude Code says since 2.1.263; any record left is too.
        // A slash command typed is marked typed too (2.1.334 does), its
        // words still the tags: read as the command when they lead
        let typed = line.contains("\"origin\":{\"kind\":\"human\"}");
        let cmd = t[s..end16(t, s, end, 4096)].contains("<command-name>/")
            && (!typed || h.contains("\"content\":\"<command-"));
        if !typed && !cmd && h.contains("\"content\":\"<") {
            return false;
        }
        self.front = false;
        self.said = false;
        let p = if !cmd {
            card_prompt(t, s, end, typed, fl)
        } else if len16(line) <= 65536 {
            read_slash_command_in(line, fl, self.zone)
        } else {
            None
        };
        if self.turn {
            self.turn = false;
            self.out.prompt = p;
            self.out.prompt_at = card_stamp(t, s, end, false, fl);
        } else if let Some(text) = p {
            self.talk.push(Said {
                who: "YOU",
                text,
                at: card_stamp(t, s, end, false, fl),
            });
        }
        true
    }
}

/// `[string]$x` of a member of `o` by `rec`, "" for none.
fn text_of(rec: &mut Rec, o: &Value, ptr: &str, name: &str) -> String {
    match member(o, name) {
        Some((k, v)) => rec.text_at(&format!("{ptr}{}", step(k)), v),
        None => String::new(),
    }
}

/// What a `queued_command` attachment's line says, when the user typed it:
/// None for a background task's news or another session's message. Only its
/// `prompt` is read: the line's `rendered` has the words again, wrapped.
fn queued_of(line: &str, fl: Flavour) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    let a = &v["attachment"];
    if a["origin"]["kind"] != "human" {
        return None;
    }
    let said = format!("{{\"content\":{}}}", a["prompt"]);
    card_prompt(&said, 0, said.len(), true, fl)
}

/// The answers of an AskUserQuestion's result line, as Get-ChatOverlayCardAnswers
/// reads them: `toolUseResult.answers` (question text to the label picked,
/// the labels joined by ", ", or the words typed under Other), one a line, in
/// the order of `toolUseResult.questions`, then any the questions do not
/// name. No question, header or note. None for no answers: a declined call's
/// `toolUseResult` is a string.
fn answers_of(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    let mut rec = Rec::parse(line.as_bytes(), fl, zone)?;
    let v = rec.v.clone();
    let (tk, res) = member(&v, "toolUseResult")?;
    let (ak, answers) = member(res, "answers").filter(|(_, a)| a.is_object())?;
    let base = format!("{}{}", step(tk), step(ak));
    let mut keys: Vec<&str> = Vec::new();
    if let Some((_, Value::Array(qs))) = member(res, "questions") {
        for q in qs {
            if let Some((_, Value::String(text))) = member(q, "question")
                && let Some((k, _)) = member(answers, text)
                && !keys.iter().any(|x| x.eq_ignore_ascii_case(k))
            {
                keys.push(k);
            }
        }
    }
    for k in answers.as_object()?.keys() {
        if !keys.iter().any(|x| x.eq_ignore_ascii_case(k)) {
            keys.push(k);
        }
    }
    let lines: Vec<String> = keys
        .into_iter()
        .filter_map(|k| {
            let (_, x) = member(answers, k)?;
            let text = rec.text_at(&format!("{base}{}", step(k)), x);
            Some(net_trim(&squash(&text)).to_string()).filter(|l| !l.is_empty())
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The todo list of a TodoWrite line, as the card's PowerShell reads it:
/// every block of the message's content that is a TodoWrite call, its todos
/// that are anything.
fn todo_of(line: &str, fl: Flavour, zone: Zone) -> Option<Todo> {
    let mut rec = Rec::parse(line.as_bytes(), fl, zone)?;
    let v = rec.v.clone();
    let (mk, msg) = member(&v, "message")?;
    if !truthy(Some(msg)) {
        return None;
    }
    let (ck, content) = member(msg, "content")?;
    let cp = format!("{}{}", step(mk), step(ck));
    let blocks: Vec<(String, &Value)> = match content {
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, b)| (format!("{cp}/{i}"), b))
            .collect(),
        Value::Null => Vec::new(),
        x => vec![(cp, x)],
    };
    let mut todos: Vec<(String, &Value)> = Vec::new();
    for (bp, b) in blocks {
        if !truthy(Some(b)) {
            continue;
        }
        let is_todo = matches!(member(b, "name"), Some((_, Value::String(n))) if n.eq_ignore_ascii_case("TodoWrite"));
        let Some((ik, input)) = member(b, "input").filter(|(_, i)| truthy(Some(i))) else {
            continue;
        };
        if !is_todo {
            continue;
        }
        let Some((tk, list)) = member(input, "todos") else {
            continue;
        };
        let tp = format!("{bp}{}{}", step(ik), step(tk));
        match list {
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    todos.push((format!("{tp}/{i}"), x));
                }
            }
            Value::Null => {}
            x => todos.push((tp, x)),
        }
    }
    todos.retain(|(_, x)| truthy(Some(x)));
    if todos.is_empty() {
        return None;
    }
    let mut done = 0;
    let mut active = None;
    let mut items = Vec::new();
    let mut doing = false;
    for (p, x) in &todos {
        let status = text_of(&mut rec, x, p, "status");
        let completed = ieq(&status, "completed");
        let working = ieq(&status, "in_progress");
        if completed {
            done += 1;
        }
        if working && !doing {
            doing = true;
            let form = member(x, "activeForm").filter(|(_, f)| truthy(Some(f)));
            active = Some(match form {
                Some((k, f)) => rec.text_at(&format!("{p}{}", step(k)), f),
                None => text_of(&mut rec, x, p, "content"),
            });
        }
        let state = if completed {
            "done"
        } else if working {
            "doing"
        } else {
            "todo"
        };
        items.push((text_of(&mut rec, x, p, "content"), state));
    }
    Some(Todo {
        done,
        count: todos.len(),
        active,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use std::fs;
    use std::time::Duration;

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    fn said(text: &str) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-11-28T01:00:00.000Z","isSidechain":false,"message":{{"role":"assistant","content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
    }

    fn dir(name: &str) -> PathBuf {
        // beside the test binary: CARGO_TARGET_TMPDIR is for integration tests
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn reply(c: &TailCache, p: &Path) -> Option<String> {
        c.read(p, None, Flavour::Core, zone()).unwrap().reply
    }

    #[test]
    fn a_file_unchanged_is_served_from_the_cache_and_a_change_reads_again() {
        let p = dir("tail-cache").join("a.jsonl");
        fs::write(&p, said("first") + "\n").unwrap();
        let c = TailCache::default();
        let fresh = read_card_tail(&p, None, Flavour::Core, zone()).unwrap();
        assert_eq!(
            c.read(&p, None, Flavour::Core, zone()).unwrap(),
            fresh,
            "a miss is the plain read"
        );
        // the kept tail is what a hit gives: marked, it shows
        c.kept.lock().unwrap()[0].tail.reply = Some("kept".into());
        assert_eq!(
            reply(&c, &p).as_deref(),
            Some("kept"),
            "unchanged: the kept tail"
        );
        // a line added: longer, read again
        fs::write(&p, said("first") + "\n" + &said("again") + "\n").unwrap();
        assert_eq!(
            reply(&c, &p).as_deref(),
            Some("again"),
            "longer: read again"
        );
        // the same length written over, a later write time: read again
        c.kept.lock().unwrap()[0].tail.reply = Some("kept".into());
        fs::write(&p, said("first") + "\n" + &said("other") + "\n").unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(SystemTime::now() + Duration::from_secs(5))
            .unwrap();
        drop(f);
        assert_eq!(
            reply(&c, &p).as_deref(),
            Some("other"),
            "rewritten: read again"
        );
        // another window asked for is a tail of its own
        let small = c.read(&p, Some(4096), Flavour::Core, zone()).unwrap();
        assert_eq!(small.reply.as_deref(), Some("other"));
        assert_eq!(c.kept.lock().unwrap().len(), 2);
    }

    #[test]
    fn blob_lines_do_not_use_up_the_window_the_calls_are_read_from() {
        // 45 calls, each followed by its result and a 150 KB blob line: the
        // 4 MB window holds 27 of them, the blob lines being 99% of it
        let blob = format!(
            r#"{{"type":"api-request-blob","sessionId":"x","hash":"h","message":{{"role":"user","content":[{{"type":"text","text":"{}"}}]}}}}"#,
            "x".repeat(150_000)
        );
        let mut s = String::from(
            r#"{"type":"user","origin":{"kind":"human"},"message":{"role":"user","content":"go"}}"#,
        );
        s.push('\n');
        for i in 0..45 {
            s += &format!(
                r#"{{"type":"assistant","timestamp":"2026-11-28T01:00:00.000Z","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"toolu_{i}","name":"Read","input":{{"file_path":"a{i}"}}}}]}}}}"#
            );
            s.push('\n');
            s += &format!(
                r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_{i}","content":"ok"}}]}}}}"#
            );
            s.push('\n');
            s += &blob;
            s.push('\n');
        }
        assert!(s.len() > MOST, "the file is past the window's cap");
        let p = dir("tail-blob-window").join("a.jsonl");
        fs::write(&p, s).unwrap();
        let t = read_card_tail(&p, None, Flavour::Core, zone()).unwrap();
        assert_eq!(
            t.calls.len(),
            CALLS,
            "the 40 newest calls, blob lines or not"
        );
        assert_eq!(t.calls.last().map(|c| c.id.as_str()), Some("toolu_44"));
        assert_eq!(t.calls[0].id, "toolu_5");
    }

    #[test]
    fn a_missing_file_is_not_kept_and_the_cache_holds_at_most_kept() {
        let d = dir("tail-cache-cap");
        let c = TailCache::default();
        assert_eq!(
            c.read(&d.join("none.jsonl"), None, Flavour::Core, zone())
                .unwrap(),
            CardTail::default()
        );
        assert!(c.kept.lock().unwrap().is_empty());
        for i in 0..KEPT + 3 {
            let p = d.join(format!("{i}.jsonl"));
            fs::write(&p, said(&format!("n{i}")) + "\n").unwrap();
            assert_eq!(reply(&c, &p), Some(format!("n{i}")));
        }
        let kept = c.kept.lock().unwrap();
        assert_eq!(kept.len(), KEPT);
        assert!(kept[0].path.ends_with("3.jsonl"), "the oldest went first");
    }

    /// `n` turns: a typed prompt `p<i>` and its reply `a<i>`.
    fn chat(n: usize) -> String {
        (1..=n)
            .map(|i| {
                format!(
                    r#"{{"type":"user","origin":{{"kind":"human"}},"timestamp":"2026-11-28T01:00:00.000Z","message":{{"role":"user","content":"p{i}"}}}}"#
                ) + "\n"
                    + &said(&format!("a{i}"))
                    + "\n"
            })
            .collect()
    }

    #[test]
    fn an_older_page_is_kept_by_its_offset_and_a_grown_file_keeps_it() {
        let p = dir("tail-pages").join("a.jsonl");
        fs::write(&p, chat(30)).unwrap();
        let c = TailCache::default();
        let t = c.read(&p, None, Flavour::Core, zone()).unwrap();
        let first = c.page(&p, t.edge, Flavour::Core, zone()).unwrap();
        assert_eq!(first.talk.len(), OLDER);
        assert_eq!(c.pages.lock().unwrap().len(), 1);
        // what is kept is what a hit gives: marked, it shows
        c.pages.lock().unwrap()[0].page.talk[0].text = "kept".into();
        assert_eq!(
            c.page(&p, t.edge, Flavour::Core, zone()).unwrap().talk[0].text,
            "kept"
        );
        // the chat grows: what is before the edge is what it was
        let mut more = fs::read(&p).unwrap();
        more.extend_from_slice(chat(3).as_bytes());
        fs::write(&p, more).unwrap();
        assert_eq!(
            c.page(&p, t.edge, Flavour::Core, zone()).unwrap().talk[0].text,
            "kept",
            "a grown file keeps its pages"
        );
        // the pages chained, and the chain kept for the same ask
        let two = c.older(&p, t.edge, 2, Flavour::Core, zone()).unwrap();
        assert_eq!(two.talk.len(), 2 * OLDER);
        c.chain.lock().unwrap().as_mut().unwrap().page.talk.clear();
        assert!(
            c.older(&p, t.edge, 2, Flavour::Core, zone())
                .unwrap()
                .talk
                .is_empty(),
            "the same ask: the kept chain"
        );
        assert_eq!(
            c.older(&p, t.edge, 1, Flavour::Core, zone())
                .unwrap()
                .talk
                .len(),
            OLDER,
            "another count is read again"
        );
        // a file cut below the page's end: an error, and nothing kept
        let kept = c.pages.lock().unwrap().len();
        fs::write(&p, chat(2)).unwrap();
        assert!(c.page(&p, t.edge, Flavour::Core, zone()).is_err());
        assert_eq!(c.pages.lock().unwrap().len(), kept);
        // at most KEPT_PAGES, the one used longest ago first out
        let body = chat(400);
        fs::write(&p, &body).unwrap();
        let ats: Vec<u64> = std::iter::once(0)
            .chain(body.match_indices('\n').map(|(i, _)| i as u64 + 1))
            .skip(20)
            .take(KEPT_PAGES + 4)
            .collect();
        let c = TailCache::default();
        for at in &ats {
            let edge = Edge {
                at: *at,
                ..Edge::default()
            };
            c.page(&p, edge, Flavour::Core, zone()).unwrap();
        }
        let kept = c.pages.lock().unwrap();
        assert_eq!(kept.len(), KEPT_PAGES);
        assert_eq!(kept[0].edge.at, ats[4], "the oldest went first");
    }
}
