//! What a sync decides before it reads a transcript: which row an unchanged
//! file keeps ([Old], [row_current]), which rows are another provider's
//! ([others]), and whether the index needs writing ([stale]).

use super::scan::Found;
use super::{antigravity, copilotcli, gemini};
use chatq_core::json::ieq;
use chatq_core::live::index::IndexRow;
use chatq_core::live::types::fold;
use chatq_core::time::Flavour;
use std::collections::HashMap;
use std::path::Path;

/// `$names -contains $provider`, which compares case-blind.
pub(super) fn named(provider: &str, names: &[&str]) -> bool {
    names.iter().any(|n| ieq(n, provider))
}

/// Whether a row is still current, for the providers synced here:
/// a Codex row from before the index kept the chat's folder has only the
/// leaf name, so it is read again once; a rollout with no cwd at all is
/// `NoCwd` and kept. A Gemini, a Copilot CLI and an Antigravity row go by
/// their own rules ([gemini::row_current], [copilotcli::row_current],
/// [antigravity::row_current]), for what is not in the chat's own file.
/// Claude's rows are always current.
/// Deferred: DEFERRED.md "Copilot chats scoped by the folder's leaf name"
pub(super) fn row_current(
    row: &IndexRow,
    gemini_home: &Path,
    sums: &mut antigravity::Sums,
    fl: Flavour,
) -> bool {
    if ieq(&row.provider, "antigravity") {
        return antigravity::row_current(row, sums, fl);
    }
    if ieq(&row.provider, "gemini") {
        return gemini::row_current(row, gemini_home);
    }
    if ieq(&row.provider, "copilotcli") {
        return copilotcli::row_current(row, fl);
    }
    if !ieq(&row.provider, "codex") {
        return true;
    }
    row.cwd.as_deref().is_some_and(|c| !c.is_empty()) || row.no_cwd
}

/// `$old`: the cached rows by `Path`, case-blind, the last of two with the
/// same path the one kept; a row with no path is none.
pub(super) struct Old<'a>(HashMap<String, &'a IndexRow>);

impl<'a> Old<'a> {
    pub fn new(cached: impl IntoIterator<Item = &'a IndexRow>) -> Old<'a> {
        Old(cached
            .into_iter()
            .filter(|r| !r.path.is_empty())
            .map(|r| (fold(&r.path), r))
            .collect())
    }

    /// The row an unchanged file keeps: its size and its write time as
    /// Discover has them are the row's, and the row is current.
    pub fn reuse(
        &self,
        f: &Found,
        gemini_home: &Path,
        sums: &mut antigravity::Sums,
        fl: Flavour,
    ) -> Option<&'a IndexRow> {
        let hit = *self.0.get(&fold(&f.path.to_string_lossy()))?;
        (hit.size == f.size && hit.mtime == f.ticks && row_current(hit, gemini_home, sums, fl))
            .then_some(hit)
    }
}

/// `$others`: what the index holds of the providers not synced, in place.
pub(super) fn others(cached: &[IndexRow], names: &[&str]) -> Vec<IndexRow> {
    cached
        .iter()
        .filter(|r| !named(&r.provider, names))
        .cloned()
        .collect()
}

/// `($reused + $others.Count) -ne $cached.Count`: the index holds a row
/// this sync does not carry on (a file gone, one listed twice).
pub(super) fn stale(reused: usize, others: usize, cached: usize) -> bool {
    reused + others != cached
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn row(provider: &str, path: &str, size: i64, mtime: i64) -> IndexRow {
        IndexRow {
            provider: provider.into(),
            path: path.into(),
            size,
            mtime,
            ..IndexRow::default()
        }
    }

    /// [row_current] and [Old::reuse] of a row no home is read for.
    fn current(r: &IndexRow) -> bool {
        row_current(r, Path::new(""), &mut no_sums(), Flavour::Desktop)
    }

    fn no_sums() -> antigravity::Sums {
        antigravity::Sums::new(Path::new(""), Path::new(""))
    }

    fn reuse<'a>(old: &Old<'a>, f: &Found) -> Option<&'a IndexRow> {
        old.reuse(f, Path::new(""), &mut no_sums(), Flavour::Desktop)
    }

    fn found(path: &str, size: i64, ticks: i64) -> Found {
        Found {
            path: PathBuf::from(path),
            base: String::new(),
            size,
            ticks,
            mtime: chrono::Utc::now(),
        }
    }

    #[test]
    fn a_codex_row_is_current_with_a_cwd_or_for_none() {
        let mut r = row("codex", "p", 1, 1);
        assert!(!current(&r));
        r.cwd = Some(String::new());
        assert!(!current(&r));
        r.no_cwd = true;
        assert!(current(&r));
        r.no_cwd = false;
        r.cwd = Some(r"D:\a\app".into());
        assert!(current(&r));
        assert!(current(&row("claude", "p", 1, 1)));
        // another provider's name in another case is still codex
        assert!(!current(&row("Codex", "p", 1, 1)));
    }

    #[test]
    fn an_unchanged_file_keeps_its_row_by_size_time_and_path_in_any_case() {
        let mut codex = row("codex", r"C:\h\a.jsonl", 10, 77);
        codex.cwd = Some("D:\\x".into());
        let cached = vec![
            row("claude", r"C:\h\Claude.jsonl", 10, 77),
            codex,
            row("claude", "", 1, 1),
        ];
        let old = Old::new(&cached);
        // the path in another case
        assert!(reuse(&old, &found(r"c:\H\claude.JSONL", 10, 77)).is_some());
        assert!(reuse(&old, &found(r"C:\h\claude.jsonl", 11, 77)).is_none());
        assert!(reuse(&old, &found(r"C:\h\claude.jsonl", 10, 78)).is_none());
        assert!(reuse(&old, &found(r"C:\h\other.jsonl", 10, 77)).is_none());
        assert!(reuse(&old, &found(r"C:\h\a.jsonl", 10, 77)).is_some());
        // the row kept is the cached one, its own path string
        let hit = reuse(&old, &found(r"c:\h\CLAUDE.jsonl", 10, 77)).expect("hit");
        assert_eq!(hit.path, r"C:\h\Claude.jsonl");
    }

    #[test]
    fn a_codex_row_that_is_not_current_is_read_again() {
        let cached = vec![row("codex", r"C:\h\a.jsonl", 10, 77)];
        assert!(reuse(&Old::new(&cached), &found(r"C:\h\a.jsonl", 10, 77)).is_none());
    }

    #[test]
    fn the_last_of_two_rows_for_a_path_is_the_one() {
        let mut a = row("claude", r"C:\h\a.jsonl", 1, 1);
        a.title = "first".into();
        let mut b = row("claude", r"C:\H\A.jsonl", 2, 2);
        b.title = "second".into();
        let cached = vec![a, b];
        let hit = reuse(&Old::new(&cached), &found(r"C:\h\a.jsonl", 2, 2)).expect("hit");
        assert_eq!(hit.title, "second");
    }

    #[test]
    fn others_are_the_providers_not_named_in_place_and_stale_counts_the_rest() {
        let cached = vec![
            row("gemini", "g1", 1, 1),
            row("claude", "c1", 1, 1),
            row("Copilot", "p1", 1, 1),
            row("CLAUDE", "c2", 1, 1),
            row("antigravity", "a1", 1, 1),
        ];
        let o = others(&cached, &["claude", "codex"]);
        let got: Vec<&str> = o.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(got, ["g1", "p1", "a1"]);
        // one claude row reused of two: the index holds a row this sync drops
        assert!(stale(1, 3, 5));
        assert!(!stale(2, 3, 5));
    }
}
