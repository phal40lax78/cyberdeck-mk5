//! The antigravity provider of the index: its `Discover` and `Describe`
//! ([chatq_core::describe::agy]) and its rule of when a row is still current,
//! over a `.gemini` folder given to them (native/vectors/index-describe.json;
//! a whole sync's in index-sync.json). Each store's titles and folders are
//! [chatq_core::agysums]'s, read once a sync ([Sums]).

use super::Rec;
use super::scan::{self, Found};
use crate::cutoff::ticks_of_instant;
use crate::types::Env;
use chatq_core::agysums::{self, Summaries};
use chatq_core::describe;
use chatq_core::live::index::IndexRow;
use chatq_core::live::transcript::is_listed_file;
use chatq_core::phoneboard::is_guid;
use chatq_core::runpre::agy_store;
use chatq_core::time::{Flavour, Instant};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// `$script:ChatAgyStores` under the `.gemini` folder, the CLI's first.
pub(super) const STORES: [&str; 2] = ["antigravity-cli", "antigravity"];

/// `<store>/brain/<guid>/.system_generated/logs/transcript.jsonl` of both
/// stores: a folder without the file is no chat yet.
pub(super) fn discover(gemini_home: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    for store in STORES {
        let brain = gemini_home.join(store).join("brain");
        for (name, _) in scan::list(&brain).dirs {
            if !is_guid(&name) {
                continue;
            }
            let mut path = brain.join(name);
            path.extend([".system_generated", "logs", "transcript.jsonl"]);
            let Some(md) = std::fs::metadata(&path).ok().filter(is_listed_file) else {
                continue;
            };
            let (Ok(modified), Ok(size)) = (md.modified(), i64::try_from(md.len())) else {
                continue;
            };
            let mtime = Instant::from(modified);
            out.push(Found {
                path,
                base: "transcript".to_string(),
                size,
                ticks: ticks_of_instant(mtime),
                mtime,
            });
        }
    }
    out
}

/// Each store's summaries for one sync: its db is copied once, when a chat of
/// it is first asked about, and not at all where none is. A db that did not
/// read is not tried again, its degraded map kept for the sync.
pub(super) struct Sums {
    data: PathBuf,
    gemini_home: PathBuf,
    stores: HashMap<String, (PathBuf, Summaries)>,
}

#[cfg(test)]
thread_local! {
    /// how many times a store has been read on this thread
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Sums {
    /// `data` is where the scratch copy of a db goes.
    pub fn new(data: &Path, gemini_home: &Path) -> Sums {
        Sums {
            data: data.to_path_buf(),
            gemini_home: gemini_home.to_path_buf(),
            stores: HashMap::new(),
        }
    }

    /// The store of the transcript at `path` (the CLI's for one that names
    /// none, as `$script:ChatAgyHome` is) and its summaries.
    fn of(&mut self, path: &str, fl: Flavour) -> &(PathBuf, Summaries) {
        let home = agy_store(path).map_or_else(
            || self.gemini_home.join(STORES[0]),
            |s| PathBuf::from(s.home),
        );
        let key = home.to_string_lossy().to_lowercase();
        self.stores.entry(key).or_insert_with(|| {
            #[cfg(test)]
            READS.set(READS.get() + 1);
            let sums = agysums::summaries(&self.data, &home, fl);
            (home, sums)
        })
    }
}

/// `Describe`: None where the file will not read, and for a chat agy killed.
pub(super) fn describe(f: &Found, env: &Env, sums: &mut Sums) -> Option<Rec> {
    let id = f.path.ancestors().nth(3)?.file_name()?.to_string_lossy();
    let (_, store) = sums.of(&f.path.to_string_lossy(), env.fl);
    let summary = store.of(&id);
    let d = describe::agy(&f.path, &id, f.mtime, summary, env.fl, env.zone)?;
    Some(Rec {
        id: d.id,
        title: d.title,
        titled: d.titled,
        group: d.group,
        cwd: summary.and_then(|s| s.cwd.clone()),
        hidden: d.hidden,
        when: d.when,
        first: d.first,
        last: d.last,
    })
}

/// The antigravity rule of a row still current. A chat agy killed since is
/// read again, and Describe drops it. A row with no folder waits for one for
/// as long as the store's db or its log was written after the chat.
pub(super) fn row_current(row: &IndexRow, sums: &mut Sums, fl: Flavour) -> bool {
    let (home, store) = sums.of(&row.path, fl);
    if store.of(&row.id).is_some_and(|s| s.killed) {
        return false;
    }
    if row.cwd.as_deref().is_some_and(|c| !c.is_empty()) {
        return true;
    }
    !["conversation_summaries.db", "conversation_summaries.db-wal"]
        .iter()
        .filter_map(|name| {
            std::fs::metadata(home.join(name))
                .ok()
                .filter(is_listed_file)
        })
        .filter_map(|md| md.modified().ok())
        .any(|at| ticks_of_instant(Instant::from(at)) > row.mtime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::testkit::Sandbox;
    use crate::index::{Ask, Provider, sync_named};
    use chatq_core::agysums::Summary;
    use chatq_core::time::Zone;

    /// Split-Path of a drive alone answers by the current folder, so no
    /// vector can hold it: the drive is its own group here.
    #[test]
    fn a_drives_root_is_grouped_as_the_drive() {
        let sb = Sandbox::new("agy-drive");
        let p = sb.root.join("transcript.jsonl");
        sb.put(&p, "{}\n");
        let sum = Summary {
            cwd: Some("c:\\".into()),
            ..Summary::default()
        };
        let d = describe::agy(
            &p,
            "id",
            chrono::Utc::now(),
            Some(&sum),
            Flavour::Desktop,
            Zone::Local,
        );
        assert_eq!(d.expect("a row").group, "c:");
    }

    #[test]
    fn a_store_is_read_once_a_sync_and_not_at_all_with_no_chat_of_it() {
        let sb = Sandbox::new("agy-reads");
        let homes = sb.homes();
        let ask = Ask {
            names: vec![Provider::Antigravity],
            force: false,
        };
        let reads = || {
            let before = READS.get();
            let out = sync_named(&sb.data(), &homes, Flavour::Desktop, &ask);
            (READS.get() - before, out.rows)
        };
        assert_eq!(reads(), (0, 0));
        let chat = |store: &str, n: u8| {
            let id = format!("0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a000{n}");
            let mut p = homes.gemini.join(store).join("brain").join(id);
            p.extend([".system_generated", "logs", "transcript.jsonl"]);
            sb.put(&p, "{\"type\":\"USER_INPUT\",\"content\":\"hi\"}\n");
        };
        chat("antigravity-cli", 1);
        chat("antigravity-cli", 2);
        assert_eq!(reads(), (1, 2));
        chat("antigravity", 3);
        assert_eq!(reads(), (2, 3));
        // every row reused: each store is still asked for what agy killed
        assert_eq!(reads(), (2, 3));
    }
}
