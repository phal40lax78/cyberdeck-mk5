//! overlay-cmd's verbs as the PowerShell host reads them: each line's
//! grammar and the words a verb may take
//! ([Receive-ChatOverlayCommands](src/overlay-data.ps1),
//! [Test-ChatOverlayVerbArg](src/overlay-data.ps1)); one pass's verbs
//! sorted the way [Invoke-ChatOverlayCycle](src/overlay-data.ps1) and
//! [Invoke-ChatOverlayAutoVerbs](src/auto-continue.ps1) take them ([Batch]);
//! and the snapshot's `commands`, those handed on to the panel
//! ([CommandList]). Pinned by native/vectors/overlay-verbs.json.
//!
//! The case rules are PowerShell's: the line's `-match` takes a verb in any
//! case, and every test of a verb's name after it (`-in`, `-contains`,
//! `-match`) is case-blind too, so `Stop` stops; the words' whitelist is
//! `-cmatch`, so `Delete s:a` is dropped. .NET's case-blind `[a-z]` takes
//! two letters past ASCII, in both editions: `İ` (U+0130), which is equal
//! to no verb after, and the Kelvin sign (U+212A), which every case-blind
//! test takes as `k` ([same]).

use chatq_core::time::{Flavour, parse_text};
use regex::Regex;
use serde_json::{Value, json};
use std::sync::LazyLock;

/// A command older than this is left over from no host running to hear it
/// ([Receive-ChatOverlayCommands](src/overlay-data.ps1)); the snapshot keeps
/// one for the panel as long ([Invoke-ChatOverlayCycle](src/overlay-data.ps1)).
pub const MAX_AGE_MS: i64 = 5 * 60 * 1000;

/// The line: `<stamp> <verb>[ <words>]`. `\s` is Unicode's white space in
/// both regex engines; `[a-z-]` under PowerShell's case-blind `-match`.
static LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\S+)\s+([A-Za-z\x{130}\x{212A}-]+)(?:\s+(\S.*?))?\s*$")
        .expect("the line pattern")
});

/// A verb as PowerShell's case-blind tests see it: ASCII lowered, the
/// Kelvin sign a `k`.
pub fn fold(v: &str) -> String {
    v.replace('\u{212A}', "k").to_ascii_lowercase()
}

/// `$v -eq $w`, `-in`, `-contains`: `v` is `w` in any case.
pub fn same(v: &str, w: &str) -> bool {
    fold(v) == w
}

/// The verbs of overlay-cmd's text, in order, each with its words one space
/// apart: lines split as ReadAllLines splits them, a byte-order mark first
/// dropped; a line whose stamp does not read, is older than 5 minutes at
/// `now_ms`, or whose words its verb does not take, dropped whole.
pub fn read(text: &str, now_ms: i64, fl: Flavour) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.split(['\r', '\n'])
        .filter_map(|l| verb_of(l, now_ms, fl))
        .collect()
}

/// One line's verb and words, or None where PowerShell drops it.
pub fn verb_of(line: &str, now_ms: i64, fl: Flavour) -> Option<String> {
    let m = LINE.captures(line)?;
    let at = parse_text(&m[1], fl)?;
    // `$at.ToUniversalTime() -lt $cut`: a stamp in the future is kept
    if at < chrono::DateTime::from_timestamp_millis(now_ms - MAX_AGE_MS)? {
        return None;
    }
    let verb = &m[2];
    match m.get(3) {
        None => Some(verb.to_string()),
        Some(w) => {
            let words = w.as_str().split_whitespace().collect::<Vec<_>>().join(" ");
            verb_arg(verb, &words).then(|| format!("{verb} {words}"))
        }
    }
}

/// A row's key: `[0-9A-Za-z_.:-]{1,400}`.
fn key(s: &str) -> bool {
    (1..=400).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
}

/// `n` to `m` ASCII digits.
fn digits(s: &str, most: usize) -> bool {
    (1..=most).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

/// [Test-ChatOverlayVerbArg](src/overlay-data.ps1): whether `verb` takes
/// these words, one space apart - case-sensitive, verb and words. No verb
/// but these takes any, so `stop now`, `lock x` and `disguise on` are not
/// verbs. `skin <id>` takes a pack's id, as `delete` takes a key: the
/// overlay's CLI writes it after an import for the panel to wear
/// (packcli.rs, `tell_overlay`). The row menu's (`archive`, `read`,
/// `unread`, `snooze`, `unsnooze`), the Slint console's `continue` and the
/// panel's `queue-show` are the Rust host's alone: PowerShell's twin has
/// none, so the Mac host drops them.
pub fn verb_arg(verb: &str, arg: &str) -> bool {
    let (k, rest) = arg.split_once(' ').unwrap_or((arg, ""));
    match verb {
        "ask-go" | "ask-leave" => {
            (1..=8000).contains(&arg.len())
                && arg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_,-".contains(&b))
        }
        "opened" => {
            key(k)
                && match rest {
                    "behind" | "late" | "nostart" => true,
                    _ => {
                        let (code, look) = rest.split_once(' ').unwrap_or((rest, ""));
                        digits(code.strip_prefix('-').unwrap_or(code), 5)
                            && (rest.len() == code.len()
                                || matches!(look, "front" | "behind" | "none" | "looking"))
                    }
                }
        }
        // the Slint console's Continue: the rows' snapshot keys (`c:<id>`) or
        // the ask's keys, `,`-joined, as `ask-go`'s are but for the `:` a
        // row's key has
        "continue" => {
            (1..=8000).contains(&arg.len())
                && arg
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_,-:".contains(&b))
        }
        // `queue-show`: the chat whose first waiting job the column picks, or
        // `job:<id>`, the job itself
        "delete" | "skin" | "archive" | "read" | "unread" | "unsnooze" | "queue-show" => key(arg),
        // a key, and the pages of earlier talk the card is scrolled back to
        "card" => match arg.split_once(' ') {
            None => key(arg),
            Some((k, more)) => key(k) && digits(more, 3),
        },
        "snooze" => key(k) && matches!(rest, "1h" | "4h" | "tomorrow"),
        "reload-answer" => key(k) && matches!(rest, "reload" | "later"),
        "auto-chip" => key(k) && matches!(rest, "dont" | "continue"),
        "config" => match k {
            "opacity" => {
                (1..=6).contains(&rest.len())
                    && rest.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            }
            "maxRows" | "recent" => digits(rest, 2),
            "theme" => matches!(rest, "dark" | "light" | "system" | "vscode"),
            "hudSize" | "characterSize" => matches!(rest, "50" | "100" | "150" | "200"),
            "animations" => matches!(rest, "on" | "off" | "windows"),
            "panelLines" => matches!(rest, "on" | "off"),
            _ => false,
        },
        _ => false,
    }
}

/// The reset ask's answer a verb gives: `ask-go` continues, `ask-leave`
/// leaves; the keys its words name, `,`-split and empty ones dropped, or
/// None for a bare verb - the chats the snapshot last saved named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub go: bool,
    pub keys: Option<Vec<String>>,
    /// the verb as written
    pub verb: String,
}

/// One pass's verbs, sorted as the PowerShell host takes them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    /// any `stop`: the host ends ([Invoke-ChatOverlayCollectLoop](src/overlay-data.ps1)
    /// looks for it before `restart`)
    pub stop: bool,
    pub restart: bool,
    /// the last of `auto-on`, `auto-ask` and `auto-off`, past its `auto-`,
    /// as written ([Invoke-ChatOverlayAutoVerbs](src/auto-continue.ps1)):
    /// the switch to set. Every one of them is taken out.
    pub auto: Option<String>,
    /// config.json to be read again: a `reload` - and a switch once set,
    /// which adds one, but that is its setter's to say
    pub reload: bool,
    /// usage asked for again
    pub refresh: bool,
    /// the first `ask-go` or `ask-leave`, whatever the config; every one is
    /// taken out. Its taker acts on it only where `autoContinue` is ask or
    /// on (Invoke-ChatOverlayCycle's `$act`)
    pub ask: Option<Ask>,
    /// for the panel, in order: the snapshot's commands
    pub panel: Vec<String>,
    /// the rest, in order: the headless host's own (`close`, `phone`,
    /// `crash-on|off`, `console*`, `queue-*`, `hotkey`) and its panel's clicks
    /// (`opened`, `delete`, `card`, `reload-answer`, `auto-chip`, `config`,
    /// and the row menu's `archive`, `read`, `unread`, `snooze`, `unsnooze`,
    /// and the Slint console's `continue`, each with its words)
    pub host: Vec<String>,
}

impl Batch {
    /// The switch set ([Invoke-ChatOverlayAutoVerbs](src/auto-continue.ps1),
    /// once Set-ChatqAutoContinue has not thrown): config.json read again.
    /// Its setter's to call: the Rust host's, at the next pass's batch once
    /// the switch's step says it was set ([super::act]).
    pub fn switch_set(&mut self) {
        self.reload = true;
    }
}

/// The headless host's own verbs, never its panel's
/// ([Invoke-ChatOverlayCycle](src/overlay-data.ps1)).
const HOST_OWN: [&str; 12] = [
    "close",
    "phone",
    "crash-on",
    "crash-off",
    "console",
    "console-key",
    "console-back",
    "console-ui",
    "queue-show",
    "queue-quiet",
    "queue-hide",
    "hotkey",
];
/// The panel's clicks, with their words (`^(opened|...) `): the row menu's
/// and the console's `continue` too, which only the Rust host takes (a bare
/// `read` is the panel's).
const CLICKS: [&str; 13] = [
    "opened ",
    "delete ",
    "card ",
    "reload-answer ",
    "auto-chip ",
    "config ",
    "archive ",
    "read ",
    "unread ",
    "snooze ",
    "unsnooze ",
    "continue ",
    "queue-show ",
];

/// `^ask-(go|leave)( |$)`, case-blind: whether `v` answers the reset ask,
/// and whether it continues.
fn ask_of(v: &str) -> Option<bool> {
    let l = fold(v);
    let is = |w: &str| l == w || l.starts_with(&format!("{w} "));
    if is("ask-go") {
        Some(true)
    } else if is("ask-leave") {
        Some(false)
    } else {
        None
    }
}

/// A pass's verbs sorted into a [Batch], as
/// [Invoke-ChatOverlayCycle](src/overlay-data.ps1) takes them from
/// [read]'s list.
pub fn group(verbs: Vec<String>) -> Batch {
    let mut b = Batch::default();
    let is_auto = |v: &str| {
        ["auto-on", "auto-ask", "auto-off"]
            .iter()
            .any(|a| same(v, a))
    };
    b.auto = verbs
        .iter()
        .rev()
        .find(|v| is_auto(v))
        .map(|v| v[5..].to_string());
    let left: Vec<String> = verbs.into_iter().filter(|v| !is_auto(v)).collect();
    let any = |w: &str| left.iter().any(|v| same(v, w));
    b.stop = any("stop");
    b.restart = any("restart");
    b.reload = any("reload");
    b.refresh = any("refresh");
    b.ask = left.iter().find_map(|v| {
        let go = ask_of(v)?;
        let keys = v.split_once(' ').map(|(_, k)| {
            k.split(',')
                .filter(|k| !k.is_empty())
                .map(str::to_string)
                .collect()
        });
        Some(Ask {
            go,
            keys,
            verb: v.split(' ').next().unwrap_or_default().to_string(),
        })
    });
    for v in left {
        let skip = ["stop", "restart", "reload", "refresh"]
            .iter()
            .any(|w| same(&v, w));
        if skip || ask_of(&v).is_some() {
            continue;
        }
        let l = fold(&v);
        if HOST_OWN.contains(&l.as_str()) || CLICKS.iter().any(|c| l.starts_with(c)) {
            b.host.push(v);
        } else {
            b.panel.push(v);
        }
    }
    b
}

/// One command for the panel, as the snapshot carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: i64,
    pub verb: String,
    /// epoch ms
    pub at: i64,
}

/// The snapshot's `commands`: each verb for the panel by an id of its own,
/// counted from 1 for the host's life, and the time it came, kept 5
/// minutes or until the panel says it is done
/// (Update-ChatOverlayCommands (removed in 0.12.0)).
#[derive(Clone, Debug, Default)]
pub struct CommandList {
    last: i64,
    list: Vec<Command>,
}

impl CommandList {
    /// A command for the panel at `at` (epoch ms), the next id.
    pub fn add(&mut self, verb: &str, at: i64) {
        self.last += 1;
        self.list.push(Command {
            id: self.last,
            verb: verb.to_string(),
            at,
        });
    }

    /// Those older than 5 minutes at `now_ms` dropped.
    pub fn prune(&mut self, now_ms: i64) {
        let cut = now_ms - MAX_AGE_MS;
        self.list.retain(|c| c.at >= cut);
    }

    /// The ids overlay-ui.json's `done` names dropped: a list of them or
    /// one, each as `[int64]` casts it ([done_id]).
    pub fn done(&mut self, ui: Option<&Value>) {
        let done: Vec<i64> = match chatq_core::json::get(ui, "done") {
            Some(Value::Array(a)) => a.iter().filter_map(done_id).collect(),
            Some(v) => done_id(v).into_iter().collect(),
            None => Vec::new(),
        };
        self.list.retain(|c| !done.contains(&c.id));
    }

    /// Before the pass, as [Invoke-ChatOverlayCycle](src/overlay-data.ps1):
    /// the batch's verbs for the panel added at `now_ms`, then the old
    /// dropped.
    pub fn hand_on(&mut self, b: &Batch, now_ms: i64) {
        for v in &b.panel {
            self.add(v, now_ms);
        }
        self.prune(now_ms);
    }

    /// After the pass, as the headless host's -OnCycle
    /// ([Start-ChatOverlayHeadlessHost](src/overlay-host.ps1)): what the
    /// panel has done dropped, then each `hotkey` handed on to it at
    /// `now_ms`, there being no console to go to
    /// (Send-ChatOverlayPanelVerb). Whether the
    /// next pass is to start at once (PassNow). The host takes the same in
    /// order with the close by hand, which turns a hotkey into a `show`
    /// ([super::host]'s loop); this is it with no close on its way.
    pub fn after_pass(&mut self, b: &Batch, ui: Option<&Value>, now_ms: i64) -> bool {
        self.done(ui);
        let mut now = false;
        for _ in b.host.iter().filter(|v| same(v, "hotkey")) {
            self.add("hotkey", now_ms);
            now = true;
        }
        now
    }

    /// `[{id, verb, at}]`, as the snapshot carries them.
    pub fn value(&self) -> Value {
        Value::Array(
            self.list
                .iter()
                .map(|c| json!({ "id": c.id, "verb": c.verb, "at": c.at }))
                .collect(),
        )
    }
}

/// One of `done` as Update-ChatOverlayCommands's
/// `[int64]$d` casts it, both editions: a number rounded half to even, a
/// bool 1 or 0, and a text trimmed that reads as a whole number, `0x` and
/// hex, or a decimal one (rounded as a number is). None for null. Where the
/// cast throws - a list or an object, a number past `i64`, any other text -
/// the throw ends the PowerShell host (its `try` round the loop); here the
/// one id is passed over. So is a text the cast takes and this does not
/// (`1,000`, 7's `12kb` or `0b11`) and one it reads as 0 (`""`): no command
/// has an id of 0.
fn done_id(v: &Value) -> Option<i64> {
    let whole = |f: f64| {
        let r = f.round_ties_even();
        (r.is_finite() && r >= i64::MIN as f64 && r < i64::MAX as f64).then_some(r as i64)
    };
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().and_then(whole)),
        Value::Bool(b) => Some(i64::from(*b)),
        Value::String(s) => {
            let s = s.trim();
            let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"));
            match hex {
                Some(h) => i64::from_str_radix(h, 16).ok(),
                None => s
                    .parse::<i64>()
                    .ok()
                    .or_else(|| s.parse::<f64>().ok().and_then(whole)),
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> i64 {
        chrono::DateTime::parse_from_rfc3339("2026-10-28T01:10:00Z")
            .unwrap()
            .timestamp_millis()
    }

    fn v(line: &str) -> Option<String> {
        verb_of(line, now(), Flavour::Desktop)
    }

    #[test]
    fn a_command_is_its_verb_and_words_from_the_last_5_minutes() {
        // Get-ChatqStamp's 7 digits, and the panel's 6
        assert_eq!(v("2026-10-28T01:09:59.1234567Z stop"), Some("stop".into()));
        assert_eq!(
            v("2026-10-28T01:09:59.123456Z  delete   s:abc "),
            Some("delete s:abc".into())
        );
        assert_eq!(v("2026-10-28T01:04:59Z stop"), None);
        assert_eq!(v("2026-10-28T01:05:00Z restart"), Some("restart".into()));
        assert_eq!(v("2027-01-01T00:00:00Z lock"), Some("lock".into()));
        assert_eq!(v("not-a-date stop"), None);
        assert_eq!(v("2026-10-28T01:09:59Z"), None);
        assert_eq!(v(""), None);
        // a zone-less stamp is UTC, as ToLocalTime takes Kind Unspecified
        assert_eq!(v("2026-10-28T01:09:00 stop"), Some("stop".into()));
    }

    #[test]
    fn a_verb_in_any_case_its_words_in_one() {
        assert_eq!(v("2026-10-28T01:09:59Z Stop"), Some("Stop".into()));
        assert_eq!(v("2026-10-28T01:09:59Z Delete s:a"), None);
        assert_eq!(
            v("2026-10-28T01:09:59Z delete S:abc"),
            Some("delete S:abc".into())
        );
        assert_eq!(v("2026-10-28T01:09:59Z stop now"), None);
        assert_eq!(v("2026-10-28T01:09:59Z disguise on"), None);
        assert_eq!(v("2026-10-28T01:09:59Z disguise"), Some("disguise".into()));
        assert_eq!(v("2026-10-28T01:09:59Z stop!"), None);
        assert_eq!(
            v("2026-10-28T01:09:59Z\u{3000}delete\u{a0}s:a\t"),
            Some("delete s:a".into())
        );
    }

    #[test]
    fn the_words_each_verb_takes() {
        assert!(verb_arg("ask-go", "k1,k2"));
        assert!(!verb_arg("ask-go", "k1 k2"));
        assert!(verb_arg("ask-leave", &"a".repeat(8000)));
        assert!(!verb_arg("ask-leave", &"a".repeat(8001)));
        assert!(verb_arg("opened", "s:a -12345 front"));
        assert!(!verb_arg("opened", "s:a 123456"));
        assert!(!verb_arg("opened", "s:a 0 Front"));
        assert!(verb_arg("opened", "s:a nostart"));
        // an overlay new chat's synthetic key, hud::new_key
        assert!(verb_arg("opened", "new:abc123def456 0 none"));
        assert!(verb_arg("opened", "new:abc123def456 nostart"));
        assert!(!verb_arg("opened", "s:a"));
        assert!(!verb_arg("opened", "s:a -"));
        assert!(!verb_arg("opened", "s:a 0 "));
        assert!(verb_arg("delete", &format!("s:{}", "x".repeat(398))));
        assert!(!verb_arg("card", &format!("s:{}", "x".repeat(399))));
        assert!(verb_arg("card", "s:a"));
        assert!(verb_arg("card", "s:a 3"));
        assert!(verb_arg("card", "s:a 999"));
        assert!(!verb_arg("card", "s:a 1234"));
        assert!(!verb_arg("card", "s:a x"));
        assert!(!verb_arg("card", "s:a "));
        assert!(!verb_arg("card", "s:a 1 2"));
        assert!(!verb_arg("delete", "s:a 3"));
        assert!(!verb_arg("delete", "s:a\"b"));
        assert!(verb_arg("skin", "my-pack"));
        assert!(verb_arg("skin", "My.Pack"));
        assert!(!verb_arg("skin", "a b"));
        assert!(!verb_arg("skin", ""));
        assert!(verb_arg("reload-answer", "12:a later"));
        assert!(!verb_arg("reload-answer", "12:a"));
        assert!(verb_arg("auto-chip", "s:a dont"));
        assert!(verb_arg("config", "opacity 1.2.3"));
        assert!(!verb_arg("config", "opacity 0.85555"));
        assert!(!verb_arg("config", "maxRows 123"));
        assert!(!verb_arg("config", "theme blue"));
        assert!(verb_arg("config", "theme vscode"));
        assert!(verb_arg("config", "panelLines on"));
        assert!(!verb_arg("config", "panelLines On"));
        assert!(!verb_arg("config", "panelLines yes"));
        assert!(!verb_arg("Config", "theme dark"));
        assert!(!verb_arg("lock", "x"));
        // the row menu's: a key, and for snooze a key and a length
        for verb in ["archive", "read", "unread", "unsnooze"] {
            assert!(verb_arg(verb, &format!("s:{}", "x".repeat(398))), "{verb}");
            assert!(!verb_arg(verb, &format!("s:{}", "x".repeat(399))), "{verb}");
            assert!(!verb_arg(verb, "s:a b"), "{verb}");
        }
        assert!(!verb_arg("Read", "s:a"));
        assert!(!verb_arg("Archive", "s:a"));
        for w in ["1h", "4h", "tomorrow"] {
            assert!(verb_arg("snooze", &format!("s:a {w}")), "{w}");
        }
        for w in ["", "2h", "60", "1H", "Tomorrow", "tomorrow 1h"] {
            assert!(!verb_arg("snooze", &format!("s:a {w}")), "{w}");
        }
        assert!(!verb_arg("snooze", "s:a"));
        assert!(!verb_arg("snooze", "1h"));
        assert!(!verb_arg("snooze", "s:a\"b 1h"));
        // the console's Continue: row keys and ask keys, `,`-joined
        assert!(verb_arg("continue", "c:a1,c:b2"));
        assert!(verb_arg("continue", "a1_u1,a2_12345"));
        assert!(verb_arg("continue", &"a".repeat(8000)));
        assert!(!verb_arg("continue", &"a".repeat(8001)));
        assert!(!verb_arg("continue", ""));
        assert!(!verb_arg("continue", "c:a1 c:b2"));
        assert!(!verb_arg("continue", "c:a\"b"));
        assert!(!verb_arg("Continue", "c:a1"));
    }

    #[test]
    fn the_consoles_continue_is_the_hosts_with_its_words() {
        let b = group(
            ["continue c:a1,c:b2", "continue"]
                .map(String::from)
                .to_vec(),
        );
        assert_eq!(b.host, ["continue c:a1,c:b2"]);
        assert_eq!(b.panel, ["continue"]);
        assert_eq!(
            v("2026-10-28T01:09:59Z continue c:a1,c:b2"),
            Some("continue c:a1,c:b2".into())
        );
        assert_eq!(v("2026-10-28T01:09:59Z continue c:a1 c:b2"), None);
    }

    /// The panel's asks about the queue column are the host's, never handed
    /// back to it; `queue-show` alone takes a chat's id.
    #[test]
    fn the_queue_columns_verbs_are_the_hosts() {
        let all = [
            "queue-show",
            "queue-show 01a2-b3",
            "queue-quiet",
            "Queue-Hide",
        ];
        let b = group(all.map(String::from).to_vec());
        assert_eq!(b.host, all);
        assert!(b.panel.is_empty());
        assert_eq!(
            v("2026-10-28T01:09:59Z queue-show 01a2-b3"),
            Some("queue-show 01a2-b3".into())
        );
        assert_eq!(v("2026-10-28T01:09:59Z queue-show a b"), None);
        assert_eq!(v("2026-10-28T01:09:59Z queue-quiet 01a2"), None);
        assert_eq!(v("2026-10-28T01:09:59Z queue-hide 01a2"), None);
        // and `queue on` is the host's to make, not a line's to say
        assert_eq!(v("2026-10-28T01:09:59Z queue on"), None);
    }

    #[test]
    fn the_row_menus_verbs_are_the_hosts() {
        let b = group(
            [
                "archive s:a",
                "read s:a",
                "unread s:a",
                "snooze s:a 1h",
                "unsnooze s:a",
                "read",
                "Snooze",
            ]
            .map(String::from)
            .to_vec(),
        );
        assert_eq!(
            b.host,
            [
                "archive s:a",
                "read s:a",
                "unread s:a",
                "snooze s:a 1h",
                "unsnooze s:a"
            ]
        );
        assert_eq!(b.panel, ["read", "Snooze"]);
        // the line itself: a bare verb gets past, one with bad words does not
        assert_eq!(
            v("2026-10-28T01:09:59Z snooze s:a tomorrow"),
            Some("snooze s:a tomorrow".into())
        );
        assert_eq!(v("2026-10-28T01:09:59Z snooze s:a 90"), None);
        assert_eq!(v("2026-10-28T01:09:59Z snooze"), Some("snooze".into()));
        assert_eq!(v("2026-10-28T01:09:59Z read s:a"), Some("read s:a".into()));
    }

    #[test]
    fn a_batch_takes_the_last_switch_the_first_answer_and_hands_the_rest_on() {
        let b = group(
            [
                "auto-on",
                "lock",
                "ask-leave k1,,k2",
                "Auto-Ask",
                "ask-go",
                "close",
                "delete s:a",
                "delete",
                "Restart",
                "refresh",
                "Lock",
            ]
            .map(String::from)
            .to_vec(),
        );
        assert!(!b.stop && b.restart && !b.reload && b.refresh);
        assert_eq!(b.auto.as_deref(), Some("Ask"));
        assert_eq!(
            b.ask,
            Some(Ask {
                go: false,
                keys: Some(vec!["k1".into(), "k2".into()]),
                verb: "ask-leave".into()
            })
        );
        assert_eq!(b.panel, ["lock", "delete", "Lock"]);
        assert_eq!(b.host, ["close", "delete s:a"]);
        assert_eq!(group(vec!["ask-go".into()]).ask.unwrap().keys, None);
        assert!(group(vec!["Reload".into()]).reload);
    }

    #[test]
    fn commands_go_by_id_and_age_and_as_the_panel_is_done() {
        let mut c = CommandList::default();
        c.add("lock", 1_000);
        c.add("show", 2_000);
        c.add("hide", 3_000);
        c.prune(1_000 + MAX_AGE_MS);
        assert_eq!(c.value().as_array().unwrap().len(), 3);
        c.prune(1_001 + MAX_AGE_MS);
        assert_eq!(
            c.value(),
            json!([{ "id": 2, "verb": "show", "at": 2_000 }, { "id": 3, "verb": "hide", "at": 3_000 }])
        );
        c.done(Some(&json!({ "DONE": 3 })));
        c.done(None);
        c.done(Some(&json!({ "done": [1, 9] })));
        assert_eq!(c.value(), json!([{ "id": 2, "verb": "show", "at": 2_000 }]));
        c.add("toggle", 4_000);
        assert_eq!(c.value()[1]["id"], 4);
    }

    #[test]
    fn a_done_id_is_what_int64_casts_and_one_that_throws_is_passed_over() {
        for (v, id) in [
            (json!(3), Some(3)),
            (json!(4.5), Some(4)),
            (json!(5.5), Some(6)),
            (json!("3"), Some(3)),
            (json!(" 4 "), Some(4)),
            (json!("+7"), Some(7)),
            (json!("5.5"), Some(6)),
            (json!("1e3"), Some(1000)),
            (json!("0x10"), Some(16)),
            (json!(true), Some(1)),
            (json!(false), Some(0)),
            // where [int64] throws
            (json!(1e30), None),
            (json!(9_223_372_036_854_775_808u64), None),
            (json!("abc"), None),
            (json!("NaN"), None),
            (json!("Infinity"), None),
            (json!([1]), None),
            (json!({ "a": 1 }), None),
            (Value::Null, None),
        ] {
            assert_eq!(done_id(&v), id, "{v}");
        }
    }

    #[test]
    fn the_two_letters_past_ascii_that_a_z_takes() {
        // İ is a verb, and equal to none after: the panel's
        assert_eq!(v("2026-10-28T01:09:59Z \u{130}"), Some("\u{130}".into()));
        assert_eq!(v("2026-10-28T01:09:59Z \u{131}"), None);
        // the Kelvin sign is a k to every case-blind test after
        let b = group(
            ["hot\u{212A}ey", "loc\u{212A}", "as\u{212A}-go", "\u{130}"]
                .map(String::from)
                .to_vec(),
        );
        assert_eq!(b.host, ["hot\u{212A}ey"]);
        assert_eq!(b.panel, ["loc\u{212A}", "\u{130}"]);
        assert!(b.ask.unwrap().go);
        // the words' whitelist is case-sensitive: no k there
        assert!(!verb_arg("as\u{212A}-go", "k1"));
    }

    #[test]
    fn done_is_read_before_the_hotkey_and_after_the_snapshot() {
        let mut c = CommandList::default();
        let b = group(["lock", "hotkey", "show"].map(String::from).to_vec());
        c.hand_on(&b, 1_000);
        // the snapshot has the pass's own, done or not
        assert_eq!(c.value().as_array().unwrap().len(), 2);
        let ui = json!({ "done": [1, 3] });
        assert!(c.after_pass(&b, Some(&ui), 1_500));
        // 1 dropped; 3, the hotkey's, came after done was read
        assert_eq!(
            c.value(),
            json!([{ "id": 2, "verb": "show", "at": 1_000 }, { "id": 3, "verb": "hotkey", "at": 1_500 }])
        );
        assert!(!c.after_pass(&group(vec!["lock".into()]), None, 2_000));
        c.hand_on(&group(vec![]), 1_501 + MAX_AGE_MS);
        assert_eq!(c.value(), json!([]));
    }
}
