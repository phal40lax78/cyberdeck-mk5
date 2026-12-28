// The chats as the shell works them (K15 to K28, K51):
// the list rebuilt from the snapshot, the index's pool, the search and the
// pick ([chats]); the pick made ([target], the WPF console's `Select-ChatConsoleTarget`);
// the index read on a worker thread each time its file changes and brought up
// to date on a thread of its own every 10 minutes ([index], `Update-ChatConsoleIndex`);
// and the watcher's word under the queue. Everything that reads a file the
// window's thread should not wait for - the index, a chat's transcript, the
// queue's jobs - runs on a thread of its own and comes back through
// `slint::invoke_from_event_loop`, the way the stdin thread's lines do.

use std::rc::Rc;
use std::time::{Duration, Instant};

use chatq_core::time::Flavour;
use chatq_overlay_collect::index::{self as chat_index, Homes};
use chatq_overlay_collect::paths::{claude_home, codex_home, copilot_home, gemini_home};
use serde_json::Value;
use slint::{ModelRc, VecModel};

use super::chats::{self, Built, Ctx, Kind};
use super::model::chat_list::PoolChat;
use super::model::watch_word::watch_word;
use super::target::Target;
use super::view::ChatRow;
use super::{Answered, worker};
use super::{Shell, index, keys, wire, with_shell};
use crate::model::{self as nv, eq, get, s};
use crate::{clock, selflog, ui};

/// How long the index's sync may run before it is given up on: far past what
/// [Sync-ChatIndex](src/core.ps1) takes for thousands of transcripts, short of
/// forever.
const SYNC_MAX: Duration = Duration::from_secs(600);

/// What the shell keeps of the list, the index and the pick. `built` holds the
/// list as made, with a search or without one; `model` only what a search
/// finds, the chats cut off being rows of the queue ([Shell::cuts_now]).
pub(super) struct ListState {
    pub model: Rc<VecModel<ChatRow>>,
    pub built: Built,
    pub pool: Vec<PoolChat>,
    /// the index file's stamp the pool was made from
    pub stamp: Option<String>,
    pub parsed: bool,
    pub reading: bool,
    /// when the sync's thread was started, while it is at work
    pub sync_began: Option<Instant>,
    pub sync_at: Option<Instant>,
    /// the syncs started, for a test to count
    pub syncs: u32,
    /// the line the keys stand on while the list has them (K55), by its key,
    /// "" for none
    pub cursor: String,
}

impl ListState {
    pub fn new() -> ListState {
        ListState {
            model: Rc::new(VecModel::default()),
            built: Built::default(),
            pool: Vec::new(),
            stamp: None,
            parsed: false,
            reading: false,
            sync_began: None,
            sync_at: None,
            syncs: 0,
            cursor: String::new(),
        }
    }

    /// Whether the sync's thread is at work: not for one that has gone on
    /// past [SYNC_MAX] (a hung drive), which is given up on, as the step it
    /// replaces was killed there. The thread cannot be stopped; its late
    /// word is ignored ([Shell::sync_done]).
    pub fn syncing(&self) -> bool {
        self.sync_began.is_some_and(|t| t.elapsed() < SYNC_MAX)
    }
}

impl Shell {
    /// Wired once, before the first snapshot is taken.
    pub(super) fn wire_list(&self) {
        let model = self.list.borrow().model.clone();
        self.ui.set_chat_rows(ModelRc::from(model));
        self.ui.on_search_edited(|| with_shell(|s| s.search_now()));
        self.ui.on_pick_line(|k| {
            let k = k.to_string();
            with_shell(move |s| s.answered("pick", s.pick(&k)));
        });
        self.ui.on_chat_move(|d| with_shell(|s| s.chat_move(d)));
        self.ui.on_chat_enter(|| with_shell(|s| s.chat_enter()));
    }

    /// Up (-1) or Down (+1) in the chat list: the cursor goes one line, over
    /// the chats and the Recent ones (a header is no place to stand), and the
    /// list is scrolled to show it (K55).
    pub(super) fn chat_move(&self, delta: i32) {
        let at = {
            let mut st = self.list.borrow_mut();
            let on: Vec<&str> = st
                .built
                .entries
                .iter()
                .filter(|e| matches!(e.kind, Kind::Chat | Kind::Recent))
                .map(|e| e.key.as_str())
                .collect();
            let Some(i) = keys::step(&on, &st.cursor, delta) else {
                return;
            };
            let key = on[i].to_string();
            st.cursor = key.clone();
            st.built.entries.iter().position(|e| e.key == key)
        };
        self.chats_now();
        if let Some(at) = at {
            self.ui.invoke_reveal_chat(at as i32);
        }
    }

    /// Enter or Space on the chat list: the line under the cursor is picked,
    /// as a click on it picks it.
    pub(super) fn chat_enter(&self) {
        let key = self.list.borrow().cursor.clone();
        if key.is_empty() {
            return;
        }
        self.answered("pick", self.pick(&key));
    }

    /// Once a second: the index looked at, and the list made again - its
    /// clocks have moved.
    pub(super) fn list_tick(&self) {
        self.index_tick();
        // a Delete's "sure?" not answered in 4 s goes back to Delete
        self.chats_now();
    }

    /// The words searched for have changed: the chats found, and the queue's
    /// own rows that have them.
    pub(super) fn search_now(&self) {
        self.chats_now();
        self.queue_now();
    }

    /// The list from what is held: the snapshot's rows and ask, the pool and
    /// the search. Only the lines that changed are written.
    pub(super) fn chats_now(&self) {
        let search = self.ui.get_search().to_string();
        let feed = self.feed.borrow();
        let raw = feed.raw();
        let rows: &[Value] = raw
            .and_then(|r| get(r, "rows"))
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice);
        let ask = raw
            .and_then(|r| get(r, "header"))
            .and_then(|h| get(h, "ask"))
            .filter(|a| !a.is_null());
        let rows_off = raw
            .and_then(|r| get(r, "config"))
            .and_then(|c| get(c, "cutOff"))
            == Some(&Value::Bool(false));
        let mut st = self.list.borrow_mut();
        let loading = st.pool.is_empty() && (st.reading || !st.parsed);
        let built = chats::build(
            &Ctx {
                rows,
                ask,
                rows_off,
                pool: &st.pool,
                search: &search,
                now_ms: ui::epoch_ms(),
                loading,
                cut_only: search.is_empty(),
                slots: self.queue_slots(),
            },
            &clock::local_wall,
        );
        drop(feed);
        // with no search the chats cut off are the queue's own rows, and their
        // header's buttons stand by the search box
        let cut = search.is_empty().then(|| {
            let rows: Vec<_> = built
                .entries
                .iter()
                .filter(|e| e.kind == Kind::Chat)
                .map(|e| {
                    let cwd = e.item.and_then(|i| built.items[i].cwd.as_deref());
                    super::queue::cut_row(e, cwd.unwrap_or_default())
                })
                .collect();
            let (all, leave) = built
                .entries
                .iter()
                .find(|e| e.kind == Kind::Head)
                .map(|h| (h.tip.clone(), h.leave.clone()))
                .unwrap_or_default();
            (rows, all, leave)
        });
        let cursor = st.cursor.clone();
        let lines = built
            .entries
            .iter()
            .filter(|_| cut.is_none())
            .map(|e| ChatRow {
                cursor: !cursor.is_empty() && e.key == cursor,
                ..ChatRow::from(e)
            })
            .collect();
        chats::fill(&st.model, lines);
        st.built = built;
        drop(st);
        if let Some((rows, all, leave)) = cut {
            let ui = &self.ui;
            if ui.get_cut_all_tip() != all.as_str() {
                ui.set_cut_all_tip(all.into());
            }
            if ui.get_cut_leave_tip() != leave.as_str() {
                ui.set_cut_leave_tip(leave.into());
            }
            self.cuts_now(rows);
        }
    }

    /// The watcher's word under the queue, from the snapshot (`Update-ChatConsoleWatcher`):
    /// the console follows no request of its own (D15), so none is being
    /// followed; the watcher is up where the header says it runs, and a job
    /// waits where the counts say one is queued or the header says it stopped.
    pub(super) fn watch_now(&self) {
        let word = {
            let feed = self.feed.borrow();
            feed.raw().map(|raw| {
                let watcher = get(raw, "header")
                    .map(|h| s(h, "watcher"))
                    .unwrap_or_default();
                let queued = get(raw, "counts").is_some_and(|c| nv::n(c, "queued") > 0)
                    || eq(&watcher, "stopped");
                watch_word(false, eq(&watcher, "running"), queued)
            })
        };
        let word = word.unwrap_or("");
        if self.ui.get_queue_note() != word {
            self.ui.set_queue_note(word.into());
        }
    }

    /// A pick: by the list line's key, a snapshot row's own key or the
    /// chat's id. The chat's card is asked for ([Shell::card_ask]).
    pub(super) fn pick(&self, arg: &str) -> Answered {
        let target = {
            let st = self.list.borrow();
            let b = &st.built;
            b.items
                .iter()
                .position(|i| i.key == arg)
                .or_else(|| b.row_keys.iter().position(|k| !k.is_empty() && k == arg))
                .or_else(|| b.items.iter().position(|i| eq(&i.id, arg)))
                .map(|at| Target::of(&b.items[at]))
        };
        let Some(t) = target else {
            selflog::line(&format!("console: pick {arg}: no such chat in the list"));
            return self.answer(&format!("no chat {arg} in the list"), "warn");
        };
        self.card_ask(&t)
    }

    /// The chat's card on the panel, where its message box is: the chat handed
    /// over in console-write.json, the panel told and the right to come to the
    /// front given, the console staying up beside it. The word is the panel's
    /// own, not the host's snapshot's, so a stale one is no bar.
    pub(super) fn card_ask(&self, t: &Target) -> Answered {
        let file = self.paths.console_write();
        if let Err(e) = chatq_core::fsx::save_text(&file, &t.row().to_string()) {
            selflog::line(&format!("console: {} not written: {e}", file.display()));
            return self.answer(&format!("its card could not be asked for: {e}"), "warn");
        }
        if !wire::send_verb("write") {
            return self.answer("its card could not be asked for", "warn");
        }
        *self.picked.borrow_mut() = t.key.clone();
        selflog::line(&format!("console: asked for the card of chat {}", t.id));
        // whichever process shows the panel: its pid is not the host's
        crate::open::grant(&[u32::MAX]);
        self.answer(&format!("opening {}", t.title), "dim")
    }

    // ---- K51: the index ----------------------------------------------------

    /// The index looked at (`Update-ChatConsoleIndex`): read
    /// again when its file's stamp is not the pool's, a sync step that ran
    /// seen to its end, and one started when the file is old.
    fn index_tick(&self) {
        let file = index::file(&self.paths);
        self.list.borrow_mut().parsed = true;
        let stamp = index::stamp(&file);
        let read = {
            let st = self.list.borrow();
            stamp
                .clone()
                .filter(|s| st.stamp.as_ref() != Some(s) && !st.reading)
        };
        if let Some(stamp) = read {
            self.index_read_start(stamp);
        }
        let now = Instant::now();
        let due = {
            let st = self.list.borrow();
            !self.no_sync
                && index::sync_due(
                    st.syncing(),
                    index::is_old(&file, std::time::SystemTime::now()),
                    st.sync_at,
                    now,
                )
        };
        if due {
            self.sync_start(now);
        }
    }

    fn index_read_start(&self, stamp: String) {
        self.list.borrow_mut().reading = true;
        let paths = self.paths.clone();
        let t = Instant::now();
        // test seam: CHATQ_CONSOLE_INDEX_SLOW=<ms> holds the read back, so the
        // list's "reading the chats..." can be looked at before it is gone
        let slow = std::env::var("CHATQ_CONSOLE_INDEX_SLOW")
            .ok()
            .and_then(|v| v.parse::<u64>().ok());
        worker::then(
            "console-index",
            move || {
                if let Some(ms) = slow {
                    std::thread::sleep(Duration::from_millis(ms));
                }
                let pool = index::read(&paths);
                (pool, t.elapsed().as_millis())
            },
            |s, r| s.index_ended(stamp, r),
        );
    }

    /// The read's thread ended. A failed one is not tried again until the
    /// file changes.
    fn index_ended(&self, stamp: String, r: Result<(Vec<PoolChat>, u128), worker::Failed>) {
        match r {
            Ok((pool, ms)) => self.index_done(stamp, pool, ms),
            Err(f) => {
                {
                    let mut st = self.list.borrow_mut();
                    st.reading = false;
                    st.stamp = Some(stamp);
                }
                self.say(
                    &format!("the chat list could not be read - {}", f.why()),
                    "warn",
                );
                self.chats_now();
            }
        }
    }

    fn index_done(&self, stamp: String, pool: Vec<PoolChat>, ms: u128) {
        selflog::line(&format!(
            "console: the index read, {} chats in {ms} ms off the window's thread",
            pool.len()
        ));
        {
            let mut st = self.list.borrow_mut();
            st.reading = false;
            st.stamp = Some(stamp);
            st.pool = pool;
        }
        self.chats_now();
    }

    /// The index brought up to date on a thread of its own: [chat_index::sync] for
    /// Claude's and Codex's chats, as Windows PowerShell 5.1's `Sync-ChatIndex`
    /// writes the file (the edition whose `When` strings the pool reads). The
    /// other two homes are for its tombstone step alone. The file it wrote is
    /// found by the next pass's stamp.
    ///
    /// Deferred: DEFERRED.md "The console's index sync in PowerShell" (the
    /// shell keeps a PowerShell writer beside this one)
    fn sync_start(&self, now: Instant) {
        let mut st = self.list.borrow_mut();
        st.sync_at = Some(now);
        if st.syncing() {
            return;
        }
        if st.sync_began.is_some() {
            selflog::line("console: the last index sync is given up on");
        }
        // told with the sync's word, so that an abandoned one's is known
        let gen_no = st.syncs + 1;
        let data = self.paths.data().to_path_buf();
        let homes = Homes {
            claude: claude_home(),
            codex: codex_home(),
            gemini: gemini_home(),
            copilot: copilot_home(),
        };
        st.sync_began = Some(now);
        st.syncs = gen_no;
        selflog::line("console: the index is old - syncing it");
        drop(st);
        let t = Instant::now();
        worker::then(
            "console-sync",
            move || chat_index::sync(&data, &homes, Flavour::Desktop),
            move |s, r| s.sync_done(gen_no, r, t.elapsed().as_millis()),
        );
    }

    /// The sync, once it has ended: said in the log. A failure leaves the
    /// index as it was, and the list what it held. The `n`th sync's word
    /// after a later one began (it was given up on) only says so.
    fn sync_done(&self, n: u32, done: Result<chat_index::Outcome, worker::Failed>, ms: u128) {
        {
            let mut st = self.list.borrow_mut();
            if n != st.syncs {
                drop(st);
                selflog::line(&format!("console: a sync given up on ended after {ms} ms"));
                return;
            }
            st.sync_began = None;
        }
        match done {
            Ok(o) => match o.save_error {
                None => selflog::line(&format!(
                    "console: index synced (fresh {}, wrote {}) in {ms} ms",
                    o.fresh, o.wrote
                )),
                Some(e) => selflog::line(&format!("console: index sync failed after {ms} ms: {e}")),
            },
            Err(f) => {
                selflog::line(&format!("console: index sync failed after {ms} ms"));
                self.say(
                    &format!(
                        "the chat list could not be brought up to date - {}",
                        f.why()
                    ),
                    "warn",
                );
            }
        }
    }

    /// What `text list` says: one line a line of the list, tab-separated -
    /// kind, key, title, project, clock, words, tone, unread.
    pub(super) fn list_text(&self) -> String {
        let st = self.list.borrow();
        st.built
            .entries
            .iter()
            .map(|e| {
                format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    e.kind.word(),
                    e.key,
                    e.title,
                    e.project,
                    e.clock,
                    e.words,
                    e.tone,
                    if e.unread { "unread" } else { "" }
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// What `text index` says: how the index stands, for a test to wait on.
    pub(super) fn index_text(&self) -> String {
        let st = self.list.borrow();
        let state = if st.reading {
            "reading"
        } else if st.stamp.is_some() {
            "read"
        } else {
            "none"
        };
        format!("{state} {} chats, {} syncs", st.pool.len(), st.syncs)
    }
}

/// Windows PowerShell 5.1, the edition the steps run in (the delete's, the
/// send's).
pub(super) fn powershell_51() -> String {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    std::path::Path::new(&root)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
        .to_string_lossy()
        .into_owned()
}
