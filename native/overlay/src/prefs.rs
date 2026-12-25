// The settings the panel holds, in one table (docs/settings-window-spec.md
// 4.4). A setting changed here goes to the host as a verb in overlay-cmd and
// is not in config.json at once; until the snapshot's config has it (or
// HOLD_FOR has gone) it shows as sent. Each key has one row of SPECS: how
// its value reads out of the config with the defaults and clamps the panel
// has always used, when the config agrees with a value held, and the verb
// that sends it. App's getters (App::theme_name, App::opacity, ...) read
// through Holds::get and App::taken lets go through Holds::release, in
// place of one copy of each for every setting.
//
// Each row has the choices a window shows too, id, words and tip: the
// Settings window's chips (settings/prefs.rs) are made of them.
//
// drive_pick is the panel's drive's way to the settings the menu no longer
// holds (app/pointer.rs, `menu <rest>`).
//
// Pure: no Slint, no files.

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::app::HUD_SIZES;
use crate::model::{self, eq, get, n, s};

/// A setting sent to the host shows as sent until config.json has it, or
/// this long.
pub(crate) const HOLD_FOR: Duration = Duration::from_secs(10);

/// A setting's name in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Theme,
    Recent,
    Auto,
    Crash,
    Opacity,
    MaxRows,
    Animations,
    PanelLines,
    HudSize,
    CharSize,
}

/// A setting's value: the kind each key reads and sends is in SPECS.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Int(i64),
    Num(f64),
    Text(String),
    Flag(bool),
}

impl Val {
    pub(crate) fn int(&self) -> i64 {
        match self {
            Val::Int(v) => *v,
            _ => 0,
        }
    }

    pub(crate) fn num(&self) -> f64 {
        match self {
            Val::Num(v) => *v,
            _ => 0.0,
        }
    }

    pub(crate) fn text(&self) -> &str {
        match self {
            Val::Text(v) => v,
            _ => "",
        }
    }

    pub(crate) fn flag(&self) -> bool {
        matches!(self, Val::Flag(true))
    }
}

/// One setting: its name in config.json, what the config says of it, whether
/// the config has a value that was sent, the host verb that sends one, and
/// its choices in the order they are shown.
pub(crate) struct Spec {
    pub key: Key,
    pub read: fn(&Value) -> Val,
    pub agrees: fn(&Value, &Val) -> bool,
    pub verb: fn(&Val) -> String,
    pub choices: &'static [Choice],
}

/// A choice: its id (Spec::val reads it), its words and its tooltip, ""
/// for none.
pub(crate) type Choice = (&'static str, &'static str, &'static str);

const THEMES: &[Choice] = &[
    ("dark", "Dark", ""),
    ("light", "Light", ""),
    ("system", "System", ""),
    (
        "vscode",
        "VS Code",
        "Follow VS Code's color theme. The window last used decides.",
    ),
];
const RECENT: &[Choice] = &[("0", "Off", ""), ("5", "5", ""), ("10", "10", "")];
const CUT: &[Choice] = &[
    (
        "on",
        "Continue",
        "Continue each chat the limit cuts off, by itself.",
    ),
    (
        "ask",
        "Ask",
        "Once the limit is over, say how many chats it cut off, and continue them on a click.",
    ),
    (
        "off",
        "Leave",
        "Only mark them. Continue in the console, or chatq '<title>' -Continue, queues one.",
    ),
];
const CRASHED: &[Choice] = &[
    (
        "on",
        "Continue",
        "When VS Code reloads, closes, crashes or runs out of memory, continue each chat it cut off, by itself.",
    ),
    (
        "off",
        "Ask",
        "When VS Code reloads, closes, crashes or runs out of memory, ask before continuing the chats it cut off.",
    ),
];
const OPACITIES: &[Choice] = &[
    ("100", "100%", ""),
    ("90", "90%", ""),
    ("80", "80%", ""),
    ("70", "70%", ""),
    ("60", "60%", ""),
    ("50", "50%", ""),
];
const ROWS: &[Choice] = &[
    ("3", "3", ""),
    ("5", "5", ""),
    ("8", "8", ""),
    ("12", "12", ""),
    ("20", "20", ""),
];
const ANIMATIONS: &[Choice] = &[
    ("on", "On", ""),
    ("off", "Off", ""),
    (
        "windows",
        "As Windows",
        "Follow Windows' own Animation effects setting",
    ),
];
const ON_OFF: &[Choice] = &[("on", "On", ""), ("off", "Off", "")];
/// HUD_SIZES as choices (a test holds them together).
const SIZES: &[Choice] = &[
    ("50", "50%", ""),
    ("100", "100%", ""),
    ("150", "150%", ""),
    ("200", "200%", ""),
];

impl Spec {
    /// The value a choice's id means.
    pub(crate) fn val(&self, id: &str) -> Val {
        match self.key {
            Key::Theme | Key::Auto | Key::Animations => Val::Text(id.into()),
            Key::Crash | Key::PanelLines => Val::Flag(id == "on"),
            Key::Opacity => Val::Num(id.parse().unwrap_or(94.0) / 100.0),
            Key::Recent | Key::MaxRows | Key::HudSize | Key::CharSize => {
                Val::Int(id.parse().unwrap_or(0))
            }
        }
    }

    /// The id of the choice that means `v`; one of no choice is a value the
    /// config has off the steps.
    pub(crate) fn id_of(&self, v: &Val) -> String {
        match (self.key, v) {
            // anything but on and ask is Leave, as the menu has it
            (Key::Auto, Val::Text(t)) => match t.to_ascii_lowercase().as_str() {
                "on" => "on".into(),
                "ask" => "ask".into(),
                _ => "off".into(),
            },
            (_, Val::Text(t)) => t.to_ascii_lowercase(),
            (_, Val::Flag(f)) => if *f { "on" } else { "off" }.into(),
            (_, Val::Int(n)) => n.to_string(),
            (_, Val::Num(n)) => ((n * 100.0).round() as i64).to_string(),
        }
    }
}

fn read_opacity(c: &Value) -> Val {
    let v = model::f(c, "opacity");
    Val::Num(if v > 0.0 { v.clamp(0.3, 1.0) } else { 0.94 })
}

fn read_rows(c: &Value) -> Val {
    let v = n(c, "maxRows");
    Val::Int(if v > 0 { v } else { 8 })
}

/// `recent` is 5 where the config has none (or null); 0 is a number, off.
fn read_recent(c: &Value) -> Val {
    Val::Int(
        get(c, "recent")
            .filter(|v| !v.is_null())
            .map_or(5, |_| n(c, "recent")),
    )
}

fn read_theme(c: &Value) -> Val {
    let t = s(c, "theme");
    Val::Text(if t.is_empty() { "vscode".into() } else { t })
}

fn read_auto(c: &Value) -> Val {
    let a = s(c, "autoContinue");
    Val::Text(if a.is_empty() { "ask".into() } else { a })
}

fn read_animations(c: &Value) -> Val {
    let a = s(c, "animations");
    Val::Text(if ["off", "windows"].contains(&a.as_str()) {
        a
    } else {
        "on".into()
    })
}

/// A size is one of HUD_SIZES, 150 where the config has none or another.
fn read_size(c: &Value, name: &str) -> Val {
    let v = n(c, name);
    Val::Int(if HUD_SIZES.contains(&v) { v } else { 150 })
}

/// The cut-off pick's verb: `on` is Continue.
fn auto_verb(v: &Val) -> String {
    match v.text() {
        "on" => "auto-on",
        "ask" => "auto-ask",
        _ => "auto-off",
    }
    .into()
}

pub(crate) static SPECS: [Spec; 10] = [
    Spec {
        key: Key::Theme,
        read: read_theme,
        agrees: |c, v| eq(&s(c, "theme"), v.text()),
        verb: |v| format!("config theme {}", v.text()),
        choices: THEMES,
    },
    Spec {
        key: Key::Recent,
        read: read_recent,
        agrees: |c, v| n(c, "recent") == v.int(),
        verb: |v| format!("config recent {}", v.int()),
        choices: RECENT,
    },
    Spec {
        key: Key::Auto,
        read: read_auto,
        agrees: |c, v| eq(&s(c, "autoContinue"), v.text()),
        verb: auto_verb,
        choices: CUT,
    },
    // not held by the panel: a bool the window's pair of chips sets
    Spec {
        key: Key::Crash,
        read: |c| Val::Flag(model::t(c, "autoContinueCrash")),
        agrees: |c, v| model::t(c, "autoContinueCrash") == v.flag(),
        verb: |v| if v.flag() { "crash-on" } else { "crash-off" }.into(),
        choices: CRASHED,
    },
    Spec {
        key: Key::Opacity,
        read: read_opacity,
        agrees: |c, v| (model::f(c, "opacity") - v.num()).abs() < 0.005,
        verb: |v| format!("config opacity {:.2}", v.num()),
        choices: OPACITIES,
    },
    Spec {
        key: Key::MaxRows,
        read: read_rows,
        agrees: |c, v| n(c, "maxRows") == v.int(),
        verb: |v| format!("config maxRows {}", v.int()),
        choices: ROWS,
    },
    Spec {
        key: Key::Animations,
        read: read_animations,
        agrees: |c, v| eq(&s(c, "animations"), v.text()),
        verb: |v| format!("config animations {}", v.text()),
        choices: ANIMATIONS,
    },
    Spec {
        key: Key::PanelLines,
        read: |c| Val::Flag(s(c, "panelLines") == "on"),
        agrees: |c, v| (s(c, "panelLines") == "on") == v.flag(),
        verb: |v| format!("config panelLines {}", if v.flag() { "on" } else { "off" }),
        choices: ON_OFF,
    },
    Spec {
        key: Key::HudSize,
        read: |c| read_size(c, "hudSize"),
        agrees: |c, v| n(c, "hudSize") == v.int(),
        verb: |v| format!("config hudSize {}", v.int()),
        choices: SIZES,
    },
    Spec {
        key: Key::CharSize,
        read: |c| read_size(c, "characterSize"),
        agrees: |c, v| n(c, "characterSize") == v.int(),
        verb: |v| format!("config characterSize {}", v.int()),
        choices: SIZES,
    },
];

pub(crate) fn spec(key: Key) -> &'static Spec {
    &SPECS[key as usize]
}

/// What a drive line `menu <rest>` picks when no menu item answers it: the
/// settings the menu held before the Settings window took them
/// (docs/settings-window-spec.md 4.6), each to the App handler its item
/// called.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Pick<'a> {
    /// `theme:`, `recent:`, `cut:`, `hud:`, `char:` (App::choice)
    Choice(&'a str),
    /// `opacity:`, `rows:` (App::preset)
    Preset(&'a str),
    /// `anim:<word>`, the word alone (App::animations_pick)
    Anim(&'a str),
    /// `crash-on`, `crash-off`, `phone` (App::act)
    Act(&'a str),
    /// `lines`: config panelLines turned over
    Lines,
    /// `demo` (App::demo)
    Demo,
    /// `skin-refresh` (App::skin_verb)
    Refresh,
}

/// The pick `rest` names, and the name its item had, which the log says
/// (`ui: menu <name>`); None for anything else.
pub(crate) fn drive_pick(rest: &str) -> Option<(&'static str, Pick<'_>)> {
    Some(match rest {
        "crash-on" | "crash-off" => ("crash-pick", Pick::Act(rest)),
        "phone" => ("phone", Pick::Act(rest)),
        "lines" => ("lines", Pick::Lines),
        "demo" => ("demo", Pick::Demo),
        "skin-refresh" => ("skin-refresh", Pick::Refresh),
        _ => {
            let (group, v) = rest.split_once(':')?;
            match group {
                "theme" => ("theme-pick", Pick::Choice(rest)),
                "recent" => ("recent-pick", Pick::Choice(rest)),
                "cut" => ("cut-pick", Pick::Choice(rest)),
                "hud" => ("hud-pick", Pick::Choice(rest)),
                "char" => ("char-pick", Pick::Choice(rest)),
                "opacity" => ("opacity-pick", Pick::Preset(rest)),
                "rows" => ("rows-pick", Pick::Preset(rest)),
                "anim" => ("anim-pick", Pick::Anim(v)),
                _ => return None,
            }
        }
    })
}

/// A value moved here and not yet in config.json: since when it was sent,
/// None while a step is still to rest. The panel's are in [Holds], by key; the
/// console holds its opacity slider's alone.
pub(crate) struct Held<T> {
    pub v: T,
    pub sent: Option<Instant>,
}

impl<T> Held<T> {
    /// Let go: it was sent, and the config `agrees` or HOLD_FOR has passed.
    pub(crate) fn gone(&self, agrees: bool, now: Instant) -> bool {
        self.sent
            .is_some_and(|t| agrees || now.duration_since(t) > HOLD_FOR)
    }
}

/// What is held, by key.
#[derive(Default)]
pub(crate) struct Holds([Option<Held<Val>>; SPECS.len()]);

impl Holds {
    /// The value now: the held one, or what the config says.
    pub(crate) fn get(&self, key: Key, cfg: &Value) -> Val {
        self.0[key as usize]
            .as_ref()
            .map_or_else(|| (spec(key).read)(cfg), |h| h.v.clone())
    }

    /// `v` held, sent at `sent` (None: still to rest, see Holds::resting).
    pub(crate) fn hold(&mut self, key: Key, v: Val, sent: Option<Instant>) {
        self.0[key as usize] = Some(Held { v, sent });
    }

    /// What is held for `key` and not yet sent: a step that has not rested.
    pub(crate) fn resting(&self, key: Key) -> Option<&Val> {
        self.0[key as usize]
            .as_ref()
            .filter(|h| h.sent.is_none())
            .map(|h| &h.v)
    }

    /// `key` let go: the config's value shows again.
    pub(crate) fn drop_hold(&mut self, key: Key) {
        self.0[key as usize] = None;
    }

    /// Whether release would let a value go that the config still does not
    /// have: one sent HOLD_FOR ago and not taken.
    pub(crate) fn expired(&self, cfg: &Value, now: Instant) -> bool {
        SPECS.iter().any(|sp| {
            self.0[sp.key as usize].as_ref().is_some_and(|h| {
                h.sent
                    .is_some_and(|t| !(sp.agrees)(cfg, &h.v) && now.duration_since(t) > HOLD_FOR)
            })
        })
    }

    /// A new snapshot's config read: each value sent that the config now has,
    /// or that has been held HOLD_FOR, let go.
    pub(crate) fn release(&mut self, cfg: &Value, now: Instant) {
        for sp in &SPECS {
            let slot = &mut self.0[sp.key as usize];
            if slot
                .as_ref()
                .is_some_and(|h| h.gone((sp.agrees)(cfg, &h.v), now))
            {
                *slot = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The configs the old getters were met with: none, empty, the usual,
    /// and every value off the rule (zero, negative, wrong type, another
    /// case).
    fn configs() -> Vec<Value> {
        vec![
            Value::Null,
            json!({}),
            json!({"opacity": 0.8, "maxRows": 12, "recent": 3, "theme": "light",
                "autoContinue": "on", "autoContinueCrash": true,
                "animations": "off", "panelLines": "on",
                "hudSize": 100, "characterSize": 200}),
            json!({"opacity": 0, "maxRows": 0, "recent": 0, "theme": "",
                "autoContinue": "", "autoContinueCrash": false,
                "animations": "", "panelLines": "off", "hudSize": 0}),
            json!({"opacity": 0.1, "maxRows": -4, "recent": null, "theme": "SYSTEM",
                "autoContinue": "Off", "animations": "windows", "panelLines": "ON",
                "hudSize": 77, "characterSize": "50"}),
            json!({"opacity": 7, "maxRows": "9", "recent": "2", "theme": "Dark",
                "animations": "sometimes", "hudSize": "100", "characterSize": 151.0}),
            json!({"Opacity": "0.55", "MaxRows": 8.5, "Recent": 5.5, "THEME": "light",
                "autoContinueCrash": "false", "autoContinue": "ask"}),
        ]
    }

    /// The panel's getters as they were before the table, one copy of each,
    /// kept to prove the table reads the same.
    mod old {
        use super::*;

        pub fn opacity(c: &Value) -> f64 {
            let v = model::f(c, "opacity");
            if v > 0.0 { v.clamp(0.3, 1.0) } else { 0.94 }
        }

        pub fn max_rows(c: &Value) -> i64 {
            let v = n(c, "maxRows");
            if v > 0 { v } else { 8 }
        }

        pub fn recent(c: &Value) -> i64 {
            get(c, "recent")
                .filter(|v| !v.is_null())
                .map_or(5, |_| n(c, "recent"))
        }

        pub fn theme(c: &Value) -> String {
            let t = s(c, "theme");
            if t.is_empty() { "vscode".into() } else { t }
        }

        pub fn auto(c: &Value) -> String {
            let a = s(c, "autoContinue");
            if a.is_empty() { "ask".into() } else { a }
        }

        pub fn animations(c: &Value) -> String {
            let a = s(c, "animations");
            if ["off", "windows"].contains(&a.as_str()) {
                a
            } else {
                "on".into()
            }
        }

        pub fn size(c: &Value, key: &str) -> i64 {
            let v = n(c, key);
            if HUD_SIZES.contains(&v) { v } else { 150 }
        }
    }

    #[test]
    fn the_table_reads_as_the_getters_did() {
        let none = Holds::default();
        for c in configs() {
            let at = |k| none.get(k, &c);
            assert_eq!(at(Key::Opacity).num(), old::opacity(&c), "{c}");
            assert_eq!(at(Key::MaxRows).int(), old::max_rows(&c), "{c}");
            assert_eq!(at(Key::Recent).int(), old::recent(&c), "{c}");
            assert_eq!(at(Key::Theme).text(), old::theme(&c), "{c}");
            assert_eq!(at(Key::Auto).text(), old::auto(&c), "{c}");
            assert_eq!(at(Key::Animations).text(), old::animations(&c), "{c}");
            assert_eq!(at(Key::HudSize).int(), old::size(&c, "hudSize"), "{c}");
            assert_eq!(
                at(Key::CharSize).int(),
                old::size(&c, "characterSize"),
                "{c}"
            );
            assert_eq!(
                at(Key::Crash).flag(),
                model::t(&c, "autoContinueCrash"),
                "{c}"
            );
            assert_eq!(
                at(Key::PanelLines).flag(),
                s(&c, "panelLines") == "on",
                "{c}"
            );
        }
    }

    /// Each choice's id and value are two ways to say one thing; the sizes
    /// are HUD_SIZES.
    #[test]
    fn a_choice_id_and_its_value_go_both_ways() {
        for sp in &SPECS {
            for (id, ..) in sp.choices {
                assert_eq!(sp.id_of(&sp.val(id)), *id, "{:?} {id}", sp.key);
            }
        }
        let sizes: Vec<String> = HUD_SIZES.iter().map(i64::to_string).collect();
        let ids: Vec<&str> = SIZES.iter().map(|c| c.0).collect();
        assert_eq!(ids, sizes);
        assert_eq!(spec(Key::Auto).id_of(&Val::Text("Never".into())), "off");
        assert_eq!(spec(Key::Opacity).id_of(&Val::Num(0.94)), "94");
    }

    #[test]
    fn the_rows_sit_at_their_keys() {
        for (i, sp) in SPECS.iter().enumerate() {
            assert_eq!(sp.key as usize, i);
        }
    }

    /// What each pick sends is what the menu sent.
    #[test]
    fn the_verbs_are_the_menus() {
        let v = |k, v| (spec(k).verb)(&v);
        assert_eq!(
            v(Key::Theme, Val::Text("light".into())),
            "config theme light"
        );
        assert_eq!(v(Key::Recent, Val::Int(0)), "config recent 0");
        assert_eq!(v(Key::Auto, Val::Text("on".into())), "auto-on");
        assert_eq!(v(Key::Auto, Val::Text("ask".into())), "auto-ask");
        assert_eq!(v(Key::Auto, Val::Text("off".into())), "auto-off");
        assert_eq!(v(Key::Crash, Val::Flag(true)), "crash-on");
        assert_eq!(v(Key::Crash, Val::Flag(false)), "crash-off");
        assert_eq!(v(Key::Opacity, Val::Num(0.9)), "config opacity 0.90");
        assert_eq!(v(Key::MaxRows, Val::Int(12)), "config maxRows 12");
        assert_eq!(
            v(Key::Animations, Val::Text("windows".into())),
            "config animations windows"
        );
        assert_eq!(v(Key::PanelLines, Val::Flag(true)), "config panelLines on");
        assert_eq!(
            v(Key::PanelLines, Val::Flag(false)),
            "config panelLines off"
        );
        assert_eq!(v(Key::HudSize, Val::Int(100)), "config hudSize 100");
        assert_eq!(v(Key::CharSize, Val::Int(200)), "config characterSize 200");
    }

    /// A held value shows over the config; one sent lets go when the config
    /// has it or HOLD_FOR has gone; one not yet sent stays.
    #[test]
    fn a_held_value_shows_until_the_config_has_it_or_ten_seconds_pass() {
        let t0 = Instant::now();
        let cfg = json!({"theme": "dark", "maxRows": 8});
        let mut h = Holds::default();
        h.hold(Key::Theme, Val::Text("light".into()), Some(t0));
        h.hold(Key::MaxRows, Val::Int(12), None);
        assert!(!h.expired(&cfg, t0 + HOLD_FOR));
        assert!(h.expired(&cfg, t0 + HOLD_FOR * 2));
        assert!(!h.expired(&json!({"theme": "light"}), t0 + HOLD_FOR * 2));
        assert_eq!(h.get(Key::Theme, &cfg).text(), "light");
        assert_eq!(h.get(Key::MaxRows, &cfg).int(), 12);
        assert_eq!(h.resting(Key::MaxRows), Some(&Val::Int(12)));
        assert_eq!(h.resting(Key::Theme), None);

        // the config disagrees and the time is not up: kept
        h.release(&cfg, t0 + HOLD_FOR);
        assert_eq!(h.get(Key::Theme, &cfg).text(), "light");
        // a step still to rest is never let go
        h.release(&cfg, t0 + HOLD_FOR * 9);
        assert_eq!(h.get(Key::MaxRows, &cfg).int(), 12);
        assert_eq!(h.get(Key::Theme, &cfg).text(), "dark");

        // the config agrees (a case apart): let go at once
        h.hold(Key::Theme, Val::Text("Light".into()), Some(t0));
        h.release(&json!({"theme": "light"}), t0);
        assert_eq!(h.get(Key::Theme, &json!({"theme": "dark"})).text(), "dark");

        // opacity agrees within 0.005
        h.hold(Key::Opacity, Val::Num(0.9), Some(t0));
        h.release(&json!({"opacity": 0.903}), t0);
        assert_eq!(h.get(Key::Opacity, &Value::Null).num(), 0.94);
        h.hold(Key::Opacity, Val::Num(0.9), Some(t0));
        h.release(&json!({"opacity": 0.91}), t0);
        assert_eq!(h.get(Key::Opacity, &Value::Null).num(), 0.9);

        h.drop_hold(Key::Opacity);
        assert_eq!(h.get(Key::Opacity, &Value::Null).num(), 0.94);
    }

    /// The console's opacity and each row of Holds let go by one rule.
    #[test]
    fn a_hold_is_gone_once_sent_and_agreed_or_ten_seconds_old() {
        let t = Instant::now();
        let mut h = Held {
            v: 0.6,
            sent: Some(t),
        };
        assert!(h.gone(true, t));
        assert!(!h.gone(false, t + HOLD_FOR));
        assert!(h.gone(false, t + HOLD_FOR + Duration::from_millis(1)));
        h.sent = None;
        assert!(!h.gone(true, t + HOLD_FOR * 2));
    }

    /// Animations and Theme held, the config empty: it does not agree (an
    /// empty config reads `on` and `dark` but is not the value said), so the
    /// hold lasts the ten seconds, as it always has.
    #[test]
    fn a_default_is_not_the_config_saying_it() {
        let t0 = Instant::now();
        let mut h = Holds::default();
        h.hold(Key::Animations, Val::Text("on".into()), Some(t0));
        h.release(&json!({}), t0 + Duration::from_secs(1));
        assert!(h.0[Key::Animations as usize].is_some());
        h.release(&json!({}), t0 + HOLD_FOR + Duration::from_millis(1));
        assert!(h.0[Key::Animations as usize].is_none());
    }

    /// Each drive line of the settings window spec's 4.6 names its handler,
    /// under the name its menu item had; what the menu never held, none.
    #[test]
    fn a_drive_line_names_the_pick_its_menu_item_made() {
        let choice = |name, rest| (rest, name, Pick::Choice(rest));
        let preset = |name, rest| (rest, name, Pick::Preset(rest));
        for (rest, name, pick) in [
            choice("theme-pick", "theme:light"),
            choice("recent-pick", "recent:off"),
            choice("cut-pick", "cut:continue"),
            choice("hud-pick", "hud:100"),
            choice("char-pick", "char:200"),
            preset("opacity-pick", "opacity:50"),
            preset("rows-pick", "rows:12"),
            ("anim:off", "anim-pick", Pick::Anim("off")),
            ("crash-on", "crash-pick", Pick::Act("crash-on")),
            ("crash-off", "crash-pick", Pick::Act("crash-off")),
            ("phone", "phone", Pick::Act("phone")),
            ("lines", "lines", Pick::Lines),
            ("demo", "demo", Pick::Demo),
            ("skin-refresh", "skin-refresh", Pick::Refresh),
        ] {
            assert_eq!(drive_pick(rest), Some((name, pick)), "{rest}");
        }
        for rest in [
            "",
            "theme",
            "size:100",
            "lock",
            "skin mini",
            "skin-import",
            "settings",
            "console",
        ] {
            assert_eq!(drive_pick(rest), None, "{rest}");
        }
    }
}
