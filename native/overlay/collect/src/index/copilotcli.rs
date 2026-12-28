//! The copilotcli provider of [src/providers.ps1](src/providers.ps1): its
//! `Discover` and `Describe`, [Read-CopilotCliPrompt] and its rule of
//! [Test-ChatIndexRowCurrent] ([src/core.ps1](src/core.ps1)), over a
//! `.copilot` folder given to them (native/vectors/index-describe.json; a
//! whole sync's in index-sync.json). workspace.yaml is read by
//! [chatq_core::copilot::workspace].

use super::Rec;
use super::scan::{self, Found};
use crate::cutoff::ticks_of_instant;
use crate::types::Env;
use crate::words::format_title;
use chatq_core::autoscan::read::{is_noise_in, ne_word};
use chatq_core::copilot::workspace;
use chatq_core::json::ieq;
use chatq_core::live::index::IndexRow;
use chatq_core::live::transcript::is_listed_file;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript::{Rec as Line, member, net_trim, squash, step};
use std::path::Path;

/// `session-state/<id>/events.jsonl`: a folder whose name starts with a dot is
/// the CLI's own, and one without the file is no chat yet.
pub(super) fn discover(home: &Path) -> Vec<Found> {
    let root = home.join("session-state");
    scan::list(&root)
        .dirs
        .into_iter()
        .filter(|(name, _)| !name.starts_with('.'))
        .filter_map(|(name, _)| {
            let path = root.join(name).join("events.jsonl");
            // the file's own size and time, as Get-Item has them: a folder's
            // listing lags behind a file the CLI holds open
            let md = std::fs::metadata(&path).ok().filter(is_listed_file)?;
            let mtime = Instant::from(md.modified().ok()?);
            Some(Found {
                path,
                base: "events".to_string(),
                size: i64::try_from(md.len()).ok()?,
                ticks: ticks_of_instant(mtime),
                mtime,
            })
        })
        .collect()
}

/// Read-CopilotCliPrompt: a `user.message`'s `data.content`, never its
/// `transformedContent`, which has the CLI's own date line in front.
fn read_prompt(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    let mut rec = Line::parse(line.as_bytes(), fl, zone)?;
    let v = rec.v.clone();
    if ne_word(member(&v, "type").map(|(_, t)| t), "user.message") {
        return None;
    }
    let (d, data) = member(&v, "data")?;
    let (k, c) = member(data, "content")?;
    if !rec.is_string_at(&format!("{}{}", step(d), step(k)), c) {
        return None;
    }
    let text = net_trim(c.as_str()?);
    (!text.is_empty() && !is_noise_in(text, fl)).then(|| squash(text))
}

/// `Describe`: None where the file will not read.
pub(super) fn describe(f: &Found, env: &Env) -> Option<Rec> {
    let (fl, zone) = (env.fl, env.zone);
    let p = scan::head_tail_prompts(
        &f.path,
        &["\"type\":\"user.message\""],
        &|l| read_prompt(l, fl, zone),
        fl,
    )?;
    let mut w = workspace(&f.path, fl);
    // the name is absent until the first prompt
    let named = w.remove("name").filter(|n| !n.is_empty());
    let titled = match named {
        None => "first message",
        Some(_) if w.get("user_named").is_some_and(|v| ieq(v, "true")) => "renamed",
        Some(_) => "auto",
    };
    let title = named
        .or_else(|| p.first.first().cloned())
        .unwrap_or_default();
    let cwd = w.remove("cwd");
    let group = cwd.as_deref().filter(|c| !c.is_empty()).map_or_else(
        || "copilotcli".to_string(),
        |c| scan::split_leaf(c.trim_end_matches(['\\', '/'])),
    );
    Some(Rec {
        id: f.path.parent()?.file_name()?.to_string_lossy().into_owned(),
        title: format_title(&title, 60),
        titled,
        group,
        cwd,
        hidden: false,
        when: scan::when_of(&p, f.mtime, fl, zone),
        first: p.first,
        last: p.last,
    })
}

/// Test-ChatIndexRowCurrent's copilotcli rule: a rename rewrites
/// workspace.yaml alone, so the chat's own file does not move.
pub(super) fn row_current(row: &IndexRow, fl: Flavour) -> bool {
    workspace(Path::new(&row.path), fl)
        .get("name")
        .filter(|n| !n.is_empty())
        .is_none_or(|n| ieq(&format_title(n, 60), &row.title))
}
