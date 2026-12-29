//! Tab's rows from the chat index and the saved prompts: the completer of a
//! title ([$script:ChatTitleCompleter](src/discoverability.ps1)'s rules), the
//! cycler's candidates ([Get-ChatCycleRows](src/discoverability.ps1)) and the
//! saved prompts' names. The index is read as it is: no sync, which can take
//! seconds. Drawing and keys stay the shell's.

use super::{prompts, rows};
use crate::out;
use crate::req::Request;
use chatq_core::live::index::{IndexRow, index_rows};
use chatq_core::time::{Flavour, Instant, parse_text};
use chatq_overlay_collect::index::{self, Homes, Provider};
use chatq_overlay_collect::{paths, words};
use std::path::{Path, PathBuf};

/// (value, text, tip)
pub type Rows = Vec<(String, String, String)>;

/// The providers a queued prompt can resume: VS Code's Copilot Chat has no
/// CLI.
const QUEUE: [&str; 4] = ["claude", "codex", "antigravity", "copilotcli"];

fn starts(text: &str, with: &str) -> bool {
    text.to_uppercase().starts_with(&with.to_uppercase())
}

fn contains(text: &str, part: &str) -> bool {
    text.to_uppercase().contains(&part.to_uppercase())
}

fn hex(word: &str) -> bool {
    word.len() >= 2 && word.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Every row Tab may offer: none of an abandoned chat, and none of a
/// subagent's without `all`.
fn offered(r: &Request, all: bool, queue: bool) -> Vec<IndexRow> {
    let mut list = index_rows(&r.paths(), r.flavour());
    list.retain(|x| {
        x.title != "(empty)"
            && (all || !x.hidden)
            && (!queue || QUEUE.iter().any(|p| rows::same(&x.provider, p)))
    });
    list
}

fn in_project(r: &Request, list: Vec<IndexRow>) -> Vec<IndexRow> {
    let s = rows::scope(&r.cwd, r.flavour());
    let mine: Vec<IndexRow> = list
        .iter()
        .filter(|x| rows::in_project(x, &s))
        .cloned()
        .collect();
    if mine.is_empty() { list } else { mine }
}

/// Newest first, `When` compared as the string it is.
fn newest_first(list: &mut [IndexRow]) {
    list.sort_by(|a, b| b.when.cmp(&a.when));
}

/// The rows whose title begins with `word`, or else holds it, one per title
/// in any case: the newest of them and how many there are, newest first.
fn by_title(list: Vec<IndexRow>, word: &str) -> Vec<(IndexRow, usize)> {
    let mut hit: Vec<IndexRow> = list
        .iter()
        .filter(|x| starts(&x.title, word))
        .cloned()
        .collect();
    if hit.is_empty() {
        hit = list
            .into_iter()
            .filter(|x| contains(&x.title, word))
            .collect();
    }
    newest_first(&mut hit);
    let mut groups: Vec<(String, IndexRow, usize)> = Vec::new();
    for x in hit {
        let key = x.title.to_uppercase();
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.2 += 1,
            None => groups.push((key, x, 1)),
        }
    }
    groups.into_iter().map(|g| (g.1, g.2)).collect()
}

fn age(when: &str, fl: Flavour, now: Instant) -> String {
    parse_text(when, fl).map_or_else(
        || "?".into(),
        |t| words::chat_age((now - t).num_milliseconds()),
    )
}

/// PowerShell's old Format-ChatMenuRow: title, owner, age and the
/// opening prompt in fixed columns, `width` the console's.
fn menu_row(x: &IndexRow, extra: usize, width: i64, fl: Flavour, now: Instant) -> String {
    let when = age(&x.when, fl, now);
    let tag = if extra > 0 {
        format!("[{extra} chats {when}]")
    } else {
        format!("[{} {when}]", x.provider)
    };
    let total = (width - 4).max(24);
    let tags = 15;
    let mut titles = ((total as f64 * 0.42).round_ties_even() as i64).clamp(12, 44);
    let mut rest = total - titles - tags - 2;
    if rest < 12 {
        titles = (total - tags - 1).max(8);
        rest = 0;
    }
    let mut text = format!(
        "{} {}",
        out::cell(&x.title, titles as usize),
        out::cell(&tag, tags as usize)
    );
    if let Some(first) = x.first.first().filter(|f| rest > 0 && !f.is_empty()) {
        let one = first.split_whitespace().collect::<Vec<_>>().join(" ");
        text.push(' ');
        text.push_str(&out::cell(&format!("> {one}"), rest as usize));
    }
    text
}

/// A preview's line: cut at 76 characters as PowerShell counts them.
fn clip(t: &str) -> String {
    let units: Vec<u16> = t.encode_utf16().collect();
    if units.len() <= 76 {
        return t.to_string();
    }
    format!("{}...", String::from_utf16_lossy(&units[..76]))
}

/// PowerShell's old Get-ChatCompletionPreview: the tooltip.
fn preview(x: &IndexRow, extra: usize, fl: Flavour, now: Instant) -> String {
    let mut lines = vec![
        x.title.clone(),
        format!("{} / {} / {}", x.provider, x.group, age(&x.when, fl, now)),
    ];
    if extra > 0 {
        lines.push(format!(
            "{extra} chats share this title - you pick from a list"
        ));
    }
    lines.extend(x.first.iter().take(2).map(|m| format!("  > {}", clip(m))));
    if let Some(end) = x.last.last()
        && x.first.join("\n").to_uppercase() != x.last.join("\n").to_uppercase()
    {
        lines.push("  ...".into());
        lines.push(format!("  > {}", clip(end)));
    }
    lines.join("\n")
}

/// In single quotes, every character PowerShell takes for one doubled.
fn quoted(title: &str) -> String {
    let mut s = String::from("'");
    for c in title.chars() {
        if matches!(c, '\'' | '\u{2018}'..='\u{201B}') {
            s.push(c);
        }
        s.push(c);
    }
    s.push('\'');
    s
}

/// The completer of a chat's title, or of its id.
pub fn titles(r: &Request, raw: &str) -> Rows {
    titles_at(r, raw, chrono::Utc::now())
}

fn titles_at(r: &Request, raw: &str, now: Instant) -> Rows {
    let word = raw.trim_matches(['\'', '"']);
    let queue = r.flag("queue");
    // chatq 3 means job 3, and chatq -New <folder> <name> names a chat not
    // made yet
    if queue
        && (r.flag("new")
            || (1..=4).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit()))
    {
        return Vec::new();
    }
    let fl = r.flavour();
    let width = r
        .args
        .get("width")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(80);
    let list = offered(r, r.flag("all"), queue);
    if list.is_empty() {
        // what was typed, so the line stays as it is; the hint is the row
        return vec![(
            raw.to_string(),
            "no index yet - run chatindex".into(),
            "No index yet - run chatindex once (~30s), or any chatfind".into(),
        )];
    }
    // an id is never scoped: a whole one is one chat. A title can start with
    // hex letters too, so no id match falls through to the titles
    if hex(word) {
        let mut ids: Vec<IndexRow> = list
            .iter()
            .filter(|x| starts(&x.id, word))
            .cloned()
            .collect();
        if !ids.is_empty() {
            newest_first(&mut ids);
            return ids
                .iter()
                .take(25)
                .map(|x| {
                    let text = menu_row(x, 0, width, fl, now);
                    (x.id.clone(), text, preview(x, 0, fl, now))
                })
                .collect();
        }
    }
    let list = if r.flag("wide") {
        list
    } else {
        in_project(r, list)
    };
    by_title(list, word)
        .iter()
        .take(25)
        .map(|(x, n)| {
            let extra = if *n > 1 { *n } else { 0 };
            (
                quoted(&x.title),
                menu_row(x, extra, width, fl, now),
                preview(x, extra, fl, now),
            )
        })
        .collect()
}

/// The cycler's candidates for what was typed after the command: (what goes
/// on the line, the chat's file, its provider), at most 40.
pub fn cycle(r: &Request, word: &str) -> Rows {
    let list = in_project(r, offered(r, false, r.flag("queue")));
    let row = |pick: String, x: &IndexRow| (pick, x.path.clone(), x.provider.clone());
    if hex(word) {
        let mut ids: Vec<IndexRow> = list
            .iter()
            .filter(|x| starts(&x.id, word))
            .cloned()
            .collect();
        if !ids.is_empty() {
            newest_first(&mut ids);
            return ids.iter().take(40).map(|x| row(x.id.clone(), x)).collect();
        }
    }
    by_title(list, word)
        .iter()
        .take(40)
        .map(|(x, _)| row(quoted(&x.title), x))
        .collect()
}

/// Whether `word` is part of a title and no whole one, so Enter fills the
/// match in instead of running ([Test-ChatPartialTarget]
/// (src/discoverability.ps1)): one row where it is.
pub fn partial(r: &Request, word: &str) -> Rows {
    let list = in_project(r, offered(r, false, false));
    if word.is_empty()
        || list.iter().any(|x| rows::same(&x.title, word))
        || !list.iter().any(|x| contains(&x.title, word))
    {
        return Vec::new();
    }
    vec![("partial".into(), "partial".into(), "partial".into())]
}

/// The age of the chat whose file `path` is, read again where the file has
/// grown since the index was written (PowerShell's old Get-ChatRowAge): the cycler shows
/// one row at a time, so one file is read.
pub fn row_age(r: &Request, path: &str) -> Rows {
    let fl = r.flavour();
    let Some(row) = index_rows(&r.paths(), fl)
        .into_iter()
        .find(|x| x.path == path)
    else {
        return Vec::new();
    };
    let homes = Homes {
        claude: PathBuf::from(&r.claude),
        codex: paths::codex_home(),
        gemini: paths::gemini_home(),
        copilot: paths::copilot_home(),
        code_user: paths::code_user(),
    };
    let when = Provider::parse(&row.provider)
        .or_else(|| (row.provider == "copilot").then_some(Provider::Copilot))
        .and_then(|p| index::moved(Path::new(&r.paths().data), p, &row, &homes, fl))
        .unwrap_or(row.when);
    let age = age(&when, fl, chrono::Utc::now());
    if age == "?" {
        return Vec::new();
    }
    vec![(age.clone(), age.clone(), age)]
}

/// The saved prompts' names that begin with `word` (chatprompts).
pub fn saved(r: &Request, word: &str) -> Rows {
    let mut names: Vec<String> = prompts::read(&r.paths().prompts(), r.flavour())
        .into_iter()
        .map(|p| p.name)
        .filter(|n| starts(n, word))
        .collect();
    names.sort_by_key(|n| n.to_uppercase());
    names
        .into_iter()
        .map(|n| (n.clone(), n.clone(), n))
        .collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::path::Path;

    /// The case's rows as Save-ChatIndex lays them out.
    fn index(rows: &Value) -> String {
        let quoted = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut csv = String::from(
            "Provider,Path,Size,Mtime,Id,Title,Titled,Group,Hidden,When,First,Last,Cwd,NoCwd\r\n",
        );
        for x in rows.as_array().unwrap() {
            let s = |k: &str| x[k].as_str().unwrap_or("").to_string();
            let many = |k: &str| {
                let all = x[k]
                    .as_array()
                    .cloned()
                    .unwrap_or_else(|| vec![x[k].clone()]);
                let all: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
                all.join("\u{1f}")
            };
            let fields = [
                s("provider"),
                format!("C:\\nv\\{}.jsonl", s("id")),
                "1".into(),
                "1".into(),
                s("id"),
                s("title"),
                "ai".into(),
                s("group"),
                if x["hidden"] == true { "True" } else { "False" }.into(),
                s("when"),
                many("first"),
                many("last"),
                s("cwd"),
                "False".into(),
            ];
            csv.push_str(&fields.map(|f| quoted(&f)).join(","));
            csv.push_str("\r\n");
        }
        csv
    }

    /// native/vectors/cli-complete.json: the completer's rows, the cycler's
    /// candidates and Enter's question, under both PowerShells.
    #[test]
    fn tabs_rows_are_the_powershells() {
        let file: Value = serde_json::from_slice(
            &std::fs::read(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vectors/cli-complete.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let base = std::env::temp_dir().join(format!("chatq-cli-complete-{}", std::process::id()));
        let cases = file["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for (n, case) in cases.iter().enumerate() {
            let input = &case["input"];
            let now = crate::cmd::rows::test::instant(input["now"].as_str().unwrap());
            for (core, edition) in [(false, "Desktop"), (true, "Core")] {
                let root = base.join(format!("{n}-{edition}"));
                std::fs::create_dir_all(root.join("data")).unwrap();
                if !input["rows"].as_array().unwrap().is_empty() {
                    std::fs::write(root.join("data/chat-index.csv"), index(&input["rows"]))
                        .unwrap();
                }
                let mut args = serde_json::Map::new();
                for k in ["queue", "new", "all", "wide", "width"] {
                    args.insert(k.into(), input[k].clone());
                }
                let r = Request {
                    cmd: "complete".into(),
                    args,
                    cwd: input["cwd"].as_str().unwrap().into(),
                    loader: String::new(),
                    root: root.to_string_lossy().into_owned(),
                    claude: root.join("claude").to_string_lossy().into_owned(),
                    core,
                };
                let word = input["word"].as_str().unwrap();
                let bare = word.trim_matches(['\'', '"']);
                let titles: Vec<Value> = titles_at(&r, word, now)
                    .into_iter()
                    .map(|(value, text, tip)| json!([value, text, tip]))
                    .collect();
                let picks: Vec<Value> = cycle(&r, bare)
                    .into_iter()
                    .map(|(pick, path, _)| {
                        let id = path
                            .trim_start_matches("C:\\nv\\")
                            .trim_end_matches(".jsonl");
                        json!([pick, id])
                    })
                    .collect();
                let got = json!({
                    "titles": titles,
                    "cycle": picks,
                    "partial": !partial(&r, bare).is_empty(),
                });
                let want = case
                    .get("expect")
                    .unwrap_or(&case["expectByEdition"][edition]);
                assert_eq!(&got, want, "{} ({edition})", case["name"]);
            }
        }
        let _ = std::fs::remove_dir_all(base);
    }
}
