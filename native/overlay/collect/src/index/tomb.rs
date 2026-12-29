//! The tombstones: data/rewritten.txt remembers a chat that was deleted,
//! because the window writes some of them back, and the next sync takes such a
//! file again while it is still a stub.
//!
//! The file is read and written as bytes. Windows PowerShell 5.1's
//! `Add-Content` wrote it in the ANSI code page and a line a build wrote so
//! holds a Korean path no UTF-8 decode returns: each line is decoded only to
//! be looked at (as UTF-8, or as the ANSI code page where it is none and the
//! file has no mark, as 5.1 reads it), and what is kept goes back exactly as
//! it lay, with the file's own byte-order mark or none.
//!
//! Only the roots a sync names are known here (claude, codex, gemini,
//! copilotcli, Antigravity's two stores, and VS Code Copilot's where that is
//! asked): a line under any other root is kept for a sync that reads it,
//! where PowerShell would look into the chat.
//! The ghost watch ([Start-ChatGhostWatch](src/shell.ps1)) is a shell's state
//! and is no business of a sync in the console.

use super::{claude, codex, copilot};
use chatq_core::time::{Flavour, Instant, Zone, parse_text};
use chrono::Duration;
use std::fs;
use std::path::Path;

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// How long a deletion is watched for.
const DAYS: i64 = 7;

/// `$line -split "`t", 2` of a line, its stamp and its path.
fn split_line(line: &str) -> Option<(&str, &str)> {
    line.split_once('\t')
}

/// The lines of `Get-Content`: a CRLF, an LF or a lone CR ends one, and an
/// ending at the end of the text begins none.
fn lines(body: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < body.len() {
        match body[i] {
            b'\n' => {
                out.push(&body[start..i]);
                i += 1;
                start = i;
            }
            b'\r' => {
                out.push(&body[start..i]);
                i += 1;
                if body.get(i) == Some(&b'\n') {
                    i += 1;
                }
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < body.len() {
        out.push(&body[start..]);
    }
    out
}

/// `-eq` on one character as `StartsWith(_, OrdinalIgnoreCase)` folds it: by
/// its upper case where that is one character.
fn fold(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// `$path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase)`
fn under(path: &str, root: &str) -> bool {
    let mut p = path.chars();
    !root.is_empty()
        && root
            .chars()
            .all(|r| p.next().is_some_and(|c| fold(c) == fold(r)))
}

#[derive(Clone, Copy)]
enum Prov {
    Claude,
    Codex,
    /// gemini and copilotcli: no `IsEmpty`, so a file that is there ends its
    /// line
    NoStub,
    /// VS Code's Copilot Chat
    Copilot,
}

/// The text of `kept` as the file holds it: the mark if it had one, every
/// line ended with a CRLF as the tombstone's writer ends them.
fn render(kept: &[&[u8]], bom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if bom {
        out.extend_from_slice(BOM);
    }
    for l in kept {
        out.extend_from_slice(l);
        out.extend_from_slice(b"\r\n");
    }
    out
}

/// `Remove-Item -Force`: a read-only file goes too.
fn remove(path: &Path) {
    if fs::remove_file(path).is_err()
        && let Ok(md) = fs::metadata(path)
    {
        let mut perm = md.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        let _ = fs::set_permissions(path, perm);
        let _ = fs::remove_file(path);
    }
}

/// The tombstones cleared: a line is dropped for no tab, a stamp that is no
/// time, an age over 7 days, or a file that has real content now; a stub
/// under the claude or codex root is deleted, its line kept. `no_stub` is the
/// gemini, copilotcli and Antigravity roots, under which no chat is a stub.
/// Returns how many chats were taken back. The file is rewritten only when its lines
/// changed, and deleted when none is left.
#[allow(clippy::too_many_arguments)]
pub(super) fn clear(
    tomb: &Path,
    claude_root: &Path,
    codex_root: &Path,
    no_stub: &[&Path],
    copilot_root: Option<&Path>,
    now: Instant,
    zone: Zone,
    fl: Flavour,
) -> usize {
    // a missing file is no work; one that will not read is left as it is
    let Ok(bytes) = fs::read(tomb) else { return 0 };
    // a UTF-16 file is none this tool wrote
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        return 0;
    }
    let bom = bytes.starts_with(BOM);
    let body = if bom { &bytes[BOM.len()..] } else { &bytes[..] };
    let (claude_root, codex_root) = (claude_root.to_string_lossy(), codex_root.to_string_lossy());
    let no_stub: Vec<_> = no_stub.iter().map(|r| r.to_string_lossy()).collect();
    let copilot_root = copilot_root.map(|r| r.to_string_lossy());
    let cutoff = zone.wall(now) - Duration::days(DAYS);
    let mut kept: Vec<&[u8]> = Vec::new();
    let mut took = 0;
    for raw in lines(body) {
        let text = match std::str::from_utf8(raw) {
            Ok(t) => t.to_string(),
            Err(_) if bom => String::from_utf8_lossy(raw).into_owned(),
            Err(_) => crate::sys::ansi_text(raw),
        };
        let Some((stamp, path)) = split_line(&text) else {
            continue;
        };
        let Some(when) = parse_text(stamp, fl) else {
            continue;
        };
        // long gone, stop watching it
        if zone.wall(when) < cutoff {
            continue;
        }
        let p = Path::new(path);
        if p.exists() {
            let prov = if under(path, &claude_root) {
                Some(Prov::Claude)
            } else if under(path, &codex_root) {
                Some(Prov::Codex)
            } else if no_stub.iter().any(|r| under(path, r)) {
                Some(Prov::NoStub)
            } else if copilot_root.as_deref().is_some_and(|r| under(path, r)) {
                Some(Prov::Copilot)
            } else {
                None
            };
            let len = fs::metadata(p)
                .ok()
                .and_then(|m| i64::try_from(m.len()).ok());
            // under no root this sync knows, or not to be looked at: kept
            if let (Some(prov), Some(len)) = (prov, len) {
                let stub = match prov {
                    Prov::Claude => claude::is_empty(p, len, fl),
                    Prov::Codex => codex::is_empty(p, len, fl),
                    Prov::NoStub => false,
                    Prov::Copilot => copilot::is_empty(p, len, fl),
                };
                if stub {
                    remove(p);
                    if !p.exists() {
                        took += 1;
                    }
                } else {
                    // it has real content now: leave it, drop the line
                    continue;
                }
            }
        }
        kept.push(raw);
    }
    if kept.is_empty() {
        let _ = fs::remove_file(tomb);
        return took;
    }
    let out = render(&kept, bom);
    if out != bytes {
        let mut tmp = tomb.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = Path::new(&tmp);
        if fs::write(tmp, &out)
            .and_then(|()| fs::rename(tmp, tomb))
            .is_err()
        {
            let _ = fs::remove_file(tmp);
        }
    }
    took
}

/// `path` as the tombstone's comparison reads it: `/` as `\`, and the case
/// folded as [under] folds it (PowerShell's `-ne` is case-blind).
fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").chars().map(fold).collect::<Vec<_>>();
    norm(a) == norm(b)
}

/// One tombstone removed: every line of the file that names
/// `path` goes, before a restored chat moves back, or a ghost watch in some
/// open shell takes the file for a stub and deletes it. The other lines stay
/// as they lay (read as bytes, with the file's own mark or none, each ended
/// with a CRLF), and a file left with no line is deleted. The file is
/// rewritten only when a line went. Returns how many lines went.
pub(super) fn forget(tomb: &Path, path: &Path) -> usize {
    let Ok(bytes) = fs::read(tomb) else { return 0 };
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        return 0;
    }
    let bom = bytes.starts_with(BOM);
    let body = if bom { &bytes[BOM.len()..] } else { &bytes[..] };
    let want = path.to_string_lossy();
    let mut kept: Vec<&[u8]> = Vec::new();
    let mut dropped = 0;
    for raw in lines(body) {
        let text = match std::str::from_utf8(raw) {
            Ok(t) => t.to_string(),
            Err(_) if bom => String::from_utf8_lossy(raw).into_owned(),
            Err(_) => crate::sys::ansi_text(raw),
        };
        if split_line(&text).is_some_and(|(_, p)| same_path(p, &want)) {
            dropped += 1;
        } else {
            kept.push(raw);
        }
    }
    if dropped == 0 {
        return 0;
    }
    if kept.is_empty() {
        remove(tomb);
        return dropped;
    }
    let mut tmp = tomb.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = Path::new(&tmp);
    if fs::write(tmp, render(&kept, bom))
        .and_then(|()| fs::rename(tmp, tomb))
        .is_err()
    {
        let _ = fs::remove_file(tmp);
        return 0;
    }
    dropped
}

#[cfg(test)]
mod tests {
    use super::super::testkit::Sandbox;
    use super::*;
    use chatq_core::time::stamp_in;
    use chrono::{FixedOffset, TimeZone, Utc};

    const ID: &str = "11111111-2222-3333-4444-555555555555";

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("offset"))
    }

    fn now() -> Instant {
        Utc.with_ymd_and_hms(2026, 12, 1, 3, 0, 0)
            .single()
            .expect("time")
    }

    /// a tombstone line for `path`, `days` before now
    fn line(days: i64, path: &Path) -> String {
        format!(
            "{}\t{}",
            stamp_in(now() - Duration::days(days), zone()),
            path.display()
        )
    }

    fn run(sb: &Sandbox) -> usize {
        clear(
            &sb.root.join("data").join("rewritten.txt"),
            &sb.claude.join("projects"),
            &sb.codex.join("sessions"),
            &[
                &sb.homes().gemini.join("tmp"),
                &sb.homes().copilot.join("session-state"),
                &sb.homes().gemini.join("antigravity-cli").join("brain"),
                &sb.homes().gemini.join("antigravity").join("brain"),
            ],
            None,
            now(),
            zone(),
            Flavour::Desktop,
        )
    }

    fn tomb(sb: &Sandbox) -> std::path::PathBuf {
        sb.root.join("data").join("rewritten.txt")
    }

    #[test]
    fn lines_split_as_get_content_splits_them() {
        assert_eq!(lines(b"a\r\nb\nc\rd"), [&b"a"[..], b"b", b"c", b"d"]);
        assert_eq!(lines(b"a\r\n\r\nb\r\n"), [&b"a"[..], b"", b"b"]);
        assert!(lines(b"").is_empty());
        assert_eq!(render(&[b"a", b"b"], true), b"\xEF\xBB\xBFa\r\nb\r\n");
        assert_eq!(render(&[b"a"], false), b"a\r\n");
    }

    #[test]
    fn a_root_is_a_prefix_in_any_case() {
        assert!(under(
            r"C:\Users\Me\.claude\projects\x\a.jsonl",
            r"c:\users\me\.CLAUDE\projects"
        ));
        assert!(!under(r"C:\other\a.jsonl", r"C:\Users"));
        assert!(!under("", "x"));
        assert!(!under("a", ""));
    }

    #[test]
    fn a_stub_is_taken_and_its_line_kept_and_real_content_ends_the_line() {
        let sb = Sandbox::new("tomb-stub");
        let proj = sb.claude.join("projects").join("slug");
        let (ghost, chat) = (proj.join(format!("{ID}.jsonl")), proj.join("real.jsonl"));
        let rollout = sb.codex.join("sessions").join("r.jsonl");
        sb.put(&ghost, "{\"type\":\"mode\"}\n");
        sb.put(
            &chat,
            "{\"type\":\"user\",\"message\":{\"content\":\"hi\"}}\n",
        );
        sb.put(&rollout, "{\"payload\":{\"cwd\":\"x\"}}\n");
        let missing = proj.join("gone.jsonl");
        let text = [
            line(1, &ghost),
            line(1, &chat),
            line(2, &rollout),
            line(1, &missing),
        ]
        .join("\r\n");
        sb.put(&tomb(&sb), &format!("\u{FEFF}{text}\r\n"));
        assert_eq!(run(&sb), 2);
        assert!(!ghost.exists() && !rollout.exists());
        assert!(chat.exists());
        let left = std::fs::read_to_string(tomb(&sb)).expect("kept");
        assert_eq!(
            left,
            format!(
                "\u{FEFF}{}\r\n{}\r\n{}\r\n",
                line(1, &ghost),
                line(2, &rollout),
                line(1, &missing)
            )
        );
        // a second run finds nothing to take and writes the same bytes
        assert_eq!(run(&sb), 0);
        assert_eq!(std::fs::read_to_string(tomb(&sb)).expect("kept"), left);
    }

    #[test]
    fn a_line_with_no_tab_a_bad_stamp_or_a_week_is_dropped() {
        let sb = Sandbox::new("tomb-drop");
        let missing = sb.claude.join("projects").join("s").join("gone.jsonl");
        let text = [
            line(0, &missing),
            line(8, &missing),
            "no tab here".to_string(),
            format!("not a time\t{}", missing.display()),
            String::new(),
            line(6, &missing),
        ]
        .join("\n");
        sb.put(&tomb(&sb), &text);
        assert_eq!(run(&sb), 0);
        // no mark stays none, and the ends are CRLF
        assert_eq!(
            std::fs::read(tomb(&sb)).expect("kept"),
            format!("{}\r\n{}\r\n", line(0, &missing), line(6, &missing)).as_bytes()
        );
    }

    #[test]
    fn a_line_under_another_root_is_kept_and_the_ansi_bytes_stay() {
        let sb = Sandbox::new("tomb-other");
        // a VS Code Copilot chat: its root is not known here
        let other = sb
            .root
            .join("workspaceStorage")
            .join("w")
            .join("chatSessions")
            .join("s.json");
        sb.put(&other, "{\"requests\":[]}");
        let mut ansi = line(1, Path::new(r"D:\x")).into_bytes();
        // a Korean name as code page 949 writes it: no UTF-8
        ansi.extend_from_slice(b"\\\xC7\xD1\xB1\xDB.jsonl");
        let mut bytes = line(1, &other).into_bytes();
        bytes.extend_from_slice(b"\r\n");
        bytes.extend_from_slice(&ansi);
        bytes.extend_from_slice(b"\r\n");
        sb.put_bytes(&tomb(&sb), &bytes);
        assert_eq!(run(&sb), 0);
        assert!(other.exists());
        // nothing changed: the same bytes
        assert_eq!(std::fs::read(tomb(&sb)).expect("kept"), bytes);
    }

    #[test]
    fn a_gemini_or_copilot_cli_chat_that_is_there_ends_its_line() {
        let sb = Sandbox::new("tomb-nostub");
        let gemini = sb.homes().gemini.join("tmp").join("p").join("chats");
        let copilot = sb.homes().copilot.join("session-state");
        let (g, c) = (
            gemini.join("session-a.jsonl"),
            copilot.join(ID).join("events.jsonl"),
        );
        // nothing a claude or codex stub test would call a chat: still left
        sb.put(&g, "{}\n");
        sb.put(&c, "{}\n");
        // chatrm writes a line for an Antigravity chat it deleted through agy:
        // one that is back ends it, in either store
        let agy = ["antigravity-cli", "antigravity"].map(|store| {
            let mut p = sb.homes().gemini.join(store).join("brain").join(ID);
            p.extend([".system_generated", "logs", "transcript.jsonl"]);
            sb.put(&p, "{}\n");
            p
        });
        let gone = gemini.join("session-b.jsonl");
        let text = [
            line(1, &g),
            line(1, &c),
            line(1, &agy[0]),
            line(1, &agy[1]),
            line(1, &gone),
        ]
        .join("\r\n");
        sb.put(&tomb(&sb), &format!("{text}\r\n"));
        assert_eq!(run(&sb), 0);
        assert!(g.exists() && c.exists() && agy.iter().all(|p| p.exists()));
        assert_eq!(
            std::fs::read_to_string(tomb(&sb)).expect("kept"),
            format!("{}\r\n", line(1, &gone))
        );
    }

    /// A stub with a Korean name under the claude root, its line as 5.1's
    /// `Add-Content` writes it (code page 949, no mark): taken, the line kept
    /// as it lay. Only where the machine's ANSI page is 949.
    #[cfg(windows)]
    #[test]
    fn a_line_in_the_ansi_code_page_finds_its_stub() {
        if crate::sys::ansi_text(b"\xC7\xD1\xB1\xDB") != "\u{D55C}\u{AE00}" {
            return;
        }
        let sb = Sandbox::new("tomb-ansi");
        let dir = sb.claude.join("projects").join("slug");
        let stub = dir.join("\u{D55C}\u{AE00}.jsonl");
        sb.put(&stub, "{\"type\":\"mode\"}\n");
        let mut bytes = line(1, &dir).into_bytes();
        bytes.extend_from_slice(b"\\\xC7\xD1\xB1\xDB.jsonl\r\n");
        sb.put_bytes(&tomb(&sb), &bytes);
        assert_eq!(run(&sb), 1);
        assert!(!stub.exists());
        assert_eq!(std::fs::read(tomb(&sb)).expect("kept"), bytes);
    }

    #[test]
    fn forget_tomb_drops_only_that_path_keeping_the_bytes() {
        let sb = Sandbox::new("tomb-forget");
        let proj = sb.claude.join("projects").join("slug");
        let (a, b) = (proj.join("a.jsonl"), proj.join("b.jsonl"));
        let data = sb.root.join("data");
        // a line in the ANSI code page stays as its bytes lay, whatever path
        // the others name
        let mut ansi = line(1, Path::new(r"D:\x")).into_bytes();
        ansi.extend_from_slice(b"\\\xC7\xD1\xB1\xDB.jsonl");
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        for l in [
            line(1, &a).into_bytes(),
            ansi.clone(),
            b"no tab here".to_vec(),
            line(2, &b).into_bytes(),
            // the same path in another case and with `/`: PowerShell's -ne is
            // case-blind, and the path is the same file
            line(3, &a).to_uppercase().replace('\\', "/").into_bytes(),
        ] {
            bytes.extend_from_slice(&l);
            bytes.extend_from_slice(b"\r\n");
        }
        sb.put_bytes(&tomb(&sb), &bytes);
        assert_eq!(crate::index::forget_tomb(&data, &a), 2);
        let mut want = b"\xEF\xBB\xBF".to_vec();
        for l in [ansi, b"no tab here".to_vec(), line(2, &b).into_bytes()] {
            want.extend_from_slice(&l);
            want.extend_from_slice(b"\r\n");
        }
        assert_eq!(std::fs::read(tomb(&sb)).expect("kept"), want);
        // a path with no line is no work, and the bytes are the same
        assert_eq!(crate::index::forget_tomb(&data, &a), 0);
        assert_eq!(std::fs::read(tomb(&sb)).expect("kept"), want);
        assert_eq!(crate::index::forget_tomb(&data, &proj.join("c.jsonl")), 0);
        // the last line of the file going deletes the file, as PowerShell does
        sb.put(&tomb(&sb), &format!("{}\r\n", line(1, &a)));
        assert_eq!(crate::index::forget_tomb(&data, &a), 1);
        assert!(!tomb(&sb).exists());
        // no file is no work
        assert_eq!(crate::index::forget_tomb(&data, &a), 0);
    }

    #[test]
    fn no_line_left_deletes_the_file_and_no_file_is_no_work() {
        let sb = Sandbox::new("tomb-empty");
        assert_eq!(run(&sb), 0);
        assert!(!tomb(&sb).exists());
        sb.put(&tomb(&sb), "junk\r\n");
        assert_eq!(run(&sb), 0);
        assert!(!tomb(&sb).exists());
    }

    #[test]
    fn a_deleted_chat_is_off_the_board_for_2_minutes_or_till_it_is_brought_back() {
        use chatq_core::culture::Culture;
        use chatq_core::paths::Paths;
        use chatq_core::phoneboard::{Build, Source, build};
        let sb = Sandbox::new("tomb-board");
        let p = Paths::new(&sb.root.to_string_lossy());
        let chat = sb
            .claude
            .join("projects")
            .join("slug")
            .join(format!("{ID}.jsonl"));
        let listed = || {
            let out = build(Build {
                paths: &p,
                snap: serde_json::json!({ "rows": [{ "key": format!("s:{ID}"), "kind": "session",
                    "chat": "idle", "status": "idle", "sessionId": ID, "title": "Parser",
                    "project": "proj", "cwd": r"D:\work\proj" }], "recent": [] }),
                source: Source::Overlay,
                jobs: &[],
                blocks: &[],
                reserve: &[],
                spare: &[],
                slots: 1,
                claude_home: &sb.claude,
                user_home: &sb.root,
                links: false,
                alive: &|_| false,
                now: now(),
                fl: Flavour::Desktop,
                zone: zone(),
                culture: &Culture::invariant(),
            })
            .expect("a board");
            out.body["open"].as_array().expect("open").len()
        };
        let deleted = |secs: i64| {
            let at = stamp_in(now() - Duration::seconds(secs), zone());
            sb.put(&tomb(&sb), &format!("{at}\t{}\r\n", chat.display()));
        };
        deleted(30);
        assert_eq!(listed(), 0, "just deleted");
        deleted(150);
        assert_eq!(listed(), 1, "past 2 minutes");
        deleted(30);
        assert_eq!(forget(&tomb(&sb), &chat), 1);
        assert_eq!(listed(), 1, "brought back");
    }
}
