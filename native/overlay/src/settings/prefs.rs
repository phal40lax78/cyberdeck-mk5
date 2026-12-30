// The General and Skin pages (docs/settings-window-spec.md 2.3, 2.4, 4):
// the rows of each, what a pick does, and what is held until the config has
// it. A pick goes to the overlay as the menu's verb in overlay-cmd while one
// runs on this data folder; with none, the window writes config.json with
// the host's own functions (collect::actions), so both write the same bytes.
//
// The model is pure: [Prefs] takes what was read ([Seen]) and says what is
// to be done ([Effect]); [read] and [write] are the two ends that touch the
// files, and the shell's (shell.rs) is the rest.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use chatq_core::hooklive::{self, Homes, Tool};
use chatq_core::json::ieq;
use chatq_core::time::Flavour;
use chatq_core::{configfile, launch};
use chatq_overlay_collect::actions::{self, ActEnv, Out};
use chatq_overlay_collect::config::{Plat, config_value, read_overlay_config};
use chatq_overlay_collect::paths::{self, OverlayPaths};
use chatq_overlay_collect::types::Env;
use serde_json::{Map, Value, json};

use super::pages::PageId;
use crate::maint::pages::{Act, Choice, Kind, Row, Tone};
use crate::packcli::{Overlay, overlay_state};
use crate::packget::{self, OFFERS, Offer, offer, size_words};
use crate::packs::{self, Op, Said};
use crate::prefs::{HOLD_FOR, Holds, Key, spec};
use crate::skin;
use crate::trayicon::{self, Art};

const DOWN: &str =
    "The overlay is not running - changes are saved to config.json and take effect when it starts.";
const NOT_TAKEN: &str = "Not taken - the overlay did not answer in 10 s.";
const OTHER: &str = "The overlay running is another version. Restart it.";
const NO_PACK: &str = "Start the overlay to wear a pack";
const NO_DEMO: &str = "Windows only";
const VS_UNSENT: &str =
    "VS Code has not sent its colours yet. In VS Code, run Developer: Reload Window.";

/// A row's name in its choices' ids (`theme:light`), and its key.
const ROWS: [(&str, Key); 10] = [
    ("theme", Key::Theme),
    ("recent", Key::Recent),
    ("cut", Key::Auto),
    ("crash", Key::Crash),
    ("opacity", Key::Opacity),
    ("rows", Key::MaxRows),
    ("animations", Key::Animations),
    ("lines", Key::PanelLines),
    ("charSize", Key::CharSize),
    ("hudSize", Key::HudSize),
];

/// What the two pages read.
#[derive(Clone, Debug, Default)]
pub(crate) struct Seen {
    pub overlay: Overlay,
    /// config.json's overlay settings as the host reads them
    pub cfg: Value,
    /// the pack worn (App's pick, crate::app::worn_skin)
    pub skin: String,
    /// Panel view is on: a pick of the pack shown lets it go, as the Skin
    /// menu's does
    pub disguised: bool,
    pub packs: Vec<skin::Pack>,
    /// Demo mode can run here: its console is Windows' own
    pub demo: bool,
    /// no data/vscode-theme.json: VS Code has sent no colours, and the theme
    /// vscode draws the stock dark look
    pub vs_unsent: bool,
    /// `live.chatsIn`: the CLIs whose open chats take a queued prompt
    pub live: Vec<Tool>,
}

/// The packs' faces by id, and the offers'.
pub(crate) type Faces = BTreeMap<String, Arc<Art>>;

/// What a press asks of the shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// a line for the running overlay (overlay-cmd)
    Send(String),
    /// no overlay runs: the verb carried out here ([write])
    Write(String),
    /// a CLI's tick: `chatq -LiveIn`'s work, done here ([live]) with an
    /// overlay or without, which has no verb for it
    Live(Tool, bool),
    /// data/skins/ read again
    Rescan,
    /// data/skins/ in Explorer
    Folder,
    /// the child that does a pack's zip work (crate::packs)
    Pack(Op),
}

#[derive(Default)]
pub(crate) struct Prefs {
    panel_only: bool,
    seen: Seen,
    holds: Holds,
    /// a pack picked and sent, not yet in the state
    picked: Option<(String, Instant)>,
    /// the footer's status line
    pub status: String,
    /// a pack child is out
    pub busy: bool,
    /// kept through a read ([look]); one that is not here has no picture
    pub faces: Faces,
}

impl Prefs {
    pub fn new(panel_only: bool) -> Prefs {
        Prefs {
            panel_only,
            ..Prefs::default()
        }
    }

    /// What was read, as it is now.
    pub fn take(&mut self, seen: Seen, now: Instant) {
        self.seen = seen;
        self.tick(now);
    }

    /// What is held let go: what the config or the state has now, and what
    /// was not taken in HOLD_FOR, which the status says. True when the rows
    /// may have changed by it.
    pub fn tick(&mut self, now: Instant) -> bool {
        let late = |t: Instant| now.duration_since(t) > HOLD_FOR;
        let pick = self
            .picked
            .as_ref()
            .map(|(id, at)| (*id == self.seen.skin, late(*at)));
        let lost = self.holds.expired(&self.seen.cfg, now) || pick == Some((false, true));
        if lost {
            self.status = NOT_TAKEN.into();
        }
        if pick.is_some_and(|(worn, late)| worn || late) {
            self.picked = None;
        }
        self.holds.release(&self.seen.cfg, now);
        lost
    }

    fn down(&self) -> bool {
        self.seen.overlay == Overlay::Off
    }

    /// The pack the radios show: the one sent, else the one worn.
    fn worn(&self) -> &str {
        self.picked
            .as_ref()
            .map_or(self.seen.skin.as_str(), |(id, _)| id.as_str())
    }

    /// There, loading or not.
    fn lists(&self, id: &str) -> bool {
        self.seen.packs.iter().any(|p| p.id == id)
    }

    fn loads(&self, id: &str) -> bool {
        self.seen
            .packs
            .iter()
            .any(|p| p.id == id && p.broken.is_none())
    }

    /// The rows of General or Skin.
    pub fn rows(&self, page: PageId) -> Vec<Row> {
        let mut out = Vec::new();
        if self.down() {
            out.push(Row::text(DOWN).tone(Tone::Warn));
            out.push(Row::gap());
        }
        match page {
            PageId::General => self.general(&mut out),
            PageId::Skin => self.skin(&mut out),
            _ => out.clear(),
        }
        out
    }

    fn general(&self, out: &mut Vec<Row>) {
        out.push(self.choice("theme", "Theme"));
        // else VS Code picked, or left as it comes, looks like Dark with no
        // word why
        if self.seen.vs_unsent && self.holds.get(Key::Theme, &self.seen.cfg).text() == "vscode" {
            out.push(Row::dim(VS_UNSENT));
        }
        out.push(self.choice("recent", "Recent chats"));
        // each choice says what it does in its own tip
        let cut = "What happens to a chat the usage limit cuts off.";
        out.push(self.choice("cut", "Cut-off chats").tip(cut));
        let crash = "What happens to the chats cut off when VS Code reloads, closes, crashes or runs out of memory.";
        out.push(self.choice("crash", "VS Code restarts").tip(crash));
        out.push(self.choice("opacity", "Panel opacity"));
        out.push(self.choice("rows", "Panel rows"));
        // a panel-only build keeps animations as config.json says, unoffered;
        // it has no Skin page, so the lines' choice is here
        out.push(if self.panel_only {
            self.lines()
        } else {
            self.choice("animations", "Animations")
        });
        out.push(Row::gap());
        out.push(Row::head("Queued prompts into open chats"));
        for t in Tool::ALL {
            let name = t.name();
            let tip = format!(
                "A queued prompt goes into an open {name} chat, with a hook in {name}'s hooks file for where one is needed. Unticked, it waits for the turn to end or the chat to close."
            );
            out.push(Row {
                id: format!("live:{}", t.word()),
                on: self.seen.live.contains(&t),
                ..Row::new(Kind::Tick, name).tip(&tip)
            });
        }
    }

    /// The pages' one tick, on Skin, and on General in a panel-only build,
    /// which has no Skin page. A press of it is its `lines:on` or
    /// `lines:off`.
    fn lines(&self) -> Row {
        Row {
            id: "lines".into(),
            on: self.holds.get(Key::PanelLines, &self.seen.cfg).flag(),
            ..Row::new(Kind::Tick, "Show lines in Panel view")
        }
    }

    fn skin(&self, out: &mut Vec<Row>) {
        let down = self.down();
        let other = self.seen.overlay == Overlay::Other;
        let act = |id: &str, icon, tip: &str, enabled| Act {
            id: id.to_string(),
            icon,
            tip: tip.to_string(),
            enabled,
        };
        let face = |id: &str| Some(self.faces.get(id).cloned().unwrap_or_default());
        let refresh = if down {
            NO_PACK
        } else if other {
            OTHER
        } else {
            "Refresh: read the packs in data\\skins again"
        };
        let import = "Import pack...: add a character from a .zip";
        out.push(Row {
            acts: vec![
                act(
                    "folder",
                    "folder",
                    "Open folder: data\\skins in Explorer",
                    true,
                ),
                act("refresh", "refresh", refresh, !down && !other),
                act("import", "plus", import, !self.busy),
            ],
            ..Row::head("Packs")
        });
        for p in &self.seen.packs {
            let why = p.broken.as_ref().map(ToString::to_string);
            let tip = if why.is_some() {
                "Export pack: not while it does not load".to_string()
            } else if p.id == skin::DEFAULT {
                "Export pack: Sparky as a new pack, its id and name the file name you give, to start your own".to_string()
            } else {
                format!("Export pack: {} as a .zip to share or keep", p.name)
            };
            let mut acts = Vec::new();
            // an older one, or one that does not load, of an offered pack
            if let Some(o) = self.download(&p.id) {
                let tip = format!(
                    "Update {} to {}, {} from GitHub. The old one is kept in data\\skins\\.replaced.",
                    o.name,
                    o.version,
                    size_words(o)
                );
                acts.push(act(&format!("get:{}", p.id), "get", &tip, !self.busy));
            }
            if p.id != skin::DEFAULT {
                let tip = format!("Remove pack: {}, kept in data\\skins\\.replaced", p.name);
                acts.push(act(&format!("remove:{}", p.id), "bin", &tip, !self.busy));
            }
            let export = format!("export:{}", p.id);
            acts.push(act(&export, "export", &tip, !self.busy && why.is_none()));
            out.push(Row {
                id: format!("pack:{}", p.id),
                on: p.id == self.worn(),
                enabled: !down && why.is_none(),
                acts,
                face: face(&p.id),
                ..Row::new(Kind::Radio, &p.name).detail(why.as_deref().unwrap_or(&p.version))
            });
        }
        // what can be downloaded, each until it is there
        for o in &OFFERS {
            if self.lists(o.id) {
                continue;
            }
            let tip = format!("Download {} from GitHub and wear it", o.name);
            out.push(Row {
                id: format!("pack:{}", o.id),
                enabled: false,
                acts: vec![act(&format!("get:{}", o.id), "get", &tip, !self.busy)],
                face: face(o.id),
                ..Row::new(Kind::Radio, o.name).detail(&size_words(o))
            });
        }
        out.push(Row::gap());
        out.push(self.lines());
        out.push(self.choice("charSize", "Character size"));
        out.push(self.choice("hudSize", "HUD size"));
        out.push(Row::gap());
        let demo = Row::button("demo", "Demo mode", self.seen.demo && !down && !other);
        out.push(if !self.seen.demo {
            demo.detail(NO_DEMO)
        } else if down {
            demo.detail(NO_PACK)
        } else if other {
            demo.detail(OTHER)
        } else {
            demo
        });
    }

    /// The offer of the pack `id`, while that pack is not there or is one
    /// the offer may replace.
    fn download(&self, id: &str) -> Option<&'static Offer> {
        let o = offer(id)?;
        let there = self.seen.packs.iter().find(|p| p.id == id);
        there.is_none_or(|p| packget::older(o, p)).then_some(o)
    }

    /// A key's row, a dropdown or for a number a slider, with the one in
    /// force checked. A value of the config's that is none of them shows as
    /// one more, on a slider in its place among the numbers.
    fn choice(&self, name: &str, label: &str) -> Row {
        let Some(&(_, key)) = ROWS.iter().find(|r| r.0 == name) else {
            unreachable!("no row {name}")
        };
        let slides = matches!(
            key,
            Key::Opacity | Key::MaxRows | Key::CharSize | Key::HudSize
        );
        let on = spec(key).id_of(&self.holds.get(key, &self.seen.cfg));
        let mut offered = offered(key);
        if !offered.iter().any(|c| c.0 == on) {
            let words = match key {
                Key::Opacity => format!("{on}%"),
                _ => on.clone(),
            };
            let at = match on.parse::<i64>() {
                Ok(v) if slides => offered
                    .iter()
                    .position(|c| c.0.parse().is_ok_and(|n: i64| n > v)),
                _ => None,
            };
            offered.insert(at.unwrap_or(offered.len()), (on.clone(), words, ""));
        }
        let choices = offered
            .into_iter()
            .map(|(id, text, tip)| Choice {
                on: id == on,
                id: format!("{name}:{id}"),
                text,
                tip: tip.to_string(),
                ..Choice::default()
            })
            .collect();
        let kind = if slides { Kind::Slider } else { Kind::Choice };
        Row {
            id: name.to_string(),
            choices,
            ..Row::new(kind, label)
        }
    }

    /// A button, a radio or a choice pressed, by its id.
    pub fn press(&mut self, id: &str, now: Instant) -> Vec<Effect> {
        self.status.clear();
        let on = self.seen.overlay == Overlay::On;
        match id {
            "refresh" if on => {
                vec![Effect::Rescan, Effect::Send("skin-refresh".into())]
            }
            "demo" if on && self.seen.demo => vec![Effect::Send("demo".into())],
            "import" => self.pack(Op::Import),
            "folder" => vec![Effect::Folder],
            _ => match id.split_once(':') {
                Some(("export", pack)) if self.loads(pack) => {
                    self.pack(Op::Export(pack.to_string()))
                }
                Some(("remove", pack)) if pack != skin::DEFAULT && self.lists(pack) => {
                    self.pack(Op::Remove(pack.to_string()))
                }
                Some(("get", pack)) => {
                    let Some(o) = self.download(pack) else {
                        return Vec::new();
                    };
                    let fx = self.pack(Op::Get(pack.to_string()));
                    if !fx.is_empty() {
                        self.status = format!("Downloading {}...", o.name);
                    }
                    fx
                }
                Some(("pack", pack)) => {
                    let shown = pack == self.worn() && !self.seen.disguised;
                    if self.down() || !self.loads(pack) || shown {
                        return Vec::new();
                    }
                    self.picked = Some((pack.to_string(), now));
                    vec![Effect::Send(format!("skin {pack}"))]
                }
                Some(("live", word)) => Tool::of(word)
                    .map(|t| Effect::Live(t, !self.seen.live.contains(&t)))
                    .into_iter()
                    .collect(),
                Some((name, choice)) => self.pick(name, choice, now),
                None => Vec::new(),
            },
        }
    }

    fn pick(&mut self, name: &str, choice: &str, now: Instant) -> Vec<Effect> {
        let Some(&(_, key)) = ROWS.iter().find(|r| r.0 == name) else {
            return Vec::new();
        };
        let sp = spec(key);
        if !offered(key).iter().any(|c| c.0 == choice)
            || sp.id_of(&self.holds.get(key, &self.seen.cfg)) == choice
        {
            return Vec::new();
        }
        let v = sp.val(choice);
        let verb = (sp.verb)(&v);
        if self.down() {
            // written at once and read back: nothing to hold
            self.holds.drop_hold(key);
            vec![Effect::Write(verb)]
        } else {
            self.holds.hold(key, v, Some(now));
            vec![Effect::Send(verb)]
        }
    }

    fn pack(&mut self, op: Op) -> Vec<Effect> {
        if self.busy {
            self.status = packs::BUSY_WORDS.into();
            return Vec::new();
        }
        self.busy = true;
        vec![Effect::Pack(op)]
    }

    /// What [write] or [live] had to say, in the status line.
    pub fn wrote(&mut self, says: Vec<String>) {
        self.status = says.join(" ");
    }

    /// The pack child could not be run.
    pub fn not_started(&mut self, op: &Op, why: &str) {
        self.busy = false;
        self.status = format!("Could not start the skin pack {}: {why}", op.name());
    }

    /// The pack child's answer: said in the status line, and a pack that
    /// came in sent to be worn.
    pub fn answered(
        &mut self,
        op: &Op,
        code: Option<i32>,
        stdout: &str,
        data: &Path,
        now: Instant,
    ) -> Vec<Effect> {
        self.busy = false;
        match packs::said(op, code, stdout, data) {
            Said::Wear { id, text } => {
                if self.down() {
                    self.status = format!(
                        "{} Start the overlay to wear it.",
                        text.replacen("Wearing", "Imported", 1)
                    );
                    return vec![Effect::Rescan];
                }
                self.status = text;
                self.picked = Some((id.clone(), now));
                vec![Effect::Rescan, Effect::Send(format!("skin {id}"))]
            }
            // an update is read again as a removal is: the overlay loads the
            // pack it wears anew, and switches to nothing
            Said::Gone { text } | Said::Updated { text } => {
                self.status = text;
                if let Op::Remove(gone) = op {
                    self.picked.take_if(|(id, _)| id == gone);
                }
                let mut fx = vec![Effect::Rescan];
                if self.seen.overlay == Overlay::On {
                    fx.push(Effect::Send("skin-refresh".into()));
                }
                fx
            }
            Said::Say { text, .. } => {
                self.status = text;
                vec![Effect::Rescan]
            }
            Said::Quiet => vec![Effect::Rescan],
        }
    }
}

/// What a key's row offers in its order, each an id, its words and its tip:
/// the menu's choices, but for opacity and the rows, whose sliders have finer
/// stops than the menu has.
fn offered(key: Key) -> Vec<(String, String, &'static str)> {
    match key {
        Key::Opacity => (30..=100)
            .step_by(5)
            .map(|n| (n.to_string(), format!("{n}%"), ""))
            .collect(),
        Key::MaxRows => (1..=30)
            .map(|n| (n.to_string(), n.to_string(), ""))
            .collect(),
        _ => spec(key)
            .choices
            .iter()
            .map(|&(id, text, tip)| (id.to_string(), text.to_string(), tip))
            .collect(),
    }
}

/// The faces that are not in `faces` yet, made: a pack's from its files, an
/// offer's from the exe. A pack that does not load has none.
pub(crate) fn look(data: &Path, packs: &[skin::Pack], faces: &mut Faces) {
    for p in packs.iter().filter(|p| p.broken.is_none()) {
        if !faces.contains_key(&p.id)
            && let Ok(s) = skin::load(data, &p.id)
            && let Some(a) = trayicon::face(&s)
        {
            faces.insert(p.id.clone(), Arc::new(a));
        }
    }
    offer_faces(faces);
}

pub(crate) fn offer_faces(faces: &mut Faces) {
    for o in &OFFERS {
        if !faces.contains_key(o.id)
            && let Some(a) = trayicon::face_of_png(o.face)
        {
            faces.insert(o.id.to_string(), Arc::new(a));
        }
    }
}

/// config.json, the worn pack, data/skins/ and the overlay, as they are now.
pub(crate) fn read(data: &Path) -> Seen {
    let plat = Plat {
        windows: true,
        mac: false,
    };
    let cfg = read_overlay_config(&data.join("config.json"), plat, Flavour::Desktop)
        .map_or(Value::Null, |c| config_value(&c));
    let packs = skin::scan(data);
    let state = chatq_core::config::read_config(&data.join("overlay-state.json"), Flavour::Desktop);
    Seen {
        overlay: overlay_state(data),
        cfg,
        skin: crate::app::worn_skin(&state, &packs),
        disguised: crate::app::disguised(&state),
        packs,
        demo: cfg!(windows),
        vs_unsent: !data.join("vscode-theme.json").exists(),
        live: hooklive::tools_on(&chatq_core::config::read_config(
            &data.join("config.json"),
            Flavour::Desktop,
        )),
    }
}

/// A CLI's tick written as `chatq -LiveIn` writes it, on this PC's own hooks
/// files and chatqd. What it says back, for the status line.
pub(crate) fn live(data: &Path, tool: Tool, on: bool) -> Vec<String> {
    // the hook's command line names the root, so a whole path
    let data = std::path::absolute(data).unwrap_or_else(|_| data.to_path_buf());
    let p = OverlayPaths::from_data(&data.to_string_lossy()).core;
    let homes = Homes {
        user: paths::user_home(),
        codex: paths::codex_home(),
        copilot: paths::copilot_home(),
    };
    let exe = || launch::hooks_exe(&p, env!("CARGO_PKG_VERSION"), chrono::Utc::now());
    live_in(&p, &homes, &exe, tool, on)
}

/// [live] over the folders and the chatqd given: `live.chatsIn`, then the
/// one CLI's hook put in or taken out.
fn live_in(
    p: &chatq_core::paths::Paths,
    homes: &Homes,
    exe: &dyn Fn() -> Option<String>,
    tool: Tool,
    on: bool,
) -> Vec<String> {
    let name = tool.name();
    // turning one off takes its hook out, which needs no chatqd
    let exe = if on { exe() } else { None };
    if on && exe.is_none() {
        return vec![format!(
            "{name} needs chatqd, which cannot be used here - nothing changed."
        )];
    }
    let fl = Flavour::Desktop;
    let saved = configfile::change(p, fl, |map| {
        let named = |m: &Map<String, Value>, n: &str| {
            let found = m.keys().find(|k| ieq(k, n));
            found.map_or_else(|| n.to_string(), Clone::clone)
        };
        let had = hooklive::tools_on(&Value::Object(map.clone()));
        let list: Vec<&str> = Tool::ALL
            .into_iter()
            .filter(|t| if *t == tool { on } else { had.contains(t) })
            .map(Tool::word)
            .collect();
        let block = map.entry(named(map, "live")).or_insert_with(|| json!({}));
        if !block.is_object() {
            *block = json!({});
        }
        let Some(block) = block.as_object_mut() else {
            return Ok(false);
        };
        let key = named(block, "chatsIn");
        // all is the setting left out, so a CLI chatq learns later is in it
        if list.len() == Tool::ALL.len() {
            block.remove(&key);
        } else {
            block.insert(key, json!(list));
        }
        Ok(true)
    });
    if let Err(e) = saved {
        return vec![format!("Not saved: {e}")];
    }
    if on && !homes.used(tool) {
        return vec![format!(
            "{name} has no chats here yet - its hook goes in at a start of the watcher once it has."
        )];
    }
    let file = homes.file(tool);
    let shown = file.display();
    let said = match hooklive::sync(tool, homes, exe.as_deref(), &p.root, on, fl) {
        Ok(true) if on && tool == Tool::Codex => {
            "Codex runs no new hook until you trust it: start codex, type /hooks and pick chatq's."
                .to_string()
        }
        Ok(true) if on => format!("{name}: a chat open now has the hook once it is opened again."),
        Ok(true) => format!("{name}: chatq's hook is taken out of {shown}."),
        Ok(false) => return Vec::new(),
        Err(why) if on => format!(
            "{name}: no hook, so its prompts wait as before - {shown} was left alone: {why}"
        ),
        Err(why) => {
            format!(
                "{name}: chatq's hook is still in {shown} - {why}; it does nothing while this is off"
            )
        }
    };
    vec![said]
}

/// With no overlay running: the verb carried out as its host does it, under
/// data/config.lock. What it says back: the host's balloons, or why nothing
/// was saved.
pub(crate) fn write(data: &Path, verb: &str) -> Vec<String> {
    let paths = chatq_overlay_collect::paths::OverlayPaths::from_data(&data.to_string_lossy()).core;
    let act = ActEnv::new(paths, Flavour::Desktop, Env::real(Flavour::Desktop).zone);
    let mut failed = Vec::new();
    let done = {
        let mut always = |line: String| crate::selflog::line(&line);
        let mut quiet = |line: String| {
            crate::selflog::line(&line);
            failed.push(line);
        };
        let mut out = Out {
            always: &mut always,
            quiet: &mut quiet,
        };
        if verb.starts_with("auto-") {
            actions::auto_verb(&act, verb, false, &mut out)
        } else if verb.starts_with("crash-") {
            actions::crash(&act, verb, &mut out)
        } else {
            actions::config(&act, verb, &mut out)
        }
    };
    match done {
        Ok(acted) if acted.done => acted
            .say
            .iter()
            .filter_map(|m| m.get("text")?.as_str().map(str::to_string))
            .collect(),
        Ok(_) => failed.iter().map(|e| format!("Not saved: {e}")).collect(),
        Err(e) => vec![format!("Not saved: {e}")],
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::Duration;

    use serde_json::json;

    use super::*;

    fn pack(id: &str, version: &str) -> skin::Pack {
        skin::Pack {
            id: id.into(),
            name: format!("{id} name"),
            version: version.into(),
            broken: None,
        }
    }

    fn seen(overlay: Overlay, cfg: Value) -> Seen {
        Seen {
            overlay,
            cfg,
            skin: "default".into(),
            disguised: false,
            packs: vec![pack("default", ""), pack("zed", "1.2.0")],
            demo: true,
            vs_unsent: false,
            live: Tool::ALL.to_vec(),
        }
    }

    fn prefs(overlay: Overlay, cfg: Value) -> Prefs {
        let mut p = Prefs::new(false);
        p.take(seen(overlay, cfg), Instant::now());
        p
    }

    fn row<'a>(rows: &'a [Row], id: &str) -> &'a Row {
        rows.iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("no row {id}"))
    }

    /// An icon of the rows, by its id.
    fn act<'a>(rows: &'a [Row], id: &str) -> &'a Act {
        rows.iter()
            .flat_map(|r| &r.acts)
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("no icon {id}"))
    }

    /// A choice row's words, and the one checked.
    fn choices<'a>(rows: &'a [Row], id: &str) -> (Vec<&'a str>, &'a str) {
        let r = row(rows, id);
        let on: Vec<_> = r.choices.iter().filter(|c| c.on).collect();
        assert_eq!(on.len(), 1, "{id}");
        (
            r.choices.iter().map(|c| c.text.as_str()).collect(),
            on[0].text.as_str(),
        )
    }

    fn cfg() -> Value {
        json!({"theme": "dark", "recent": 5, "autoContinue": "ask",
            "autoContinueCrash": false, "opacity": 0.9, "maxRows": 8,
            "animations": "on", "panelLines": "off", "hudSize": 150,
            "characterSize": 150})
    }

    /// A label that is already a word has no mark beside it: no row of General
    /// or Skin asks for one.
    #[test]
    fn no_labelled_row_has_a_mark() {
        for panel_only in [false, true] {
            let p = Prefs::new(panel_only);
            for page in [PageId::General, PageId::Skin] {
                for r in p.rows(page) {
                    if matches!(r.kind, Kind::Choice | Kind::Slider | Kind::Tick) {
                        assert_eq!((r.icon, r.sign), ("", None), "{}", r.text);
                    }
                }
            }
        }
    }

    #[test]
    fn general_shows_each_choice_with_the_configs_checked() {
        let p = prefs(Overlay::On, cfg());
        let rows = p.rows(PageId::General);
        let ids: Vec<(Kind, &str)> = rows.iter().map(|r| (r.kind, r.id.as_str())).collect();
        assert_eq!(
            ids,
            [
                (Kind::Choice, "theme"),
                (Kind::Choice, "recent"),
                (Kind::Choice, "cut"),
                (Kind::Choice, "crash"),
                (Kind::Slider, "opacity"),
                (Kind::Slider, "rows"),
                (Kind::Choice, "animations"),
                (Kind::Gap, ""),
                (Kind::Head, ""),
                (Kind::Tick, "live:antigravity"),
                (Kind::Tick, "live:codex"),
                (Kind::Tick, "live:copilotcli")
            ]
        );
        assert_eq!(
            choices(&rows, "theme"),
            (vec!["Dark", "Light", "System", "VS Code"], "Dark")
        );
        assert_eq!(choices(&rows, "recent"), (vec!["Off", "5", "10"], "5"));
        assert_eq!(
            choices(&rows, "cut"),
            (vec!["Continue", "Ask", "Leave"], "Ask")
        );
        assert_eq!(choices(&rows, "crash"), (vec!["Continue", "Ask"], "Ask"));
        let (percent, on) = choices(&rows, "opacity");
        let steps: Vec<String> = (6..=20).map(|n| format!("{}%", n * 5)).collect();
        assert_eq!(
            (percent, on),
            (steps.iter().map(String::as_str).collect(), "90%")
        );
        let (counts, on) = choices(&rows, "rows");
        let all: Vec<String> = (1..=30).map(|n| n.to_string()).collect();
        assert_eq!(
            (counts, on),
            (all.iter().map(String::as_str).collect(), "8")
        );
        // the label says what the setting is about, each choice what it does
        assert!(row(&rows, "cut").tip.contains("usage limit"));
        assert!(row(&rows, "crash").tip.contains("VS Code reloads"));
        let cut = &row(&rows, "cut").choices[0].tip;
        assert!(cut.starts_with("Continue each chat the limit cuts off"));
        let crash = &row(&rows, "crash").choices[1].tip;
        assert!(crash.starts_with("When VS Code reloads, closes"));
        // the overlay up: no note, and no line of hints under a row
        assert!(
            rows.iter()
                .all(|r| r.tone != Tone::Warn && r.tone != Tone::Dim)
        );
    }

    #[test]
    fn a_value_off_the_stops_is_one_more_in_its_place_and_it_is_checked() {
        let mut c = cfg();
        c["recent"] = json!(3);
        c["opacity"] = json!(0.94);
        let rows = prefs(Overlay::On, c).rows(PageId::General);
        // a dropdown's goes last
        assert_eq!(choices(&rows, "recent"), (vec!["Off", "5", "10", "3"], "3"));
        // a slider's goes between its neighbours
        let (words, on) = choices(&rows, "opacity");
        let at = words.iter().position(|w| *w == "94%").unwrap();
        assert_eq!(
            (&words[at - 1..=at + 1], on),
            (&["90%", "94%", "95%"][..], "94%")
        );
        assert_eq!(words.len(), 16);
    }

    #[test]
    fn a_panel_only_build_has_the_lines_in_place_of_animations() {
        let mut p = Prefs::new(true);
        p.take(seen(Overlay::On, cfg()), Instant::now());
        let rows = p.rows(PageId::General);
        assert!(rows.iter().all(|r| r.id != "animations"));
        let lines = row(&rows, "lines");
        assert_eq!(
            (lines.kind, lines.on, lines.text.as_str()),
            (Kind::Tick, false, "Show lines in Panel view")
        );
    }

    #[test]
    fn the_sizes_are_sliders_and_the_lines_a_tick() {
        let mut p = prefs(Overlay::On, cfg());
        let rows = p.rows(PageId::Skin);
        for id in ["charSize", "hudSize"] {
            assert_eq!(row(&rows, id).kind, Kind::Slider, "{id}");
            assert_eq!(
                choices(&rows, id),
                (vec!["50%", "100%", "150%", "200%"], "150%")
            );
        }
        let lines = row(&rows, "lines");
        assert_eq!((lines.kind, lines.on), (Kind::Tick, false));
        assert_eq!(act(&rows, "import").icon, "plus");
        // what the shell sends for the tick going on, then off
        let now = Instant::now();
        assert_eq!(
            p.press("lines:on", now),
            [Effect::Send("config panelLines on".into())]
        );
        assert!(row(&p.rows(PageId::Skin), "lines").on);
        assert_eq!(p.press("lines:on", now), []);
        assert_eq!(
            p.press("lines:off", now),
            [Effect::Send("config panelLines off".into())]
        );
        assert!(!row(&p.rows(PageId::Skin), "lines").on);
    }

    /// With the overlay up each pick is the menu's line.
    #[test]
    fn a_pick_sends_the_menus_verb() {
        let mut p = prefs(Overlay::On, cfg());
        let now = Instant::now();
        for (id, verb) in [
            ("theme:light", "config theme light"),
            ("recent:0", "config recent 0"),
            ("cut:on", "auto-on"),
            ("cut:off", "auto-off"),
            ("crash:on", "crash-on"),
            ("opacity:35", "config opacity 0.35"),
            ("opacity:100", "config opacity 1.00"),
            ("rows:1", "config maxRows 1"),
            ("rows:30", "config maxRows 30"),
            ("animations:windows", "config animations windows"),
            ("lines:on", "config panelLines on"),
            ("charSize:100", "config characterSize 100"),
            ("hudSize:200", "config hudSize 200"),
            ("pack:zed", "skin zed"),
        ] {
            assert_eq!(p.press(id, now), [Effect::Send(verb.into())], "{id}");
        }
        // what is shown already, and what is no choice, sends nothing
        for id in [
            "theme:light",
            "pack:zed",
            "theme:blue",
            "opacity:33",
            "rows:31",
            "nothing:1",
            "x",
        ] {
            assert_eq!(p.press(id, now), [], "{id}");
        }
        assert_eq!(
            p.press("refresh", now),
            [Effect::Rescan, Effect::Send("skin-refresh".into())]
        );
        assert_eq!(p.press("demo", now), [Effect::Send("demo".into())]);
        // and the rows show it at once
        assert_eq!(choices(&p.rows(PageId::General), "theme").1, "Light");
        // in Panel view the pack shown is still a pick: it lets the view go
        let mut s = seen(Overlay::On, cfg());
        s.disguised = true;
        p.take(s, now);
        assert_eq!(p.press("pack:zed", now), [Effect::Send("skin zed".into())]);
    }

    /// A data folder of its own with a config.json.
    fn data(name: &str, config: &str) -> PathBuf {
        let data = crate::maint::scratch("settings-prefs", name).join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("config.json"), config).unwrap();
        data
    }

    const FIXTURE: &str = r#"{"keep": 1, "overlay": {"width": 400, "theme": "dark"}}"#;

    /// With no overlay running the window writes config.json as the host
    /// does for the same lines: the same picks, one fixture, both ways.
    #[test]
    fn with_no_overlay_a_pick_writes_what_the_host_would() {
        let ours = data("window", FIXTURE);
        let hosts = data("host", FIXTURE);
        let ids = [
            "theme:light",
            "recent:10",
            "cut:on",
            "crash:off",
            "opacity:60",
            "rows:3",
            "animations:off",
            "lines:on",
            "charSize:50",
            "hudSize:100",
        ];
        let mut down = Prefs::new(false);
        let mut up = prefs(Overlay::On, json!({"autoContinueCrash": true}));
        down.take(read(&ours), Instant::now());
        assert_eq!(down.seen.overlay, Overlay::Off);
        let paths = chatq_overlay_collect::paths::OverlayPaths::from_data(&hosts.to_string_lossy());
        let env = ActEnv::new(
            paths.core,
            Flavour::Desktop,
            Env::real(Flavour::Desktop).zone,
        );
        let mut nothing = |_: String| {};
        let mut nothing2 = |_: String| {};
        let mut out = Out {
            always: &mut nothing,
            quiet: &mut nothing2,
        };
        for id in ids {
            let now = Instant::now();
            let fx = down.press(id, now);
            let [Effect::Write(verb)] = fx.as_slice() else {
                panic!("{id}: {fx:?}");
            };
            // turning Continue on is the one write with something to say: the
            // host's notice of it
            let says = write(&ours, verb);
            assert_eq!(says.len(), usize::from(id == "cut:on"), "{id}: {says:?}");
            down.take(read(&ours), now);
            let fx = up.press(id, now);
            let [Effect::Send(line)] = fx.as_slice() else {
                panic!("{id}: {fx:?}");
            };
            let done = match line.split('-').next() {
                Some("auto") => actions::auto_verb(&env, line, false, &mut out),
                Some("crash") => actions::crash(&env, line, &mut out),
                _ => actions::config(&env, line, &mut out),
            };
            assert!(done.unwrap().done, "{id}");
        }
        let text = |d: &Path| fs::read_to_string(d.join("config.json")).unwrap();
        assert_eq!(text(&ours), text(&hosts));
        // and the rows say what was written, with the note that heads them
        let rows = down.rows(PageId::General);
        assert_eq!(rows[0].tone, Tone::Warn);
        assert_eq!(rows[0].text, DOWN);
        assert_eq!(choices(&rows, "theme").1, "Light");
        assert_eq!(choices(&rows, "crash").1, "Ask");
        assert_eq!(choices(&rows, "animations").1, "Off");
    }

    /// The three ticks' rows: which are on.
    fn ticked(p: &Prefs) -> Vec<bool> {
        let rows = p.rows(PageId::General);
        Tool::ALL
            .into_iter()
            .map(|t| row(&rows, &format!("live:{}", t.word())).on)
            .collect()
    }

    /// Homes where all three CLIs have been used.
    fn homes(data: &Path) -> Homes {
        let user = data.parent().unwrap().join("home");
        for d in [
            ".gemini/antigravity-cli",
            ".codex/sessions",
            ".copilot/session-state",
        ] {
            fs::create_dir_all(user.join(d)).unwrap();
        }
        Homes {
            codex: user.join(".codex"),
            copilot: user.join(".copilot"),
            user,
        }
    }

    fn a_chatqd() -> Option<String> {
        Some(r"C:\chatq\chatqd.exe".to_string())
    }

    fn config(data: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(data.join("config.json")).unwrap()).unwrap()
    }

    fn core(data: &Path) -> chatq_core::paths::Paths {
        OverlayPaths::from_data(&data.to_string_lossy()).core
    }

    #[test]
    fn the_ticks_show_the_clis_the_config_names_all_until_it_is_set() {
        let d = data("live-read", "{}");
        let mut p = Prefs::new(false);
        p.take(read(&d), Instant::now());
        assert_eq!(ticked(&p), [true, true, true]);
        fs::write(d.join("config.json"), r#"{"live": {"chatsIn": ["codex"]}}"#).unwrap();
        p.take(read(&d), Instant::now());
        assert_eq!(ticked(&p), [false, true, false]);
        // a press is the other state, with an overlay or without one
        let now = Instant::now();
        assert_eq!(
            p.press("live:codex", now),
            [Effect::Live(Tool::Codex, false)]
        );
        assert_eq!(
            p.press("live:copilotcli", now),
            [Effect::Live(Tool::Copilot, true)]
        );
    }

    #[test]
    fn a_tick_writes_the_list_and_its_hook() {
        let d = data("live-write", FIXTURE);
        let (p, homes) = (core(&d), homes(&d));
        for tool in Tool::ALL {
            let file = homes.file(tool);
            let says = live_in(&p, &homes, &a_chatqd, tool, true);
            assert!(says[0].contains("hook"), "{says:?}");
            assert!(fs::read_to_string(&file).unwrap().contains("chatqd.exe"));
            // off: out of the list and the file, with no chatqd needed
            let says = live_in(&p, &homes, &|| None, tool, false);
            assert!(says[0].contains("taken out of"), "{says:?}");
            assert!(!file.exists() || !fs::read_to_string(&file).unwrap().contains("chatqd.exe"));
            let rest: Vec<&str> = (Tool::ALL.into_iter().filter(|t| *t != tool))
                .map(Tool::word)
                .collect();
            assert_eq!(config(&d)["live"], json!({"chatsIn": rest}));
            // all three on again is the setting left out, the rest as it was
            live_in(&p, &homes, &a_chatqd, tool, true);
            assert_eq!(config(&d)["live"], json!({}));
            assert_eq!(config(&d)["keep"], 1);
        }
    }

    #[test]
    fn a_tick_that_cannot_be_carried_out_says_why() {
        let d = data("live-fail", "{not json");
        let (p, homes) = (core(&d), homes(&d));
        let says = live_in(&p, &homes, &a_chatqd, Tool::Codex, false);
        assert!(says[0].starts_with("Not saved:"), "{says:?}");
        fs::write(d.join("config.json"), "{}").unwrap();
        let says = live_in(&p, &homes, &|| None, Tool::Codex, true);
        assert!(says[0].contains("needs chatqd"), "{says:?}");
        assert_eq!(config(&d), json!({}));
        // a hooks file that does not read is left alone
        fs::write(homes.file(Tool::Codex), "{not json").unwrap();
        let says = live_in(&p, &homes, &a_chatqd, Tool::Codex, true);
        assert!(says[0].contains("was left alone"), "{says:?}");
        assert_eq!(
            fs::read_to_string(homes.file(Tool::Codex)).unwrap(),
            "{not json"
        );
    }

    #[test]
    fn a_config_that_cannot_be_written_says_so() {
        let d = data("broken", "{not json");
        let says = write(&d, "config theme light");
        assert_eq!(says.len(), 1, "{says:?}");
        assert!(says[0].starts_with("Not saved: "), "{says:?}");
        let mut p = Prefs::new(false);
        p.wrote(says);
        assert!(p.status.starts_with("Not saved: "));
    }

    #[test]
    fn with_no_overlay_the_packs_and_demo_wait_for_one() {
        let mut p = prefs(Overlay::Off, cfg());
        let rows = p.rows(PageId::Skin);
        assert_eq!(rows[0].text, DOWN);
        for id in ["pack:default", "pack:zed", "demo"] {
            assert!(!row(&rows, id).enabled, "{id}");
        }
        assert!(!act(&rows, "refresh").enabled);
        assert_eq!(act(&rows, "refresh").tip, NO_PACK);
        assert_eq!(row(&rows, "demo").detail, NO_PACK);
        for id in [
            "folder",
            "import",
            "remove:zed",
            "export:default",
            "export:zed",
            "get:ferris",
        ] {
            assert!(act(&rows, id).enabled, "{id}");
        }
        let now = Instant::now();
        for id in ["pack:zed", "refresh", "demo"] {
            assert_eq!(p.press(id, now), [], "{id}");
        }
    }

    #[test]
    fn another_versions_overlay_greys_refresh_and_demo() {
        let mut p = prefs(Overlay::Other, cfg());
        let rows = p.rows(PageId::Skin);
        assert!(!row(&rows, "demo").enabled && !act(&rows, "refresh").enabled);
        assert_eq!(row(&rows, "demo").detail, OTHER);
        assert_eq!(act(&rows, "refresh").tip, OTHER);
        assert!(row(&rows, "pack:zed").enabled);
        let now = Instant::now();
        assert_eq!(p.press("refresh", now), []);
        assert_eq!(p.press("demo", now), []);
        assert_eq!(
            p.press("theme:light", now),
            [Effect::Send("config theme light".into())]
        );
    }

    #[test]
    fn demo_is_windows_only() {
        let mut s = seen(Overlay::On, cfg());
        s.demo = false;
        let mut p = Prefs::new(false);
        p.take(s, Instant::now());
        let rows = p.rows(PageId::Skin);
        assert!(!row(&rows, "demo").enabled);
        assert_eq!(row(&rows, "demo").detail, NO_DEMO);
        assert_eq!(p.press("demo", Instant::now()), []);
    }

    #[test]
    fn the_skin_page_lists_the_packs_and_a_broken_one_with_its_reason() {
        let mut s = seen(Overlay::On, cfg());
        let mut bad = pack("bad", "0.1");
        let error = skin::SkinError {
            file: "skin.json".into(),
            rule: "not there".into(),
        };
        let why = error.to_string();
        bad.broken = Some(error);
        s.packs.push(bad);
        s.skin = "zed".into();
        let mut p = Prefs::new(false);
        p.take(s, Instant::now());
        let rows = p.rows(PageId::Skin);
        let radios: Vec<_> = rows
            .iter()
            .filter(|r| r.kind == Kind::Radio)
            .map(|r| (r.id.as_str(), r.on, r.enabled, r.detail.as_str()))
            .collect();
        assert_eq!(
            radios,
            [
                ("pack:default", false, true, ""),
                ("pack:zed", true, true, "1.2.0"),
                ("pack:bad", false, false, why.as_str()),
                ("pack:ferris", false, false, "2.8 MB"),
            ]
        );
        // Export is the last of each pack's icons, so they line up; one that
        // does not load is removed but not exported; Default stays
        let acts: Vec<Vec<&str>> = rows
            .iter()
            .filter(|r| r.kind == Kind::Radio)
            .map(|r| r.acts.iter().map(|a| a.id.as_str()).collect())
            .collect();
        assert_eq!(
            acts,
            [
                &["export:default"][..],
                &["remove:zed", "export:zed"],
                &["remove:bad", "export:bad"],
                &["get:ferris"],
            ]
        );
        assert!(!act(&rows, "export:bad").enabled && act(&rows, "remove:bad").enabled);
        // each row keeps a face's place, with a picture or not
        assert!(
            rows.iter()
                .filter(|r| r.kind == Kind::Radio)
                .all(|r| r.face.is_some())
        );
        for id in [
            "pack:bad",
            "export:bad",
            "pack:ferris",
            "remove:default",
            "remove:gone",
            "get:zed",
            "get:gone",
        ] {
            assert_eq!(p.press(id, Instant::now()), [], "{id}");
        }
        assert!(!p.busy);
    }

    /// Ferris is offered until a pack with that id is there; one there
    /// already is offered again only as an update.
    #[test]
    fn a_download_is_offered_until_it_is_there() {
        let mut p = prefs(Overlay::On, cfg());
        let now = Instant::now();
        let get = Op::Get("ferris".into());
        assert_eq!(p.press("get:ferris", now), [Effect::Pack(get.clone())]);
        assert_eq!(p.status, "Downloading Ferris...");
        assert!(!act(&p.rows(PageId::Skin), "get:ferris").enabled);
        assert_eq!(p.press("get:ferris", now), []);
        assert_eq!(p.status, packs::BUSY_WORDS);
        let out = json!({"outcome": "refused", "error": "GitHub answered 404.", "shown": false});
        let fx = p.answered(&get, Some(1), &out.to_string(), Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan]);
        assert_eq!(p.status, "Not downloaded: GitHub answered 404.");
        assert!(act(&p.rows(PageId::Skin), "get:ferris").enabled);

        let out = json!({"outcome": "imported", "id": "ferris", "name": "Ferris", "version": "1"});
        let fx = p.answered(&get, Some(0), &out.to_string(), Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan, Effect::Send("skin ferris".into())]);
        let mut s = seen(Overlay::On, cfg());
        s.packs.push(pack("ferris", "1"));
        p.take(s, now);
        let rows = p.rows(PageId::Skin);
        assert!(row(&rows, "pack:ferris").on);
        assert!(
            rows.iter()
                .flat_map(|r| &r.acts)
                .all(|a| a.id != "get:ferris")
        );
        assert_eq!(p.press("get:ferris", now), []);
        assert_eq!(rows.iter().filter(|r| r.id == "pack:ferris").count(), 1);
    }

    /// An offered pack that is older than its offer, or does not load, has
    /// the update's icon; the same or a newer one, or one with no version to
    /// compare, has none.
    #[test]
    fn an_older_pack_is_offered_the_update() {
        let with = |there: skin::Pack| {
            let mut s = seen(Overlay::On, cfg());
            s.packs.push(there);
            let mut p = Prefs::new(false);
            p.take(s, Instant::now());
            p
        };
        let mut broken = pack("ferris", "");
        broken.broken = Some(skin::SkinError {
            file: "skin.json".into(),
            rule: "not there".into(),
        });
        for old in [pack("ferris", "1.0.0"), broken] {
            let mut p = with(old);
            let rows = p.rows(PageId::Skin);
            let update = act(&rows, "get:ferris");
            assert_eq!((update.icon, update.enabled), ("get", true));
            assert_eq!(
                update.tip,
                "Update Ferris to 1.1.0, 2.8 MB from GitHub. The old one is kept in data\\skins\\.replaced."
            );
            let ferris: Vec<&Row> = rows.iter().filter(|r| r.id == "pack:ferris").collect();
            assert_eq!(ferris.len(), 1);
            let ids: Vec<&str> = ferris[0].acts.iter().map(|a| a.id.as_str()).collect();
            assert_eq!(ids, ["get:ferris", "remove:ferris", "export:ferris"]);
            assert_eq!(
                p.press("get:ferris", Instant::now()),
                [Effect::Pack(Op::Get("ferris".into()))]
            );
            assert_eq!(p.status, "Downloading Ferris...");
            assert!(!act(&p.rows(PageId::Skin), "get:ferris").enabled);
        }
        for version in ["1.1.0", "1.2.0", ""] {
            let mut p = with(pack("ferris", version));
            let rows = p.rows(PageId::Skin);
            assert!(
                rows.iter()
                    .flat_map(|r| &r.acts)
                    .all(|a| a.id != "get:ferris"),
                "{version}"
            );
            assert_eq!(p.press("get:ferris", Instant::now()), [], "{version}");
        }
    }

    /// An update is said, and the overlay reads the packs again, which loads
    /// the worn one anew: no pack is picked, whichever is worn.
    #[test]
    fn an_update_is_said_and_switches_to_nothing() {
        let get = Op::Get("ferris".into());
        let out = json!({"outcome": "imported", "id": "ferris", "name": "Ferris",
            "version": "1.1.0", "replaced": ".replaced/ferris-1"})
        .to_string();
        let with = |worn: &str, version: &str| {
            let mut s = seen(Overlay::On, cfg());
            s.skin = worn.into();
            s.packs.push(pack("ferris", version));
            s
        };
        let now = Instant::now();
        for worn in ["ferris", "zed"] {
            let mut p = Prefs::new(false);
            p.take(with(worn, "1.0.0"), now);
            p.press("get:ferris", now);
            let fx = p.answered(&get, Some(0), &out, Path::new("data"), now);
            assert_eq!(
                fx,
                [Effect::Rescan, Effect::Send("skin-refresh".into())],
                "{worn}"
            );
            assert_eq!(p.status, "Updated Ferris to 1.1.0.");
            assert_eq!(p.worn(), worn);
            p.take(with(worn, "1.1.0"), now);
            let rows = p.rows(PageId::Skin);
            let ferris = row(&rows, "pack:ferris");
            assert_eq!(
                (ferris.detail.as_str(), ferris.on),
                ("1.1.0", worn == "ferris")
            );
            assert!(ferris.acts.iter().all(|a| a.id != "get:ferris"));
        }
        // no overlay: nothing to tell
        let mut p = prefs(Overlay::Off, cfg());
        let fx = p.answered(&get, Some(0), &out, Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan]);
        assert_eq!(p.status, "Updated Ferris to 1.1.0.");
    }

    /// The folder icon and the bin: a removed pack is said, the overlay reads
    /// the packs again, and a pick of it is not waited for.
    #[test]
    fn a_pack_is_removed_and_its_pick_let_go() {
        let mut p = prefs(Overlay::On, cfg());
        let now = Instant::now();
        assert_eq!(p.press("folder", now), [Effect::Folder]);
        p.press("pack:zed", now);
        let op = Op::Remove("zed".into());
        assert_eq!(p.press("remove:zed", now), [Effect::Pack(op.clone())]);
        let out = json!({"outcome": "removed", "name": "Zed", "kept": ".replaced/zed-1"});
        let out = out.to_string();
        let fx = p.answered(&op, Some(0), &out, Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan, Effect::Send("skin-refresh".into())]);
        assert_eq!(
            p.status,
            "Removed Zed. It is kept in data\\skins\\.replaced\\zed-1."
        );
        assert_eq!(p.worn(), "default");
        // no overlay, nothing to tell; a No leaves the pick alone
        let mut p = prefs(Overlay::Off, cfg());
        let fx = p.answered(&op, Some(0), &out, Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan]);
        let mut p = prefs(Overlay::On, cfg());
        p.press("pack:zed", now);
        let no = json!({"outcome": "cancelled"}).to_string();
        let fx = p.answered(&op, Some(4), &no, Path::new("data"), now);
        assert_eq!((fx, p.worn()), (vec![Effect::Rescan], "zed"));
    }

    #[test]
    fn export_saves_its_rows_pack_one_child_at_a_time() {
        let mut p = prefs(Overlay::On, cfg());
        let now = Instant::now();
        assert_eq!(
            p.press("export:zed", now),
            [Effect::Pack(Op::Export("zed".into()))]
        );
        let rows = p.rows(PageId::Skin);
        for id in [
            "import",
            "remove:zed",
            "export:default",
            "export:zed",
            "get:ferris",
        ] {
            assert!(!act(&rows, id).enabled, "{id}");
        }
        assert_eq!(p.press("import", now), []);
        assert_eq!(p.status, packs::BUSY_WORDS);
        // a cancel: nothing said, and the next one may go
        let cancelled = json!({"outcome": "cancelled"}).to_string();
        let fx = p.answered(
            &Op::Export("zed".into()),
            Some(4),
            &cancelled,
            Path::new("data"),
            now,
        );
        assert_eq!(fx, [Effect::Rescan]);
        assert_eq!(p.press("import", now), [Effect::Pack(Op::Import)]);
    }

    #[test]
    fn an_imported_pack_is_sent_to_be_worn_and_with_no_overlay_only_said() {
        let out =
            json!({"outcome": "imported", "id": "zed", "name": "Zed", "version": "2"}).to_string();
        let now = Instant::now();
        let mut p = prefs(Overlay::On, cfg());
        let fx = p.answered(&Op::Import, Some(0), &out, Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan, Effect::Send("skin zed".into())]);
        assert_eq!(p.status, "Wearing Zed 2.");
        assert!(row(&p.rows(PageId::Skin), "pack:zed").on);
        let mut p = prefs(Overlay::Off, cfg());
        let fx = p.answered(&Op::Import, Some(0), &out, Path::new("data"), now);
        assert_eq!(fx, [Effect::Rescan]);
        assert_eq!(p.status, "Imported Zed 2. Start the overlay to wear it.");
    }

    /// A pick shows at once; the config having it lets it go quietly; ten
    /// seconds without brings the old value back and says so.
    #[test]
    fn a_pick_is_held_until_the_config_has_it_or_ten_seconds_pass() {
        let t0 = Instant::now();
        let mut p = prefs(Overlay::On, cfg());
        p.press("theme:light", t0);
        p.press("pack:zed", t0);
        assert!(!p.tick(t0 + HOLD_FOR));
        assert_eq!(choices(&p.rows(PageId::General), "theme").1, "Light");
        assert!(row(&p.rows(PageId::Skin), "pack:zed").on);

        let mut agreed = seen(Overlay::On, cfg());
        agreed.cfg["theme"] = json!("light");
        agreed.skin = "zed".into();
        p.take(agreed, t0 + Duration::from_secs(1));
        assert_eq!(p.status, "");
        assert!(!p.tick(t0 + HOLD_FOR * 2));
        assert_eq!(p.status, "");

        p.press("rows:12", t0);
        p.press("pack:default", t0);
        assert!(p.tick(t0 + HOLD_FOR + Duration::from_millis(1)));
        assert_eq!(p.status, NOT_TAKEN);
        assert_eq!(choices(&p.rows(PageId::General), "rows").1, "8");
        assert!(row(&p.rows(PageId::Skin), "pack:zed").on);
    }

    /// Every line the pages can send gets through the host's reading of
    /// overlay-cmd: the settings to the host, the skin verbs to its panel.
    #[test]
    fn every_line_the_pages_send_gets_through_the_host() {
        use chatq_overlay_collect::host::verbs;
        let now = chrono::Utc::now();
        let batch = |verb: &str| {
            let line = format!("{} {verb}\n", now.format("%Y-%m-%dT%H:%M:%S%.6fZ"));
            let read = verbs::read(&line, now.timestamp_millis(), Flavour::Desktop);
            assert_eq!(read, [verb]);
            verbs::group(read)
        };
        for (_, key) in ROWS {
            let sp = spec(key);
            for c in offered(key) {
                let verb = (sp.verb)(&sp.val(&c.0));
                let b = batch(&verb);
                if key == Key::Auto {
                    assert_eq!(b.auto.as_deref(), Some(c.0.as_str()), "{verb}");
                } else {
                    assert_eq!(b.host, [verb.as_str()], "{verb}");
                }
            }
        }
        for verb in ["skin zed", "skin-refresh", "demo"] {
            assert_eq!(batch(verb).panel, [verb]);
        }
    }

    #[test]
    fn read_takes_the_config_the_state_and_no_overlay() {
        let d = data("read", r#"{"overlay": {"theme": "light", "maxRows": 12}}"#);
        fs::write(
            d.join("overlay-state.json"),
            r#"{"skin": "gone", "disguise": false}"#,
        )
        .unwrap();
        let s = read(&d);
        assert_eq!(s.overlay, Overlay::Off);
        assert_eq!(s.cfg["theme"], "light");
        assert_eq!(s.cfg["maxRows"], 12);
        // a pick whose pack is not there shows as the default; a panel-only
        // build is always disguised, and a disguised pick is kept
        let panel_only = crate::app::PANEL_ONLY;
        assert_eq!(s.skin, if panel_only { "gone" } else { "default" });
        assert_eq!(s.disguised, panel_only);
        assert_eq!(s.packs.len(), 1);
        assert_eq!(s.demo, cfg!(windows));
        assert!(s.vs_unsent);
        fs::write(d.join("vscode-theme.json"), "{}").unwrap();
        assert!(!read(&d).vs_unsent);
    }

    /// Under Theme while VS Code's is the one in force and it has sent
    /// nothing, a pick not yet in the config included.
    #[test]
    fn a_note_says_when_vs_code_has_sent_no_colours() {
        let with = |theme: &str, unsent: bool| {
            let mut c = cfg();
            c["theme"] = json!(theme);
            let mut s = seen(Overlay::On, c);
            s.vs_unsent = unsent;
            let mut p = Prefs::new(false);
            p.take(s, Instant::now());
            p
        };
        let noted = |p: &Prefs| {
            let rows = p.rows(PageId::General);
            let at = rows.iter().position(|r| r.text == VS_UNSENT);
            assert!(at.is_none_or(|i| rows[i - 1].id == "theme"));
            at.is_some()
        };
        assert!(noted(&with("vscode", true)));
        assert!(!noted(&with("vscode", false)));
        let mut p = with("dark", true);
        assert!(!noted(&p));
        p.press("theme:vscode", Instant::now());
        assert!(noted(&p));
    }
}
