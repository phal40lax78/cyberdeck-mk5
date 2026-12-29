// `--chat-act`: the phone board's archive and delete of one Claude chat, for
// chatqd, which cannot link the collector. No window; the answer goes to
// `--out`:
//
//   --chat-act --format 1 --act delete|archive --data DIR --sid S --cwd C
//              --title T --home H --transcript P [--at MS] [--len N]
//              --out FILE
//
// `--format 1` comes first and the rest in any order. A flag's value is the
// next argument whatever it looks like: a chat's title may start with "--".
// The work and its checks are [remove::chatact] in the collector. The file
// is `{"ok","say","why"}`: `say` for the phone, `why` a fixed reason for
// replies.log. Exit codes: 0 the chat went; 1 it was kept, or `--out` could
// not be written (the caller then looks at the disk); 3 another format,
// nothing read or written; 64 bad usage.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::remove::chatact::{self, Ask};
use chatq_overlay_collect::remove::{RemoveEnv, RemoveSeams, binok, recycle};
use serde_json::json;

const FORMAT: &str = "1";
const KEPT: i32 = 1;
const OTHER_FORMAT: i32 = 3;
const USAGE: i32 = 64;

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first().is_some_and(|a| a == "--chat-act")
}

#[derive(Debug)]
struct Args {
    archive: bool,
    data: PathBuf,
    sid: String,
    cwd: String,
    title: String,
    home: PathBuf,
    transcript: PathBuf,
    since: Option<Instant>,
    since_len: Option<i64>,
    out: PathBuf,
}

/// The arguments after the exe; the Err is the exit code.
fn parse(argv: &[OsString]) -> Result<Args, i32> {
    let [_, flag, format, rest @ ..] = argv else {
        return Err(USAGE);
    };
    if flag != "--format" {
        return Err(USAGE);
    }
    // before the rest: a newer chatqd may pass what this exe has no name for
    if format != FORMAT {
        return Err(OTHER_FORMAT);
    }
    let (mut act, mut data, mut sid, mut cwd, mut title) = (None, None, None, None, None);
    let (mut home, mut transcript, mut at, mut len, mut out) = (None, None, None, None, None);
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let slot = match flag.to_str() {
            Some("--act") => &mut act,
            Some("--data") => &mut data,
            Some("--sid") => &mut sid,
            Some("--cwd") => &mut cwd,
            Some("--title") => &mut title,
            Some("--home") => &mut home,
            Some("--transcript") => &mut transcript,
            Some("--at") => &mut at,
            Some("--len") => &mut len,
            Some("--out") => &mut out,
            _ => return Err(USAGE),
        };
        *slot = Some(it.next().ok_or(USAGE)?.clone());
    }
    let word = |v: Option<OsString>| v.and_then(|v| v.into_string().ok()).ok_or(USAGE);
    let path = |v: Option<OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from).ok_or(USAGE);
    let number = |v: Option<OsString>| match v {
        None => Ok(None),
        Some(v) => v
            .to_str()
            .and_then(|s| s.parse::<i64>().ok())
            .map(Some)
            .ok_or(USAGE),
    };
    let archive = match word(act)?.as_str() {
        "archive" => true,
        "delete" => false,
        _ => return Err(USAGE),
    };
    let sid = word(sid)?;
    // it names files and folders
    if sid.is_empty()
        || !sid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(USAGE);
    }
    let since = match number(at)? {
        Some(ms) => Some(Instant::from_timestamp_millis(ms).ok_or(USAGE)?),
        None => None,
    };
    Ok(Args {
        archive,
        data: path(data)?,
        sid,
        cwd: word(cwd)?,
        title: word(title)?,
        home: path(home)?,
        transcript: path(transcript)?,
        since,
        since_len: number(len)?,
        out: path(out)?,
    })
}

/// The run over `seams` and `bin`: the exit code.
fn run(
    argv: &[OsString],
    seams: &RemoveSeams,
    bin: Arc<dyn Fn(&Path) -> bool + Send + Sync>,
) -> i32 {
    let a = match parse(argv) {
        Ok(a) => a,
        Err(code) => return code,
    };
    let env = RemoveEnv::new(&a.data, a.home, Flavour::Desktop, Zone::Local);
    let ask = Ask {
        archive: a.archive,
        sid: &a.sid,
        cwd: &a.cwd,
        title: &a.title,
        transcript: &a.transcript,
        since: a.since,
        since_len: a.since_len,
    };
    let o = chatact::run(&ask, &env, seams, bin);
    let text = json!({"ok": o.ok, "say": o.say, "why": o.why}).to_string();
    let written = chatq_core::fsx::save_text(&a.out, &text).is_ok();
    if o.ok && written { 0 } else { KEPT }
}

/// [run] on this machine. Nothing is printed, a panic's message included: it
/// could name a chat.
pub fn main(argv: &[OsString]) -> i32 {
    std::panic::set_hook(Box::new(|_| {}));
    let seams = RemoveSeams {
        bin: Arc::new(recycle::remove_kept),
        ..RemoveSeams::real()
    };
    run(argv, &seams, Arc::new(binok::takes))
}

#[cfg(test)]
mod tests;
