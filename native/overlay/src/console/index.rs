// The chats the index knows, for Recent and the search (K51, docs/
// console-slint-spec.md 4.1): data/chat-index.csv read on a worker thread each
// time the file changes, the pool of it sorted once per version, and the
// index brought up to date by [chatq_overlay_collect::index::sync] on a thread
// of its own every 10 minutes (1.3.37). The reading is
// the WPF console's `Update-ChatConsoleIndex`, `Start-ChatConsoleIndexRead`
// and `Get-ChatConsoleChatItems`'s pool; the sync was the
// step `console-index` (`Start-ChatConsoleIndexSync`), which
// the WPF console still starts.
//
// Windows PowerShell's reading of the file is the one the rows follow
// ([jobrow::index_rows] with `Flavour::Desktop`): the index is written by the
// 5.1 loader, and its `When` strings are read as 5.1 reads them.

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chatq_core::time::{Flavour, parse_text};
use chatq_overlay_collect::jobrow::{IndexRow, index_rows};
use chatq_overlay_collect::paths::OverlayPaths;

use super::model::chat_list::PoolChat;

/// How old the index file must be, and how long since the last sync was
/// started, for a sync to start (`Update-ChatConsoleIndex`'s 10 minutes).
pub const SYNC_AFTER: Duration = Duration::from_secs(600);

/// .NET ticks (100 ns) at 1970-01-01.
const UNIX_TICKS: u128 = 621_355_968_000_000_000;

/// The index file's version, as [Get-ChatIndexStamp](src/core.ps1) says it:
/// the time of its last write in .NET ticks and its length; None where there
/// is no file.
pub fn stamp(file: &Path) -> Option<String> {
    let m = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!("{}:{}", t.as_nanos() / 100 + UNIX_TICKS, m.len()))
}

/// `data/chat-index.csv`.
pub fn file(paths: &OverlayPaths) -> std::path::PathBuf {
    paths.data().join("chat-index.csv")
}

/// The pool of an index: `Get-ChatConsoleChatItems`'s
/// `$C.Pool` - the Claude and Codex chats not hidden, with a title that is not
/// empty or "(empty)" - newest first, a chat with no date last. The sort is
/// stable, as a list of equal dates is kept in the index's own order.
pub fn pool_of(rows: Vec<IndexRow>, fl: Flavour) -> Vec<PoolChat> {
    let mut pool: Vec<PoolChat> = rows
        .into_iter()
        .filter(|r| {
            (r.provider.eq_ignore_ascii_case("claude") || r.provider.eq_ignore_ascii_case("codex"))
                && !r.hidden
                && !r.title.is_empty()
                && r.title != "(empty)"
        })
        .map(|r| PoolChat {
            when_ms: parse_text(&r.when, fl).map(|t| t.timestamp_millis()),
            id: r.id,
            provider: r.provider,
            title: r.title,
            path: r.path,
        })
        .collect();
    pool.sort_by_key(|c| std::cmp::Reverse(c.when_ms.unwrap_or(i64::MIN)));
    pool
}

/// The index read and sorted: what the worker thread does.
pub fn read(paths: &OverlayPaths) -> Vec<PoolChat> {
    pool_of(index_rows(&paths.core, Flavour::Desktop), Flavour::Desktop)
}

/// Whether the index file is old enough to bring up to date: written 10
/// minutes ago or more, and none counts as old (`Update-ChatConsoleIndex`'s
/// `catch { $true }`).
pub fn is_old(file: &Path, now: SystemTime) -> bool {
    std::fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .is_none_or(|t| now.duration_since(t).is_ok_and(|d| d >= SYNC_AFTER))
}

/// Whether a sync starts now: none runs, the file is old and the last one
/// started 10 minutes ago or more (or never).
pub fn sync_due(running: bool, old: bool, last: Option<Instant>, now: Instant) -> bool {
    !running && old && last.is_none_or(|l| now.duration_since(l) >= SYNC_AFTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(provider: &str, id: &str, title: &str, when: &str) -> IndexRow {
        IndexRow {
            provider: provider.into(),
            id: id.into(),
            title: title.into(),
            when: when.into(),
            path: format!("p/{id}"),
            ..IndexRow::default()
        }
    }

    /// `n` rows of a synthetic index, dates a minute apart, one in eleven
    /// hidden and one in seven with none.
    pub(crate) fn synthetic(n: usize) -> Vec<IndexRow> {
        (0..n)
            .map(|i| {
                let mut r = row(
                    if i % 5 == 0 { "codex" } else { "claude" },
                    &format!("id-{i:05}"),
                    &format!("chat number {i} about the {} thing", i % 97),
                    &if i % 7 == 0 {
                        String::new()
                    } else {
                        format!(
                            "2026-11-{:02}T{:02}:{:02}:00.0000000Z",
                            1 + i % 28,
                            i % 24,
                            i % 60
                        )
                    },
                );
                r.hidden = i % 11 == 0;
                r
            })
            .collect()
    }

    #[test]
    fn the_pool_keeps_claude_and_codex_titled_and_in_view_newest_first() {
        let rows = vec![
            row("claude", "a", "old", "2026-01-01T00:00:00.0000000Z"),
            row("Codex", "b", "newest", "2026-03-01T00:00:00.0000000Z"),
            row("claude", "c", "no date", ""),
            row("claude", "d", "", "2026-02-01T00:00:00.0000000Z"),
            row("claude", "e", "(empty)", "2026-02-01T00:00:00.0000000Z"),
            row("gemini", "f", "other", "2026-02-01T00:00:00.0000000Z"),
            IndexRow {
                hidden: true,
                ..row("claude", "g", "hidden", "2026-02-01T00:00:00.0000000Z")
            },
            row("claude", "h", "middle", "2026-02-01T00:00:00.0000000Z"),
        ];
        let ids: Vec<String> = pool_of(rows, Flavour::Desktop)
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["b", "h", "a", "c"]);
    }

    #[test]
    fn equal_dates_keep_the_indexs_own_order() {
        let rows = (0..5)
            .map(|i| {
                row(
                    "claude",
                    &format!("x{i}"),
                    "t",
                    "2026-02-01T00:00:00.0000000Z",
                )
            })
            .collect();
        let ids: Vec<String> = pool_of(rows, Flavour::Desktop)
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["x0", "x1", "x2", "x3", "x4"]);
    }

    #[test]
    fn a_sync_starts_for_an_old_file_once_every_ten_minutes() {
        let t = Instant::now();
        let later = t + SYNC_AFTER;
        assert!(sync_due(false, true, None, t));
        assert!(!sync_due(true, true, None, t), "one runs");
        assert!(!sync_due(false, false, None, t), "the file is new");
        assert!(!sync_due(false, true, Some(t), t + SYNC_AFTER / 2));
        assert!(sync_due(false, true, Some(t), later));
    }

    #[test]
    fn a_file_is_old_at_ten_minutes_and_a_missing_one_is_old() {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("console-test")
            .join("index-old");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("chat-index.csv");
        assert!(is_old(&f, SystemTime::now()), "no file");
        assert_eq!(stamp(&f), None);
        std::fs::write(&f, "Provider\n").unwrap();
        let at = std::fs::metadata(&f).unwrap().modified().unwrap();
        assert!(!is_old(&f, at + SYNC_AFTER - Duration::from_secs(1)));
        assert!(is_old(&f, at + SYNC_AFTER));
        let s = stamp(&f).unwrap();
        assert!(s.ends_with(":9") && s.contains(':'), "{s}");
    }

    /// K51's Tier 0 timing: the 2,000 rows the PowerShell reader took 2 s
    /// for. The pool is made, sorted and the list searched well inside what a
    /// worker thread may take; the bound is generous (a debug build, a busy
    /// machine) and the figure measured is printed.
    #[test]
    fn two_thousand_index_rows_make_the_pool_and_the_list_in_good_time() {
        use crate::console::model::chat_list::{Input, chat_list};
        let rows = synthetic(2000);
        let t = Instant::now();
        let pool = pool_of(rows, Flavour::Desktop);
        let made = t.elapsed();
        assert!(pool.len() > 1700, "{}", pool.len());
        let now = 1_800_000_000_000;
        let utc = |ms: i64| {
            chrono::DateTime::from_timestamp_millis(ms)
                .unwrap()
                .naive_utc()
        };
        let t = Instant::now();
        for search in ["", "thing", "chat number 1 about the 9"] {
            let got = chat_list(
                &Input {
                    rows: &[],
                    ask_items: &[],
                    rows_off: false,
                    pool: &pool,
                    search,
                    text: &[],
                    now_ms: now,
                },
                &utc,
            )
            .unwrap();
            assert!(got.recent.len() <= 50);
        }
        let listed = t.elapsed();
        eprintln!("2000 index rows: pool {made:?}, three lists {listed:?}");
        assert!(made < Duration::from_secs(2), "pool {made:?}");
        assert!(listed < Duration::from_secs(1), "lists {listed:?}");
    }
}
