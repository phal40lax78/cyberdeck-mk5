//! `install-finish`: what [chatinstall](src/discoverability.ps1) does past
//! the shell's own half (the profile line, Unblock-File): the version line,
//! the index for Tab, the CLIs found, and what runs moved onto this copy.

use super::{find, menu, queue, rows};
use crate::out::{self, Colour};
use crate::req::Request;
use crate::words::overlay;
use chatq_core::{clifind, fsx};
use chatq_overlay_collect::host::launch;
use chatq_overlay_collect::paths;
use std::path::Path;

pub fn run(r: &Request) -> i32 {
    let Some(ctx) = rows::Ctx::of(r) else {
        return 1;
    };
    let p = r.paths();
    let ours = r.loader.as_str();
    let data = Path::new(&p.data);
    // read before anything is written: data/ outlives the scripts an update
    // overwrites, so this is the only trace of which copy was here before
    let stamp_file = data.join("version.txt");
    let was = std::fs::read_to_string(&stamp_file)
        .ok()
        .and_then(|t| {
            t.trim_start_matches('\u{FEFF}')
                .lines()
                .next()
                .map(|l| l.trim().to_string())
        })
        .filter(|s| !s.is_empty());
    let built = std::fs::read_to_string(data.join("build.json"))
        .map(|t| menu::build_stamp(&t, ours, r.flavour(), chatq_core::time::Zone::Local))
        .unwrap_or_default();
    for (line, colour) in version_lines(was.as_deref(), ours, &built) {
        out::say(&line, colour);
    }

    // Tab reads the index and never builds it
    let index = data.join("chat-index.csv");
    if !index.exists() {
        out::say(
            "    building the index for Tab completion (~30s)...",
            Colour::DarkGray,
        );
        let done = rows::sync_said(&ctx, &[], false);
        let (line, colour) = index_line(done.rows.len(), done.save_error.is_some());
        out::say(&line, colour);
    }

    let env = clifind::Env::process(&paths::user_home(), &ctx.homes.claude);
    cli_lines(&env);

    // the user asking for it again is one of what ends the strike fuse
    let q = queue::Ctx::new(r);
    if let Err(e) = chatq_core::launch::clear_fuse(&q.p) {
        out::say(
            &format!(
                "    the watcher's strike fuse could not be cleared - {}",
                e.kind()
            ),
            Colour::Yellow,
        );
    }
    if !r.flag("NoRestart") {
        match overlay::restart_to(&p, ours) {
            Ok((watcher, panel)) => {
                for line in restart_lines(watcher, panel, q.slots()) {
                    out::say(&line, Colour::DarkGray);
                }
            }
            Err(e) => out::say(
                &format!("    what runs was not restarted - {e}"),
                Colour::Yellow,
            ),
        }
    }

    // the VSIX and install.ps1 put the overlay there before this runs; where
    // neither did, say so now rather than leave one that never appears
    if cfg!(windows) && launch::wanted(&overlay::overlay_paths(&p)).is_none() {
        out::say(
            &format!("    no overlay on this PC for {ours} - there is no chatq-overlay.exe for it"),
            Colour::Yellow,
        );
        out::say(
            &format!("      {}", overlay::missing(&p, ours).1),
            Colour::DarkGray,
        );
    }

    // last, so a run that ended earlier leaves the old stamp and the next one
    // still says the real change. As Set-Content -Encoding UTF8 writes it
    let bom = if r.core { "" } else { "\u{FEFF}" };
    let end = if cfg!(windows) { "\r\n" } else { "\n" };
    let _ = fsx::save_text(&stamp_file, &format!("{bom}{ours}{end}"));
    0
}

/// Which of the two just happened, an update or the copy there already.
fn version_lines(was: Option<&str>, ours: &str, built: &str) -> Vec<(String, Colour)> {
    let tag = if built.is_empty() {
        String::new()
    } else {
        format!(" ({built})")
    };
    let Some(was) = was else {
        return vec![(format!("    version {ours}{tag}"), Colour::DarkGray)];
    };
    if was == ours {
        return vec![(
            format!("    version {ours} - unchanged{tag}"),
            Colour::DarkGray,
        )];
    }
    // one that will not parse reads as a change, never as unchanged
    let newer = matches!(
        (clifind::parse_version(was), clifind::parse_version(ours)),
        (Some(a), Some(b)) if clifind::cmp_version(&a, &b).is_gt()
    );
    if newer {
        vec![
            (
                format!("    DOWNGRADED {was} -> {ours}{tag}"),
                Colour::Yellow,
            ),
            (
                "    an older copy just overwrote a newer one".to_string(),
                Colour::Yellow,
            ),
        ]
    } else {
        vec![(format!("    updated {was} -> {ours}{tag}"), Colour::Green)]
    }
}

/// What became of the index a first install builds; no chat yet is no failure,
/// though nothing is written then.
fn index_line(chats: usize, failed: bool) -> (String, Colour) {
    if failed {
        return (
            "    could not build it - run chatindex when convenient".into(),
            Colour::Yellow,
        );
    }
    let s = if chats == 1 { "" } else { "s" };
    (format!("    indexed {chats} chat{s}"), Colour::DarkGray)
}

/// Each CLI chatq runs: its version and where it came from, since which of
/// two installs runs the jobs is otherwise invisible.
fn cli_lines(env: &clifind::Env) {
    let mut any = false;
    for (name, shown) in [
        ("claude", "claude"),
        ("codex", "codex"),
        ("antigravity", "agy"),
        ("copilotcli", "copilot"),
    ] {
        let [path, ver, from, warn] = find::cli_report(name, env);
        let Some(path) = path.as_str() else {
            continue;
        };
        any = true;
        let ver = ver.as_str().unwrap_or("(version unknown)");
        let from = from.as_str().unwrap_or("");
        out::say(&format!("    {shown} {ver} - {from}"), Colour::DarkGray);
        out::say(&format!("      {path}"), Colour::DarkGray);
        if let Some(w) = warn.as_str() {
            out::say(&format!("    {w}"), Colour::Yellow);
        }
    }
    if !any {
        out::say(
            "    no claude, codex, agy or copilot CLI found - chatq needs one, or CHATQ_CLAUDE / CHATQ_CODEX / CHATQ_ANTIGRAVITY / CHATQ_COPILOTCLI",
            Colour::Yellow,
        );
    }
}

/// What to say of [overlay::restart_to]'s answers.
fn restart_lines(watcher: &str, panel: &str, slots: u32) -> Vec<String> {
    let mut lines = Vec::new();
    let after = if slots > 1 {
        "the jobs it is running"
    } else {
        "its current job"
    };
    match watcher {
        "asked" => lines.push(format!(
            "    the running watcher switches to this copy after {after}"
        )),
        "newer" => lines.push("    the running watcher is a newer copy, so it is left".to_string()),
        _ => {}
    }
    match panel {
        "asked" => lines.push("    the overlay restarts on this copy".to_string()),
        "newer" => lines.push("    the running overlay is a newer copy, so it is left".to_string()),
        _ => {}
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cli_lines_say_version_source_path_and_warning() {
        use crate::out::capture;
        let home = find::fake::home("install-cli-lines");
        let env = find::fake::env(&home);
        find::fake::bundled_codex(&home);
        let on = find::fake::cli(&home.join("onpath"), "codex", "codex-cli 0.150.0");
        capture::start();
        cli_lines(&env);
        let text = capture::take();
        assert!(text.contains("    codex 0.150.0 - on PATH"), "{text}");
        let on = on.to_string_lossy().to_lowercase();
        assert!(text.to_lowercase().contains(&on), "{text}");
        assert!(
            text.contains("the codex on PATH (0.150.0) is older than"),
            "{text}"
        );
    }

    #[test]
    fn no_chat_to_index_is_no_failure() {
        let said = |n, failed| index_line(n, failed).0.trim().to_string();
        assert_eq!(said(0, false), "indexed 0 chats");
        assert_eq!(said(1, false), "indexed 1 chat");
        assert_eq!(
            said(3, true),
            "could not build it - run chatindex when convenient"
        );
    }

    #[test]
    fn the_version_line_says_which_way_it_went() {
        let said = |was| {
            version_lines(was, "1.2.3", "")
                .into_iter()
                .map(|(l, _)| l.trim().to_string())
                .collect::<Vec<_>>()
                .join(" / ")
        };
        assert_eq!(said(None), "version 1.2.3");
        assert_eq!(said(Some("1.2.3")), "version 1.2.3 - unchanged");
        assert_eq!(said(Some("1.2.2")), "updated 1.2.2 -> 1.2.3");
        assert_eq!(said(Some("junk")), "updated junk -> 1.2.3");
        assert_eq!(
            said(Some("1.10.0")),
            "DOWNGRADED 1.10.0 -> 1.2.3 / an older copy just overwrote a newer one"
        );
        assert_eq!(restart_lines("newer", "not running", 1).len(), 1);
    }
}
