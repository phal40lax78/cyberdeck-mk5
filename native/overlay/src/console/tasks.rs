// VS Code's tasks in the queue pane: the rows the snapshot has of them
// (collect's `tasks`), above the jobs in the same list. The list is shared,
// the order is not: a window's tasks wait only for that window's tasks, the
// watcher's jobs only for jobs.
//
// Nothing here is read from disk or decides what a task does. Each act is
// written to data/task-request (collect's tasks::ask), which the task's own
// window answers by what it then does, and the next snapshot shows it.
//
// Ids, for `click <id>` (acts.rs `act`): job:<key> picks a task as it does a
// job, its key being the snapshot row's (t:<host pid>:<id>);
// taskact:<stop|show|go|clear>:<key> are its buttons; queuein:<folder> is
// "Queue a task..." under the + of that folder's heading.

use std::time::{Duration, Instant};

use chatq_overlay_collect::tasks;
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde_json::Value;

use super::Answered;
use super::Shell;
use super::details::{Head, Line, btn, row as buttons};
use super::model::job_status::{Short, overlay_when};
use super::queue::Row;
use crate::hud::folder_key;
use crate::model::{self as nv, eq, get, s};
use crate::{open, selflog};

/// A window answers within a second, and the host reads the tasks every 2.
const LATE: Duration = Duration::from_secs(5);

/// Whether an id of the queue list is a task's: a job's has no colon.
pub(super) fn is_task(id: &str) -> bool {
    id.starts_with("t:")
}

/// The snapshot's tasks, in its order: a window's together, a held one first,
/// then what runs, then its queue. One that ended waits for nothing: it is
/// the panel's, till it is read.
fn listed(raw: &Value) -> Vec<&Value> {
    nv::list(raw, "rows")
        .into_iter()
        .filter(|r| nv::row_task(r) && !nv::task_ended(r))
        .collect()
}

pub(super) fn find<'a>(raw: &'a Value, key: &str) -> Option<&'a Value> {
    listed(raw).into_iter().find(|r| eq(&s(r, "key"), key))
}

/// Where a task stands, as a job's words are put, and the tone.
fn words<Tz: TimeZone>(r: &Value, now: NaiveDateTime, zone: &Tz) -> (String, &'static str) {
    let detail = s(r, "detail");
    if nv::task_held(r) {
        return (detail, "waiting");
    }
    if nv::t(r, "starting") || nv::t(r, "stopping") {
        return (s(r, "stateWords"), "running");
    }
    if !eq(&s(r, "status"), "running") {
        let text = if detail.is_empty() {
            "queued".into()
        } else {
            detail
        };
        return (text, "queued");
    }
    let since = get(r, "since")
        .and_then(Value::as_i64)
        .and_then(DateTime::from_timestamp_millis)
        .map(|t| overlay_when(t.with_timezone(zone).naive_local(), now));
    let mut text = since.map_or("running".into(), |t| format!("running since {t}"));
    if !detail.is_empty() {
        text += &format!(", {detail}");
    }
    (text, "running")
}

/// [words] as a row's mark and figure: held for your answer, starting or
/// stopping, what it is queued after, since when it runs and what comes then.
fn short<Tz: TimeZone>(r: &Value, now: NaiveDateTime, zone: &Tz) -> Short {
    let detail = s(r, "detail");
    let (mark, text) = if nv::task_held(r) {
        ("waiting", detail)
    } else if nv::t(r, "starting") || nv::t(r, "stopping") {
        ("run", s(r, "stateWords"))
    } else if !eq(&s(r, "status"), "running") {
        ("queued", detail)
    } else {
        let since = get(r, "since")
            .and_then(Value::as_i64)
            .and_then(DateTime::from_timestamp_millis)
            .map(|t| overlay_when(t.with_timezone(zone).naive_local(), now));
        let text = match since {
            Some(t) if !detail.is_empty() => format!("{t}, {detail}"),
            Some(t) => t,
            None => detail,
        };
        ("run", text)
    };
    Short { mark, text }
}

/// The tasks as rows of the queue list; `sel` the row picked. No bin: what
/// can be done to one is under its details.
pub(super) fn rows<Tz: TimeZone>(
    raw: &Value,
    now: NaiveDateTime,
    zone: &Tz,
    sel: &str,
) -> Vec<Row> {
    listed(raw)
        .into_iter()
        .map(|r| {
            let id = s(r, "key");
            let (words, tone) = words(r, now, zone);
            Row {
                selected: !sel.is_empty() && eq(&id, sel),
                id,
                seq: String::new(),
                title: s(r, "title"),
                cwd: s(r, "cwd"),
                project: s(r, "project"),
                words,
                tone,
                short: short(r, now, zone),
                ..Row::default()
            }
        })
        .collect()
}

/// The box of a task: its name and where it stands, then its window and
/// folder, and what can be asked of it now.
pub(super) fn details<Tz: TimeZone>(r: &Value, now: NaiveDateTime, zone: &Tz) -> (Head, Vec<Line>) {
    let key = s(r, "key");
    let (words, tone) = words(r, now, zone);
    let head = Head {
        seq: "task".into(),
        title: s(r, "title"),
        words,
        tone,
        short: short(r, now, zone),
        ..Head::default()
    };
    let mut out = vec![Line::text(
        format!(
            "VS Code task \u{b7} {} \u{b7} {}",
            s(r, "window"),
            s(r, "cwd")
        ),
        "faint",
        11.0,
    )];
    let act = |label: &str, what: &str, tip: &str| btn(label, format!("taskact:{what}:{key}"), tip);
    let mut b = Vec::new();
    if nv::task_held(r) {
        b.push(act("Go on", "go", nv::TASK_GO_TIP));
        b.push(act("Clear the queue", "clear", nv::TASK_CLEAR_TIP));
    } else if eq(&s(r, "status"), "running") {
        if !nv::t(r, "stopping") {
            b.push(act(
                "Stop",
                "stop",
                "Stop it with Ctrl+C, as in its terminal",
            ));
        }
        b.push(act("Show in VS Code", "show", nv::TASK_SHOW_TIP));
    } else if nv::t(r, "starting") {
        if !nv::t(r, "stopping") {
            b.push(act("Stop", "stop", "Stop it as soon as it runs"));
        }
    } else {
        b.push(act(
            "Take it out",
            "stop",
            "Take it out of the queue - the others stay",
        ));
    }
    if !b.is_empty() {
        out.push(buttons(b));
    }
    (head, out)
}

/// The open VS Code windows as (name, folder), one a folder: the snapshot
/// does not say which folders share a window.
fn windows(raw: &Value) -> Vec<(String, String)> {
    get(raw, "ui")
        .map(|ui| nv::list(ui, "windows"))
        .unwrap_or_default()
        .into_iter()
        .map(|w| (s(w, "window"), s(w, "cwd")))
        .collect()
}

/// What an answer changes of a row.
fn look(r: &Value) -> String {
    format!("{} {}", s(r, "status"), s(r, "stateWords"))
}

/// An act asked of a window and not seen done yet.
pub(super) struct Asked {
    key: String,
    title: String,
    was: String,
    at: Instant,
}

impl Shell {
    /// `f` on the snapshot held, null for none yet.
    fn raw<T>(&self, f: impl FnOnce(&Value) -> T) -> T {
        let feed = self.feed.borrow();
        f(feed.raw().unwrap_or(&Value::Null))
    }

    /// The list's rows and, with one picked, its box.
    pub(super) fn task_rows(
        &self,
        now: NaiveDateTime,
        sel: &str,
    ) -> (Vec<Row>, Option<(Head, Vec<Line>)>) {
        self.raw(|raw| {
            let shown = find(raw, sel).map(|r| details(r, now, &Local));
            (rows(raw, now, &Local, sel), shown)
        })
    }

    /// The VS Code windows open, None before a snapshot names any list of them.
    pub(super) fn windows_open(&self) -> Option<Vec<(String, String)>> {
        self.raw(|raw| {
            get(raw, "ui")
                .and_then(|ui| get(ui, "windows"))
                .is_some_and(Value::is_array)
                .then(|| windows(raw))
        })
    }

    pub(super) fn task_there(&self, key: &str) -> bool {
        self.raw(|raw| find(raw, key).is_some())
    }

    /// A task's button, `<what>:<its key>`.
    pub(super) fn task_act(&self, id: &str) -> Answered {
        let (act, key) = id.split_once(':').unwrap_or((id, ""));
        let Some(r) = self.raw(|raw| find(raw, key).cloned()) else {
            return self.answer("that task is gone", "warn");
        };
        if let Err(a) = self.task_sent(act, tasks::ask(&self.paths.data(), key, act)) {
            return a;
        }
        let title = s(&r, "title");
        let said = match act {
            "show" => {
                return self.window_front(&s(&r, "window"), &s(&r, "cwd"));
            }
            "go" => "going on with the queue".to_string(),
            "clear" => "clearing the queue of tasks".to_string(),
            _ if eq(&s(&r, "status"), "queued") && !nv::t(&r, "starting") => {
                format!("taking '{title}' out of the queue")
            }
            _ => format!("stopping '{title}'"),
        };
        let answered = self.answer(&said, "dim");
        self.queue.borrow_mut().asked = Some(Asked {
            key: key.to_string(),
            title,
            was: look(&r),
            at: Instant::now(),
        });
        answered
    }

    /// Once a second: an ask whose row changed or went is done, and one with
    /// no change in [LATE] is said.
    pub(super) fn task_tick(&self) {
        let Some(a) = self.queue.borrow_mut().asked.take() else {
            return;
        };
        if self.raw(|raw| find(raw, &a.key).map(look)) != Some(a.was.clone()) {
            return;
        }
        if a.at.elapsed() < LATE {
            self.queue.borrow_mut().asked = Some(a);
            return;
        }
        self.say(
            &format!("VS Code has not answered about '{}'", a.title),
            "warn",
        );
    }

    /// "Queue a task..." in the window on `cwd`: the list of tasks is VS
    /// Code's, which knows them and what they ask, so nothing starts by one
    /// click here.
    pub(super) fn task_queue_in(&self, cwd: &str) -> Answered {
        let key = folder_key(cwd);
        let there = self
            .raw(windows)
            .into_iter()
            .find(|(_, c)| !key.is_empty() && folder_key(c) == key);
        let Some((window, cwd)) = there else {
            return self.answer("that VS Code window is closed", "warn");
        };
        let sent = tasks::ask_queue(&self.paths.data(), &window, &cwd);
        match self.task_sent("queue", sent) {
            Ok(()) => self.window_front(&window, &cwd),
            Err(a) => a,
        }
    }

    /// Whether the request was written; where it could not be, said.
    fn task_sent(&self, act: &str, sent: std::io::Result<()>) -> Result<(), Answered> {
        match sent {
            Ok(()) => {
                selflog::line(&format!("console: task {act} asked"));
                Ok(())
            }
            Err(e) => {
                selflog::line(&format!("console: task {act} not asked: {e}"));
                Err(self.answer("VS Code could not be asked", "warn"))
            }
        }
    }

    /// The VS Code window named `name` to the front, over the console: what
    /// was asked is seen only there, where a chat's open leaves the console
    /// in front. One look, as the window is open already.
    fn window_front(&self, name: &str, cwd: &str) -> Answered {
        let was = open::foreground();
        let pids = open::code_pids();
        open::grant(&pids);
        let front = nv::select_window(cwd, &open::windows(&pids), &open::profiles(), name)
            .is_some_and(|h| open::raise(h, was).front);
        selflog::line(&format!("console: a task's window in front: {front}"));
        self.answer(
            &if front {
                format!("asked in the VS Code window '{name}'")
            } else {
                format!("asked in the VS Code window '{name}' - bring it to the front")
            },
            "dim",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    /// 2026-12-23 12:04 in Korea.
    const SINCE: i64 = 1_797_995_040_000;

    fn kst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn now() -> NaiveDateTime {
        NaiveDateTime::parse_from_str("2026-12-23T12:06:00", "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    fn task(id: &str, title: &str, status: &str, detail: &str) -> Value {
        json!({ "key": format!("t:7:{id}"), "kind": "task", "status": status, "title": title,
            "project": "web", "cwd": r"C:\w\web", "window": "no-such-window-web",
            "detail": detail, "stateWords": status, "since": null })
    }

    fn snap(rows: Vec<Value>, windows: &[(&str, &str)]) -> Value {
        let w: Vec<Value> = windows
            .iter()
            .map(|(n, c)| json!({ "window": n, "cwd": c }))
            .collect();
        json!({ "schema": 1, "at": 1, "rows": rows, "ui": { "windows": w } })
    }

    fn acts(l: &[Line]) -> Vec<String> {
        l.iter()
            .flat_map(|l| &l.btns)
            .map(|b| format!("{}={}", b.label, b.id))
            .collect()
    }

    #[test]
    fn the_rows_are_the_snapshots_tasks_alone_in_its_order() {
        let mut run = task("1", "Package", "running", "then Install");
        run["since"] = json!(SINCE);
        let mut ended = task("3", "Lint", "cutoff", "failed, exit 1");
        ended["exitCode"] = json!(1);
        let raw = snap(
            vec![
                ended,
                run,
                task("2", "Install", "queued", "after Package"),
                json!({ "key": "s:1", "kind": "session", "title": "a chat" }),
            ],
            &[],
        );
        let r = rows(&raw, now(), &kst(), "t:7:2");
        let got: Vec<_> = r
            .iter()
            .map(|r| (r.title.as_str(), r.words.as_str(), r.tone, r.selected))
            .collect();
        assert_eq!(
            got,
            [
                (
                    "Package",
                    "running since 12:04, then Install",
                    "running",
                    false
                ),
                ("Install", "after Package", "queued", true),
            ]
        );
        // the same as a mark and a figure, the words its tooltip
        let short: Vec<_> = r
            .iter()
            .map(|r| (r.short.mark, r.short.text.as_str()))
            .collect();
        assert_eq!(
            short,
            [("run", "12:04, then Install"), ("queued", "after Package")]
        );
        assert!(r.iter().all(|r| is_task(&r.id) && r.del_label.is_empty()));
    }

    #[test]
    fn a_task_offers_what_its_window_can_do_to_it_now() {
        let of = |r: &Value| acts(&details(r, now(), &kst()).1);
        assert_eq!(
            of(&task("1", "Package", "running", "")),
            [
                "Stop=taskact:stop:t:7:1",
                "Show in VS Code=taskact:show:t:7:1"
            ]
        );
        assert_eq!(
            of(&task("2", "Install", "queued", "after Package")),
            ["Take it out=taskact:stop:t:7:2"]
        );
        let held = task("held-5", "x.ps1", "waiting", "ended - go on with Install?");
        assert_eq!(
            of(&held),
            [
                "Go on=taskact:go:t:7:held-5",
                "Clear the queue=taskact:clear:t:7:held-5"
            ]
        );
        assert_eq!(
            words(&held, now(), &kst()),
            ("ended - go on with Install?".into(), "waiting")
        );
        // past taking out while it starts, and nothing more once stopping
        let mut s = task("3", "Ask", "queued", "");
        s["starting"] = json!(true);
        assert_eq!(of(&s), ["Stop=taskact:stop:t:7:3"]);
        s["stopping"] = json!(true);
        assert!(of(&s).is_empty());
    }

    fn shell(name: &str, raw: &Value) -> (Shell, std::path::PathBuf) {
        let dir = crate::scratch::scratch("console", name);
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("overlay.json"), raw.to_string()).unwrap();
        let args = crate::console::Args {
            data,
            host_pid: 0,
            open: crate::console::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| crate::console::view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        assert!(shell.feed.borrow_mut().read(true, Instant::now()));
        (shell, dir)
    }

    /// What was asked, less its id and time; the file gone for the next.
    fn asked(sh: &Shell) -> Option<Value> {
        let f = sh.paths.data().join("task-request");
        let mut v: Value = serde_json::from_slice(&std::fs::read(&f).ok()?).unwrap();
        std::fs::remove_file(&f).unwrap();
        for k in ["id", "at", "v"] {
            v.as_object_mut().unwrap().remove(k);
        }
        Some(v)
    }

    #[test]
    fn a_tasks_buttons_ask_its_window_and_one_not_answered_is_said() {
        let raw = snap(
            vec![
                task("1", "Package", "running", "then Install"),
                task("2", "Install", "queued", "after Package"),
            ],
            &[],
        );
        let (sh, dir) = shell("task-acts", &raw);
        sh.act("job:t:7:2");
        assert!(sh.queue.borrow().sel_is("t:7:2"));
        // the Delete key does nothing: the row has no bin
        sh.queue_delete();
        assert_eq!(asked(&sh), None);
        sh.act("taskact:stop:t:7:2");
        assert_eq!(
            asked(&sh),
            Some(json!({ "pid": 7, "act": "stop", "task": 2 }))
        );
        assert_eq!(sh.ui.get_status(), "taking 'Install' out of the queue");
        sh.act("taskact:stop:t:7:1");
        assert_eq!(asked(&sh).unwrap()["task"], 1);
        assert_eq!(sh.ui.get_status(), "stopping 'Package'");
        // no change yet, then none for too long
        sh.task_tick();
        assert_eq!(sh.ui.get_status(), "stopping 'Package'");
        sh.queue.borrow_mut().asked.as_mut().unwrap().at = Instant::now() - LATE;
        sh.task_tick();
        assert_eq!(
            sh.ui.get_status(),
            "VS Code has not answered about 'Package'"
        );
        assert!(sh.queue.borrow().asked.is_none());
        // one that went meanwhile asks nothing
        sh.act("taskact:stop:t:7:9");
        assert_eq!(asked(&sh), None);
        assert_eq!(sh.ui.get_status(), "that task is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The names are no real window's, so none is brought to the front.
    #[test]
    fn queue_a_task_asks_the_window_on_that_folder() {
        let two = [
            ("no-such-window-a", r"C:\w\a"),
            ("no-such-window-b", r"C:\w\b"),
        ];
        let (sh, dir) = shell("task-queue-in", &snap(vec![], &two));
        // a heading's folder is its first row's, in whatever case that has
        for c in [r"C:\w\b", "c:/W/b/"] {
            sh.act(&format!("queuein:{c}"));
            assert_eq!(
                asked(&sh),
                Some(json!({ "act": "queue", "window": "no-such-window-b", "cwd": r"C:\w\b" }))
            );
        }
        // closed since the menu came up
        sh.act(r"queuein:C:\w\c");
        assert_eq!(asked(&sh), None);
        assert_eq!(sh.ui.get_status(), "that VS Code window is closed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
