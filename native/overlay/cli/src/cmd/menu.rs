//! chat, the cheat sheet of the chat commands.

use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::paths::join;
use chatq_core::time::{Flavour, Zone, parse_text};
use serde_json::Value;

const FIND: [&str; 11] = [
    "  chatfind \"text\"        find chats by title or message",
    "  chatdigest [-Since 12h]  what each chat did since then, in one screen",
    "  chatchanges [\"title\"] [-Turns 5]  the files each turn of a chat changed",
    "  chatusage [-Days 7] [-ByProject]  tokens and turns per day, from the transcripts",
    "  chatcache [-AllProjects]  which chats' prompt cache is still warm, and for how long",
    "  chatrm <id> | \"title\"  delete a chat",
    "  chatarchive ...        put it away instead; chatrestore brings it back",
    "  chatarchive -OlderThan 25   archive chats before Claude Code's 30-day cleanup",
    "  chatclean              delete ghost chats, list hidden ones again",
    "  chatproviders          which tools were found, and where",
    "  chatindex              rebuild the tab-completion index",
];

const QUEUE: [&str; 13] = [
    "  chatq \"title\" [-Prompt s]  queue a prompt for that chat",
    "  chatq \"title\" -Prompt s -Every 2h|daily 09:00|weekdays 09:00  repeat it on a schedule",
    "  chatq \"title\" -Prompt s -WhenSpare [30]  run it only in the 5h window's last minutes, if quota is left",
    "  chatq -Checkpoint 90|off  near the usage limit, chats at work write a handoff note the continue quotes",
    "  chatq -LiveIn all|none|codex,...  which of Antigravity, Codex and Copilot CLI take a prompt into an open chat",
    "  chatprompts [-Save n t]  saved prompts; chatq \"title\" -Use n sends one",
    "  chatqlist [-Board]     what is queued, when it sends, what ran",
    "  chatq -New \"folder\" -Worktree [-Prompt s]  a new chat on a branch of its own, in a worktree beside the repo",
    "  chatqrm / chatqrun     drop a job / requeue one, or -Now",
    "  chatqrm -Worktrees     remove the clean worktrees of finished jobs",
    "  chatqlog / chatnotify  what a run did / phone alerts",
    "  chatnotify -Setup      phone alerts and replies from the phone, in a window",
    "  chatnotify -Pair -Qr   pair the phone by its camera: a QR code in this console",
];

const RUNNING: [&str; 11] = [
    "  chatrun \"cmd\" [-Name n]  a long command that outlives the chat; chatruns lists, -Wait n / -Stop n (not chatqrun, which starts the queue)",
    "  cyberdeck                  every open chat and live usage, always on top",
    "  cyberdeck -Print           the same, once, in this console",
    "  cyberdeck -Theme           dark, light, system or vscode; -Opacity 85",
    "  cyberdeck -Rows            1 to 30 chats shown",
    "  cyberdeck -UsageView       lines, or bars with reset countdowns (-Print)",
    "  cyberdeck -Compact         on: no prompt lines (-Print); -ChipDelay 400 ms",
    "  cyberdeck -Recent          0 to 20 chats not open listed under them",
    "  cyberdeck -ServiceStatus on|off  a badge when Claude Code or Codex is down on its status page",
    "  chatconsole            write, queue and continue chats in a window",
    "",
];

const SETUP: [&str; 3] = [
    "  chatinstall            load these in every new shell (once)",
    "  chatuninstall [-All]   undo that; -All removes the folder too",
    "  chatdoctor             check the install: what is wrong and how to fix it",
];

const TAB: [&str; 3] = [
    "  Tab fills in the argument: type any part of a title, no quotes needed",
    "  -Provider claude|copilot|codex|gemini|antigravity|copilotcli   -Deep   -All   -AllProjects   -Force",
    "  Get-Help chatfind -Full           full help, examples and notes",
];

/// [Get-ChatBuildStamp](src/discoverability.ps1): where this copy was built
/// from, by data/build.json; '' for none, or one of another version.
pub(super) fn build_stamp(text: &str, version: &str, fl: Flavour, zone: Zone) -> String {
    let Ok(b) = serde_json::from_str::<Value>(text.trim_start_matches('\u{FEFF}')) else {
        return String::new();
    };
    let commit = b["commit"].as_str().unwrap_or("");
    if b["version"].as_str() != Some(version)
        || commit.len() < 7
        || !commit.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return String::new();
    }
    let sha = &commit[..7];
    match b["dirty"].as_bool() {
        Some(false) => return format!("commit {sha}"),
        Some(true) => {}
        None => return String::new(),
    }
    let mut said = format!("working tree {sha}");
    if let Some(n) = b["changed"].as_i64() {
        said += &format!(" + {n} changed");
    }
    if let Some(at) = b["built"].as_str().and_then(|s| parse_text(s, fl)) {
        said += &format!(", {}", zone.wall(at).format("%-d %b %H:%M"));
    }
    said
}

pub fn run(r: &Request) -> i32 {
    let block = |lines: &[&str], colour| {
        for l in lines {
            out::say(l, colour);
        }
    };
    out::line("");
    out::say("  find and delete", Colour::DarkGray);
    block(&FIND, Colour::Cyan);
    out::line("");
    out::say(
        "  queue prompts for when the usage limit resets",
        Colour::DarkGray,
    );
    block(&QUEUE, Colour::Cyan);
    out::line("");
    out::say("  see what is running", Colour::DarkGray);
    block(&RUNNING[..10], Colour::Cyan);
    out::line("");
    block(&SETUP, Colour::DarkGray);
    out::line("");
    block(&TAB, Colour::Plain);
    out::line("");
    let built = std::fs::read_to_string(join(&r.paths().data, "build.json"))
        .map(|t| build_stamp(&t, &r.loader, r.flavour(), Zone::Local))
        .unwrap_or_default();
    let built = if built.is_empty() {
        built
    } else {
        format!(" ({built})")
    };
    out::say(
        &format!("  Cyberdeck Mk.5 {}{built}", r.loader),
        Colour::DarkGray,
    );
    out::say(
        &format!("  {}", join(&r.root, "Chat-Session-Agent-Mk5.ps1")),
        Colour::DarkGray,
    );
    out::line("");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cheat_sheet_lists_the_qr_pairing() {
        assert!(QUEUE.iter().any(|l| l.contains("chatnotify -Pair -Qr")));
    }

    #[test]
    fn a_build_stamp_is_told_only_for_this_version() {
        let zone = Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap());
        let of = |t: &str| build_stamp(t, "1.2.3", Flavour::Desktop, zone);
        let dirty = r#"{"version":"1.2.3","commit":"0123456789ab","dirty":true,"changed":2,"built":"2026-11-02T03:04:00.000Z"}"#;
        assert_eq!(of(dirty), "working tree 0123456 + 2 changed, 2 Nov 12:04");
        assert_eq!(
            of(r#"{"version":"1.2.3","commit":"abcdef012","dirty":false}"#),
            "commit abcdef0"
        );
        assert_eq!(
            of(r#"{"version":"1.2.2","commit":"abcdef012","dirty":false}"#),
            ""
        );
        assert_eq!(
            of(r#"{"version":"1.2.3","commit":"abc","dirty":false}"#),
            ""
        );
        assert_eq!(of("not json"), "");
    }
}
