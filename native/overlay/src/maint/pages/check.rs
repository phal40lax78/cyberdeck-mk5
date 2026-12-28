// The Check page (docs/maintenance-spec.md 3.4.2 and 7.1), pure like the pages
// beside it: one table of the privacy and update items and of check.rs's other
// rows, each with a tick, its name, what it is now and what is wanted; and
// Apply in the footer, plan-first, for the rows that differ. A child of
// pages.rs, like history.rs.
//
// The list is asked for when the page is first shown and again after what
// changes it (a tick, an Apply, an Import, the History page's daily tick), not
// when the window opens: reading a row may run `claude plugin list`.
//
// A tick says "chosen": it goes to `choices.json` and never to the machine.
// Every privacy item has its row whatever is ticked, in one order, so one
// unticked is where it was, with nothing read for it. The rows of check.rs that
// are not in that list are always checked: their tick is on and greyed.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{Effect, Event, Job, Kind, Row, Tag, Tone, list, n, plural, s};
use crate::maint::setup::privacy;

/// The line under the heading.
pub const LINE: &str = "What Chat Manager keeps as you chose it on this PC, as it is now. Apply writes the rows that differ; a tick only changes what you chose, never the PC.";
/// The head of a plan, which the window brings on view when it comes.
const PLAN: &str = "chk-plan";
/// What an Apply did, and the line over the table.
const DONE: &str = "chk-done";
const SAYS: &str = "chk-says";
/// What the plan says of UAC.
pub const UAC_LINE: &str = "Windows will ask for permission once, for the machine-wide values.";

/// An Apply plan as the page was shown it, and the rows it was made for.
#[derive(Debug)]
pub struct ApplyPlan {
    pub ids: Vec<String>,
    pub plan: Value,
}

#[derive(Debug, Default)]
pub struct Check {
    /// the list was asked for since it last changed
    asked: bool,
    /// a check is out
    pub checking: bool,
    pub checked: bool,
    pub items: Vec<Value>,
    pub error: Option<String>,
    pub plan: Option<ApplyPlan>,
    pub planning: bool,
    /// the plan being made was asked for choices that have changed since: it
    /// is dropped when it comes
    discard: bool,
    /// the rows of the plan being made
    asking: Option<Vec<String>>,
    pub result: Option<Value>,
}

/// A row that Apply writes now: it has an Apply and it is not as chosen.
fn differs(item: &Value) -> bool {
    item["apply"].as_bool().unwrap_or(false) && s(item, "state") != "as chosen"
}

/// The tone of what a row is now: only one that is not as chosen stands out.
fn tone_of(state: &str) -> Tone {
    match state {
        "differs" | "absent" | "note" => Tone::Warn,
        _ => Tone::Dim,
    }
}

impl Check {
    /// The first showing of the page asks for the list, later ones only when
    /// something made it stale.
    pub fn want(&mut self) -> Vec<Effect> {
        if self.asked {
            return Vec::new();
        }
        self.ask()
    }

    fn ask(&mut self) -> Vec<Effect> {
        self.asked = true;
        self.checking = true;
        vec![Effect::Job(Job::CheckRun)]
    }

    /// What was shown is no longer what is: the next showing reads again, and
    /// a plan shown (or being made) was made for choices that are not these
    /// any more, so it is never run (spec 7.1: Apply writes only what is
    /// ticked).
    pub fn stale(&mut self) {
        self.asked = false;
        self.plan = None;
        self.discard = self.planning;
    }

    /// The rows an Apply would write.
    pub fn applicable(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|i| differs(i))
            .map(|i| s(i, "id").to_string())
            .collect()
    }

    // ---- what the user does ----------------------------------------------

    /// A press of this page's buttons; None for an id that is not its own.
    /// `status` is the window's status line.
    pub fn press(&mut self, id: &str, writing: bool, status: &mut String) -> Option<Vec<Effect>> {
        Some(match id {
            "chk-again" if !writing => {
                self.result = None;
                self.error = None;
                self.ask()
            }
            "chk-apply" if !writing && !self.planning => {
                let ids = self.applicable();
                if ids.is_empty() {
                    return Some(Vec::new());
                }
                self.plan_apply(ids, status)
            }
            "chk-run" if !writing => {
                let Some(p) = &self.plan else {
                    return Some(Vec::new());
                };
                if n(&p.plan, "writes") == 0 {
                    return Some(Vec::new());
                }
                *status = "Applying...".into();
                vec![Effect::Job(Job::ApplyRun {
                    ids: p.ids.clone(),
                    plan_id: s(&p.plan, "planId").to_string(),
                })]
            }
            "chk-cancel" => {
                self.plan = None;
                self.result = None;
                self.error = None;
                Vec::new()
            }
            _ if id.starts_with("chk-") => Vec::new(),
            _ => return None,
        })
    }

    fn plan_apply(&mut self, ids: Vec<String>, status: &mut String) -> Vec<Effect> {
        self.plan = None;
        self.result = None;
        self.error = None;
        self.planning = true;
        self.asking = Some(ids.clone());
        *status = "Looking at what Apply would do...".into();
        vec![Effect::Job(Job::ApplyPlan(ids))]
    }

    /// The item a tick of this page is for (`chk:<id>`): one of the user's own
    /// choices, as the other rows' ticks are for good.
    pub fn tick_item(id: &str) -> Option<&str> {
        id.strip_prefix("chk:")
            .filter(|i| privacy::find(i).is_some())
    }

    /// A tick was written to the choices: the list is read again, after it.
    pub fn after_tick(&mut self) -> Vec<Effect> {
        self.stale();
        self.result = None;
        self.ask()
    }

    // ---- what the worker says --------------------------------------------

    pub fn on_event(&mut self, ev: &Event) -> Vec<Effect> {
        let line = &ev.line;
        let outcome = s(line, "outcome");
        let error = s(line, "error").to_string();
        let mut fx = Vec::new();
        match ev.tag {
            Tag::CheckRun => {
                self.checking = false;
                if outcome == "checked" {
                    self.checked = true;
                    self.items = list(line, "items").to_vec();
                    self.error = None;
                } else {
                    self.checked = false;
                    self.items.clear();
                    self.error = Some(error);
                }
            }
            Tag::ApplyPlan => {
                self.planning = false;
                let ids = self.asking.take().unwrap_or_default();
                if std::mem::take(&mut self.discard) {
                    return fx;
                }
                if outcome == "plan" {
                    self.plan = Some(ApplyPlan {
                        ids,
                        plan: line.clone(),
                    });
                    self.error = None;
                } else {
                    self.plan = None;
                    self.error = Some(error);
                }
            }
            Tag::ApplyRun => {
                let ids = self.plan.take().map(|p| p.ids);
                match outcome {
                    "applied" | "partly" => {
                        self.result = Some(line.clone());
                        self.error = None;
                        // what the machine is now
                        fx.extend(self.ask());
                    }
                    "changed" => {
                        // what was shown is not what would be done: look again
                        self.error = Some(error);
                        if let Some(ids) = ids {
                            self.planning = true;
                            self.asking = Some(ids.clone());
                            fx.push(Effect::Job(Job::ApplyPlan(ids)));
                        }
                    }
                    _ => {
                        self.error = Some(error);
                        fx.extend(self.ask());
                    }
                }
            }
            _ => {}
        }
        fx
    }

    /// The row that says what the last plan or Apply came to.
    pub fn look(&self) -> Option<&'static str> {
        if self.plan.is_some() {
            Some(PLAN)
        } else if self.error.is_some() {
            Some(SAYS)
        } else {
            self.result.as_ref().map(|_| DONE)
        }
    }

    // ---- the page's rows ---------------------------------------------------

    /// `chosen` is the privacy items ticked in the choices.
    pub fn rows(&self, writing: bool, chosen: &BTreeSet<String>) -> Vec<Row> {
        let again = !writing && !self.checking;
        let todo = self.applicable();
        let mut r = vec![Row::dim(LINE).with_act("chk-again", "refresh", "Check again", again)];
        let says = match (&self.error, self.checked) {
            (Some(e), _) => Row::text(e).tone(Tone::Error),
            (None, false) => Row::dim("Looking..."),
            (None, true) => match todo.len() {
                0 => Row::text("Everything checked is as you chose it.").tone(Tone::Ok),
                1 => Row::text("1 row differs from what you chose.").tone(Tone::Warn),
                k => Row::text(&format!("{k} rows differ from what you chose.")).tone(Tone::Warn),
            },
        };
        r.push(says.id(SAYS));
        r.push(Row::gap());
        r.push(Row {
            value: "Now".into(),
            detail: "Wanted".into(),
            ..Row::new(Kind::Cols, "Item")
        });
        for item in privacy::CATALOG {
            let on = chosen.contains(item.id);
            // one unticked a moment ago is still among what was read
            let read = self.items.iter().find(|i| on && s(i, "id") == item.id);
            r.push(cells(item.id, item.words, read, on).tip(item.scope.word()));
        }
        let ours = |i: &Value| privacy::find(s(i, "id")).is_some();
        for i in self.items.iter().filter(|i| !ours(i)) {
            r.push(
                cells(s(i, "id"), s(i, "text"), Some(i), true)
                    .disabled()
                    .tip("Always checked"),
            );
        }
        // the footer's button: Apply plans, then runs the plan that is shown
        match &self.plan {
            Some(p) => r.extend(plan_rows(p, writing)),
            None => {
                let on = !todo.is_empty() && !writing && !self.planning;
                r.push(Row::writer("chk-apply", "Apply...", on).main());
            }
        }
        if self.planning && self.plan.is_none() {
            r.push(Row::dim("Looking..."));
        }
        if let Some(done) = &self.result {
            r.extend(result_rows(done));
        }
        r
    }
}

/// One row of the table: its tick and name, and of what was read what it is now
/// and what is wanted.
fn cells(id: &str, words: &str, read: Option<&Value>, on: bool) -> Row {
    let of = |key: &str| read.map_or("", |i| s(i, key));
    let row = Row {
        id: format!("chk:{id}"),
        on,
        value: of("now").to_string(),
        ..Row::new(Kind::Cells, words)
    }
    .detail(of("wanted"))
    .tone(tone_of(of("state")));
    // under *Now* a mark says these two; the value keeps the word
    match of("now") {
        "installed" => row.sign("done", tone_of(of("state")), "installed"),
        "not installed" => row.sign("failed", Tone::Dim, "not installed"),
        _ => row,
    }
}

/// The plan of an Apply: what each row would do, UAC when it is asked, and
/// the button that runs this plan.
fn plan_rows(p: &ApplyPlan, writing: bool) -> Vec<Row> {
    let writes = n(&p.plan, "writes") as usize;
    let mut r = vec![Row::gap(), Row::head("What Apply would do").id(PLAN)];
    for i in list(&p.plan, "rows") {
        let does = match s(i, "action") {
            "write" => "write",
            _ => "nothing to do",
        };
        let mut row = Row::text(&format!("{}  {does}", s(i, "text"))).detail(&format!(
            "now: {}  wanted: {}",
            s(i, "now"),
            s(i, "wanted")
        ));
        if does != "write" {
            row = row.tone(Tone::Dim);
        }
        r.push(row);
        let files = list(i, "files").len();
        if files > 0 {
            r.push(Row::dim(&format!(
                "{} moved into data\\backups, nothing is deleted.",
                plural(files, "old copy", "old copies")
            )));
        }
    }
    if p.plan["asksWindows"].as_bool().unwrap_or(false) {
        r.push(Row::text(UAC_LINE).tone(Tone::Warn));
    }
    r.push(
        Row::text(&format!("{} to write.", plural(writes, "row", "rows"))).tone(if writes > 0 {
            Tone::Ok
        } else {
            Tone::Warn
        }),
    );
    r.push(
        Row::writer("chk-run", "Apply", writes > 0 && !writing)
            .main()
            .with_act("chk-cancel", "close", "Cancel", true),
    );
    r
}

fn result_rows(done: &Value) -> Vec<Row> {
    let outcome = s(done, "outcome");
    let mut r = vec![
        Row::gap(),
        Row::head(match outcome {
            "applied" => "Applied",
            "partly" => "Applied, partly",
            _ => "Not applied",
        })
        .id(DONE),
    ];
    for i in list(done, "items") {
        let id = s(i, "id");
        if i["ok"].as_bool().unwrap_or(false) {
            r.push(Row::text(id).icon("done").icon_tip("done").tone(Tone::Ok));
        } else {
            r.push(Row::text(&format!("{id}: {}", s(i, "why"))).tone(Tone::Error));
        }
    }
    for f in list(done, "failed") {
        // an item's failure is shown above; a failure of the backup file is not
        if s(f, "id") == "backup.json" {
            r.push(Row::text(&format!("{}: {}", s(f, "id"), s(f, "why"))).tone(Tone::Error));
        }
    }
    let backup = s(done, "backup");
    if !backup.is_empty() {
        r.push(Row::dim(&format!("The old values are kept in {backup}.")));
    }
    r
}
