// The queue and the box over its foot (K40, K41, K43, K49, K50): the
// jobs as the WPF console's `Update-ChatConsoleQueue` lists them - the open
// ones, then those that ended in the last day, newest first, each with where
// it stands - and the one picked in full ([details]). Before them stand
// the chats cut off, as the chat list has them ([cut_row]), and VS Code's
// tasks, from the snapshot ([tasks](super::tasks)). All of them are under
// their projects' headings, the panel's own ([grouped]). A row's bin, there under
// the pointer, removes its job: it asks "sure?" for 5 s, as
// `Invoke-ChatConsoleJobAction` does. A cut-off chat's row has no bin.
//
// What they show is read from disk on a worker thread, every 2 s and
// after each write (a click's own look at the job files it is about to
// change, in Remove and Don't continue, is on the window's thread, as the
// write behind it is): the jobs, their prompts' first lines, the sends' times (the
// blocks behind them are looked at every 10 s at most), and, for the job
// picked, its auto marker, its files and its prompt. The pane is made on the
// window's thread from what came back.
//
// Ids, for `click <id>` (acts.rs `act`): job:<id> picks a job, remove:<id>
// is its row's bin and the box's, cancel:<id> the box's over a run (it asks as
// the bin does, then runs the act's `cancel`), sheetclose shuts the box (Esc,
// a press beside it, or the window losing the focus), dontjob:<id> (acts.rs)
// is Don't continue, jobopen:<id> is Open in VS Code, or Watch while it runs,
// and jobact:<what>[=<value>]:<id> are the buttons of the act `console-job`
// (send.rs). editsave is the box's pencil, the act's `save` of its words, and
// boxsend its paper plane ([Shell::box_send]).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::Instant;

use chatq_core::attach;
use chatq_core::board::{Block, prompt_stats, read_prompt};
use chatq_core::fsx::read_json;
use chatq_core::joblog;
use chatq_core::jobs::{find_exact, get_jobs, is_continue, state_in};
use chatq_core::jobstore::{Removed, remove_job};
use chatq_core::permitlive::LIVE;
use chatq_core::time::Flavour;
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::autochip::auto_when;
use chatq_overlay_collect::marks::marker_key;
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::queue::{eta_send_at, get_blocks, slots};
use chatq_overlay_collect::types::{Env, JobView};
use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use serde_json::{Value, json};
use slint::{Model, ModelRc, VecModel};

use super::chats::Entry;
use super::compose::Dd;
use super::details::{self, Facts, Head, Line, Words};
use super::model::job_status::{Short, Status, date, job_short, job_status};
use super::model::remove_step::{KEEP_MS, RemoveStep, remove_step};
use super::model::select::{Chat, select_chats};
use super::send::{Native, Outcome, What, job_key};
use super::state;
use super::tasks::{self, is_task};
use super::tips;
use super::view::{BoxHead, ConsoleWindow, DdAt, DetailRow, JobBtn, Opt, QueueRow};
use super::{Answered, worker};
use super::{Shell, keys, with_shell};
use crate::device::cards::Pending;
use crate::hud::{folder_key, quest_name, window_name};
use crate::model::{get, s};
use crate::permit::{self, Ask, End};
use crate::selflog;

/// How long a request's buttons take no click once the requests before them, or
/// the call they are for, changed.
const ASKS_STILL: std::time::Duration = std::time::Duration::from_millis(800);

/// How often the queue is read on its own.
pub const EVERY_MS: u64 = 2000;
/// How long the blocks behind the sends' times are kept before they are
/// looked at again: the scan reads transcripts.
const BLOCKS_MS: u128 = 10_000;

// ---- the rows -----------------------------------------------------------------

/// A job of the queue list, a VS Code task or a chat cut off, as it is told;
/// or a project's heading over them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// the job's id, the task's key, or the chat list's key of the chat; a
    /// heading's is `in:<folder>`
    pub id: String,
    /// a project's heading: `title` its name, `cwd` its folder ("" for one
    /// known by name alone, which has no +), `bare` one with no row under it,
    /// `window` one with a window of VS Code on that very folder
    pub head: bool,
    pub bare: bool,
    pub window: bool,
    /// where the row belongs: its folder, else its project's name
    pub cwd: String,
    pub project: String,
    /// a job that has ended, which a project not open in VS Code does not show
    pub ended: bool,
    /// the job's number, "" for a task or a chat
    pub seq: String,
    pub title: String,
    /// the prompt's first line, `continue` for a continue
    pub first: String,
    pub words: String,
    pub tone: &'static str,
    /// `words` as a mark and a figure for the row's end, `words` their tooltip
    pub short: Short,
    /// a job that starts a new chat: a plus before its title
    pub fresh: bool,
    pub selected: bool,
    /// the bin's words: `Remove`, `sure?` while it asks, "" for no bin
    pub del_label: &'static str,
    pub del_tip: &'static str,
    /// a cut-off chat's buttons, "" for none
    pub go: &'static str,
    pub go_tip: String,
    pub open: &'static str,
    pub open_tip: &'static str,
}

/// Whether a row's id is a cut-off chat's: a job's has no colon, and a task's
/// key starts `t:`.
pub fn is_cut(id: &str) -> bool {
    id.starts_with("cutoff:")
}

/// Whether a row's id is a chat's own request ([Ask::row]).
pub fn is_live(id: &str) -> bool {
    id.strip_prefix(LIVE).is_some_and(|r| r.starts_with(':'))
}

/// The requests of the user's own chats, the list's first lines under a
/// heading of their own: no job to stand under, and each soon runs out.
fn live_rows<Tz: TimeZone>(asks: &[Ask], sel: &str, zone: &Tz) -> Vec<Row> {
    let mut out: Vec<Row> = asks
        .iter()
        .filter(|a| a.live())
        .map(|a| {
            let id = a.row();
            let (words, tone, short) = ask_says(a, zone);
            Row {
                title: a.title.clone(),
                selected: id == sel,
                words,
                tone,
                short,
                id,
                ..Row::default()
            }
        })
        .collect();
    if !out.is_empty() {
        let head = Row {
            id: format!("{LIVE}:"),
            head: true,
            title: "Your chats ask".into(),
            ..Row::default()
        };
        out.insert(0, head);
    }
    out
}

/// A chat cut off as a row of the queue, from the chat list's own line of it
/// and the chat's folder: its title, what its state says (when it comes back
/// is in it), and the line's buttons. No bin: a job's stands there, and here
/// nothing deletes a chat.
pub fn cut_row(e: &Entry, cwd: &str) -> Row {
    Row {
        id: e.key.clone(),
        title: e.title.clone(),
        cwd: cwd.to_string(),
        project: e.project.clone(),
        words: e.words.clone(),
        tone: e.tone,
        short: e.short.clone(),
        go: e.go,
        go_tip: if e.go == "Continue" {
            e.tip.clone()
        } else {
            e.dont_tip.clone()
        },
        open: e.open,
        open_tip: e.open_tip,
        ..Row::default()
    }
}

/// Whether a job's row has the bin: not a running one, which is cancelled
/// first, and not the continue auto-continue has waiting, which the details'
/// Don't continue drops.
fn bin_offered(j: &Value) -> bool {
    !state_in(j, &["running"]) && !(state_in(j, &["queued"]) && get(j, "auto").is_some_and(truthy))
}

/// Whether a job waits or runs: the states the list always shows.
fn is_open(j: &Value) -> bool {
    state_in(j, &["queued", "running", "needs-input"])
}

/// The jobs the list shows, in its order: the open ones in the queue's own,
/// then those that ended in the last day, the latest end first.
pub fn listed<'a, Tz: TimeZone>(
    jobs: &'a [Value],
    now: NaiveDateTime,
    zone: &Tz,
) -> Vec<&'a Value> {
    let day = now - chrono::Duration::days(1);
    let ended = |j: &Value| date(get(j, "endedAt"), zone);
    let open = jobs.iter().filter(|j| is_open(j));
    let mut shut: Vec<(Option<NaiveDateTime>, &Value)> = jobs
        .iter()
        .filter(|j| !is_open(j))
        .map(|j| (ended(j), j))
        .filter(|(at, _)| at.is_some_and(|a| a > day))
        .collect();
    shut.sort_by_key(|s| std::cmp::Reverse(s.0));
    open.chain(shut.into_iter().map(|(_, j)| j)).collect()
}

/// The list's rows: `etas` and `firsts` by job id, `sel` the job picked,
/// `asking` the job whose bin asks "sure?" ("" for none of either).
pub fn rows<Tz: TimeZone>(
    jobs: &[Value],
    etas: &HashMap<String, String>,
    firsts: &HashMap<String, String>,
    now: NaiveDateTime,
    zone: &Tz,
    sel: &str,
    asking: &str,
) -> Vec<Row> {
    listed(jobs, now, zone)
        .into_iter()
        .map(|j| {
            let id = s(j, "id");
            let eta = etas.get(&id).map_or("", String::as_str);
            let st = job_status(j, eta, now, zone);
            let (del_label, del_tip) = match bin_offered(j) {
                false => ("", ""),
                true if !asking.is_empty() && id == asking => ("sure?", tips::REMOVE),
                true => ("Remove", tips::REMOVE),
            };
            Row {
                del_label,
                del_tip,
                seq: s(j, "seq"),
                title: s(j, "title"),
                fresh: s(j, "kind").eq_ignore_ascii_case("new"),
                first: firsts.get(&id).cloned().unwrap_or_default(),
                words: st.text,
                tone: st.tone,
                short: job_short(j, eta, now, zone),
                selected: !sel.is_empty() && id == sel,
                cwd: s(j, "cwd"),
                ended: !is_open(j),
                id,
                ..Row::default()
            }
        })
        .collect()
}

/// `rows` under their projects' headings, as the panel's dividers part its
/// chats ([folder_groups](crate::hud::folder_groups)): the project of the first
/// row first, then the other folders open in VS Code. `open` is those windows,
/// name and folder (None before a snapshot names them). What has ended in a
/// project with no window is left out, but for the row picked. With words
/// searched for, only the rows that have every one of them (in the title, the
/// prompt's first line or the project) and the projects named by them stand,
/// open or not, those of `known` (the folders used last) with them.
pub fn grouped(
    rows: Vec<Row>,
    open: Option<&[(String, String)]>,
    known: &[String],
    search: &str,
) -> Vec<Row> {
    let searched = !search.is_empty();
    // in an open folder, or under it (a worktree's, a part's). No window open
    // at all hides nothing: VS Code is shut, or its extension not there
    let is_window = |key: &str| {
        open.is_none_or(|o| {
            o.is_empty()
                || o.iter().any(|(_, cwd)| {
                    let w = folder_key(cwd);
                    !w.is_empty()
                        && key
                            .strip_prefix(&w)
                            .is_some_and(|t| t.is_empty() || t.starts_with('/'))
                })
        })
    };
    let heading = |title: String, cwd: String| Row {
        id: format!("in:{cwd}"),
        head: true,
        title,
        cwd,
        ..Row::default()
    };
    let mut groups: Vec<(String, Row, Vec<Row>)> = Vec::new();
    for r in rows {
        let at = if r.cwd.trim().is_empty() {
            &r.project
        } else {
            &r.cwd
        };
        let key = folder_key(at);
        if r.ended && !r.selected && !searched && !is_window(&key) {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(g) => g.2.push(r),
            None => {
                let name = quest_name(&json!({ "project": r.project, "cwd": r.cwd }));
                groups.push((key, heading(name, r.cwd.clone()), vec![r]));
            }
        }
    }
    let windows = open.unwrap_or_default().iter().cloned();
    let used = known.iter().map(|f| (String::new(), f.clone()));
    for (window, cwd) in windows.chain(used).filter(|(_, cwd)| !cwd.is_empty()) {
        let key = folder_key(&cwd);
        if groups.iter().all(|g| g.0 != key) {
            let name = window_name(&json!({ "window": window, "cwd": cwd }));
            groups.push((key, heading(name, cwd), Vec::new()));
        }
    }
    let has = |title: String, project: &str| {
        let chat = Chat {
            title,
            project: project.into(),
        };
        !select_chats(&[Some(chat)], search, 0).is_empty()
    };
    let mut out = Vec::new();
    for (key, mut head, mut rows) in groups {
        if searched {
            rows.retain(|r| {
                // the plus before a new chat's title is "new:" to a search
                let new = if r.fresh { "new: " } else { "" };
                has(format!("{new}{} {}", r.title, r.first), &head.title)
            });
            if rows.is_empty() && !has(String::new(), &head.title) {
                continue;
            }
        }
        head.bare = rows.is_empty();
        head.window = open
            .unwrap_or_default()
            .iter()
            .any(|(_, cwd)| !cwd.is_empty() && folder_key(cwd) == key);
        out.push(head);
        out.extend(rows);
    }
    out
}

impl Row {
    /// What the row starts with: `#7`, `task`, or `cut`, which the window
    /// leaves out: the row's words say it.
    fn mark(&self) -> String {
        if is_cut(&self.id) {
            "cut".into()
        } else if is_task(&self.id) {
            "task".into()
        } else if is_live(&self.id) {
            "ask".into()
        } else {
            format!("#{}", self.seq)
        }
    }
}

impl From<&Row> for QueueRow {
    fn from(r: &Row) -> QueueRow {
        QueueRow {
            id: r.id.as_str().into(),
            seq: if is_cut(&r.id) || is_live(&r.id) || r.head {
                String::new()
            } else {
                r.mark()
            }
            .into(),
            title: r.title.as_str().into(),
            first: r.first.as_str().into(),
            words: r.words.as_str().into(),
            tone: r.tone.into(),
            mark: r.short.mark.into(),
            short: r.short.text.as_str().into(),
            fresh: r.fresh,
            selected: r.selected,
            empty: false,
            cursor: false,
            del_label: r.del_label.into(),
            del_tip: r.del_tip.into(),
            cut: is_cut(&r.id),
            head: r.head,
            bare: r.bare,
            cwd: r.cwd.as_str().into(),
            window: r.window,
            go_label: r.go.into(),
            go_tip: r.go_tip.as_str().into(),
            open_label: r.open.into(),
            open_tip: r.open_tip.into(),
        }
    }
}

fn job_btn(b: Option<&details::Btn>) -> JobBtn {
    b.map_or_else(JobBtn::default, |b| JobBtn {
        label: b.label.as_str().into(),
        id: b.id.as_str().into(),
        off: b.off,
        tip: b.tip.as_str().into(),
        icon: b.icon.into(),
    })
}

impl BoxHead {
    pub(super) fn of(h: &Head) -> BoxHead {
        BoxHead {
            seq: h.seq.as_str().into(),
            title: h.title.as_str().into(),
            words: h.words.as_str().into(),
            tone: h.tone.into(),
            mark: h.short.mark.into(),
            short: h.short.text.as_str().into(),
            bin: job_btn(Some(&h.bin)),
        }
    }
}

impl From<&Line> for DetailRow {
    fn from(l: &Line) -> DetailRow {
        DetailRow {
            text: l.text.as_str().into(),
            tone: l.tone.into(),
            size: l.size,
            bold: l.bold,
            whole: l.whole,
            chips: l.chips,
            slot: 0,
            mark: l.mark.into(),
            dot: l.dot.into(),
            right: l.right.as_str().into(),
            right_mark: l.right_mark.into(),
            tip: l.tip.as_str().into(),
            // a dropdown line's boxes are [Runs]'s to set
            d1: DdAt::default(),
            d2: DdAt::default(),
            d3: DdAt::default(),
            // a dropdown line's choices are its rows ([Runs]), not buttons
            b1: job_btn(l.btns.first().filter(|_| !l.chips)),
            b2: job_btn(l.btns.get(1).filter(|_| !l.chips)),
            b3: job_btn(l.btns.get(2).filter(|_| !l.chips)),
        }
    }
}

/// The three dropdowns of the details (a waiting job has When, then Mode
/// and Model, or a Codex job's Sandbox): the window holds each one's rows,
/// press ids and words as `run-*` of its slot, and a `chips` line says which it
/// draws. Kept in the window's models, as the form's are, because a
/// list is open only while its line is the same one: a row rebuilt on every
/// redraw would shut it.
pub(super) struct Runs([Dd; 3]);

impl Runs {
    pub fn new() -> Runs {
        Runs([Dd::new(), Dd::new(), Dd::new()])
    }

    /// Wired once.
    pub fn wire(&self, ui: &ConsoleWindow) {
        let [a, b, c] = &self.0;
        ui.set_run_rows_1(ModelRc::from(a.rows.clone()));
        ui.set_run_ids_1(ModelRc::from(a.vals.clone()));
        ui.set_run_rows_2(ModelRc::from(b.rows.clone()));
        ui.set_run_ids_2(ModelRc::from(b.vals.clone()));
        ui.set_run_rows_3(ModelRc::from(c.rows.clone()));
        ui.set_run_ids_3(ModelRc::from(c.vals.clone()));
    }

    /// `lines` into the details' list: the dropdown lines take a slot each, in
    /// order, and their choices go to that slot's models. A choice's press id
    /// is the chip's own (`jobact:mode=<v>:<job>`). Dropdowns that follow one
    /// another stand on one line where a window `window` pixels wide holds
    /// them ([packed]).
    pub fn show(
        &self,
        ui: &ConsoleWindow,
        model: &VecModel<DetailRow>,
        lines: &[Line],
        window: f32,
    ) {
        let mut chips = lines.iter().filter(|l| l.chips);
        let words: Vec<_> = self
            .0
            .iter()
            .map(|dd| {
                dd.set(
                    chips
                        .next()
                        .map(|l| {
                            l.btns
                                .iter()
                                .map(|b| Opt {
                                    label: b.label.as_str().into(),
                                    value: b.id.as_str().into(),
                                    tip: b.tip.as_str().into(),
                                    on: b.on,
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                )
            })
            .collect();
        ui.set_run_sum_1(words[0].clone());
        ui.set_run_sum_2(words[1].clone());
        ui.set_run_sum_3(words[2].clone());
        fill(model, packed(lines, window - details::AROUND));
    }
}

/// What a dropdown's box takes of its line: the words chosen in it, at 6 px a
/// character, the 36 px of its padding and chevron (widgets' `Pick`), and 2 px
/// to spare.
fn box_width(l: &Line) -> f32 {
    let on = l
        .btns
        .iter()
        .find(|b| b.on)
        .map_or("", |b| b.label.as_str());
    (on.chars().count() as f32 * 6.0 + 38.0).clamp(60.0, 170.0)
}

/// The details' rows of `lines`, in `room` pixels: a row a line, but for the
/// dropdowns, which share one while their marks and boxes fit it. A row's
/// dropdowns take its `slot` and the ones after it.
fn packed(lines: &[Line], room: f32) -> Vec<DetailRow> {
    // a box's mark and the gap to it, and the gap between two dropdowns
    const MARK: f32 = 15.0;
    const GAP: f32 = 8.0;
    let mut rows: Vec<DetailRow> = Vec::new();
    let (mut slot, mut used) = (0, 0.0);
    for l in lines {
        if !l.chips {
            rows.push(DetailRow::from(l));
            used = 0.0;
            continue;
        }
        slot += 1;
        let width = box_width(l);
        let at = DdAt {
            mark: l.mark.into(),
            label: l.text.as_str().into(),
            width,
        };
        let takes = MARK + width;
        match rows.last_mut() {
            Some(r) if used > 0.0 && used + GAP + takes <= room => {
                if r.d2.label.is_empty() {
                    r.d2 = at;
                } else {
                    r.d3 = at;
                }
                used += GAP + takes;
            }
            _ => {
                let mut r = DetailRow::from(l);
                (r.slot, r.d1) = (slot, at);
                rows.push(r);
                used = takes;
            }
        }
    }
    rows
}

/// `rows` into `model`: a row that changed is written, rows past the end of
/// the model added and its extra ones dropped, so a list the user has
/// scrolled keeps its place while the lines under it come and go.
pub fn fill<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    let have = model.row_count();
    for (i, r) in rows.iter().enumerate().take(have) {
        if model.row_data(i).as_ref() != Some(r) {
            model.set_row_data(i, r.clone());
        }
    }
    if rows.len() > have {
        model.extend(rows.into_iter().skip(have));
    } else {
        while model.row_count() > rows.len() {
            model.remove(model.row_count() - 1);
        }
    }
}

// ---- the read -----------------------------------------------------------------

/// What the worker is asked.
struct Req {
    paths: OverlayPaths,
    sel: String,
    /// the job whose reply is held and the size its log was then
    held: Option<(String, u64)>,
}

/// What the worker read for the job picked.
struct Picked {
    id: String,
    auto_note: String,
    dont_tip: String,
    files: String,
    /// `files`' names and size apart ([Facts::file_names])
    file_names: String,
    file_size: String,
    /// the job's transcript is a file ([Facts::chat_there])
    chat_there: bool,
    /// the prompt as the box's text starts from
    /// (`Read-ChatqPrompt`), "" for a job whose prompt is not edited
    prompt: String,
    /// for a finished job, its log's size and last words
    reply: Option<Reply>,
}

/// A finished job's last words, from its log: `text` is None where the log is
/// still the size the held words were read at.
#[derive(Clone)]
struct Reply {
    len: u64,
    text: Option<String>,
}

/// One read of the queue.
struct Fresh {
    jobs: Vec<Value>,
    etas: HashMap<String, String>,
    firsts: HashMap<String, String>,
    picked: Option<Picked>,
    /// the watcher's blocks as the send preview reads them
    /// ([blocks_value]); looked at on the worker, never on the window's thread
    blocks: Value,
    /// the N the watcher runs with (state.json's `slots`)
    slots: u32,
    /// the permission requests the runs wait on, the next to run out first
    asks: Vec<Ask>,
}

/// The number of the job a send to `chat` waits for, 0 for none
/// (`Update-ChatConsolePreview`): with one slot the job
/// running; with `slots` several, the one running in that chat, else the first
/// only while every slot is taken.
fn waits_for(jobs: &[Value], provider: &str, chat: Option<&str>, slots: u32) -> i32 {
    let runs: Vec<&Value> = jobs.iter().filter(|j| state_in(j, &["running"])).collect();
    let own = chat.filter(|_| slots > 1).and_then(|c| {
        runs.iter().find(|j| {
            s(j, "provider").eq_ignore_ascii_case(provider)
                && s(j, "sessionId").eq_ignore_ascii_case(c)
        })
    });
    let waits = match own {
        Some(j) => Some(*j),
        None if slots <= 1 || runs.len() as u32 >= slots => runs.first().copied(),
        None => None,
    };
    waits.map_or(0, |j| s(j, "seq").parse::<i32>().unwrap_or(0))
}

/// How many queued jobs a send in turn goes after: `provider`'s, or with no
/// limit on N only those of the chat it goes to, since no other holds it.
fn ahead_of(jobs: &[Value], provider: &str, chat: Option<&str>, slots: u32) -> i32 {
    jobs.iter()
        .filter(|j| state_in(j, &["queued"]) && s(j, "provider").eq_ignore_ascii_case(provider))
        .filter(|j| {
            slots < chatq_core::board::NO_CAP
                || chat.is_some_and(|c| s(j, "sessionId").eq_ignore_ascii_case(c))
        })
        .count() as i32
}

/// The blocks as `Get-ChatConsoleBlockFrom` takes the
/// watcher's: a lane's name to `{ until (epoch ms), type, source }`.
fn blocks_value(b: &[(String, Block)]) -> Value {
    let mut m = serde_json::Map::new();
    for (lane, b) in b {
        m.insert(
            lane.clone(),
            json!({
                "until": b.until.map(|u| u.timestamp_millis()),
                "type": b.kind,
                "source": b.source,
            }),
        );
    }
    Value::Object(m)
}

/// The blocks the sends' times go by, and when they were looked at.
type Looked = Option<(Instant, Vec<(String, Block)>)>;
static BLOCKS: Mutex<Looked> = Mutex::new(None);

fn blocks(paths: &OverlayPaths, env: &Env) -> Vec<(String, Block)> {
    let mut held = BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, b)) = held.as_ref()
        && at.elapsed().as_millis() < BLOCKS_MS
    {
        return b.clone();
    }
    let lock = paths.core.lock();
    let b = get_blocks(
        paths,
        &|| chatq_overlay_collect::watch::alive(&lock),
        Utc::now(),
        env,
    );
    *held = Some((Instant::now(), b.clone()));
    b
}

/// The prompt's first line of a job, `continue` for a continue
/// (`Update-ChatConsoleQueue`).
fn first_of(j: &Value, queue_dir: &str) -> String {
    let cont = |name: &str| is_continue(chatq_core::json::get(Some(j), name));
    if cont("kind") || cont("retryAs") {
        return "continue".into();
    }
    read_prompt(queue_dir, j)
        .ok()
        .flatten()
        .map(|p| prompt_stats(&p).first)
        .unwrap_or_default()
}

/// When each waiting job of `jobs` is sent, by its id, as the queue says it.
fn etas(
    jobs: &[Value],
    looked: &[(String, Block)],
    slots: u32,
    env: &Env,
) -> HashMap<String, String> {
    let mut etas = HashMap::new();
    if jobs.iter().any(|j| state_in(j, &["queued"])) {
        let views: Vec<JobView> = jobs
            .iter()
            .map(|j| JobView {
                job: j.clone(),
                first: String::new(),
            })
            .collect();
        let (eta, _) = eta_send_at(&views, looked, slots, Utc::now(), env);
        for j in jobs {
            let id = s(j, "id");
            if let Some(e) = eta.get(&id) {
                etas.insert(id, e.clone());
            }
        }
    }
    etas
}

/// A message waiting for its chat, as the chat's hover card counts it
/// (app/compose.rs).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Waiting {
    pub id: String,
    pub provider: String,
    pub session: String,
    /// when it goes, or what it waits for
    pub says: String,
    /// the continue auto-continue queued, which a cut-off chat's card shows
    /// as its answer already
    pub auto: bool,
}

/// Every queued job, in the queue's order.
pub(crate) fn waiting(paths: &OverlayPaths) -> Vec<Waiting> {
    let env = Env::real(Flavour::Desktop);
    let queue_dir = paths.core.queue_dir();
    let jobs = get_jobs(&queue_dir, env.fl, env.zone);
    if !jobs.iter().any(|j| state_in(j, &["queued"])) {
        return Vec::new();
    }
    let now = Local::now().naive_local();
    let etas = etas(&jobs, &blocks(paths, &env), slots(paths, &env), &env);
    jobs.iter()
        .filter(|j| state_in(j, &["queued"]))
        .map(|j| {
            let id = s(j, "id");
            let eta = etas.get(&id).map_or("", String::as_str);
            Waiting {
                provider: s(j, "provider"),
                session: s(j, "sessionId"),
                says: job_status(j, eta, now, &Local).text,
                auto: get(j, "auto").is_some_and(truthy),
                id,
            }
        })
        .collect()
}

/// The job of the chat of `session` that the card's queued line speaks of:
/// the first message waiting, in the queue's order. The continue auto-continue
/// queued only where nothing else waits, as the card's line leaves it out
/// (app/compose.rs).
fn first_waiting(jobs: &[Value], session: &str) -> Option<String> {
    let of = || (jobs.iter()).filter(|j| state_in(j, &["queued"]) && s(j, "sessionId") == session);
    of().find(|j| !get(j, "auto").is_some_and(truthy))
        .or_else(|| of().next())
        .map(|j| s(j, "id"))
}

/// The queue and what the job `req.sel` needs, read from the files.
fn read(req: &Req) -> Fresh {
    let env = Env::real(Flavour::Desktop);
    let queue_dir = req.paths.core.queue_dir();
    let dir = queue_dir.to_string_lossy().into_owned();
    let jobs = get_jobs(&queue_dir, env.fl, env.zone);
    let now = Local::now().naive_local();
    let mut firsts = HashMap::new();
    for j in listed(&jobs, now, &Local) {
        firsts.insert(s(j, "id"), first_of(j, &dir));
    }
    // the sends' times, as every job's own: only a waiting job has one
    let looked = blocks(&req.paths, &env);
    let slots = slots(&req.paths, &env);
    let etas = etas(&jobs, &looked, slots, &env);
    let picked = (!req.sel.is_empty())
        .then(|| find_exact(&jobs, &req.sel))
        .flatten()
        .map(|j| pick_read(req, &env, j, now));
    Fresh {
        jobs,
        etas,
        firsts,
        picked,
        blocks: blocks_value(&looked),
        slots,
        asks: permit::open(
            &mut Pending::default(),
            Path::new(&req.paths.core.data),
            env.fl,
            Utc::now(),
        ),
    }
}

/// What the details of one job read of the disk.
fn pick_read(req: &Req, env: &Env, j: &Value, now: NaiveDateTime) -> Picked {
    let id = s(j, "id");
    let core = &req.paths.core;
    // the continue auto-continue queued: its marker's words, and what the
    // Don't continue's tip says it is not sent for
    let (mut auto_note, mut dont_tip) = (String::new(), String::new());
    if get(j, "auto").is_some_and(truthy) {
        let key = format!("{}_{}", s(j, "sessionId"), s(j, "cutUuid"));
        let marker = marker_key(&key)
            .then(|| read_json(&req.paths.auto_dir().join(format!("{key}.json")), env.fl))
            .flatten();
        auto_note = super::model::auto_note::auto_job_note(marker.as_ref(), now, &Local);
        let act = ActEnv::new(core.clone(), env.fl, env.zone);
        dont_tip = format!(
            "Not {} - its cut-off is not queued again; Continue on the chat's own row queues one",
            auto_when(&act, j)
        );
    }
    let files = attach::list_for(core, &id);
    let (file_names, file_size) = if files.is_empty() {
        Default::default()
    } else {
        attach::names_and_size(&files, &env.culture, ".", env.fl)
    };
    let files = attach::summary(&files, &env.culture, ".", env.fl);
    // a finished job's reply in full: the job keeps only an excerpt of it
    let reply = get(j, "result").is_some_and(truthy).then(|| {
        let path = core.log_dir().join(format!("{id}.jsonl"));
        let len = std::fs::metadata(path).map_or(0, |m| m.len());
        let held = req.held.as_ref().is_some_and(|h| h.0 == id && h.1 == len);
        let text = (!held).then(|| {
            joblog::entries(core, &id, joblog::CAP, env.fl)
                .into_iter()
                .rev()
                .find(|e| e.kind == joblog::Kind::Text)
                .map(|e| e.text)
                .unwrap_or_default()
        });
        Reply { len, text }
    });
    Picked {
        id,
        auto_note,
        dont_tip,
        files,
        file_names,
        file_size,
        reply,
        chat_there: {
            let p = s(j, "path");
            !p.is_empty() && std::path::Path::new(&p).exists()
        },
        prompt: if details::editable(j) {
            read_prompt(&core.queue_dir().to_string_lossy(), j)
                .ok()
                .flatten()
                .unwrap_or_default()
        } else {
            String::new()
        },
    }
}

/// `if ($x)` of a value read from JSON.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(t) => !t.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(_) => true,
    }
}

// ---- what the shell keeps -------------------------------------------------------

/// The seq of the job running in the chat of `job`, "" for none: two jobs of
/// one chat go one after the other.
fn running_beside(jobs: &[Value], job: &Value) -> String {
    let chat = s(job, "sessionId");
    jobs.iter()
        .find(|j| !chat.is_empty() && state_in(j, &["running"]) && s(j, "sessionId") == chat)
        .map(|j| s(j, "seq"))
        .unwrap_or_default()
}

/// What the shell keeps of the queue and the details.
pub(super) struct QueueState {
    pub rows_model: Rc<VecModel<QueueRow>>,
    pub lines_model: Rc<VecModel<DetailRow>>,
    runs: Runs,
    fresh: Option<Fresh>,
    /// the chats cut off, the list's first rows ([Shell::cuts_now])
    cuts: Vec<Row>,
    /// the job or the task picked, "" for none
    sel: String,
    /// what was asked of a task's window and is not seen done yet
    pub asked: Option<tasks::Asked>,
    /// the job the keys stand on while the list has them (K55), "" for none
    pub(super) cursor: String,
    /// the job whose bin asked "sure?", `cancel:<id>` where it is a run's,
    /// `permit:<key>` for an Allow of that request (`Ask::key`),
    /// and when
    confirm: Option<(String, Instant)>,
    /// when the picked job's requests last changed under the pointer
    asks_moved: Option<Instant>,
    /// the jobs Now was the last place picked for ([Shell::placed])
    now_asked: HashSet<String>,
    reading: bool,
    again: bool,
    /// reads begun, for a test to count
    reads: u32,
    /// the rows and lines as drawn, for `text`
    rows: Vec<Row>,
    head: Head,
    lines: Vec<Line>,
    /// the job whose words the box holds, and the file's
    /// words it was filled from, "" for a message ($C.EditFor and $C.EditWas):
    /// what is in the
    /// box and is not these is a change being typed, which a redraw keeps
    edit_for: String,
    edit_was: String,
    /// what that text is for: a job that starts, or is queued again, changes it
    edit_kind: Words,
    /// what was typed for a job and neither saved nor sent, by its id: the box
    /// goes with a press beside it, and has it again when the job is picked
    typed: HashMap<(String, Words), String>,
}

impl QueueState {
    pub fn new() -> QueueState {
        QueueState {
            rows_model: Rc::new(VecModel::default()),
            lines_model: Rc::new(VecModel::default()),
            runs: Runs::new(),
            fresh: None,
            cuts: Vec::new(),
            sel: String::new(),
            asked: None,
            cursor: String::new(),
            confirm: None,
            asks_moved: None,
            now_asked: HashSet::new(),
            reading: false,
            again: false,
            reads: 0,
            rows: Vec::new(),
            head: Head::default(),
            lines: Vec::new(),
            edit_for: String::new(),
            edit_was: String::new(),
            edit_kind: Words::Message,
            typed: HashMap::new(),
        }
    }

    pub fn sel_is(&self, id: &str) -> bool {
        self.sel == id
    }

    /// The words neither saved nor sent, for the state: those put aside, and
    /// the open box's where it is not what it was filled with. A job that has
    /// gone takes its words with it.
    fn typed_now(&self, open: &str) -> Vec<(String, Words, String)> {
        let mut out: Vec<(String, Words, String)> = self
            .typed
            .iter()
            .map(|((id, kind), text)| (id.clone(), *kind, text.clone()))
            .collect();
        if !self.edit_for.is_empty() && open != self.edit_was {
            out.push((self.edit_for.clone(), self.edit_kind, open.to_string()));
        }
        if let Some(f) = &self.fresh {
            out.retain(|(id, _, _)| find_exact(&f.jobs, id).is_some());
        }
        // a steady order, so the file changes only when the words do
        out.sort_by(|a, b| (&a.0, a.1 as u8).cmp(&(&b.0, b.1 as u8)));
        out
    }
}

/// Where a job stands whose run waits on `asks`: for you, not on its work.
fn asks_status<Tz: TimeZone>(asks: &[Ask], id: &str, zone: &Tz) -> Option<(Status, Short)> {
    let a = asks.iter().find(|a| a.row() == id && !a.answered)?;
    let (words, tone, short) = ask_says(a, zone);
    let status = Status {
        text: format!("needs you - {words}"),
        tone,
    };
    Some((status, short))
}

/// A request's words, their tone and what a line shows of them. One with risk
/// labels is red, the labels after its words and alone on the line: its end
/// has room for one of the two, and the words are the tooltip.
pub(super) fn ask_says<Tz: TimeZone>(a: &Ask, zone: &Tz) -> (String, &'static str, Short) {
    let short = details::ask_short(a, zone);
    let why = chatq_core::risk::words(&a.risk);
    if a.answered {
        (short.text.clone(), "dim", short)
    } else if why.is_empty() {
        (short.text.clone(), "waiting", short)
    } else {
        let words = format!("{} - {why}", short.text);
        (words, "error", Short { text: why, ..short })
    }
}

/// What a click on a button that asks says, by what the removal answered; `what`
/// is what it does (`remove #12`), `on` the button.
fn ask_words(step: RemoveStep, what: &str, on: &str) -> (String, &'static str) {
    let stale = step == RemoveStep::Stale;
    (
        format!(
            "{what}? Click {on} again within 5 s{}",
            if stale {
                " - the last ask had run out"
            } else {
                ""
            }
        ),
        if stale { "warn" } else { "dim" },
    )
}

impl Shell {
    /// Wired once, with the list.
    pub(super) fn wire_queue(&self) {
        let st = self.queue.borrow();
        self.ui.set_queue_rows(ModelRc::from(st.rows_model.clone()));
        self.ui
            .set_detail_rows(ModelRc::from(st.lines_model.clone()));
        st.runs.wire(&self.ui);
        self.ui.on_queue_move(|d| with_shell(|s| s.queue_move(d)));
        self.ui.on_queue_enter(|| with_shell(|s| s.queue_enter()));
        self.ui.on_queue_delete(|| with_shell(|s| s.queue_delete()));
    }

    /// Up (-1) or Down (+1) in the queue list: the cursor goes one job, past
    /// the headings, and the list is scrolled to show it (K55).
    pub(super) fn queue_move(&self, delta: i32) {
        let at = {
            let mut st = self.queue.borrow_mut();
            let ids: Vec<&str> = st
                .rows
                .iter()
                .filter(|r| !r.head)
                .map(|r| r.id.as_str())
                .collect();
            let Some(i) = keys::step(&ids, &st.cursor, delta) else {
                return;
            };
            let id = ids[i].to_string();
            let at = st.rows.iter().position(|r| r.id == id).unwrap_or(0);
            st.cursor = id;
            at
        };
        self.queue_now();
        self.ui
            .invoke_reveal_queue(at as f32 * keys::QUEUE_HEIGHT, keys::QUEUE_HEIGHT);
    }

    /// Enter or Space on the queue list: the line under the cursor is picked,
    /// if a search has not left it out since.
    pub(super) fn queue_enter(&self) {
        let id = {
            let st = self.queue.borrow();
            let at = st.rows.iter().find(|r| !r.head && r.id == st.cursor);
            at.map(|r| r.id.clone())
        };
        if let Some(id) = id {
            self.answered("list", self.job_pick(&id));
        }
    }

    /// Delete in the queue list: what a click on a row's bin does, through
    /// the same act, so the ask, its 5 s and its words are the click's. The
    /// row is the one the keys stand on, else the picked one, and it is not
    /// picked. A row with no bin (a running job's) takes no key.
    pub(super) fn queue_delete(&self) {
        let id = {
            let st = self.queue.borrow();
            let row = |id: &str| st.rows.iter().find(|r| r.id == id);
            match row(&st.cursor).or_else(|| row(&st.sel)) {
                Some(r) if !r.del_label.is_empty() => r.id.clone(),
                _ => return,
            }
        };
        self.act(&format!("remove:{id}"));
    }

    /// Once a second: a Remove asked and not answered in 5 s is put back to
    /// Remove, and said so (`Update-ChatConsoleAsks`).
    pub(super) fn queue_tick(&self) {
        self.task_tick();
        let old = {
            let mut st = self.queue.borrow_mut();
            let due = st
                .confirm
                .as_ref()
                .is_some_and(|(_, t)| t.elapsed().as_millis() as i64 > KEEP_MS);
            if due { st.confirm.take() } else { None }
        };
        let Some((id, _)) = old else { return };
        if id.starts_with("permit:") {
            self.queue_now();
            self.say(
                "not allowed - Allow was not clicked again within 5 s",
                "dim",
            );
            return;
        }
        let seq = self.job_seq(id.strip_prefix("cancel:").unwrap_or(&id));
        self.queue_now();
        self.say(
            &format!(
                "{} - the bin was not clicked again within 5 s",
                if seq.is_empty() {
                    "kept".to_string()
                } else {
                    format!("#{seq} kept")
                }
            ),
            "dim",
        );
    }

    fn job_seq(&self, id: &str) -> String {
        let st = self.queue.borrow();
        st.fresh
            .as_ref()
            .and_then(|f| find_exact(&f.jobs, id))
            .map(|j| s(j, "seq"))
            .unwrap_or_default()
    }

    /// What the send preview reads of the queue
    /// (`Update-ChatConsolePreview`): the jobs queued ahead
    /// ([ahead_of]), the number of the job the send waits for (0 for none), the
    /// watcher's blocks and its N (`slots`). The send is a new chat's: with
    /// several slots it waits for a job only when every slot is taken. A queue
    /// not yet read has none of them.
    pub(super) fn queue_view(&self, provider: &str) -> (i32, i32, Value, u32) {
        let st = self.queue.borrow();
        let Some(f) = &st.fresh else {
            return (0, 0, Value::Null, 1);
        };
        let ahead = ahead_of(&f.jobs, provider, None, f.slots);
        let running = waits_for(&f.jobs, provider, None, f.slots);
        (ahead, running, f.blocks.clone(), f.slots)
    }

    /// The N the watcher runs with, as the last read of the queue had it; 1
    /// before one.
    pub(super) fn queue_slots(&self) -> u32 {
        self.queue.borrow().fresh.as_ref().map_or(1, |f| f.slots)
    }

    /// The queue read on a worker thread: now, or when the one under way is
    /// done.
    pub(super) fn queue_read(&self) {
        let req = {
            let mut st = self.queue.borrow_mut();
            if st.reading {
                st.again = true;
                return;
            }
            st.reading = true;
            st.reads += 1;
            let held = (st.fresh.as_ref())
                .and_then(|f| f.picked.as_ref())
                .and_then(|p| Some((p.id.clone(), p.reply.as_ref()?.len)));
            Req {
                paths: self.paths.clone(),
                sel: st.sel.clone(),
                held,
            }
        };
        worker::then("console-queue", move || read(&req), |s, r| s.queue_ended(r));
    }

    /// The read's thread ended. A failed one leaves the list it had, and says
    /// that it may be old.
    fn queue_ended(&self, r: Result<Fresh, worker::Failed>) {
        match r {
            Ok(fresh) => self.queue_done(fresh),
            Err(f) => {
                let again = {
                    let mut st = self.queue.borrow_mut();
                    st.reading = false;
                    std::mem::take(&mut st.again)
                };
                self.say(
                    &format!(
                        "the queue could not be read, the list may be old - {}",
                        f.why()
                    ),
                    "warn",
                );
                if again {
                    self.queue_read();
                }
            }
        }
    }

    fn queue_done(&self, mut fresh: Fresh) {
        let again = {
            let mut st = self.queue.borrow_mut();
            st.reading = false;
            st.typed
                .retain(|(id, _), _| fresh.jobs.iter().any(|j| s(j, "id") == *id));
            // a log not read again leaves the words already held
            let old = st.fresh.as_ref().and_then(|f| f.picked.as_ref());
            if let (Some(new), Some(old)) = (fresh.picked.as_mut(), old)
                && new.id == old.id
                && let Some(reply) = new.reply.as_mut().filter(|r| r.text.is_none())
            {
                reply.text = old.reply.as_ref().and_then(|r| r.text.clone());
            }
            let held = |f: &Fresh| -> Vec<(String, bool)> {
                (f.asks.iter().filter(|a| a.row() == st.sel))
                    .map(|a| (a.key(), a.answered))
                    .collect()
            };
            if let Some(old) = st.fresh.as_ref()
                && !held(&fresh).starts_with(&held(old))
            {
                st.asks_moved = Some(Instant::now());
            }
            st.fresh = Some(fresh);
            std::mem::take(&mut st.again)
        };
        self.queue_now();
        // the preview says what the queue ahead and the blocks are
        self.compose_now();
        // and Continue all's tip, how many go at once
        self.chats_now();
        if again {
            self.queue_read();
        } else {
            self.chat_pick();
        }
    }

    /// `chat <session id>`, once a read begun after it is drawn: the first
    /// message waiting for that chat picked and its box open; with none,
    /// nothing. Held over the folder dialog, a Send and a write, whose form a
    /// pick would shut under them: a later read takes it then. `job <id>` is
    /// taken here too: that job, if the read has it.
    pub(super) fn chat_pick(&self) {
        if self.dialog_up() || self.send.borrow().holds_back() {
            return;
        }
        let asked = self.job_asked.borrow_mut().take();
        let session = self.chat_asked.borrow_mut().take();
        let job = (self.queue.borrow().fresh.as_ref()).and_then(|f| match &asked {
            Some(id) => (f.jobs.iter().any(|j| s(j, "id") == *id)
                || f.asks.iter().any(|a| a.row() == *id))
            .then(|| id.clone()),
            None => first_waiting(&f.jobs, session.as_ref()?),
        });
        if let Some(id) = job {
            self.answered("chat", self.job_pick(&id));
        }
    }

    /// What the last console's boxes held unsent, for each job's box to show
    /// when it is next opened.
    pub(super) fn typed_restore(&self) {
        let kept = state::typed_of(&self.state.borrow());
        let mut st = self.queue.borrow_mut();
        for (id, kind, text) in kept {
            st.typed.insert((id, kind), text);
        }
    }

    /// [QueueState::typed_now], with the box as it is.
    pub(super) fn typed_now(&self) -> Vec<(String, Words, String)> {
        let open = self.ui.get_edit_text();
        self.queue.borrow().typed_now(&open)
    }

    /// A new snapshot: the tasks are its. Before the jobs' first read there
    /// is no list to draw.
    pub(super) fn queue_snapshot(&self) {
        if self.queue.borrow().fresh.is_some() {
            self.queue_now();
        }
    }

    /// The chats cut off, as the list just made has them (list.rs): the rows
    /// drawn again where one changed.
    pub(super) fn cuts_now(&self, cuts: Vec<Row>) {
        let draw = {
            let mut st = self.queue.borrow_mut();
            let changed = st.cuts != cuts;
            st.cuts = cuts;
            changed && st.fresh.is_some()
        };
        if draw {
            self.queue_now();
        }
    }

    /// The list and the details drawn from what is held.
    pub(super) fn queue_now(&self) {
        let now = Local::now().naive_local();
        let mut st = self.queue.borrow_mut();
        let st = &mut *st;
        let search = self.ui.get_search().to_string();
        let (tasks, task) = self.task_rows(now, &st.sel);
        // a task ends with its row: nothing is left to show of it
        if is_task(&st.sel) && task.is_none() {
            st.sel.clear();
        }
        // a chat's request ends with its line too
        if let Some(f) = &st.fresh
            && is_live(&st.sel)
            && f.asks.iter().all(|a| a.row() != st.sel)
        {
            st.sel.clear();
        }
        let asking_live = st
            .fresh
            .as_ref()
            .map_or_else(Vec::new, |f| live_rows(&f.asks, &st.sel, &Local));
        let live = st.fresh.as_ref().and_then(|f| {
            let a = f.asks.iter().find(|a| a.live() && a.row() == st.sel)?;
            let sure = (st.confirm.as_ref())
                .is_some_and(|(k, _)| k.strip_prefix("permit:") == Some(a.key().as_str()));
            let cols = details::columns(self.ui.get_win_w());
            Some(details::live(a, sure, cols, &Local))
        });
        let (jobs, job) = match &st.fresh {
            None => (Vec::new(), None),
            Some(f) => {
                let asking = st.confirm.as_ref().map_or("", |(id, _)| id);
                let mut rows = rows(&f.jobs, &f.etas, &f.firsts, now, &Local, &st.sel, asking);
                for r in &mut rows {
                    if let Some((st, short)) = asks_status(&f.asks, &r.id, &Local) {
                        (r.words, r.tone, r.short) = (st.text, st.tone, short);
                    }
                }
                let cols = details::columns(self.ui.get_win_w());
                (rows, Self::details_of(f, st, now, cols))
            }
        };
        // a search's own list has the chats cut off
        let cuts = st.cuts.iter().filter(|_| search.is_empty()).cloned();
        let known = if search.is_empty() {
            Vec::new()
        } else {
            self.recent_folders()
        };
        let mut rows = asking_live;
        rows.extend(grouped(
            cuts.chain(tasks).chain(jobs).collect(),
            self.windows_open().as_deref(),
            &known,
            &search,
        ));
        let (head, lines) = live.or(task).or(job).unwrap_or_default();
        let mut shown: Vec<QueueRow> = rows
            .iter()
            .map(|r| QueueRow {
                cursor: !st.cursor.is_empty() && r.id == st.cursor,
                ..QueueRow::from(r)
            })
            .collect();
        if shown.is_empty() && search.is_empty() {
            shown.push(QueueRow {
                title: "nothing queued".into(),
                empty: true,
                ..QueueRow::default()
            });
        }
        fill(&st.rows_model, shown);
        self.ui.set_box_head(BoxHead::of(&head));
        st.runs
            .show(&self.ui, &st.lines_model, &lines, self.ui.get_win_w());
        self.edit_show(st);
        st.rows = rows;
        st.head = head;
        st.lines = lines;
    }

    /// The box's text, for the job picked: a waiting job's prompt, filled from
    /// the file when the job is first shown and again whenever nothing was
    /// typed since, so a prompt changed elsewhere shows, and one being typed is
    /// kept across the redraws (`Show-ChatConsoleDetails`'s `$typed`); else
    /// empty, for a message to the job's chat ([details::words]).
    fn edit_show(&self, st: &mut QueueState) {
        let ui = &self.ui;
        let read = st.fresh.as_ref().and_then(|f| f.picked.as_ref());
        let there = read.is_some_and(|p| p.id == st.sel && p.chat_there);
        let what = st
            .fresh
            .as_ref()
            .and_then(|f| find_exact(&f.jobs, &st.sel))
            .and_then(|j| {
                // a new chat's job has its chat's id from the start, and no
                // chat to write to before its first run has made it
                let unborn = s(j, "kind").eq_ignore_ascii_case("new") && !there;
                details::words(j).filter(|w| *w == Words::Prompt || !unborn)
            });
        // another job's, or the same one's for another end: what was typed
        // waits for that job and that end. A prompt never goes out as a
        // message, nor a message over a prompt
        let same = st.edit_for == st.sel;
        let turned = same && what.is_some_and(|w| w != st.edit_kind);
        if (!same || turned) && !st.edit_for.is_empty() {
            let id = std::mem::take(&mut st.edit_for);
            let was = std::mem::take(&mut st.edit_was);
            let text = ui.get_edit_text().to_string();
            if text != was {
                st.typed.insert((id, st.edit_kind), text);
                if turned && st.edit_kind == Words::Prompt {
                    self.say(
                        "it is no longer waiting: the change to its prompt was not saved",
                        "warn",
                    );
                }
            }
            // written with the draft, a second from now
            self.draft_changed();
        }
        ui.set_edit_saves(what == Some(Words::Prompt));
        let Some(kind) = what else {
            ui.set_edit_shown(false);
            return;
        };
        let file = match kind {
            Words::Message => Some(String::new()),
            Words::Prompt => st
                .fresh
                .as_ref()
                .and_then(|f| f.picked.as_ref())
                .filter(|p| p.id == st.sel)
                .map(|p| p.prompt.clone()),
        };
        match file {
            Some(file) => {
                if st.edit_for != st.sel {
                    let text = st.typed.remove(&(st.sel.clone(), kind));
                    ui.set_edit_text(text.unwrap_or_else(|| file.clone()).into());
                } else if ui.get_edit_text().as_str() == st.edit_was {
                    ui.set_edit_text(file.as_str().into());
                }
                st.edit_was = file;
                st.edit_for = st.sel.clone();
                st.edit_kind = kind;
                ui.set_edit_shown(true);
            }
            // the job's own read has not come: the box stays for the same job
            // and is not there for another
            None if st.edit_for != st.sel => ui.set_edit_shown(false),
            None => {}
        }
    }

    /// The prompt in the box as it is saved: with no blank ends, as the file
    /// is read back, so the box is the file's again; None, and said, for an
    /// empty one, which would fail its job.
    fn edit_to_save(&self) -> Result<String, Answered> {
        let text = self.ui.get_edit_text().trim().to_string();
        if text.is_empty() {
            return Err(self.answer("the prompt is empty - nothing saved", "warn"));
        }
        if self.ui.get_edit_text() != text.as_str() {
            self.ui.set_edit_text(text.as_str().into());
        }
        Ok(text)
    }

    /// The pencil (`Invoke-ChatConsoleJobAction`'s
    /// `save`): the box's words to the job's file by the act, which keeps the
    /// file's head and the job's place.
    pub(super) fn job_save(&self) -> Answered {
        let id = self.queue.borrow().sel.clone();
        if id.is_empty() || !self.ui.get_edit_shown() || !self.ui.get_edit_saves() {
            return self.answer("no waiting prompt to save", "warn");
        }
        match self.edit_to_save() {
            Ok(text) => self.job_write(&id, "save", "", &text),
            Err(a) => a,
        }
    }

    /// The paper plane. Over a waiting job it is sent now, in the words the box
    /// has: a change is saved first. Over any other, and over a continue with
    /// something written, the words are a message to the job's chat, a job of
    /// its own at the front of the queue.
    pub(super) fn box_send(&self) -> Answered {
        let (job, changed) = {
            let st = self.queue.borrow();
            let job = st
                .fresh
                .as_ref()
                .and_then(|f| find_exact(&f.jobs, &st.sel))
                .cloned();
            (job, self.ui.get_edit_text().as_str() != st.edit_was)
        };
        let Some(job) = job.filter(|_| self.ui.get_edit_shown()) else {
            return self.answer("no job is open to send", "warn");
        };
        let id = s(&job, "id");
        let text = self.ui.get_edit_text().to_string();
        let waits = state_in(&job, &["queued"]);
        if self.ui.get_edit_saves() && changed {
            match self.edit_to_save() {
                Ok(text) => self.job_save_now(&id, &text),
                Err(a) => a,
            }
        } else if text.trim().is_empty() && self.just_sent() {
            // the second click of a double-click finds the box it just
            // emptied: no "send now" to a continue, and nothing to say
            Answered::Quiet("the second click of a double-click on send")
        } else if waits && (self.ui.get_edit_saves() || text.trim().is_empty()) {
            self.job_write(&id, "now", "", "")
        } else if text.trim().is_empty() {
            self.answer("nothing written yet", "warn")
        } else {
            self.job_message(&job, text)
        }
    }

    /// The message the box sent for job `id`, queued: its words are gone from
    /// it, unless they were changed since.
    pub(super) fn box_sent(&self, id: &str, text: &str) {
        {
            let mut st = self.queue.borrow_mut();
            if st.edit_for == id {
                if self.ui.get_edit_text().as_str() == text {
                    self.ui.set_edit_text("".into());
                }
            } else {
                let key = (id.to_string(), Words::Message);
                if st.typed.get(&key).is_some_and(|t| t == text) {
                    st.typed.remove(&key);
                }
            }
        }
        self.draft_changed();
    }

    /// Job `id`'s prompt saved as `text`: that is the file's now, no longer a
    /// change to keep.
    pub(super) fn box_saved(&self, id: &str, text: &str) {
        {
            let mut st = self.queue.borrow_mut();
            let picked = st.fresh.as_mut().and_then(|f| f.picked.as_mut());
            if let Some(p) = picked.filter(|p| p.id == id) {
                p.prompt = text.to_string();
            }
            if st.edit_for == id && st.edit_kind == Words::Prompt {
                st.edit_was = text.to_string();
            } else {
                let key = (id.to_string(), Words::Prompt);
                if st.typed.get(&key).is_some_and(|t| t == text) {
                    st.typed.remove(&key);
                }
            }
        }
        self.draft_changed();
    }

    /// The window has lost the focus: the box of the job picked goes with it.
    /// The new chat's form stays, for a file dragged from another window.
    pub(super) fn blur(&self) {
        self.ui.invoke_close_menu();
        if self.ui.get_sheet_shown() && !self.ui.get_is_new() && !self.dialog_up() {
            self.answered("blur", self.sheet_close());
        }
    }

    /// Job `id` was given the place `act`: its When list shows Now for as long
    /// as that was the last.
    pub(super) fn placed(&self, id: &str, act: &str) {
        let mut st = self.queue.borrow_mut();
        match act {
            "now" => {
                st.now_asked.insert(id.to_string());
            }
            "first" | "turn" => {
                st.now_asked.remove(id);
            }
            _ => {}
        }
    }

    /// The box's top line and its lines for the job picked, None for none.
    fn details_of(
        f: &Fresh,
        st: &QueueState,
        now: NaiveDateTime,
        cols: usize,
    ) -> Option<(Head, Vec<Line>)> {
        let job = (!st.sel.is_empty())
            .then(|| find_exact(&f.jobs, &st.sel))
            .flatten()?;
        let p = f.picked.as_ref().filter(|p| p.id == st.sel);
        let facts = Facts {
            auto_note: p.map(|p| p.auto_note.clone()).unwrap_or_default(),
            dont_tip: p.map(|p| p.dont_tip.clone()).unwrap_or_default(),
            files: p.map(|p| p.files.clone()).unwrap_or_default(),
            file_names: p.map(|p| p.file_names.clone()).unwrap_or_default(),
            file_size: p.map(|p| p.file_size.clone()).unwrap_or_default(),
            chat_there: p.is_some_and(|p| p.chat_there),
            reply: p
                .and_then(|p| p.reply.as_ref())
                .and_then(|r| r.text.clone())
                .unwrap_or_default(),
            asks: (f.asks.iter())
                .filter(|a| a.row() == st.sel)
                .cloned()
                .collect(),
            sure: (st.confirm.as_ref())
                .and_then(|(k, _)| k.strip_prefix("permit:"))
                .unwrap_or_default()
                .to_string(),
            now_asked: st.now_asked.contains(&st.sel),
            behind: running_beside(&f.jobs, job),
        };
        let (status, short) = asks_status(&f.asks, &st.sel, &Local).unwrap_or_else(|| {
            (
                job_status(job, "", now, &Local),
                job_short(job, "", now, &Local),
            )
        });
        // the ask is of the bin there now: a Remove asked of a job that has
        // started since is no answer to its Cancel
        let key = if state_in(job, &["running"]) {
            format!("cancel:{}", st.sel)
        } else {
            st.sel.clone()
        };
        let asking = st.confirm.as_ref().is_some_and(|(id, _)| *id == key);
        Some((
            details::head(job, &status, short, &facts, asking),
            details::build(job, &facts, cols, now, &Local),
        ))
    }

    // ---- the buttons -------------------------------------------------------------

    /// A line of the list picked: the job in full and no bin asking (`Update-ChatConsoleQueue`'s click).
    /// A chat cut off is no job: its card is opened, as a search's find is.
    pub(super) fn job_pick(&self, id: &str) -> Answered {
        if is_cut(id) {
            return self.pick(id);
        }
        if is_live(id) {
            let there = (self.queue.borrow().fresh.as_ref())
                .is_some_and(|f| f.asks.iter().any(|a| a.row() == id));
            if !there {
                return self.answer("that request is gone", "warn");
            }
            if !self.queue.borrow().sel_is(id) {
                self.ui.set_detail_gen(self.ui.get_detail_gen() + 1);
            }
            self.queue_pick(id);
            return Answered::Shown;
        }
        if is_task(id) {
            if !self.task_there(id) {
                return self.answer("that task is gone", "warn");
            }
            self.queue_pick(id);
            return Answered::Shown;
        }
        {
            let mut st = self.queue.borrow_mut();
            if st
                .fresh
                .as_ref()
                .is_some_and(|f| find_exact(&f.jobs, id).is_none())
            {
                drop(st);
                return self.answer(&format!("no job {id} in the queue"), "warn");
            }
            if st.sel != id {
                self.ui.set_detail_gen(self.ui.get_detail_gen() + 1);
            }
            st.sel = id.to_string();
            st.confirm = None;
        }
        selflog::line(&format!("console: job {id} picked"));
        // its details stand where the new chat's form does
        self.form_close();
        self.queue_now();
        self.reveal_picked();
        self.queue_read();
        Answered::Shown
    }

    /// The row picked brought in view: the sheet that came up over the list's
    /// foot may have left it below the list's end.
    fn reveal_picked(&self) {
        let at = {
            let st = self.queue.borrow();
            st.rows.iter().position(|r| r.id == st.sel)
        };
        if let Some(at) = at {
            self.ui
                .invoke_reveal_queue(at as f32 * keys::QUEUE_HEIGHT, keys::QUEUE_HEIGHT);
        }
    }

    /// Esc while the box is up, a press beside it, and the window losing the
    /// focus: the form shut, its words kept, and no job picked.
    pub(super) fn sheet_close(&self) -> Answered {
        // keys that were in one of its boxes go to the window, whose next Esc
        // clears the search
        if self.ui.get_at() < 5 {
            self.ui.invoke_focus_keys();
        }
        self.queue_pick("");
        Answered::Shown
    }

    /// A task picked, or "" for nothing: neither has files to read.
    pub(super) fn queue_pick(&self, id: &str) {
        {
            let mut st = self.queue.borrow_mut();
            st.sel = id.to_string();
            st.confirm = None;
        }
        self.form_close();
        self.queue_now();
        self.reveal_picked();
    }

    /// The job a Send just made, picked: its details show once the queue is
    /// read (`Invoke-ChatConsoleSend`'s `Sel` and `Confirm`).
    /// Unlike [Shell::job_pick] the queue need not hold it yet.
    pub(super) fn job_select(&self, id: &str) {
        {
            let mut st = self.queue.borrow_mut();
            st.sel = id.to_string();
            st.confirm = None;
        }
        self.queue_now();
        self.queue_read();
    }

    /// A job's Open in VS Code, or Watch while it runs
    /// (`Invoke-ChatConsoleJobAction` `open`, `watch`): the
    /// same open as a list line's, from the one row of its chat the job makes
    /// (`Get-ChatConsoleJobRow`).
    pub(super) fn job_open(&self, id: &str) -> Answered {
        let row = {
            let st = self.queue.borrow();
            st.fresh
                .as_ref()
                .and_then(|f| find_exact(&f.jobs, id))
                .map(|j| {
                    json!({ "kind": "session", "provider": s(j, "provider"),
                        "sessionId": s(j, "sessionId"), "cwd": s(j, "cwd"),
                        "title": s(j, "title") })
                })
        };
        match row {
            Some(r) => {
                let title = s(&r, "title");
                self.open_chat(r, title, String::new())
            }
            None => self.answer("that job is gone", "warn"),
        }
    }

    /// Whether a click on a bin is the one that does `what`: the first asks, a
    /// later one within 5 s is the answer, and the
    /// second half of a double-click answers nothing. Every click says what it
    /// did. `key` is what the ask is kept under.
    fn bin_sure(&self, key: &str, what: &str, seq: &str) -> Result<(), Answered> {
        self.sure(key, &format!("{what} #{seq}"), "the bin")
    }

    /// [Shell::bin_sure] for any button, `on` its name.
    fn sure(&self, key: &str, what: &str, on: &str) -> Result<(), Answered> {
        let since = {
            let st = self.queue.borrow();
            st.confirm
                .as_ref()
                .filter(|(k, _)| k == key)
                .map_or(-1, |(_, t)| t.elapsed().as_millis() as i64)
        };
        match remove_step(since, KEEP_MS) {
            RemoveStep::Double => Err(self.answer(
                &format!("a double-click is not an answer - click {on} once more to {what}"),
                "warn",
            )),
            step @ (RemoveStep::Ask | RemoveStep::Stale) => {
                self.queue.borrow_mut().confirm = Some((key.to_string(), Instant::now()));
                self.queue_now();
                let (text, tone) = ask_words(step, what, on);
                Err(self.answer(&text, tone))
            }
            RemoveStep::Remove => Ok(()),
        }
    }

    /// Allow once or Deny of the permission request a run or a chat waits on,
    /// `<allow|deny>=<rid>:<job id>`, `live` for a chat's (permit.rs). The call allowed is the one the
    /// pane shows, and an allow is asked twice, as a bin is. Nothing but these
    /// two buttons may come here.
    pub(super) fn permit_act(&self, key: &str) -> Answered {
        let found = job_key(key).and_then(|(what, rid, job)| {
            let st = self.queue.borrow();
            let asks = &st.fresh.as_ref()?.asks;
            let ask = asks.iter().find(|a| a.rid == rid && a.job == job)?;
            Some((what == "allow", ask.clone()))
        });
        let Some((allow, ask)) = found else {
            self.queue_read();
            return self.answer("that request is gone", "warn");
        };
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        // the click was meant for the buttons that stood here before
        let moved = self.queue.borrow().asks_moved;
        if moved.is_some_and(|at| at.elapsed() < ASKS_STILL) {
            return self.answer("what it asks has just changed - look again", "warn");
        }
        let what = if ask.live() {
            format!("allow {} for {}", ask.tool, ask.title)
        } else {
            format!("allow {} for #{}", ask.tool, ask.seq)
        };
        if allow && let Err(a) = self.sure(&format!("permit:{}", ask.key()), &what, "Allow") {
            return a;
        }
        self.queue.borrow_mut().confirm = None;
        self.queue_now();
        let core = self.paths.core.clone();
        self.native_run(What::Job, move || {
            let end = permit::answer(
                Path::new(&core.data),
                &core.config(),
                &ask,
                allow,
                Flavour::Desktop,
                Utc::now(),
            );
            let sent = end == End::Sent;
            Native::Said(Outcome {
                text: end.words(&ask, allow),
                tone: if sent { "dim" } else { "warn" },
                done: sent,
                wake: None,
                job: Value::Null,
            })
        })
    }

    /// The box's bin over a run: asks as a Remove does, then the act's
    /// `cancel`.
    pub(super) fn job_cancel(&self, id: &str) -> Answered {
        let key = format!("cancel:{id}");
        if let Err(a) = self.bin_sure(&key, "cancel", &self.job_seq(id)) {
            return a;
        }
        self.queue.borrow_mut().confirm = None;
        self.queue_now();
        self.job_write(id, "cancel", "", "")
    }

    /// A click on a job's bin (`Invoke-ChatConsoleJobAction`
    /// `remove`), once it is sure ([Shell::bin_sure]).
    pub(super) fn job_remove(&self, id: &str) -> Answered {
        let env = Env::real(Flavour::Desktop);
        let jobs = get_jobs(&self.paths.core.queue_dir(), env.fl, env.zone);
        let Some(j) = find_exact(&jobs, id) else {
            let said = self.answer("that job is gone", "warn");
            self.queue_read();
            return said;
        };
        let seq = s(j, "seq");
        if let Err(a) = self.bin_sure(id, "remove", &seq) {
            return a;
        }
        let by = remove_job(
            &self.paths.core,
            j,
            "the console",
            env.fl,
            env.zone,
            Utc::now(),
        );
        let (text, tone) = if by == Removed::Ok {
            let mut st = self.queue.borrow_mut();
            if st.sel == id {
                st.sel.clear();
            }
            (
                format!("removed #{seq} - the queued prompt; the chat itself stays"),
                "dim",
            )
        } else {
            let now = get_jobs(&self.paths.core.queue_dir(), env.fl, env.zone);
            let running = find_exact(&now, id).is_some_and(|n| state_in(n, &["running"]));
            (
                if running {
                    format!("#{seq} is running - cancel it first")
                } else {
                    format!("#{seq} could not be removed - its file is in use; try again")
                },
                "warn",
            )
        };
        selflog::line(&format!("console: remove {id}: {text}"));
        self.queue.borrow_mut().confirm = None;
        let said = self.answer(&text, tone);
        self.queue_read();
        said
    }

    // ---- text ----------------------------------------------------------------------

    /// `text jobs`, `groups`, `job`, `job-head`, `job-lines`, `job-acts`,
    /// `job-arm`,
    /// `queue-reads`, `edit-shown` and `edit`: the list a line a row (id, #seq,
    /// `task` or `cut`,
    /// title, first, words, tone, 1 for the one picked, the bin's words -
    /// `Remove`, `sure?` or empty - tab-separated); its headings (the
    /// project's name, its folder, how many rows are under it); the id picked;
    /// the box's top line (#seq, title, words, tone, the bin's words, id and
    /// tip); its
    /// lines (tone and text; a line of buttons by their labels; a dropdown row
    /// as `chips`, its label and its chips, the one in force starred); every
    /// button but the chips (label, id, off or on, tip); the job asking "sure?";
    /// the reads begun; whether the box has a text, and its words.
    pub(super) fn queue_text(&self, id: &str) -> Option<String> {
        let st = self.queue.borrow();
        Some(match id {
            "jobs" => st
                .rows
                .iter()
                .filter(|r| !r.head)
                .map(|r| {
                    format!(
                        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        r.id,
                        r.mark(),
                        r.title,
                        r.first,
                        r.words,
                        r.tone,
                        u8::from(r.selected),
                        r.del_label
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            "groups" => {
                let mut out: Vec<(&Row, usize)> = Vec::new();
                for r in &st.rows {
                    if r.head {
                        out.push((r, 0));
                    } else if let Some(last) = out.last_mut() {
                        last.1 += 1;
                    }
                }
                out.iter()
                    .map(|(r, n)| format!("{}\t{}\t{n}", r.title, r.cwd))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            "job" => st.sel.clone(),
            "job-head" => {
                let h = &st.head;
                [
                    &h.seq,
                    &h.title,
                    &h.words,
                    h.tone,
                    &h.bin.label,
                    &h.bin.id,
                    &h.bin.tip,
                ]
                .join("\t")
            }
            "queue-cursor" => st.cursor.clone(),
            "job-lines" => st
                .lines
                .iter()
                .map(|l| {
                    if l.chips {
                        // a dropdown row: its label, and each chip's words, the
                        // one in force marked with a `*`
                        format!(
                            "chips\t{}\t{}",
                            l.text,
                            l.btns
                                .iter()
                                .map(|b| format!("{}{}", if b.on { "*" } else { "" }, b.label))
                                .collect::<Vec<_>>()
                                .join("\t")
                        )
                    } else if l.btns.is_empty() {
                        format!("{}\t{}", l.tone, l.text)
                    } else {
                        format!(
                            "buttons\t{}",
                            l.btns
                                .iter()
                                .map(|b| b.label.as_str())
                                .collect::<Vec<_>>()
                                .join("\t")
                        )
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
            "job-acts" => st
                .lines
                .iter()
                .filter(|l| !l.chips)
                .flat_map(|l| &l.btns)
                .map(|b| {
                    format!(
                        "{}\t{}\t{}\t{}",
                        b.label,
                        b.id,
                        if b.off { "off" } else { "on" },
                        b.tip
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            "job-arm" => st
                .confirm
                .as_ref()
                .map(|(id, _)| id.clone())
                .unwrap_or_default(),
            "queue-reads" => st.reads.to_string(),
            // the box's text: whether it is there, and its words
            "edit-shown" => self.ui.get_edit_shown().to_string(),
            "edit" => self.ui.get_edit_text().to_string(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn kst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn now() -> NaiveDateTime {
        NaiveDateTime::parse_from_str("2026-11-30T10:00:00", "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    fn job(id: &str, seq: u32, state: &str, ended: Option<&str>) -> Value {
        let mut j = json!({ "id": id, "seq": seq, "state": state, "title": format!("job {seq}"),
            "provider": "claude", "kind": "followup" });
        if let Some(e) = ended {
            j["endedAt"] = json!(e);
        }
        j
    }

    /// A waiting request that is risky is red and says why, on its line and
    /// after its words, a chat's own and a run's.
    #[test]
    fn a_risky_requests_row_says_why_on_its_line_and_in_its_words() {
        let until = 1_795_914_000_000 + 17 * 60_000;
        let ask = |job: &str, risk: &str| {
            let mut a = crate::permit::drawn(job, "r1", &["x"], until);
            a.risk = risk.into();
            a
        };
        let row = |a: Ask| live_rows(&[a], "", &kst()).remove(1);
        let got = row(ask("live", "d"));
        assert_eq!(
            (got.words.as_str(), got.tone),
            ("Bash, until 10:17 - DELETES FILES", "error")
        );
        assert_eq!(
            (got.short.mark, got.short.text.as_str()),
            ("waiting", "DELETES FILES")
        );
        let plain = row(ask("live", ""));
        assert_eq!(
            (plain.short.text.as_str(), plain.tone),
            ("Bash, until 10:17", "waiting")
        );
        let mut sent = ask("live", "d");
        sent.answered = true;
        let sent = row(sent);
        assert_eq!((sent.words.as_str(), sent.tone), ("sent", "dim"));
        let (got, short) = asks_status(&[ask("j1", "i")], "j1", &kst()).unwrap();
        assert_eq!(
            (got.text.as_str(), got.tone),
            ("needs you - Bash, until 10:17 - INSTALLS", "error")
        );
        assert_eq!(short.text, "INSTALLS");
    }

    #[test]
    fn a_send_waits_for_the_run_of_its_chat_or_the_first_once_every_slot_is_taken() {
        let run = |seq: u32, sid: &str| {
            let mut j = job(&format!("r{seq}"), seq, "running", None);
            j["sessionId"] = json!(sid);
            j
        };
        let jobs = [run(7, "a"), run(8, "b"), job("q", 9, "queued", None)];
        // one slot: the run going, whoever it is for
        assert_eq!(waits_for(&jobs[..1], "claude", Some("zz"), 1), 7);
        assert_eq!(waits_for(&[], "claude", None, 1), 0);
        // three slots, two taken: only its own chat's run holds it
        assert_eq!(waits_for(&jobs, "claude", Some("B"), 3), 8);
        assert_eq!(waits_for(&jobs, "claude", Some("c"), 3), 0);
        assert_eq!(waits_for(&jobs, "claude", None, 3), 0);
        assert_eq!(waits_for(&jobs, "codex", Some("a"), 3), 0);
        // every slot taken: the first, the chat's own run first of all
        assert_eq!(waits_for(&jobs, "claude", Some("c"), 2), 7);
        assert_eq!(waits_for(&jobs, "claude", Some("b"), 2), 8);
    }

    #[test]
    fn with_no_limit_a_send_goes_after_its_own_chats_jobs_alone() {
        let queued = |seq: u32, sid: &str| {
            let mut j = job(&format!("q{seq}"), seq, "queued", None);
            j["sessionId"] = json!(sid);
            j
        };
        let jobs = [queued(1, "a"), queued(2, "b"), queued(3, "b")];
        let none = chatq_core::board::NO_CAP;
        assert_eq!(ahead_of(&jobs, "claude", Some("c"), 4), 3);
        assert_eq!(ahead_of(&jobs, "claude", Some("c"), none), 0);
        assert_eq!(ahead_of(&jobs, "claude", Some("B"), none), 2);
        assert_eq!(ahead_of(&jobs, "claude", None, none), 0);
        assert_eq!(ahead_of(&jobs, "codex", Some("a"), none), 0);
    }

    #[test]
    fn open_jobs_come_first_then_the_last_days_newest_first() {
        // now is 10:00 KST on the 30th: 01:00Z
        let jobs = vec![
            job("old", 1, "done", Some("2026-11-29T00:59:00Z")),
            job("a", 2, "done", Some("2026-11-29T05:00:00Z")),
            job("q", 3, "queued", None),
            job("b", 4, "failed", Some("2026-11-30T00:30:00Z")),
            job("r", 5, "running", None),
            job("n", 6, "needs-input", None),
            job("nodate", 7, "done", None),
        ];
        let ids: Vec<String> = listed(&jobs, now(), &kst())
            .iter()
            .map(|j| s(j, "id"))
            .collect();
        // the queue's own order for the open ones; old, undated ones left out
        assert_eq!(ids, ["q", "r", "n", "b", "a"]);
    }

    #[test]
    fn a_row_says_where_the_job_stands_and_what_it_asks() {
        let mut j = job("a", 2, "done", Some("2026-11-30T00:30:00Z"));
        j["kind"] = json!("new");
        let mut q = job("q", 3, "queued", None);
        q["kind"] = json!("continue");
        let etas = HashMap::from([("q".to_string(), "14:30".to_string())]);
        let firsts = HashMap::from([("a".to_string(), "write the notes".to_string())]);
        let r = rows(&[q, j], &etas, &firsts, now(), &kst(), "a", "");
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].words.as_str(), r[0].tone), ("sends 14:30", "queued"));
        assert!(!r[0].selected);
        // a new chat's job: its plus, not a word of its title
        assert_eq!((r[1].title.as_str(), r[1].fresh), ("job 2", true));
        assert_eq!(r[1].first, "write the notes");
        assert_eq!((r[1].words.as_str(), r[1].tone), ("done 09:30", "busy"));
        assert!(r[1].selected);
    }

    #[test]
    fn a_row_has_the_bin_unless_it_runs_or_auto_continue_waits_with_it() {
        let auto = |id: &str, seq: u32, state: &str, ended: Option<&str>| {
            let mut j = job(id, seq, state, ended);
            j["auto"] = json!({ "why": "limit" });
            j
        };
        let ended = Some("2026-11-30T00:30:00Z");
        let jobs = vec![
            job("q", 1, "queued", None),
            job("r", 2, "running", None),
            job("n", 3, "needs-input", None),
            auto("qa", 4, "queued", None),
            auto("na", 5, "needs-input", None),
            job("d", 6, "done", ended),
            auto("fa", 7, "failed", ended),
            job("s", 8, "skipped", ended),
        ];
        let bins = |asking: &str| -> Vec<(String, &'static str)> {
            rows(
                &jobs,
                &HashMap::new(),
                &HashMap::new(),
                now(),
                &kst(),
                "",
                asking,
            )
            .into_iter()
            .map(|r| {
                assert_eq!(
                    r.del_tip,
                    if r.del_label.is_empty() {
                        ""
                    } else {
                        tips::REMOVE
                    }
                );
                (r.id, r.del_label)
            })
            .collect()
        };
        let got: HashMap<String, &str> = bins("").into_iter().collect();
        for id in ["q", "n", "na", "d", "fa", "s"] {
            assert_eq!(got[id], "Remove", "{id}");
        }
        for id in ["r", "qa"] {
            assert_eq!(got[id], "", "{id}");
        }
        // the one asking says so, and no other; a job with no bin never does
        let got: HashMap<String, &str> = bins("n").into_iter().collect();
        assert_eq!((got["n"], got["q"]), ("sure?", "Remove"));
        assert_eq!(bins("r").iter().filter(|r| r.1 == "sure?").count(), 0);
    }

    #[test]
    fn fill_keeps_what_is_there_and_adds_or_drops_the_rest() {
        let m = VecModel::from(vec![1, 2, 3]);
        fill(&m, vec![1, 5, 3, 4]);
        assert_eq!(m.iter().collect::<Vec<_>>(), [1, 5, 3, 4]);
        fill(&m, vec![1]);
        assert_eq!(m.iter().collect::<Vec<_>>(), [1]);
        fill(&m, vec![]);
        assert_eq!(m.row_count(), 0);
    }

    #[test]
    fn the_ask_says_what_to_click_and_a_stale_one_says_it_ran_out() {
        let (t, tone) = ask_words(RemoveStep::Ask, "remove #12", "the bin");
        assert_eq!(
            (t.as_str(), tone),
            ("remove #12? Click the bin again within 5 s", "dim")
        );
        let (t, tone) = ask_words(RemoveStep::Stale, "cancel #12", "the bin");
        assert!(t.starts_with("cancel #12?"));
        assert!(t.ends_with(" - the last ask had run out") && tone == "warn");
    }

    /// Rows of the queue in projects, by (id, folder, whether it has ended).
    fn in_projects(of: &[(&str, &str, bool)]) -> Vec<Row> {
        of.iter()
            .map(|(id, cwd, ended)| Row {
                id: (*id).into(),
                title: format!("job {id}"),
                cwd: (*cwd).into(),
                ended: *ended,
                ..Row::default()
            })
            .collect()
    }

    /// The rows as told: a heading by its name, `+` after it where it is bare.
    fn told(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match (r.head, r.bare) {
                (true, true) => format!("{} +", r.title),
                (true, false) => r.title.clone(),
                _ => r.id.clone(),
            })
            .collect()
    }

    /// The projects stand in their first rows' order, then the windows with
    /// nothing queued; the folder's case and slashes are one project's. What
    /// ended in a project not open is left out, what waits there is not.
    #[test]
    fn rows_stand_under_their_projects_and_the_ended_of_closed_ones_are_left_out() {
        let rows = || {
            in_projects(&[
                ("a", r"C:\w\web", false),
                ("b", r"C:\w\api", false),
                ("c", r"c:/w/WEB/", false),
                ("d", r"C:\w\web", true),
                ("e", r"C:\w\old", true),
                ("f", r"C:\w\shut", false),
            ])
        };
        let open = [
            ("web".to_string(), r"C:\w\web".to_string()),
            ("notes".to_string(), r"C:\w\notes".to_string()),
        ];
        assert_eq!(
            told(&grouped(rows(), Some(&open), &[], "")),
            ["WEB", "a", "c", "d", "API", "b", "SHUT", "f", "NOTES +"]
        );
        // whose tasks can be queued: the folder's own window, in any case
        let g = grouped(rows(), Some(&open), &[], "");
        let on: Vec<&str> = g
            .iter()
            .filter(|r| r.window)
            .map(|r| r.title.as_str())
            .collect();
        assert_eq!(on, ["WEB", "NOTES"]);
        // the one picked stays though its project is closed
        let mut picked = rows();
        picked[4].selected = true;
        assert!(told(&grouped(picked, Some(&open), &[], "")).contains(&"e".to_string()));
        // the windows not known: nothing is left out
        assert!(told(&grouped(rows(), None, &[], "")).contains(&"e".to_string()));
        // nor with no window open: VS Code shut, or no extension in it
        assert!(told(&grouped(rows(), Some(&[]), &[], "")).contains(&"e".to_string()));
        // a folder under an open one is open; one that only starts alike is not
        let under = in_projects(&[
            ("g", r"C:\w\web\.claude\worktrees\x", true),
            ("h", r"C:\w\website", true),
        ]);
        let g = told(&grouped(under, Some(&open), &[], ""));
        assert!(g.contains(&"g".to_string()) && !g.contains(&"h".to_string()));
        // no folder at all: the project's name, and no + to press
        let named = vec![Row {
            id: "x".into(),
            project: "notes".into(),
            ..Row::default()
        }];
        let g = grouped(named, Some(&[]), &[], "");
        assert_eq!(told(&g), ["NOTES", "x"]);
        assert_eq!(g[0].cwd, "");
        assert!(grouped(Vec::new(), Some(&[]), &[], "").is_empty());
    }

    /// Words searched for: the rows that have them, or whose project does,
    /// open or not, and the projects they name, a folder used last with them.
    #[test]
    fn a_search_finds_rows_and_projects_open_or_not() {
        let rows = || {
            in_projects(&[
                ("a", r"C:\w\web", false),
                ("b", r"C:\w\web", true),
                ("e", r"C:\w\old", true),
            ])
        };
        let open = [("web".to_string(), r"C:\w\web".to_string())];
        let known = [r"C:\w\older".to_string(), r"C:\w\web".to_string()];
        let find = |w: &str| told(&grouped(rows(), Some(&open), &known, w));
        assert_eq!(find("old"), ["OLD", "e", "OLDER +"]);
        assert_eq!(find("job a"), ["WEB", "a"]);
        assert_eq!(find("WEB job"), ["WEB", "a", "b"]);
        assert!(find("nothing like it").is_empty());
    }

    /// A shell over a data folder with `jobs` in its queue.
    fn shell_of(name: &str, jobs: &[Value]) -> (Shell, std::path::PathBuf) {
        let dir = crate::scratch::scratch("console", name);
        let data = dir.join("data");
        std::fs::create_dir_all(data.join("queue")).unwrap();
        for j in jobs {
            let id = s(j, "id");
            std::fs::write(data.join("queue").join(format!("{id}.json")), j.to_string()).unwrap();
            std::fs::write(
                data.join("queue").join(format!("{id}.prompt.md")),
                format!("the words of {id}"),
            )
            .unwrap();
        }
        let args = crate::console::Args {
            data,
            host_pid: 0,
            open: crate::console::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| crate::console::view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        shell.wire_queue();
        (shell, dir)
    }

    /// The job `id` picked, its files read.
    fn picked(shell: &Shell, id: &str) {
        let fresh = read(&Req {
            paths: shell.paths.clone(),
            sel: id.into(),
            held: None,
        });
        let mut st = shell.queue.borrow_mut();
        st.fresh = Some(fresh);
        st.sel = id.into();
        drop(st);
        shell.queue_now();
    }

    fn told_job(id: &str, seq: u32, state: &str) -> Value {
        let mut j = job(id, seq, state, None);
        j["promptFile"] = json!(format!("{id}.prompt.md"));
        j["sessionId"] = json!("abc");
        j
    }

    /// The box has a waiting job's own words, and none for a run, whose
    /// text is a message; what was typed for one job is there again when it is
    /// picked again, and the paper plane with nothing typed says so.
    #[test]
    fn the_box_keeps_what_was_typed_for_each_job() {
        let (sh, dir) = shell_of(
            "queue-box-typed",
            &[
                told_job("j1", 1, "queued"),
                told_job("j2", 2, "queued"),
                told_job("j3", 3, "running"),
            ],
        );
        let ui = &sh.ui;
        picked(&sh, "j1");
        assert!(ui.get_edit_shown() && ui.get_edit_saves());
        assert_eq!(ui.get_edit_text(), "the words of j1");
        ui.set_edit_text("half a thought".into());
        picked(&sh, "j3");
        assert!(ui.get_edit_shown() && !ui.get_edit_saves());
        assert_eq!(ui.get_edit_text(), "");
        sh.box_send();
        assert_eq!(ui.get_status(), "nothing written yet");
        ui.set_edit_text("go on".into());
        // the box shut, and another job's
        sh.sheet_close();
        assert!(!ui.get_sheet_shown());
        picked(&sh, "j2");
        assert_eq!(ui.get_edit_text(), "the words of j2");
        picked(&sh, "j1");
        assert_eq!(ui.get_edit_text(), "half a thought");
        picked(&sh, "j3");
        assert_eq!(ui.get_edit_text(), "go on");
        // the message sent: gone from the box, unless it was changed since
        sh.box_sent("j3", "go");
        assert_eq!(ui.get_edit_text(), "go on");
        sh.box_sent("j3", "go on");
        assert_eq!(ui.get_edit_text(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A console started over the same data folder, as the next show of the
    /// column does: the state read and its typed words restored.
    fn reopened(dir: &std::path::Path) -> Shell {
        let args = crate::console::Args {
            data: dir.join("data"),
            host_pid: 0,
            open: crate::console::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| crate::console::view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        shell.wire_queue();
        shell.typed_restore();
        shell
    }

    /// The ids of the jobs whose words the state file holds.
    fn kept_of(dir: &std::path::Path) -> Vec<String> {
        let text = std::fs::read_to_string(dir.join("data").join("console-state.json")).unwrap();
        state::typed_of(&state::read_state(Some(&text)))
            .into_iter()
            .map(|(id, _, _)| id)
            .collect()
    }

    /// The column goes and its process with it: a prompt edit and a message,
    /// put aside or still in the open box, are there again in the next one.
    #[test]
    fn unsent_words_are_there_again_after_the_console_ends() {
        let (sh, dir) = shell_of(
            "queue-typed-kept",
            &[told_job("j1", 1, "queued"), told_job("j3", 3, "running")],
        );
        picked(&sh, "j1");
        sh.ui.set_edit_text("half a thought".into());
        // the box shut: written with the next draft
        sh.sheet_close();
        assert!(sh.compose.borrow().dirty.is_some());
        picked(&sh, "j3");
        sh.ui.set_edit_text("go on".into());
        sh.save_state();
        assert_eq!(kept_of(&dir), ["j1", "j3"]);
        let next = reopened(&dir);
        picked(&next, "j1");
        assert_eq!(next.ui.get_edit_text(), "half a thought");
        picked(&next, "j3");
        assert_eq!(next.ui.get_edit_text(), "go on");
        // one never opened is kept all the same
        reopened(&dir).save_state();
        assert_eq!(kept_of(&dir), ["j1", "j3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Words sent or saved, a prompt as its file has it and a job that has
    /// gone leave nothing in the state.
    #[test]
    fn words_sent_saved_unchanged_or_of_a_gone_job_are_not_kept() {
        let (sh, dir) = shell_of(
            "queue-typed-dropped",
            &[
                told_job("j1", 1, "queued"),
                told_job("j2", 2, "queued"),
                told_job("j3", 3, "running"),
            ],
        );
        let kept = |sh: &Shell| {
            sh.save_state();
            kept_of(&dir)
        };
        picked(&sh, "j1");
        sh.ui.set_edit_text("the words of j1".into());
        assert!(kept(&sh).is_empty(), "as the file has it");
        // saved, in the open box and in one put aside
        sh.ui.set_edit_text("better".into());
        sh.box_saved("j1", "better");
        assert!(kept(&sh).is_empty(), "saved");
        picked(&sh, "j2");
        sh.ui.set_edit_text("better still".into());
        sh.sheet_close();
        assert_eq!(kept(&sh), ["j2"]);
        sh.box_saved("j2", "better still");
        assert!(kept(&sh).is_empty(), "saved while shut");
        // a message sent
        picked(&sh, "j3");
        sh.ui.set_edit_text("go on".into());
        assert_eq!(kept(&sh), ["j3"]);
        sh.box_sent("j3", "go on");
        assert!(kept(&sh).is_empty(), "sent");
        // the job removed while its box is open, and one put aside
        sh.ui.set_edit_text("and again".into());
        picked(&sh, "j2");
        sh.ui.set_edit_text("never mind".into());
        assert_eq!(kept(&sh), ["j2", "j3"]);
        for id in ["j2", "j3"] {
            std::fs::remove_file(sh.paths.core.queue_dir().join(format!("{id}.json"))).unwrap();
        }
        sh.queue_done(read(&Req {
            paths: sh.paths.clone(),
            sel: "j2".into(),
            held: None,
        }));
        assert!(kept(&sh).is_empty(), "gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished job's box says the run's last words from its log, not the
    /// excerpt the job kept; the log is read again only once it has grown.
    #[test]
    fn a_finished_jobs_reply_is_read_from_its_log() {
        let mut j = told_job("j1", 1, "done");
        j["result"] = json!({ "excerpt": "cut short" });
        let (sh, dir) = shell_of("queue-reply", &[j]);
        let said = |text: &str| {
            format!(
                "{}\n",
                json!({ "type": "assistant",
                    "message": { "content": [{ "type": "text", "text": text }] } })
            )
        };
        let lines = || sh.queue_text("job-lines").unwrap();
        let reread = || {
            let held = (sh.queue.borrow().fresh.as_ref())
                .and_then(|f| f.picked.as_ref())
                .and_then(|p| Some((p.id.clone(), p.reply.as_ref()?.len)));
            read(&Req {
                paths: sh.paths.clone(),
                sel: "j1".into(),
                held,
            })
        };
        // no log: the excerpt
        picked(&sh, "j1");
        assert!(lines().contains("cut short"));
        let log = dir.join("data").join("logs");
        std::fs::create_dir_all(&log).unwrap();
        let log = log.join("j1.jsonl");
        std::fs::write(&log, said("first") + &said("all of it")).unwrap();
        sh.queue_done(reread());
        assert!(lines().contains("all of it"), "{}", lines());
        assert!(!lines().contains("cut short") && !lines().contains("first"));
        // the same size: not read, the words kept
        let fresh = reread();
        let reply = fresh.picked.as_ref().and_then(|p| p.reply.as_ref());
        assert!(reply.is_some_and(|r| r.text.is_none()));
        sh.queue_done(fresh);
        assert!(lines().contains("all of it"));
        std::fs::write(&log, said("all of it") + &said("and more")).unwrap();
        sh.queue_done(reread());
        assert!(lines().contains("and more"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The card's queued line leaves out the continue auto-continue queued, so
    /// the box it opens is a message's; the continue only where it is alone.
    #[test]
    fn a_message_is_picked_before_an_auto_continue() {
        let mut auto = told_job("j1", 1, "queued");
        auto["auto"] = json!({ "why": "limit" });
        let jobs = [auto, told_job("j2", 2, "queued")];
        assert_eq!(first_waiting(&jobs, "abc").as_deref(), Some("j2"));
        assert_eq!(first_waiting(&jobs[..1], "abc").as_deref(), Some("j1"));
        assert_eq!(first_waiting(&jobs, "xyz"), None);
    }

    /// The files of a job in `shell_of`'s folder written again in `state`.
    fn turned(sh: &Shell, id: &str, seq: u32, state: &str) {
        let path = sh.paths.core.queue_dir().join(format!("{id}.json"));
        std::fs::write(path, told_job(id, seq, state).to_string()).unwrap();
        picked(sh, id);
    }

    /// A change to a prompt whose job starts meanwhile is no message to its
    /// chat, and a message over an ended job is no prompt once that is queued
    /// again: each waits for the end it was written for.
    #[test]
    fn typed_words_keep_to_what_they_were_written_for() {
        let (sh, dir) = shell_of("queue-box-turned", &[told_job("j1", 1, "queued")]);
        let ui = &sh.ui;
        picked(&sh, "j1");
        ui.set_edit_text("the words, better".into());
        turned(&sh, "j1", 1, "running");
        assert!(ui.get_edit_shown() && !ui.get_edit_saves());
        assert_eq!(ui.get_edit_text(), "");
        assert!(ui.get_status().contains("was not saved"));
        ui.set_edit_text("and the docs".into());
        turned(&sh, "j1", 1, "queued");
        assert!(ui.get_edit_saves());
        assert_eq!(ui.get_edit_text(), "the words, better");
        turned(&sh, "j1", 1, "failed");
        assert_eq!(ui.get_edit_text(), "and the docs");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An emptied prompt is neither saved nor sent, and one saved is put back
    /// with no blank ends, as its file is read.
    #[test]
    fn an_empty_prompt_is_not_saved_and_blank_ends_are_cut() {
        let (sh, dir) = shell_of("queue-box-empty", &[told_job("j1", 1, "queued")]);
        let ui = &sh.ui;
        picked(&sh, "j1");
        ui.set_edit_text(" \n".into());
        for act in ["editsave", "boxsend"] {
            ui.set_status("".into());
            sh.act(act);
            assert_eq!(ui.get_status(), "the prompt is empty - nothing saved");
        }
        assert_eq!(ui.get_edit_text(), " \n");
        ui.set_edit_text("better words\n".into());
        assert_eq!(sh.edit_to_save().ok().as_deref(), Some("better words"));
        assert_eq!(ui.get_edit_text(), "better words");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A new chat whose first run made none has nothing to write to.
    #[test]
    fn a_new_chat_that_was_never_made_takes_no_message() {
        let mut j = told_job("j1", 1, "failed");
        j["kind"] = json!("new");
        let (sh, dir) = shell_of("queue-box-unborn", &[j.clone()]);
        picked(&sh, "j1");
        assert!(!sh.ui.get_edit_shown());
        let chat = dir.join("chat.jsonl");
        std::fs::write(&chat, "{}").unwrap();
        j["path"] = json!(chat.to_string_lossy());
        let path = sh.paths.core.queue_dir().join("j1.json");
        std::fs::write(path, j.to_string()).unwrap();
        picked(&sh, "j1");
        assert!(sh.ui.get_edit_shown());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A run that waits on a permission says so in its row and its box. One
    /// click on Allow once asks, and allows nothing.
    #[test]
    fn an_allow_is_asked_twice_and_a_run_that_waits_says_so() {
        use crate::device::testkit::{JOB, PERMIT_RID};
        let (sh, dir) = shell_of("queue-permit", &[]);
        crate::device::testkit::permit(Path::new(&sh.paths.core.data));
        picked(&sh, JOB);
        let rows = sh.queue_text("jobs").unwrap();
        assert!(rows.contains("\tneeds you - Bash, until "), "{rows}");
        assert!(sh.ui.get_box_head().words.starts_with("needs you - Bash"));
        let lines = sh.queue_text("job-lines").unwrap();
        assert!(lines.contains("buttons\tAllow once\tDeny"), "{lines}");
        assert!(lines.contains("text\tcommand: npm"), "{lines}");

        sh.act(&format!("permit:allow={PERMIT_RID}:{JOB}"));
        assert_eq!(
            sh.ui.get_status(),
            "allow Bash for #12? Click Allow again within 5 s"
        );
        let lines = sh.queue_text("job-lines").unwrap();
        assert!(lines.contains("Allow - sure?"), "{lines}");
        // the other half of a double-click
        sh.act(&format!("permit:allow={PERMIT_RID}:{JOB}"));
        assert!(sh.ui.get_status().starts_with("a double-click is not"));
        sh.act("permit:allow=another:job");
        assert_eq!(sh.ui.get_status(), "that request is gone");
        let answers = Path::new(&sh.paths.core.data).join("permit").join(JOB);
        assert!(!answers.join(format!("{PERMIT_RID}.ans.json")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A chat's own request stands first, under its own heading, and is asked
    /// twice as a run's is. Its line and box go with it.
    #[test]
    #[cfg(windows)]
    fn a_chats_own_request_has_its_line_first_and_goes_with_it() {
        use crate::device::testkit::LIVE_RID;
        let (sh, dir) = shell_of("queue-live", &[told_job("j1", 1, "queued")]);
        let data = std::path::PathBuf::from(&sh.paths.core.data);
        let held = crate::device::testkit::live(&data);
        let row = format!("live:{LIVE_RID}");
        picked(&sh, "");
        sh.act(&format!("job:{row}"));
        let rows = sh.queue_text("jobs").unwrap();
        assert!(
            rows.starts_with(&format!("{row}\task\tTidy the notes\t\tBash, until ")),
            "{rows}"
        );
        assert!(
            sh.queue_text("groups")
                .unwrap()
                .starts_with("Your chats ask\t\t1")
        );
        assert_eq!(sh.queue_text("job").unwrap(), row);
        assert!(sh.ui.get_sheet_shown());
        let lines = sh.queue_text("job-lines").unwrap();
        assert!(lines.contains("buttons\tAllow once\tDeny"), "{lines}");

        sh.act(&format!("permit:allow={LIVE_RID}:live"));
        assert_eq!(
            sh.ui.get_status(),
            "allow Bash for Tidy the notes? Click Allow again within 5 s"
        );
        assert!(
            sh.queue_text("job-lines")
                .unwrap()
                .contains("Allow - sure?")
        );
        sh.act(&format!("permit:allow={LIVE_RID}:live"));
        assert!(sh.ui.get_status().starts_with("a double-click is not"));
        let answer = data
            .join("permit-live")
            .join(format!("{LIVE_RID}.ans.json"));
        assert!(!answer.exists());
        drop(held);
        picked(&sh, &row);
        assert_eq!(sh.queue_text("job").unwrap(), "");
        assert!(!sh.queue_text("jobs").unwrap().contains(LIVE_RID));
        assert!(!sh.ui.get_sheet_shown());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The box goes with the window's focus, the new chat's form does not. A
    /// run's bin asks before it cancels.
    #[test]
    fn the_box_goes_with_the_focus_and_a_runs_bin_asks_first() {
        let (sh, dir) = shell_of("queue-box-blur", &[told_job("j3", 3, "running")]);
        picked(&sh, "j3");
        sh.act("cancel:j3");
        assert_eq!(
            sh.ui.get_status(),
            "cancel #3? Click the bin again within 5 s"
        );
        assert_eq!(sh.ui.get_box_head().bin.label, "sure?");
        // asked as a Remove before it started: no answer to its Cancel
        sh.queue.borrow_mut().confirm = Some(("j3".into(), Instant::now()));
        sh.queue_now();
        assert_eq!(sh.ui.get_box_head().bin.label, "Cancel");
        // the row's own bin is another thing: a run has none
        assert!(sh.queue_text("jobs").unwrap().ends_with('\t'));
        assert!(sh.ui.get_sheet_shown());
        sh.blur();
        assert!(!sh.ui.get_sheet_shown());
        sh.act("newin:C:\\w\\web");
        assert!(sh.ui.get_is_new());
        assert_eq!(sh.ui.get_folder(), "C:\\w\\web");
        sh.blur();
        assert!(sh.ui.get_is_new());
        // what the view asks before its + shuts the form: any spelling
        sh.wire_compose();
        assert!(
            sh.ui
                .invoke_same_folder("c:/w/WEB/".into(), "C:\\w\\web".into())
        );
        assert!(
            !sh.ui
                .invoke_same_folder("C:\\w\\api".into(), "C:\\w\\web".into())
        );
        // the same + again shuts it, another project's moves it
        sh.act("newin:C:\\w\\api");
        assert!(sh.ui.get_is_new());
        assert_eq!(sh.ui.get_folder(), "C:\\w\\api");
        sh.act("newin:C:\\w\\api");
        assert!(!sh.ui.get_is_new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `chat <id>` picks that chat's first waiting message, in the queue's
    /// order, once the queue has been read; a chat with none picks nothing,
    /// and either way the ask is done with.
    #[test]
    fn a_chat_asked_for_has_its_first_waiting_message_picked() {
        let mut other = told_job("j3", 3, "queued");
        other["sessionId"] = json!("xyz");
        let (sh, dir) = shell_of(
            "queue-chat",
            &[
                told_job("j1", 1, "done"),
                told_job("j2", 2, "queued"),
                told_job("j4", 4, "queued"),
                other,
            ],
        );
        let ask = |id: &str| *sh.chat_asked.borrow_mut() = Some(id.into());
        // asked before the first read: held
        ask("abc");
        assert_eq!(sh.queue.borrow().sel, "");
        let fresh = || {
            read(&Req {
                paths: sh.paths.clone(),
                sel: String::new(),
                held: None,
            })
        };
        sh.queue_done(fresh());
        assert_eq!(sh.queue.borrow().sel, "j2");
        assert!(sh.ui.get_sheet_shown(), "its box is open");
        assert_eq!(*sh.chat_asked.borrow(), None);
        ask("xyz");
        sh.queue_done(fresh());
        assert_eq!(sh.queue.borrow().sel, "j3");
        ask("gone");
        sh.queue_done(fresh());
        assert_eq!(sh.queue.borrow().sel, "j3", "none waiting: nothing");
        assert_eq!(*sh.chat_asked.borrow(), None);
        // a read under way when it came may be older than the ask
        ask("abc");
        sh.queue.borrow_mut().again = true;
        sh.queue_done(fresh());
        assert_eq!(sh.queue.borrow().sel, "j3");
        assert!(sh.chat_asked.borrow().is_some());
        // `job <id>` picks that very job, and one that is gone nothing
        sh.chat_asked.take();
        let ask = |id: &str| *sh.job_asked.borrow_mut() = Some(id.into());
        ask("j1");
        sh.queue_done(fresh());
        assert_eq!(sh.queue.borrow().sel, "j1");
        ask("gone");
        sh.queue_done(fresh());
        assert_eq!(sh.queue.borrow().sel, "j1");
        assert_eq!(*sh.job_asked.borrow(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Delete on the queue list is a click on the bin of the row the keys
    /// stand on, else the picked one: the same ask and the same words, a double
    /// press no answer, none at all for a row with no bin, and nothing picked
    /// by it.
    #[test]
    fn the_delete_key_asks_as_the_bins_click_does_and_a_job_without_one_takes_none() {
        let dir = crate::scratch::scratch("console", "queue-delete-key");
        let data = dir.join("data");
        std::fs::create_dir_all(data.join("queue")).unwrap();
        for (id, seq, state) in [("j1", 7, "queued"), ("j2", 8, "running")] {
            std::fs::write(
                data.join("queue").join(format!("{id}.json")),
                json!({ "id": id, "seq": seq, "state": state, "title": id,
                    "provider": "claude", "kind": "followup" })
                .to_string(),
            )
            .unwrap();
        }
        let args = crate::console::Args {
            data: data.clone(),
            host_pid: 0,
            open: crate::console::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| crate::console::view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        let pick = |id: &str| {
            let fresh = read(&Req {
                paths: shell.paths.clone(),
                sel: id.into(),
                held: None,
            });
            let mut st = shell.queue.borrow_mut();
            st.fresh = Some(fresh);
            st.sel = id.into();
            st.confirm = None;
            drop(st);
            shell.queue_now();
            shell.ui.set_status("".into());
        };
        let asking = || shell.queue.borrow().confirm.as_ref().map(|c| c.0.clone());
        // nothing picked, and a running job (its row has no bin)
        shell.queue_delete();
        pick("j2");
        shell.queue_delete();
        assert_eq!((asking(), shell.ui.get_status().as_str()), (None, ""));
        // a queued one: asked, and a second press at once is no answer
        pick("j1");
        shell.queue_delete();
        assert_eq!(asking().as_deref(), Some("j1"));
        assert_eq!(
            shell.ui.get_status().as_str(),
            "remove #7? Click the bin again within 5 s"
        );
        shell.queue_delete();
        assert_eq!(
            shell.ui.get_status().as_str(),
            "a double-click is not an answer - click the bin once more to remove #7"
        );
        assert!(data.join("queue").join("j1.json").exists());
        // the keys outline j1 while j2 is picked: the key asks about j1, whose
        // row says so, and j2 stays picked
        pick("j2");
        shell.queue.borrow_mut().cursor = "j1".into();
        shell.queue_delete();
        assert_eq!(shell.queue.borrow().sel, "j2");
        assert_eq!(asking().as_deref(), Some("j1"));
        let bins = || -> Vec<String> {
            shell
                .queue_text("jobs")
                .unwrap()
                .lines()
                .map(|l| l.rsplit('\t').next().unwrap().to_string())
                .collect()
        };
        assert_eq!(bins(), ["sure?", ""]);
        // nothing picked at all, the keys' row is enough
        pick("");
        shell.queue_delete();
        assert_eq!(asking().as_deref(), Some("j1"));
        assert_eq!(shell.queue.borrow().sel, "");
        // the keys on the running job's row: its row has no bin, and the
        // picked one is not asked about in its place
        pick("j1");
        shell.queue.borrow_mut().cursor = "j2".into();
        shell.queue_delete();
        assert_eq!((asking(), shell.ui.get_status().as_str()), (None, ""));
        assert_eq!(bins(), ["Remove", ""]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A data folder made for one read, removed with it.
    struct Sandbox(std::path::PathBuf);

    impl Sandbox {
        fn new(name: &str) -> Sandbox {
            // under the exe's own data/, as the console's other tests are: no
            // product file goes in the system's temp folder
            let root = std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("data")
                .join("console-test")
                .join(format!("queue-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("data").join("queue")).unwrap();
            std::fs::create_dir_all(root.join("data").join("logs")).unwrap();
            Sandbox(root)
        }

        fn paths(&self) -> OverlayPaths {
            OverlayPaths::from_data(&self.0.join("data").to_string_lossy())
        }

        fn put(&self, rel: &str, text: &str) {
            let p = self.0.join("data").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_waiting_message_is_listed_and_an_ended_one_is_not() {
        let sb = Sandbox::new("waiting");
        assert!(waiting(&sb.paths()).is_empty());
        for (id, state, kind) in [
            ("j1", "queued", "followup"),
            ("j2", "queued", "continue"),
            ("j3", "done", "followup"),
        ] {
            sb.put(
                &format!("queue/{id}.json"),
                &json!({ "id": id, "seq": 1, "state": state, "kind": kind,
                    "provider": "claude", "promptFile": format!("{id}.prompt.md"),
                    "sessionId": "abc" })
                .to_string(),
            );
            sb.put(
                &format!("queue/{id}.prompt.md"),
                "the first line\nthe second\n",
            );
        }
        let w = waiting(&sb.paths());
        let of = |id: &str| w.iter().find(|w| w.id == id).unwrap();
        assert_eq!(w.len(), 2);
        assert!(!of("j1").says.is_empty());
        assert_eq!(of("j2").session, "abc");
    }

    #[test]
    fn the_worker_reads_the_jobs_their_first_lines_and_the_job_picked() {
        let sb = Sandbox::new("read");
        let ended = Utc::now().to_rfc3339();
        sb.put(
            "queue/j1.json",
            &json!({ "id": "j1", "seq": 1, "state": "done", "title": "first job",
                "kind": "followup", "promptFile": "j1.prompt.md", "endedAt": ended,
                "sessionId": "abc" })
            .to_string(),
        );
        sb.put("queue/j1.prompt.md", "\n  the first line\nthe second\n");
        sb.put(
            "queue/j2.json",
            &json!({ "id": "j2", "seq": 2, "state": "done", "title": "a continue",
                "kind": "continue", "endedAt": ended })
            .to_string(),
        );
        sb.put("queue/j1/a.txt", "12345");
        let mut req = Req {
            paths: sb.paths(),
            sel: "j1".into(),
            held: None,
        };
        let f = read(&req);
        assert_eq!(f.jobs.len(), 2);
        assert_eq!(f.firsts["j1"], "the first line");
        assert_eq!(f.firsts["j2"], "continue");
        assert!(f.etas.is_empty());
        let p = f.picked.unwrap();
        assert_eq!(p.id, "j1");
        assert!(p.auto_note.is_empty());
        assert!(p.files.starts_with("1 file"), "{}", p.files);
        // no job picked, or one that is gone: no extras
        req.sel = String::new();
        assert!(read(&req).picked.is_none());
        req.sel = "nope".into();
        assert!(read(&req).picked.is_none());
    }

    #[test]
    fn an_auto_job_reads_its_marker_for_its_note() {
        let sb = Sandbox::new("auto");
        sb.put(
            "queue/ja.json",
            &json!({ "id": "ja", "seq": 3, "state": "failed", "title": "auto",
                "kind": "continue", "sessionId": "s1", "cutUuid": "u1",
                "auto": { "why": "limit" } })
            .to_string(),
        );
        sb.put(
            "auto/s1_u1.json",
            &json!({ "why": "overloaded", "cutAt": "2026-11-30T01:00:00Z" }).to_string(),
        );
        let req = Req {
            paths: sb.paths(),
            sel: "ja".into(),
            held: None,
        };
        let p = read(&req).picked.unwrap();
        assert!(
            p.auto_note.contains("a 529 cut this chat off"),
            "{}",
            p.auto_note
        );
        assert!(
            p.dont_tip.starts_with("Not for this 529 - "),
            "{}",
            p.dont_tip
        );
    }

    /// A read that failed is not one still under way: said, and the next
    /// one starts.
    #[test]
    fn a_read_that_failed_is_said_and_the_next_one_starts() {
        let (sh, dir) = shell_of("queue-read-failed", &[]);
        sh.queue.borrow_mut().reading = true;
        sh.queue_ended(Err(worker::Failed::Panicked));
        assert!(!sh.queue.borrow().reading);
        assert!(sh.ui.get_status().contains("the list may be old"));
        let reads = sh.queue.borrow().reads;
        sh.queue_read();
        assert_eq!(sh.queue.borrow().reads, reads + 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
