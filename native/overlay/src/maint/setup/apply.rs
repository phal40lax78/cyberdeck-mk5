// `setup apply <item>...` (docs/maintenance-spec.md 7.1, 4.3, 5.5, step 4.2):
// writes the privacy and update items that are not yet as chosen. Plan first:
// the plan names each row as Check reads it (its *now*) and what Apply would
// do, with a `planId` over those; the run reads again and refuses with
// `changed` when the id differs. Then the write: the old values go into
// `data/backups/apply-<stamp>/backup.json` first, user items are written in
// this process, and machine items in one elevated child (elevate.rs, one UAC
// for the lot), or in this process when it is already elevated.
//
// Three of Check's other rows (check.rs, steps 4.3 and 6.3) have an Apply too:
// the old `.pre-restore` copies are moved into
// `data/backups/pre-restore-<stamp>/`, the history backup runs `backup run`,
// and the token saver runs its switch again with the mode chosen (hook/saver.rs,
// through the [Plugin] seam). Their plan names the files; they need no UAC and
// no registry old values.
//
// Everything that touches the machine is a seam the caller hands in
// ([Hands]); a test's are a table, a log and an elevator that raises no prompt.

use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use super::backups::{self, Backup};
use super::check::{self, Other};
use super::elevate::{self, Asked, Elevator};
use super::export::{Mode, Stamp};
use super::privacy::{self, Check, Item, Machine, Scope, State, Writer};
use crate::maint::backup::pass;
use crate::maint::env::Env;
use crate::maint::hook::saver::{self, Plugin};
use crate::maint::out::{self, Sink};
use crate::maint::run::Runner;

/// What Apply reads and writes the machine through.
pub struct Hands<'a> {
    pub machine: &'a dyn Machine,
    pub writer: &'a dyn Writer,
    pub runner: &'a dyn Runner,
    pub elevator: &'a dyn Elevator,
    /// the running exe: started again, elevated, for the machine items
    pub exe: &'a Path,
    /// the clock: the history row's age is read against it
    pub now: DateTime<Utc>,
    /// the token saver's plugin step (spec 8.4), for its row's Apply and
    /// Import's last step
    pub plugin: &'a dyn Plugin,
}

/// The seams that reach the machine, without the runner and the clock: what
/// Import hands its privacy step, which has a runner of its own.
pub struct Gear<'a> {
    pub machine: &'a dyn Machine,
    pub writer: &'a dyn Writer,
    pub elevator: &'a dyn Elevator,
    pub exe: &'a Path,
    pub plugin: &'a dyn Plugin,
}

impl<'a> Gear<'a> {
    pub fn hands(&self, runner: &'a dyn Runner, now: DateTime<Utc>) -> Hands<'a> {
        Hands {
            machine: self.machine,
            writer: self.writer,
            runner,
            elevator: self.elevator,
            exe: self.exe,
            now,
            plugin: self.plugin,
        }
    }
}

/// One item asked for: Check's reading of it, and whether Apply writes it.
struct Row {
    item: &'static Item,
    check: Check,
    write: bool,
}

impl Row {
    fn json(&self) -> Value {
        let mut v = self.check.json();
        v["action"] = json!(if self.write { "write" } else { "nothing to do" });
        v
    }
}

/// One of Check's other rows asked for (check.rs): `old-pre-restore`,
/// `history-backup` or `token-saver`, and whether Apply writes it.
struct OtherRow {
    other: Other,
    write: bool,
}

impl OtherRow {
    fn json(&self) -> Value {
        let mut v = self.other.json();
        v["action"] = json!(if self.write { "write" } else { "nothing to do" });
        if self.other.id == check::PRE_RESTORE {
            // the plan is the list of files
            v["files"] = json!(
                self.other
                    .files
                    .iter()
                    .map(|f| f.to_string_lossy())
                    .collect::<Vec<_>>()
            );
        }
        v
    }
}

/// What was asked for: the privacy items in the catalog's order, then the
/// other rows in Check's.
struct Wanted {
    rows: Vec<Row>,
    others: Vec<OtherRow>,
}

impl Wanted {
    fn writes(&self) -> usize {
        self.rows.iter().filter(|r| r.write).count()
            + self.others.iter().filter(|o| o.write).count()
    }
}

/// The rows of the items named, each once. An id that is no row Apply writes,
/// or none at all, is a refusal.
fn rows(ids: &[String], env: &Env, h: &Hands) -> Result<Wanted, String> {
    if ids.is_empty() {
        return Err("no item was given to apply".into());
    }
    for id in ids {
        if let Some(why) = check::no_apply(id) {
            return Err(why);
        }
        if privacy::find(id).is_none() && !check::APPLYING.contains(&id.as_str()) {
            return Err(format!("{id} is not an item of the privacy catalog"));
        }
    }
    let rows = privacy::CATALOG
        .iter()
        .filter(|i| ids.iter().any(|id| id == i.id))
        .map(|item| {
            let check = privacy::check(item, h.machine);
            Row {
                item,
                // what stands is not written; what differs, is not set yet or
                // could not be read is; PlatformIO not installed yet has
                // nothing to write (it applies once it is there)
                write: privacy::to_write(item, h.machine),
                check,
            }
        })
        .collect();
    let others = check::APPLYING
        .iter()
        .filter(|id| ids.iter().any(|i| i == *id))
        .filter_map(|id| check::other(id, env, h.runner, h.now))
        .map(|other| OtherRow {
            write: other.state != State::AsChosen,
            other,
        })
        .collect();
    Ok(Wanted { rows, others })
}

/// The first 16 hex of SHA-256 over each row's *now*, with what is wanted
/// and what would be done (spec 4.3), and the files to move.
fn plan_id(w: &Wanted) -> String {
    let mut canonical = json!({
        "rows": w.rows.iter().map(|r| json!({
            "id": r.item.id,
            "now": r.check.now,
            "wanted": r.check.wanted,
            "write": r.write,
        })).collect::<Vec<_>>()
    });
    if !w.others.is_empty() {
        canonical["others"] = json!(
            w.others
                .iter()
                .map(|o| json!({
                    "id": o.other.id,
                    "now": o.other.now,
                    "wanted": o.other.wanted,
                    "write": o.write,
                    "files": o.other.files,
                }))
                .collect::<Vec<_>>()
        );
    }
    let mut id = chatq_core::fsx::sha256_hex(canonical.to_string().as_bytes());
    id.truncate(16);
    id
}

fn item_row(id: &str, ok: bool, why: Option<&str>, elevated: bool) -> Value {
    json!({"id": id, "ok": ok, "why": why, "elevated": elevated})
}

/// `setup apply <item>...`: the plan, or the write.
pub fn apply(env: &Env, h: &Hands, stamp: &Stamp, ids: &[String], mode: Mode, sink: &mut dyn Sink) {
    let wanted = match rows(ids, env, h) {
        Ok(r) => r,
        Err(e) => {
            sink.emit(out::refused(&e));
            return;
        }
    };
    let plan = plan_id(&wanted);
    let machine_rows = wanted
        .rows
        .iter()
        .any(|r| r.write && r.item.scope == Scope::Machine);
    // UAC is asked only for machine items that differ, and not when this
    // process already is the administrator
    let asks = machine_rows && !h.elevator.is_elevated();
    match mode {
        Mode::Plan => sink.emit(json!({
            "outcome": "plan",
            "op": "apply",
            "planId": plan,
            "rows": wanted
                .rows
                .iter()
                .map(Row::json)
                .chain(wanted.others.iter().map(OtherRow::json))
                .collect::<Vec<_>>(),
            "writes": wanted.writes(),
            "asksWindows": asks,
        })),
        Mode::Run(given) if given != plan => sink.emit(out::changed()),
        Mode::Run(_) => run_apply(env, h, stamp, &wanted, asks, sink),
    }
}

/// What a write has to say: the apply folder (when one was made), each item
/// and each failure.
type Done = (Option<String>, Vec<Value>, Vec<Value>);

/// An item's row said, and its failure kept.
fn note(items: &mut Vec<Value>, failed: &mut Vec<Value>, v: Value) {
    if v["ok"] != true {
        failed.push(json!({"id": v["id"], "why": v["why"]}));
    }
    items.push(v);
}

/// The privacy items: the folder for the old values, the user items in this
/// process, the machine items in one elevated child or here. An Err is a
/// refusal made before anything was written.
fn run_privacy(
    env: &Env,
    h: &Hands,
    stamp: &Stamp,
    rows: &[Row],
    asks: bool,
    total: u64,
    sink: &mut dyn Sink,
) -> Result<Done, String> {
    let user: Vec<&'static Item> = rows
        .iter()
        .filter(|r| r.write && r.item.scope == Scope::User)
        .map(|r| r.item)
        .collect();
    let machine: Vec<&'static Item> = rows
        .iter()
        .filter(|r| r.write && r.item.scope == Scope::Machine)
        .map(|r| r.item)
        .collect();
    if user.is_empty() && machine.is_empty() {
        return Ok((None, Vec::new(), Vec::new()));
    }
    // the folder for the old values, before anything is written
    let mut backup = Backup::begin_kind(env, stamp, "apply", "apply")
        .map_err(|e| format!("the backup folder could not be made, so nothing was written: {e}"))?;
    let (items, failed) = write_items(env, h, &mut backup, &user, &machine, asks, total, sink);
    Ok((
        Some(backup.dir.to_string_lossy().into_owned()),
        items,
        failed,
    ))
}

/// Import's step 11 (spec 5.2.3): the ticked items that do not stand yet,
/// written with the old values going into the import's own backup folder (the
/// elevated child takes its `import-<stamp>` name). Returns each item's row and
/// each failure, as an Apply's outcome says them.
pub(super) fn write_ticked(
    env: &Env,
    h: &Hands,
    backup: &mut Backup,
    ticked: &[&'static Item],
    sink: &mut dyn Sink,
) -> (Vec<Value>, Vec<Value>) {
    let differing: Vec<&'static Item> = ticked
        .iter()
        .copied()
        .filter(|i| privacy::to_write(i, h.machine))
        .collect();
    let of = |scope| -> Vec<&'static Item> {
        differing
            .iter()
            .copied()
            .filter(|i| i.scope == scope)
            .collect()
    };
    let (user, machine) = (of(Scope::User), of(Scope::Machine));
    let asks = !machine.is_empty() && !h.elevator.is_elevated();
    write_items(
        env,
        h,
        backup,
        &user,
        &machine,
        asks,
        differing.len() as u64,
        sink,
    )
}

/// The old values of what `items` would write over, kept in `backup.json`
/// before the first of them is written (spec 7.1): a write that dies halfway
/// has still left them.
fn keep_olds(backup: &mut Backup, items: &[&'static Item], m: &dyn Machine) -> io::Result<()> {
    let rows: Vec<Value> = items
        .iter()
        .flat_map(|i| privacy::olds(i, m))
        .map(|o| o.json())
        .collect();
    backup.record_before(&rows);
    backup.write()
}

/// Every item answered with the same refusal: nothing of it was written.
fn refuse_all(
    items: &mut Vec<Value>,
    failed: &mut Vec<Value>,
    which: &[&'static Item],
    elevated: bool,
    e: &io::Error,
    total: u64,
    sink: &mut dyn Sink,
) {
    let why = format!("not written: the old values could not be kept: {e}");
    for i in which {
        note(items, failed, item_row(i.id, false, Some(&why), elevated));
        sink.emit(out::step_item("apply", i.id, items.len() as u64, total));
    }
}

/// The user items in this process, then the machine items in one elevated
/// child (`asks`) or in this process, each item's old values kept in `backup`
/// (and `backup.json` written) before the first write of the group, so a write
/// that dies halfway has left them. Values that could not be kept are not
/// written over.
#[allow(clippy::too_many_arguments)]
fn write_items(
    env: &Env,
    h: &Hands,
    backup: &mut Backup,
    user: &[&'static Item],
    machine: &[&'static Item],
    asks: bool,
    total: u64,
    sink: &mut dyn Sink,
) -> (Vec<Value>, Vec<Value>) {
    let mut items: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();

    if !user.is_empty() {
        match keep_olds(backup, user, h.machine) {
            Ok(()) => {
                for d in privacy::apply(user, h.machine, h.writer, h.runner, &env.home) {
                    note(
                        &mut items,
                        &mut failed,
                        item_row(d.id, d.ok, d.why.as_deref(), false),
                    );
                    sink.emit(out::step_item("apply", d.id, items.len() as u64, total));
                }
            }
            Err(e) => refuse_all(&mut items, &mut failed, user, false, &e, total, sink),
        }
    }

    if !machine.is_empty() {
        let before_machine = backup.rows();
        match keep_olds(backup, machine, h.machine) {
            Err(e) => refuse_all(&mut items, &mut failed, machine, asks, &e, total, sink),
            Ok(()) if asks => {
                let name = backup
                    .dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let ids: Vec<&str> = machine.iter().map(|i| i.id).collect();
                sink.emit(out::note("Windows will ask for permission once."));
                let asked = h.elevator.run(h.exe, &elevate::command(env, &name, &ids));
                let said: Vec<elevate::Said> = match asked {
                    Asked::Declined => {
                        // nothing was written: the old values kept for it are
                        // not of a change
                        backup.rewind(before_machine);
                        no_answer(&ids, "not applied (UAC declined)")
                    }
                    Asked::Failed(e) => no_answer(&ids, &format!("not applied: {e}")),
                    Asked::Ran(code) => match elevate::read_result(&backup.dir, &ids) {
                        Ok(s) => s,
                        Err(e) => no_answer(
                            &ids,
                            &format!(
                                "the elevated step gave no answer (exit {code}): {e}; see data\\logs\\setup.log"
                            ),
                        ),
                    },
                };
                // the child's own `before` rows are the ones kept above
                for (id, ok, why, _) in said {
                    note(
                        &mut items,
                        &mut failed,
                        item_row(&id, ok, why.as_deref(), true),
                    );
                    sink.emit(out::step_item("apply", &id, items.len() as u64, total));
                }
                if let Err(e) = backup.write() {
                    failed.push(json!({"id": "backup.json", "why": e.to_string()}));
                }
            }
            Ok(()) => {
                for d in privacy::apply(machine, h.machine, h.writer, h.runner, &env.home) {
                    note(
                        &mut items,
                        &mut failed,
                        item_row(d.id, d.ok, d.why.as_deref(), false),
                    );
                    sink.emit(out::step_item("apply", d.id, items.len() as u64, total));
                }
            }
        }
    }

    (items, failed)
}

fn run_apply(env: &Env, h: &Hands, stamp: &Stamp, w: &Wanted, asks: bool, sink: &mut dyn Sink) {
    let total = w.writes() as u64;
    let (backup, mut items, mut failed) =
        match run_privacy(env, h, stamp, &w.rows, asks, total, sink) {
            Ok(d) => d,
            Err(e) => {
                sink.emit(out::refused(&e));
                return;
            }
        };
    for o in w.others.iter().filter(|o| o.write) {
        let id = o.other.id;
        let (ok, why, more) = match id {
            check::PRE_RESTORE => move_pre_restore(env, stamp, &o.other.files),
            check::TOKEN_SAVER => run_saver(env, h.plugin, sink),
            _ => run_history(env, h.now, sink),
        };
        let mut v = item_row(id, ok, why.as_deref(), false);
        if let (Some(v), Value::Object(more)) = (v.as_object_mut(), more) {
            v.extend(more);
        }
        note(&mut items, &mut failed, v);
        sink.emit(out::step_item("apply", id, items.len() as u64, total));
    }
    sink.emit(json!({
        "outcome": if failed.is_empty() { "applied" } else { "partly" },
        "backup": backup,
        "items": items,
        "failed": failed,
    }));
}

/// A file left by the old script moved into `dir` under its path (the same
/// `files/home/...` shape an import's backup uses): renamed, or copied then
/// removed when the folder is on another drive.
fn move_one(env: &Env, dir: &Path, file: &Path) -> Result<(), String> {
    // read again: it was a plain file when the plan was made
    let m = fs::symlink_metadata(file).map_err(|e| e.to_string())?;
    if !m.is_file() || m.file_attributes() & pass::REPARSE != 0 {
        return Err("it is no longer a plain file".into());
    }
    let to = dir.join(backups::copy_rel(&env.home, file));
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if to.exists() {
        return Err(format!("{} is already there", to.display()));
    }
    if fs::rename(file, &to).is_ok() {
        return Ok(());
    }
    backups::copy_keeping_time(file, &to).map_err(|e| e.to_string())?;
    fs::remove_file(file).map_err(|e| {
        // the copy stands; the original does too
        format!("copied, but the original could not be removed: {e}")
    })
}

/// `old-pre-restore`: the files moved into `data/backups/pre-restore-<stamp>/`.
fn move_pre_restore(env: &Env, stamp: &Stamp, files: &[PathBuf]) -> (bool, Option<String>, Value) {
    let dir = env
        .backups_dir()
        .join(format!("pre-restore-{}", backups::stamp_name(&stamp.made)));
    let made = fs::create_dir_all(env.backups_dir()).and_then(|()| fs::create_dir(&dir));
    if let Err(e) = made {
        return (
            false,
            Some(format!(
                "the folder {} could not be made: {e}",
                dir.display()
            )),
            json!({}),
        );
    }
    let mut moved = 0;
    let mut bad: Vec<String> = Vec::new();
    for f in files {
        match move_one(env, &dir, f) {
            Ok(()) => moved += 1,
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    let why =
        (!bad.is_empty()).then(|| format!("moved {moved} of {}; {}", files.len(), bad.join("; ")));
    (
        bad.is_empty(),
        why,
        json!({"folder": dir.to_string_lossy(), "moved": moved}),
    )
}

/// `history-backup`: `backup run`, in this process, at the caller's clock.
fn run_history(
    env: &Env,
    now: DateTime<Utc>,
    sink: &mut dyn Sink,
) -> (bool, Option<String>, Value) {
    let o = pass::run_at(env, sink, now);
    let more = json!({"copied": o["copied"], "dir": o["dir"]});
    match o["outcome"].as_str() {
        Some("backedUp") => (true, None, more),
        Some("partly") => (
            false,
            Some(format!(
                "the backup pass left {} file(s) uncopied",
                o["failed"].as_array().map_or(0, Vec::len)
            )),
            more,
        ),
        _ => (
            false,
            Some(
                o["error"]
                    .as_str()
                    .unwrap_or("the backup pass was refused")
                    .to_string(),
            ),
            json!({}),
        ),
    }
}

/// `token-saver`: the switch again with the mode the choices say (spec 8.4);
/// the choice is written as it stands, and the plugin step runs.
fn run_saver(env: &Env, plugin: &dyn Plugin, sink: &mut dyn Sink) -> (bool, Option<String>, Value) {
    let mode = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json")).token_saver;
    let mode = if matches!(mode.as_str(), "warn" | "deny") {
        mode
    } else {
        "off".to_string()
    };
    let o = saver::set(env, &mode, plugin, sink);
    match o["outcome"].as_str() {
        Some("saver") => (
            true,
            None,
            json!({"mode": o["mode"], "plugin": o["plugin"], "say": o["say"]}),
        ),
        _ => (
            false,
            Some(
                o["error"]
                    .as_str()
                    .unwrap_or("the token saver switch was refused")
                    .to_string(),
            ),
            json!({"mode": o["mode"], "plugin": o["plugin"]}),
        ),
    }
}

/// Every id answered with the same words.
fn no_answer(ids: &[&str], why: &str) -> Vec<elevate::Said> {
    ids.iter()
        .map(|id| (id.to_string(), false, Some(why.to_string()), Vec::new()))
        .collect()
}

/// What tests hand an operation that wants a [Gear]: a PC where nothing is
/// set and the three services are there, and an elevator that raises no
/// prompt. No write goes anywhere but its table and its log.
#[cfg(test)]
pub mod kit {
    use std::rc::Rc;

    use super::*;
    use crate::maint::run::Fake as FakeRunner;
    use crate::maint::setup::elevate::fake::Fake as FakeElevator;
    use crate::maint::setup::privacy::Svc;
    use crate::maint::setup::privacy::fake::{Rig, Table};

    pub struct Kit {
        pub rig: Rc<Rig>,
        pub el: FakeElevator,
        /// the token saver's plugin step: it answers that it installed
        pub plug: saver::Fake,
    }

    fn pc() -> Rc<Rig> {
        let rig = Rig::new(Table::default());
        for s in ["DiagTrack", "dmwappushservice", "WerSvc"] {
            rig.t.borrow_mut().services.insert(
                s.into(),
                Svc::Is {
                    disabled: false,
                    stopped: false,
                },
            );
        }
        Rc::new(rig)
    }

    /// This process is already an administrator: machine items go in-process.
    pub fn kit() -> Kit {
        Kit {
            rig: pc(),
            el: FakeElevator::new(true, |_| panic!("no child when already elevated")),
            plug: saver::Fake::ok("installed"),
        }
    }

    impl Kit {
        /// UAC is asked and said no to.
        pub fn declining() -> Kit {
            Kit {
                rig: pc(),
                el: FakeElevator::declining(),
                plug: saver::Fake::ok("installed"),
            }
        }

        /// UAC is asked and said yes to: the child runs in-process over the
        /// same table, as the real one would over the real machine.
        pub fn asking(env: &Env) -> Kit {
            let rig = pc();
            let (env, r) = (env.clone(), Rc::clone(&rig));
            Kit {
                rig,
                el: FakeElevator::new(false, move |args| {
                    let words: Vec<&str> = args[2..].iter().map(String::as_str).collect();
                    let o = elevate::run(
                        &env,
                        &elevate::parse(&words),
                        &*r,
                        &*r,
                        &FakeRunner::new(&[]),
                    );
                    Asked::Ran(out::exit_code(&o))
                }),
                plug: saver::Fake::ok("installed"),
            }
        }

        pub fn gear(&self) -> Gear<'_> {
            Gear {
                machine: &*self.rig,
                writer: &*self.rig,
                elevator: &self.el,
                exe: Path::new(r"C:\fake\chatq-overlay.exe"),
                plugin: &self.plug,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::rc::Rc;

    use super::super::elevate::fake::Fake as FakeElevator;
    use super::super::privacy::fake::{Rig, Table};
    use super::super::privacy::{Hive, Svc, Val};
    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::run::Fake as FakeRunner;
    use crate::maint::scratch;

    fn stamp() -> Stamp {
        Stamp {
            made: "2026-12-16T10:15:00Z".into(),
            unix: 1_797_416_100,
            machine: "PC".into(),
        }
    }

    fn fx(name: &str) -> Env {
        let d = scratch("apply", name);
        Env::under(&d.join("home"), &d.join("root"))
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn exe() -> &'static Path {
        Path::new(r"C:\fake\chatq-overlay.exe")
    }

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(stamp().unix, 0).unwrap()
    }

    /// A PC where nothing is set, a service that is there, and an elevator
    /// that runs the child in-process over the same table.
    fn pc() -> Rc<Rig> {
        let rig = Rig::new(Table::default());
        for s in ["DiagTrack", "dmwappushservice", "WerSvc"] {
            rig.t.borrow_mut().services.insert(
                s.into(),
                Svc::Is {
                    disabled: false,
                    stopped: false,
                },
            );
        }
        Rc::new(rig)
    }

    fn child_of(env: &Env, rig: &Rc<Rig>) -> FakeElevator {
        let (env, rig) = (env.clone(), Rc::clone(rig));
        FakeElevator::new(false, move |args| {
            let words: Vec<&str> = args[2..].iter().map(String::as_str).collect();
            let o = elevate::run(
                &env,
                &elevate::parse(&words),
                &*rig,
                &*rig,
                &FakeRunner::new(&[]),
            );
            Asked::Ran(out::exit_code(&o))
        })
    }

    fn go(
        env: &Env,
        rig: &Rig,
        el: &FakeElevator,
        what: &[&str],
        mode: Mode,
    ) -> (Vec<Value>, Value) {
        let runner = FakeRunner::new(&[]);
        let h = Hands {
            machine: rig,
            writer: rig,
            runner: &runner,
            elevator: el,
            exe: exe(),
            now: now(),
            plugin: &saver::Fake::ok("installed"),
        };
        let mut c = Collect::default();
        apply(env, &h, &stamp(), &ids(what), mode, &mut c);
        let o = c.outcome().unwrap().clone();
        (c.0, o)
    }

    fn plan_of(env: &Env, rig: &Rig, el: &FakeElevator, what: &[&str]) -> Value {
        go(env, rig, el, what, Mode::Plan).1
    }

    fn backup_doc(env: &Env) -> Value {
        let p = env
            .backups_dir()
            .join("apply-20261216-101500")
            .join("backup.json");
        serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
    }

    #[test]
    fn apply_without_yes_only_plans() {
        let env = fx("plan");
        let rig = pc();
        let el = child_of(&env, &rig);
        let (lines, plan) = go(&env, &rig, &el, &["advertising-id", "location"], Mode::Plan);
        assert_eq!(lines.len(), 1);
        assert_eq!(plan["outcome"], "plan");
        assert_eq!(plan["op"], "apply");
        assert_eq!(plan["planId"].as_str().unwrap().len(), 16);
        assert_eq!(plan["writes"], 2);
        assert_eq!(plan["asksWindows"], true);
        // each row as Check shows it, with what Apply would do, in the catalog's order
        let rows = plan["rows"].as_array().unwrap();
        assert_eq!(rows[0]["id"], "advertising-id");
        assert_eq!(rows[0]["state"], "absent");
        assert_eq!(rows[0]["action"], "write");
        assert_eq!(rows[1]["scope"], "machine");
        // nothing was written, asked or made
        assert!(rig.log.borrow().is_empty());
        assert!(el.asked.borrow().is_empty());
        assert!(!env.backups_dir().exists());
        // the same state is the same plan, and another choice another
        assert_eq!(
            plan_of(&env, &rig, &el, &["location", "advertising-id"])["planId"],
            plan["planId"]
        );
        assert_ne!(
            plan_of(&env, &rig, &el, &["advertising-id"])["planId"],
            plan["planId"]
        );
    }

    #[test]
    fn apply_refuses_a_changed_now() {
        let env = fx("changed");
        let rig = pc();
        let el = child_of(&env, &rig);
        let plan = plan_of(&env, &rig, &el, &["advertising-id"]);
        let id = plan["planId"].as_str().unwrap().to_string();
        // the value was set by someone else after the plan was shown
        let key = privacy::find("advertising-id").unwrap().regs[0].key;
        rig.t.borrow_mut().regs.insert(
            (Hive::Cu, key.to_string(), "Enabled".to_string()),
            Val::D(1),
        );
        let (_, o) = go(&env, &rig, &el, &["advertising-id"], Mode::Run(&id));
        assert_eq!(o["outcome"], "changed", "{o}");
        assert!(rig.log.borrow().is_empty());
        assert!(!env.backups_dir().exists());
        // a plan id that was never one is the same
        let (_, o) = go(
            &env,
            &rig,
            &el,
            &["advertising-id"],
            Mode::Run("0123456789abcdef"),
        );
        assert_eq!(o["outcome"], "changed");
    }

    #[test]
    fn apply_writes_user_items_without_elevation() {
        let env = fx("user");
        let rig = pc();
        let el = child_of(&env, &rig);
        let what = ["advertising-id", "env-dotnet-telemetry"];
        let id = plan_of(&env, &rig, &el, &what)["planId"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(plan_of(&env, &rig, &el, &what)["asksWindows"], false);
        let (lines, o) = go(&env, &rig, &el, &what, Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        assert!(el.asked.borrow().is_empty(), "no UAC for user items");
        assert_eq!(out::exit_code(&o), 0);
        assert!(
            o["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["ok"] == true && i["elevated"] == false)
        );
        // progress, then the outcome last
        assert!(lines[..lines.len() - 1].iter().all(|l| l["kind"] == "step"));
        // the write, and the environment broadcast
        let log = rig.log.borrow();
        assert!(
            log.iter()
                .any(|l| l.contains("AdvertisingInfo") && l.contains("Enabled=0"))
        );
        assert_eq!(log.iter().filter(|l| *l == "broadcast").count(), 1);
        drop(log);
        // and it stands now: a second plan has nothing to write
        let again = plan_of(&env, &rig, &el, &what);
        assert_eq!(again["writes"], 0);
        assert_eq!(again["rows"][0]["action"], "nothing to do");
    }

    #[test]
    fn apply_sends_machine_items_in_one_elevated_child() {
        let env = fx("machine");
        let rig = pc();
        let el = child_of(&env, &rig);
        let what = [
            "advertising-id",
            "location",
            "error-reporting",
            "telemetry-services",
        ];
        let id = plan_of(&env, &rig, &el, &what)["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (lines, o) = go(&env, &rig, &el, &what, Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        // one UAC, for the machine items alone, by the exe it was handed
        let asked = el.asked.borrow();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, exe());
        assert_eq!(
            asked[0].1,
            [
                "setup",
                "elevated",
                "--root",
                &*env.root.to_string_lossy(),
                "--backup",
                "apply-20261216-101500",
                "location",
                "error-reporting",
                "telemetry-services",
            ]
        );
        drop(asked);
        assert!(lines.iter().any(|l| l["kind"] == "note"));
        let items = o["items"].as_array().unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(items[0]["id"], "advertising-id");
        assert_eq!(items[0]["elevated"], false);
        assert!(
            items[1..]
                .iter()
                .all(|i| i["ok"] == true && i["elevated"] == true),
            "{items:?}"
        );
        // the machine now stands as chosen, services included
        for id in what {
            assert_eq!(
                privacy::check(privacy::find(id).unwrap(), &*rig).state,
                State::AsChosen,
                "{id}"
            );
        }
        // and the child's old values are folded into the apply folder's backup.json
        let doc = backup_doc(&env);
        assert_eq!(doc["kind"], "apply");
        let keys: Vec<&str> = doc["registry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["key"].as_str().unwrap())
            .collect();
        assert!(keys.iter().any(|k| k.starts_with("HKCU\\")));
        assert!(keys.iter().any(|k| k.starts_with("HKLM\\")));
        assert!(
            doc["others"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["service"] == "WerSvc")
        );
        assert!(
            env.backups_dir()
                .join("apply-20261216-101500")
                .join(elevate::RESULT)
                .is_file()
        );
    }

    #[test]
    fn an_elevated_process_writes_its_machine_items_itself() {
        let env = fx("already");
        let rig = pc();
        let el = FakeElevator::new(true, |_| panic!("no child when already elevated"));
        let plan = plan_of(&env, &rig, &el, &["location"]);
        assert_eq!(plan["asksWindows"], false);
        let id = plan["planId"].as_str().unwrap().to_string();
        let (_, o) = go(&env, &rig, &el, &["location"], Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        assert!(el.asked.borrow().is_empty());
        assert_eq!(
            privacy::check(privacy::find("location").unwrap(), &*rig).state,
            State::AsChosen
        );
        assert!(
            backup_doc(&env)["registry"][0]["key"]
                .as_str()
                .unwrap()
                .starts_with("HKLM\\")
        );
    }

    #[test]
    fn declined_uac_is_partly_exit_6() {
        let env = fx("declined");
        let rig = pc();
        let el = FakeElevator::declining();
        let what = ["advertising-id", "location", "telemetry-services"];
        let id = plan_of(&env, &rig, &el, &what)["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(&env, &rig, &el, &what, Mode::Run(&id));
        assert_eq!(o["outcome"], "partly", "{o}");
        assert_eq!(out::exit_code(&o), 6);
        // the user item went in; the machine ones were not applied, and say why
        let items = o["items"].as_array().unwrap();
        assert_eq!(items[0]["ok"], true);
        let failed = o["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 2);
        assert!(
            failed
                .iter()
                .all(|f| f["why"] == "not applied (UAC declined)"),
            "{failed:?}"
        );
        let log = rig.log.borrow();
        assert!(
            log.iter()
                .all(|l| !l.contains("HKLM") && !l.contains("disable")),
            "{log:?}"
        );
        drop(log);
        assert_eq!(el.asked.borrow().len(), 1);
        // the old value of the user item is kept all the same
        assert_eq!(backup_doc(&env)["registry"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn declined_with_machine_items_alone_is_still_partly() {
        let env = fx("declined-alone");
        let rig = pc();
        let el = FakeElevator::declining();
        let id = plan_of(&env, &rig, &el, &["location"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(&env, &rig, &el, &["location"], Mode::Run(&id));
        assert_eq!(
            (o["outcome"].as_str(), out::exit_code(&o)),
            (Some("partly"), 6)
        );
        assert!(rig.log.borrow().is_empty());
    }

    #[test]
    fn a_child_that_leaves_no_answer_is_not_applied() {
        let env = fx("silent");
        let rig = pc();
        // it ran and refused: exit 1, no result file
        let el = FakeElevator::new(false, |_| Asked::Ran(1));
        let id = plan_of(&env, &rig, &el, &["location"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(&env, &rig, &el, &["location"], Mode::Run(&id));
        assert_eq!(o["outcome"], "partly", "{o}");
        assert!(
            o["failed"][0]["why"]
                .as_str()
                .unwrap()
                .contains("no answer (exit 1)"),
            "{o}"
        );
        // it could not be started
        let env = fx("silent2");
        let el = FakeElevator::new(false, |_| Asked::Failed("no process".into()));
        let id = plan_of(&env, &rig, &el, &["location"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(&env, &rig, &el, &["location"], Mode::Run(&id));
        assert_eq!(o["failed"][0]["why"], "not applied: no process");
    }

    #[test]
    fn apply_records_old_values() {
        let env = fx("old");
        let rig = pc();
        let key = privacy::find("advertising-id").unwrap().regs[0].key;
        rig.t.borrow_mut().regs.insert(
            (Hive::Cu, key.to_string(), "Enabled".to_string()),
            Val::D(1),
        );
        let el = child_of(&env, &rig);
        let id = plan_of(&env, &rig, &el, &["advertising-id"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(&env, &rig, &el, &["advertising-id"], Mode::Run(&id));
        assert_eq!(o["outcome"], "applied");
        let doc = backup_doc(&env);
        assert_eq!(doc["format"], 1);
        assert_eq!(doc["kind"], "apply");
        assert_eq!(
            doc["registry"],
            json!([{"key": format!(r"HKCU\{key}"), "name": "Enabled",
                    "before": {"type": "dword", "data": 1}}])
        );
        assert!(doc.get("others").is_none());
        // the folder is the stamp's, and Undo import does not see it
        assert!(env.backups_dir().join("apply-20261216-101500").is_dir());
    }

    /// A writer that looks at `backup.json` on disk at its first write.
    struct Spy<'a> {
        rig: &'a Rig,
        dir: PathBuf,
        seen: std::cell::RefCell<Vec<Value>>,
    }

    impl Writer for Spy<'_> {
        fn set_reg(&self, h: Hive, k: &str, n: &str, w: privacy::Want) -> Result<(), String> {
            if let Ok(b) = fs::read(self.dir.join("backup.json")) {
                self.seen
                    .borrow_mut()
                    .push(serde_json::from_slice(&b).unwrap());
            }
            self.rig.set_reg(h, k, n, w)
        }
        fn disable_service(&self, n: &str) -> Result<(), String> {
            self.rig.disable_service(n)
        }
        fn broadcast_env(&self) {
            self.rig.broadcast_env()
        }
    }

    #[test]
    fn the_old_values_are_on_disk_before_the_first_write() {
        let env = fx("before-first-write");
        let rig = pc();
        let key = privacy::find("advertising-id").unwrap().regs[0].key;
        rig.t.borrow_mut().regs.insert(
            (Hive::Cu, key.to_string(), "Enabled".to_string()),
            Val::D(1),
        );
        let el = FakeElevator::new(true, |_| panic!("no child when already elevated"));
        let id = plan_of(&env, &rig, &el, &["advertising-id", "location"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        // what the machine value's old rows are, before anything is written
        let want = privacy::olds(privacy::find("location").unwrap(), &*rig)
            .iter()
            .filter(|o| {
                o.json()["key"]
                    .as_str()
                    .is_some_and(|k| k.starts_with("HKLM\\"))
            })
            .count();
        let spy = Spy {
            rig: &rig,
            dir: env.backups_dir().join("apply-20261216-101500"),
            seen: Default::default(),
        };
        let runner = FakeRunner::new(&[]);
        let h = Hands {
            machine: &*rig,
            writer: &spy,
            runner: &runner,
            elevator: &el,
            exe: exe(),
            now: now(),
            plugin: &saver::Fake::ok("installed"),
        };
        let mut c = Collect::default();
        apply(
            &env,
            &h,
            &stamp(),
            &ids(&["advertising-id", "location"]),
            Mode::Run(&id),
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "applied");
        let seen = spy.seen.borrow();
        // the user value and the machine one: each was in the file when the
        // first value of its group went in
        assert!(seen.len() >= 2, "{seen:?}");
        assert_eq!(
            seen[0]["registry"],
            json!([{"key": format!(r"HKCU\{key}"), "name": "Enabled",
                    "before": {"type": "dword", "data": 1}}])
        );
        let machine_first = seen
            .iter()
            .find(|d| {
                d["registry"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["key"].as_str().unwrap().starts_with("HKLM\\"))
            })
            .expect("the machine value's old row was on disk before it was written");
        // all of the machine group's old rows, at once, beside the user's
        let machine_rows = machine_first["registry"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["key"].as_str().unwrap().starts_with("HKLM\\"))
            .count();
        assert!(want >= 1);
        assert_eq!(machine_rows, want);
        assert_eq!(
            machine_first["registry"].as_array().unwrap().len(),
            1 + machine_rows,
            "{machine_first:?}"
        );
    }

    #[test]
    fn a_child_that_wrote_and_then_left_no_answer_has_still_left_the_old_values() {
        let env = fx("died-after-writing");
        let rig = pc();
        // the child writes its items, then its answer is lost (disk full, killed)
        let (e, r) = (env.clone(), Rc::clone(&rig));
        let el = FakeElevator::new(false, move |args| {
            let words: Vec<&str> = args[2..].iter().map(String::as_str).collect();
            let o = elevate::run(&e, &elevate::parse(&words), &*r, &*r, &FakeRunner::new(&[]));
            let _ = fs::remove_file(
                e.backups_dir()
                    .join("apply-20261216-101500")
                    .join(elevate::RESULT),
            );
            Asked::Ran(out::exit_code(&o) + 1)
        });
        let id = plan_of(&env, &rig, &el, &["location", "telemetry-services"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(
            &env,
            &rig,
            &el,
            &["location", "telemetry-services"],
            Mode::Run(&id),
        );
        assert_eq!(o["outcome"], "partly", "{o}");
        assert!(
            o["failed"][0]["why"]
                .as_str()
                .unwrap()
                .contains("no answer"),
            "{o}"
        );
        // the values were changed all the same ...
        assert_eq!(
            privacy::check(privacy::find("location").unwrap(), &*rig).state,
            State::AsChosen
        );
        // ... and the old ones are in backup.json
        let doc = backup_doc(&env);
        assert_eq!(doc["registry"].as_array().unwrap().len(), 2, "{doc}");
        assert!(
            doc["others"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["service"] == "DiagTrack"),
            "{doc}"
        );
    }

    #[test]
    fn a_declined_prompt_keeps_no_old_values_of_what_was_never_written() {
        let env = fx("declined-keeps-none");
        let rig = pc();
        let el = FakeElevator::declining();
        let id = plan_of(&env, &rig, &el, &["location", "telemetry-services"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(
            &env,
            &rig,
            &el,
            &["location", "telemetry-services"],
            Mode::Run(&id),
        );
        assert_eq!(o["outcome"], "partly");
        let doc = backup_doc(&env);
        assert_eq!(doc["registry"], json!([]), "{doc}");
        assert!(doc.get("others").is_none(), "{doc}");
    }

    #[test]
    fn platformio_not_installed_is_not_a_failure_of_apply_or_of_import() {
        let env = fx("pio-absent");
        let rig = pc();
        let el = FakeElevator::new(true, |_| panic!("no child"));
        let plan = plan_of(&env, &rig, &el, &["platformio-telemetry"]);
        assert_eq!(plan["writes"], 0, "{plan}");
        assert_eq!(plan["rows"][0]["action"], "nothing to do");
        let id = plan["planId"].as_str().unwrap().to_string();
        let (_, o) = go(&env, &rig, &el, &["platformio-telemetry"], Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        assert_eq!(o["failed"], json!([]));
        // and Import's step: nothing to write, nothing failed
        let runner = FakeRunner::new(&[]);
        let h = Hands {
            machine: &*rig,
            writer: &*rig,
            runner: &runner,
            elevator: &el,
            exe: exe(),
            now: now(),
            plugin: &saver::Fake::ok("installed"),
        };
        let mut backup = Backup::begin(&env, &stamp(), "test").unwrap();
        let mut c = Collect::default();
        let (items, failed) = write_ticked(
            &env,
            &h,
            &mut backup,
            &[privacy::find("platformio-telemetry").unwrap()],
            &mut c,
        );
        assert!(
            items.is_empty() && failed.is_empty(),
            "{items:?} {failed:?}"
        );
        // installed, telemetry on: it is written
        rig.t.borrow_mut().pio = Some(false);
        let plan = plan_of(&env, &rig, &el, &["platformio-telemetry"]);
        assert_eq!(plan["writes"], 1);
    }

    #[test]
    fn values_that_cannot_be_kept_are_not_written_over() {
        let env = fx("cannot-keep");
        let rig = pc();
        let el = FakeElevator::new(true, |_| panic!("no child"));
        let runner = FakeRunner::new(&[]);
        let h = Hands {
            machine: &*rig,
            writer: &*rig,
            runner: &runner,
            elevator: &el,
            exe: exe(),
            now: now(),
            plugin: &saver::Fake::ok("installed"),
        };
        let mut backup = Backup::begin(&env, &stamp(), "test").unwrap();
        // backup.json cannot be written: something that is no file stands there
        let file = backup.dir.join("backup.json");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        let mut c = Collect::default();
        let (items, failed) = write_ticked(
            &env,
            &h,
            &mut backup,
            &[
                privacy::find("advertising-id").unwrap(),
                privacy::find("location").unwrap(),
            ],
            &mut c,
        );
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i["ok"] == false), "{items:?}");
        assert_eq!(failed.len(), 2);
        assert!(
            failed[0]["why"]
                .as_str()
                .unwrap()
                .contains("old values could not be kept"),
            "{failed:?}"
        );
        assert!(rig.log.borrow().is_empty(), "{:?}", rig.log.borrow());
    }

    #[test]
    fn nothing_that_differs_writes_nothing_and_makes_no_folder() {
        let env = fx("standing");
        let rig = Rc::new(Rig::new(
            Table::default().with(privacy::find("advertising-id").unwrap()),
        ));
        let el = FakeElevator::declining();
        let id = plan_of(&env, &rig, &el, &["advertising-id"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        let (_, o) = go(&env, &rig, &el, &["advertising-id"], Mode::Run(&id));
        assert_eq!(o["outcome"], "applied");
        assert_eq!(o["items"], json!([]));
        assert!(rig.log.borrow().is_empty());
        assert!(!env.backups_dir().exists());
    }

    #[test]
    fn an_unknown_item_or_none_is_refused_before_anything() {
        let env = fx("refuse");
        let rig = pc();
        let el = child_of(&env, &rig);
        for what in [
            vec!["no-such-item"],
            vec!["location", "no-such-item"],
            vec![],
        ] {
            for mode in [Mode::Plan, Mode::Run("x")] {
                let (_, o) = go(&env, &rig, &el, &what, mode);
                assert_eq!(o["outcome"], "refused", "{what:?}");
            }
        }
        assert!(rig.log.borrow().is_empty());
        assert!(el.asked.borrow().is_empty());
    }

    #[test]
    fn a_folder_that_cannot_be_made_stops_the_write() {
        let env = fx("folder");
        let rig = pc();
        let el = child_of(&env, &rig);
        let id = plan_of(&env, &rig, &el, &["advertising-id"])["planId"]
            .as_str()
            .unwrap()
            .to_string();
        // the stamp's folder is there already: a second apply in the same second
        fs::create_dir_all(env.backups_dir().join("apply-20261216-101500")).unwrap();
        let (_, o) = go(&env, &rig, &el, &["advertising-id"], Mode::Run(&id));
        assert_eq!(o["outcome"], "refused", "{o}");
        assert!(rig.log.borrow().is_empty());
    }

    // ---- Check's other rows with an Apply (step 4.3)

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn plan_id_of(o: &Value) -> String {
        o["planId"].as_str().unwrap().to_string()
    }

    #[test]
    fn pre_restore_copies_counted_and_moved_into_backups() {
        let env = fx("prerestore");
        let rig = pc();
        let el = child_of(&env, &rig);
        let a = env.claude.join("settings.json.pre-restore");
        let b = env.vscode_user.join("settings.json.pre-restore");
        put(&a, "old a");
        put(&b, "old b");
        put(&env.claude.join("settings.json"), "{}");
        // Check counts them
        let c = check::pre_restore(&env);
        assert_eq!(c.now, "2 files");
        // the plan lists them, and writes nothing
        let (lines, plan) = go(&env, &rig, &el, &["old-pre-restore"], Mode::Plan);
        assert_eq!(lines.len(), 1);
        assert_eq!(plan["writes"], 1);
        assert_eq!(plan["asksWindows"], false);
        let row = &plan["rows"][0];
        assert_eq!(
            (row["id"].as_str(), row["action"].as_str()),
            (Some("old-pre-restore"), Some("write"))
        );
        assert_eq!(row["files"].as_array().unwrap().len(), 2);
        assert!(a.is_file() && b.is_file() && !env.backups_dir().exists());
        // the run moves them under the stamp's folder, by their paths below the home
        let id = plan_id_of(&plan);
        let (_, o) = go(&env, &rig, &el, &["old-pre-restore"], Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        assert!(o["backup"].is_null(), "no registry folder was made: {o}");
        assert_eq!(o["items"][0]["moved"], 2);
        assert!(!a.exists() && !b.exists());
        let dir = env.backups_dir().join("pre-restore-20261216-101500");
        assert_eq!(o["items"][0]["folder"], dir.to_string_lossy().as_ref());
        assert_eq!(
            fs::read_to_string(dir.join("files/home/.claude/settings.json.pre-restore")).unwrap(),
            "old a"
        );
        assert_eq!(
            fs::read_to_string(
                dir.join("files/home/AppData/Roaming/Code/User/settings.json.pre-restore")
            )
            .unwrap(),
            "old b"
        );
        // the files that were not copies stand, and nothing is left to count
        assert!(env.claude.join("settings.json").is_file());
        assert_eq!(check::pre_restore(&env).now, "none");
        assert!(!env.backups_dir().join("apply-20261216-101500").exists());
        // a second plan has nothing to write
        assert_eq!(plan_of(&env, &rig, &el, &["old-pre-restore"])["writes"], 0);
        // nothing touched the registry or the services
        assert!(rig.log.borrow().is_empty() && el.asked.borrow().is_empty());
    }

    #[test]
    fn a_changed_list_of_old_copies_is_a_changed_plan() {
        let env = fx("prerestore-changed");
        let rig = pc();
        let el = child_of(&env, &rig);
        put(&env.claude.join("a.pre-restore"), "1");
        let id = plan_id_of(&plan_of(&env, &rig, &el, &["old-pre-restore"]));
        // another copy, then the same count with another name
        put(&env.claude.join("b.pre-restore"), "2");
        let (_, o) = go(&env, &rig, &el, &["old-pre-restore"], Mode::Run(&id));
        assert_eq!(o["outcome"], "changed");
        let id = plan_id_of(&plan_of(&env, &rig, &el, &["old-pre-restore"]));
        fs::remove_file(env.claude.join("b.pre-restore")).unwrap();
        put(&env.claude.join("c.pre-restore"), "3");
        let (_, o) = go(&env, &rig, &el, &["old-pre-restore"], Mode::Run(&id));
        assert_eq!(o["outcome"], "changed");
        assert!(env.claude.join("a.pre-restore").is_file(), "nothing moved");
        assert!(!env.backups_dir().exists());
    }

    #[test]
    fn a_pre_restore_folder_that_is_there_moves_nothing_and_says_so() {
        let env = fx("prerestore-folder");
        let rig = pc();
        let el = child_of(&env, &rig);
        let f = env.claude.join("a.pre-restore");
        put(&f, "1");
        let id = plan_id_of(&plan_of(&env, &rig, &el, &["old-pre-restore"]));
        fs::create_dir_all(env.backups_dir().join("pre-restore-20261216-101500")).unwrap();
        let (_, o) = go(&env, &rig, &el, &["old-pre-restore"], Mode::Run(&id));
        assert_eq!(o["outcome"], "partly", "{o}");
        assert!(
            o["failed"][0]["why"]
                .as_str()
                .unwrap()
                .contains("could not be made")
        );
        assert!(f.is_file());
    }

    #[test]
    fn a_file_that_vanished_before_the_move_is_that_items_why() {
        let env = fx("prerestore-vanished");
        let rig = pc();
        let el = child_of(&env, &rig);
        put(&env.claude.join("a.pre-restore"), "1");
        put(&env.claude.join("b.pre-restore"), "2");
        // the files are read by the plan; one goes before the run reads its own
        let w = rows(
            &ids(&["old-pre-restore"]),
            &env,
            &Hands {
                machine: &*rig,
                writer: &*rig,
                runner: &FakeRunner::new(&[]),
                elevator: &el,
                exe: exe(),
                now: now(),
                plugin: &saver::Fake::ok("installed"),
            },
        )
        .unwrap();
        fs::remove_file(env.claude.join("a.pre-restore")).unwrap();
        let (ok, why, more) = move_pre_restore(&env, &stamp(), &w.others[0].other.files);
        assert!(!ok);
        let why = why.unwrap();
        assert!(why.starts_with("moved 1 of 2; "), "{why}");
        assert_eq!(more["moved"], 1);
        assert!(!env.claude.join("b.pre-restore").exists());
    }

    #[test]
    fn the_history_row_applies_a_backup_pass() {
        let env = fx("history");
        let rig = pc();
        let el = child_of(&env, &rig);
        let chat = env.claude.join("projects").join("c---app").join("a.jsonl");
        put(&chat, "{\"a\":1}\n");
        // no pass has run: the row differs, the plan writes it
        let plan = plan_of(&env, &rig, &el, &["history-backup"]);
        assert_eq!(plan["rows"][0]["state"], "absent");
        assert_eq!(plan["rows"][0]["action"], "write");
        assert_eq!(plan["asksWindows"], false);
        assert!(!env.backups_dir().exists());
        let id = plan_id_of(&plan);
        let (lines, o) = go(&env, &rig, &el, &["history-backup"], Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        assert_eq!(o["items"][0]["id"], "history-backup");
        assert_eq!(o["items"][0]["copied"], 1);
        // the pass's own progress comes before the outcome, and its file is made
        assert!(lines[..lines.len() - 1].iter().all(|l| l["kind"] == "step"));
        assert!(env.setup_dir().join("backup-last.json").is_file());
        assert!(
            env.backups_dir()
                .join("history")
                .join("backup.json")
                .is_file()
        );
        // the pass was dated by the clock Apply was given, so the row is not due
        // and a second plan has nothing to write
        let again = plan_of(&env, &rig, &el, &["history-backup"]);
        assert_eq!(again["writes"], 0, "{again}");
        assert!(rig.log.borrow().is_empty());
    }

    /// Apply for the token saver's row, over a plugin step of the test's own.
    fn saver_apply(env: &Env, plugin: &saver::Fake, mode: Mode) -> (Vec<Value>, Value) {
        let rig = pc();
        let el = child_of(env, &rig);
        let runner = FakeRunner::new(&[]);
        let h = Hands {
            machine: &*rig,
            writer: &*rig,
            runner: &runner,
            elevator: &el,
            exe: exe(),
            now: now(),
            plugin,
        };
        let mut c = Collect::default();
        apply(env, &h, &stamp(), &ids(&["token-saver"]), mode, &mut c);
        let o = c.outcome().unwrap().clone();
        (c.0, o)
    }

    #[test]
    fn the_saver_row_applies_the_switch_with_the_chosen_mode() {
        let env = fx("saver-apply");
        chatq_core::setupchoices::update(&env.setup_dir().join("choices.json"), |c| {
            c.token_saver = "deny".into()
        })
        .unwrap();
        // chosen, and the plugin has no hook: the plan writes it, and writes nothing yet
        let plug = saver::Fake::ok("installed");
        let (_, plan) = saver_apply(&env, &plug, Mode::Plan);
        assert_eq!(plan["rows"][0]["id"], "token-saver", "{plan}");
        assert_eq!(plan["rows"][0]["action"], "write");
        assert_eq!(plug.calls(), 0);
        let id = plan_id_of(&plan);
        let (lines, o) = saver_apply(&env, &plug, Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        assert_eq!(o["items"][0]["id"], "token-saver");
        assert_eq!(o["items"][0]["mode"], "deny");
        assert_eq!(o["items"][0]["plugin"], "installed");
        // the plugin step ran once, and read the mode in choices.json as it ran
        assert_eq!(plug.calls(), 1);
        assert!(plug.saw.borrow()[0].contains("\"deny\""));
        // its progress comes before the outcome
        assert!(lines.iter().any(|l| l["step"] == "plugin"));

        // a step that was refused is that row's failure, and the choice stays
        let bad = saver::Fake::new(Err("claude is not on PATH".into()));
        let (_, plan) = saver_apply(&env, &bad, Mode::Plan);
        let (_, o) = saver_apply(&env, &bad, Mode::Run(&plan_id_of(&plan)));
        assert_eq!(o["outcome"], "partly", "{o}");
        assert_eq!(o["failed"][0]["id"], "token-saver");
        assert!(
            o["failed"][0]["why"]
                .to_string()
                .contains("claude is not on PATH")
        );
        let c = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json"));
        assert_eq!(c.token_saver, "deny");
    }

    #[test]
    fn rows_with_no_apply_are_refused_by_name() {
        let env = fx("noapply");
        let rig = pc();
        let el = child_of(&env, &rig);
        for id in ["chatq-ask", "your-hooks"] {
            for mode in [Mode::Plan, Mode::Run("x")] {
                let (_, o) = go(&env, &rig, &el, &["location", id], mode);
                assert_eq!(o["outcome"], "refused", "{id}");
                assert!(o["error"].as_str().unwrap().contains("no Apply"), "{o}");
            }
        }
        assert!(rig.log.borrow().is_empty() && el.asked.borrow().is_empty());
    }

    #[test]
    fn privacy_and_other_rows_go_in_one_apply() {
        let env = fx("mixed");
        let rig = pc();
        let el = child_of(&env, &rig);
        let f = env.claude.join("a.pre-restore");
        put(&f, "1");
        let what = ["advertising-id", "old-pre-restore"];
        let plan = plan_of(&env, &rig, &el, &what);
        assert_eq!(plan["writes"], 2);
        assert_eq!(plan["rows"][0]["id"], "advertising-id");
        assert_eq!(plan["rows"][1]["id"], "old-pre-restore");
        let id = plan_id_of(&plan);
        let (lines, o) = go(&env, &rig, &el, &what, Mode::Run(&id));
        assert_eq!(o["outcome"], "applied", "{o}");
        let ids: Vec<&str> = o["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["advertising-id", "old-pre-restore"]);
        // the registry's old values and the moved copies are in their own folders
        assert!(
            o["backup"]
                .as_str()
                .unwrap()
                .contains("apply-20261216-101500")
        );
        assert!(
            env.backups_dir()
                .join("pre-restore-20261216-101500")
                .is_dir()
        );
        // progress counts both writes
        let steps: Vec<(u64, u64)> = lines
            .iter()
            .filter(|l| l["kind"] == "step")
            .map(|l| (l["done"].as_u64().unwrap(), l["of"].as_u64().unwrap()))
            .collect();
        assert_eq!(steps, [(1, 2), (2, 2)]);
        assert!(!f.exists());
    }
}
