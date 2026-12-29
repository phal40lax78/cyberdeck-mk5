//! Which chat a typed target means: chatq's pick with what it prints it by,
//! and chatchanges' row.

use super::rows::{self, Ctx};
use chatq_core::live::index::IndexRow;
use icu_normalizer::ComposingNormalizer;
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// One limit window: chats this close cannot be told apart by their age.
const WINDOW_HOURS: i64 = 5;

static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9a-fA-F]{6,}(-[0-9a-fA-F-]*)?$").expect("the id pattern"));
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{Nd}]$").expect("the letter pattern"));

fn nfc(text: &str) -> String {
    ComposingNormalizer::new_nfc().normalize(text).into_owned()
}

/// A title's plain form: composed, one space between words. macOS types Hangul
/// decomposed, the transcript holds it composed.
fn norm(text: &str) -> String {
    nfc(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Character pairs of each word, padded so a word's ends count too.
fn bigrams(text: &str) -> HashMap<(char, char), i64> {
    let spaced: String = nfc(text)
        .chars()
        .map(|c| {
            let low = c.to_lowercase().next().unwrap_or(c);
            let mut buf = [0; 4];
            // past U+FFFF PowerShell sees two units, neither a letter
            if u32::from(low) <= 0xFFFF && WORD.is_match(low.encode_utf8(&mut buf)) {
                low
            } else {
                ' '
            }
        })
        .collect();
    let mut out = HashMap::new();
    for word in spaced.split_whitespace() {
        let p: Vec<char> = std::iter::once(' ')
            .chain(word.chars())
            .chain(std::iter::once(' '))
            .collect();
        for pair in p.windows(2) {
            *out.entry((pair[0], pair[1])).or_insert(0) += 1;
        }
    }
    out
}

fn cosine(a: &HashMap<(char, char), i64>, b: &HashMap<(char, char), i64>) -> f64 {
    let dot: i64 = a.iter().map(|(k, n)| n * b.get(k).unwrap_or(&0)).sum();
    if dot == 0 {
        return 0.0;
    }
    let square = |m: &HashMap<(char, char), i64>| m.values().map(|n| n * n).sum::<i64>() as f64;
    dot as f64 / (square(a).sqrt() * square(b).sqrt())
}

/// 0.6 on the title, 0.4 on the chat's own prompts against what was typed plus
/// the prompt's first 2000 units.
fn relevance(row: &IndexRow, typed: &str, prompt: &str) -> f64 {
    let asked = bigrams(typed);
    let more = if prompt.is_empty() {
        asked.clone()
    } else {
        let head: Vec<u16> = prompt.encode_utf16().take(2000).collect();
        bigrams(&format!("{typed} {}", String::from_utf16_lossy(&head)))
    };
    let body: Vec<&str> = row
        .first
        .iter()
        .chain(&row.last)
        .map(String::as_str)
        .collect();
    let score =
        0.6 * cosine(&asked, &bigrams(&row.title)) + 0.4 * cosine(&more, &bigrams(&body.join(" ")));
    (score * 1000.0).round_ties_even() / 1000.0
}

/// Whether the typed words are the title: the index clips a long title with '...', so its
/// stem counts.
fn title_is(title: &str, typed: &str) -> bool {
    let t = norm(title).to_lowercase();
    let typed = typed.to_lowercase();
    t == typed
        || (t.encode_utf16().count() > 10
            && t.strip_suffix("...")
                .is_some_and(|stem| typed.starts_with(stem)))
}

/// The chat picked, and why: what chatq prints it by.
#[derive(Debug)]
pub struct Pick {
    pub row: IndexRow,
    /// id, exact, contains, words or nomatch, with /newest or /relevance
    pub rule: String,
    /// the rule without its /newest or /relevance
    pub tier: &'static str,
    pub score: Option<f64>,
    pub runner: Option<IndexRow>,
    pub runner_score: Option<f64>,
    /// how many were active within 5 h of the newest
    pub cluster: usize,
    pub candidates: usize,
    /// found outside this folder's project
    pub wide: bool,
    pub no_project: bool,
}

/// [pick]'s row, with no prompt to tell two chats apart by.
pub fn resolve(
    ctx: &Ctx,
    rows: Vec<IndexRow>,
    target: &str,
    all_projects: bool,
) -> Result<IndexRow, String> {
    pick(ctx, rows, target, "", all_projects).map(|p| p.row)
}

/// The one chat meant, or why none is. An id is that chat; otherwise the
/// exact title, then the title holding it, then every word - this project
/// first; nothing matched is a guess among this project's chats. Of several,
/// the newest, unless others were active within 5 h of it: then the most
/// relevant.
pub fn pick(
    ctx: &Ctx,
    rows: Vec<IndexRow>,
    target: &str,
    prompt: &str,
    all_projects: bool,
) -> Result<Pick, String> {
    let typed = norm(target.trim().trim_matches(['\'', '"']));
    if typed.is_empty() {
        return Err("no target given".into());
    }
    let all: Vec<IndexRow> = rows
        .into_iter()
        .filter(|r| !r.hidden && r.title != "(empty)")
        .collect();
    if all.is_empty() {
        return Err("no chats found on this machine".into());
    }
    // naming a Copilot chat says why, rather than quietly taking another
    let made = |p: Pick| {
        let row = &p.row;
        if rows::same(&row.provider, "copilot") {
            Err(format!(
                "'{}' is a Copilot Chat session of VS Code - only a chat started in Copilot CLI can be resumed, so nothing can deliver a prompt to it. Type more of the title to pick a Claude, Codex, Antigravity or Copilot CLI chat.",
                row.title
            ))
        } else {
            Ok(p)
        }
    };
    if ID.is_match(&typed) {
        let low = typed.to_lowercase();
        let hit: Vec<&IndexRow> = all
            .iter()
            .filter(|r| r.id.to_lowercase().starts_with(&low))
            .collect();
        match hit.len() {
            // 'facade' is a fine title and valid hex
            0 => {}
            1 => {
                return made(Pick {
                    row: hit[0].clone(),
                    rule: "id".into(),
                    tier: "id",
                    score: None,
                    runner: None,
                    runner_score: None,
                    cluster: 1,
                    candidates: 1,
                    wide: false,
                    no_project: false,
                });
            }
            n => return Err(format!("'{typed}' starts {n} chat ids - type more of it")),
        }
    }
    let here = rows::scope(&ctx.cwd, ctx.fl);
    let mut mine: Vec<&IndexRow> = all
        .iter()
        .filter(|r| all_projects || rows::in_project(r, &here))
        .collect();
    let no_project = mine.is_empty();
    if no_project {
        mine = all.iter().collect();
    }
    let mut pools = vec![(mine.clone(), false)];
    if !all_projects && !no_project {
        pools.push((all.iter().collect(), true));
    }
    let low = typed.to_lowercase();
    let words: Vec<&str> = low.split(' ').collect();
    let mut found: Vec<&IndexRow> = Vec::new();
    let mut tier = "nomatch";
    let mut wide = false;
    'pools: for (pool, outside) in &pools {
        for (n, name) in ["exact", "contains", "words"].into_iter().enumerate() {
            found = pool
                .iter()
                .copied()
                .filter(|r| match n {
                    0 => title_is(&r.title, &typed),
                    1 => norm(&r.title).to_lowercase().contains(&low),
                    _ => {
                        let t = norm(&r.title).to_lowercase();
                        words.len() > 1 && words.iter().all(|w| t.contains(w))
                    }
                })
                .collect();
            if !found.is_empty() {
                (tier, wide) = (name, *outside);
                break 'pools;
            }
        }
    }
    if found.is_empty() {
        if no_project && !all_projects {
            return Err(format!(
                "no chat title matches '{typed}', and this folder is not a project - cd into the project, type more of the title, or add -AllProjects to guess across all of them"
            ));
        }
        found = mine
            .into_iter()
            .filter(|r| {
                ["claude", "codex", "antigravity", "copilotcli"]
                    .iter()
                    .any(|p| rows::same(&r.provider, p))
            })
            .collect();
        if found.is_empty() {
            return Err(format!(
                "no chat title matches '{typed}', and this project has no Claude, Codex, Antigravity or Copilot CLI chat to guess from"
            ));
        }
    }
    found.sort_by_key(|r| std::cmp::Reverse(ctx.when(r)));
    let candidates = found.len();
    let newest = ctx.when(found[0]);
    let close: Vec<&IndexRow> = found
        .iter()
        .copied()
        .filter(|r| match (newest, ctx.when(r)) {
            (Some(a), Some(b)) => a - b <= chrono::Duration::hours(WINDOW_HOURS),
            _ => true,
        })
        .collect();
    let picked = |row: &IndexRow, rule: String, score, runner: Option<&IndexRow>, runner_score| {
        made(Pick {
            row: row.clone(),
            rule,
            tier,
            score,
            runner: runner.cloned(),
            runner_score,
            cluster: close.len(),
            candidates,
            wide,
            no_project,
        })
    };
    if close.len() == 1 {
        let rule = if candidates > 1 {
            format!("{tier}/newest")
        } else {
            tier.to_string()
        };
        return picked(close[0], rule, None, found.get(1).copied(), None);
    }
    // by score, the newer first where two are even: the sort keeps the order
    let mut scored: Vec<(&IndexRow, f64)> = close
        .iter()
        .map(|r| (*r, relevance(r, &typed, prompt)))
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    picked(
        scored[0].0,
        format!("{tier}/relevance"),
        Some(scored[0].1),
        Some(scored[1].0),
        Some(scored[1].1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// native/vectors/cli-resolve.json: the chat each target means, or why
    /// there is none.
    #[test]
    fn the_chat_meant_is_the_powershells() {
        rows::test::replay("cli-resolve", |dir, fl, input, now| {
            let ctx = rows::test::ctx(dir, fl, input["cwd"].as_str().unwrap(), now);
            let rows = rows::test::rows(dir, &input["chats"], now);
            let target = input["target"].as_str().unwrap();
            let got = resolve(&ctx, rows, target, input["allProjects"] == true);
            json!(got.map_or_else(|why| why, |row| row.id))
        });
    }

    #[test]
    fn hangul_typed_decomposed_reads_composed() {
        assert_eq!(norm("  \u{1112}\u{1161}\u{11AB}  a "), "\u{D55C} a");
    }

    const CWD: &str = "/work/app";

    fn chat(id: &str, title: &str, when: &str, first: &str) -> IndexRow {
        IndexRow {
            provider: "claude".into(),
            id: id.into(),
            title: title.into(),
            group: rows::scope(CWD, chatq_core::time::Flavour::Core).slug,
            when: when.into(),
            first: vec![first.into()],
            ..IndexRow::default()
        }
    }

    fn asked(chats: &[IndexRow], target: &str, prompt: &str) -> Pick {
        let now = rows::test::instant("2026-11-02T03:00:00Z");
        let dir = std::path::Path::new("unread");
        let ctx = rows::test::ctx(dir, chatq_core::time::Flavour::Core, CWD, now);
        pick(&ctx, chats.to_vec(), target, prompt, false).unwrap()
    }

    #[test]
    fn a_hangul_title_typed_decomposed_is_still_exact() {
        let chats = [
            chat("a", "\u{D55C}\u{AE00}", "2026-11-02T01:00:00Z", ""),
            chat("b", "other", "2026-11-02T02:00:00Z", ""),
        ];
        let typed = "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}";
        let got = asked(&chats, typed, "");
        assert_eq!((got.row.id.as_str(), got.rule.as_str()), ("a", "exact"));
    }

    #[test]
    fn within_five_hours_the_more_relevant_wins_past_them_the_newer() {
        let old = |when| chat("old", "card UI", when, "");
        let new = chat(
            "new",
            "card and a much longer redesign",
            "2026-11-02T02:00:00Z",
            "",
        );
        // 4 h 59 apart
        let got = asked(&[new.clone(), old("2026-11-01T21:01:00Z")], "card", "");
        assert_eq!(got.row.id, "old");
        assert_eq!(got.rule, "contains/relevance");
        assert_eq!(got.cluster, 2);
        assert_eq!(got.runner.map(|r| r.id).as_deref(), Some("new"));
        assert!(got.score > got.runner_score && got.runner_score.is_some());
        // 5 h 03 apart
        let got = asked(&[new, old("2026-11-01T20:57:00Z")], "card", "");
        assert_eq!(got.row.id, "new");
        assert_eq!(got.rule, "contains/newest");
        assert_eq!(got.cluster, 1);
    }

    #[test]
    fn the_prompt_decides_between_look_alikes() {
        let chats = [
            chat(
                "cards",
                "card UI",
                "2026-11-02T02:00:00Z",
                "colour of the cards",
            ),
            chat("tabs", "tabs UI", "2026-11-02T01:00:00Z", "merge the tabs"),
        ];
        assert_eq!(asked(&chats, "UI", "merge the tabs").row.id, "tabs");
        assert_eq!(asked(&chats, "UI", "colour of the cards").row.id, "cards");
    }

    #[test]
    fn a_codex_thread_name_resolves_to_its_row() {
        let mut codex = chat("x", "login flow", "2026-11-02T01:00:00Z", "");
        codex.provider = "codex".into();
        codex.group = "app".into();
        codex.cwd = Some(CWD.into());
        let chats = [codex, chat("a", "other", "2026-11-02T02:00:00Z", "")];
        let got = asked(&chats, "login flow", "");
        assert_eq!(got.row.id, "x");
        assert_eq!(got.rule, "exact");
    }

    #[test]
    fn a_guess_never_reaches_the_nested_sibling() {
        let mut sibling = chat("m", "mobile", "2026-11-02T02:00:00Z", "");
        sibling.group = rows::scope("/work/app/Mobile", chatq_core::time::Flavour::Core).slug;
        let chats = [sibling, chat("a", "desk", "2026-11-01T02:00:00Z", "")];
        let got = asked(&chats, "zzzz", "");
        assert_eq!(got.row.id, "a");
        assert_eq!(got.tier, "nomatch");
    }

    #[test]
    fn bigrams_score_likeness_hangul_too() {
        let like = |a: &str, b: &str| cosine(&bigrams(a), &bigrams(b));
        assert!((like("card UI redesign", "card UI redesign") - 1.0).abs() < 1e-9);
        assert_eq!(like("card UI redesign", "zzz qqq"), 0.0);
        // a Hangul word shared, and its syllables letters
        assert!(like("\u{B85C}\u{ADF8}\u{C778} a", "\u{B85C}\u{ADF8}\u{C778} b") > 0.0);
        assert_eq!(bigrams("\u{D55C}\u{AE00}").values().sum::<i64>(), 3);
        assert_eq!(like("", ""), 0.0);
        assert_eq!(like("", "card"), 0.0);
    }
}
