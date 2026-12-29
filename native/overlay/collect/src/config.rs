//! The overlay's settings: config.json's `overlay` block and the top-level
//! auto-continue settings, the object the snapshot carries as `config`.
//!
//! The casts are PowerShell's: `[int]` rounds half to even and parses a
//! string, `[double]` parses one, and the two editions parse strings
//! differently (pwsh 7 also takes its own number literals: `1kb`, `0b101`,
//! `-0x10`, `7u`). A cast PowerShell refuses fails the whole
//! `[pscustomobject]@{...}` statement, so the config is `$null` (or throws
//! into a caller's `try`): [overlay_config] is None then.

use chatq_core::json;
use chatq_core::time::Flavour;
use serde_json::{Map, Number, Value};
use std::path::Path;

/// `$script:ChatqIsWindows` and `$script:ChatIsMac`, the defaults of
/// `autoStart` and `liveUsage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plat {
    pub windows: bool,
    pub mac: bool,
}

/// The settings, field for field, in the snapshot's order.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayConfig {
    /// `width`, [260, 800], 380
    pub width: i32,
    /// `maxRows`, [1, 30], 8
    pub max_rows: i32,
    /// `opacity`, [0.3, 1.0], 0.94
    pub opacity: f64,
    /// `hudSize`, [50, 200], 150: Character view's HUD size, % (the panel
    /// takes 50, 100, 150 or 200 and reads another as 150)
    pub hud_size: i32,
    /// `characterSize`, as `hudSize`: the stage and its bar
    pub character_size: i32,
    /// `animations`: on, off or windows (Windows' own "Animation effects")
    pub animations: String,
    /// `panelLines`: on or off - the skin's lines written at the tile panel's foot, folded or in Panel view
    pub panel_lines: String,
    /// `theme`: dark, light, system or vscode; vscode where none is set,
    /// dark for a word it does not know
    pub theme: String,
    /// `prompts`
    pub prompts: bool,
    /// `chipDelayMs`, [100, 3000], 400
    pub chip_delay_ms: i32,
    /// `hotkey`; None (`$null`) for an empty list
    pub hotkey: Option<String>,
    /// `consoleHotkey`, as `hotkey`
    pub console_hotkey: Option<String>,
    /// `nextHotkey`, as `hotkey`
    pub next_hotkey: Option<String>,
    /// `autoStart`
    pub auto_start: bool,
    /// `liveUsage`
    pub live_usage: bool,
    /// `usageSeconds`, [60, 3600], 300
    pub usage_seconds: i32,
    /// `usageView`: lines or bars
    pub usage_view: String,
    /// `copilotUsage`
    pub copilot_usage: bool,
    /// `codexUsage`
    pub codex_usage: bool,
    /// `antigravityUsage`
    pub antigravity_usage: bool,
    /// `cutOff`
    pub cut_off: bool,
    /// `recent`, [0, 20], 5
    pub recent: i32,
    /// `autoContinue`: on, ask or off
    pub auto_continue: String,
    /// `autoContinueCrash`
    pub auto_continue_crash: bool,
    /// `askAutoSeconds`, [0, 3600], 0
    pub ask_auto_seconds: i32,
    /// `memoryWarn`, [0, 99], 95
    pub memory_warn: i32,
    /// `leakGB`, [0, 64], 2
    pub leak_gb: f64,
    /// `restartMB`, [0, 4096], 300
    pub restart_mb: i32,
    /// `panel`: ps or native
    pub panel: String,
    /// `panelChosen`
    pub panel_chosen: bool,
    /// `host`: rust (this collector as the host, `--host`; the default on
    /// Windows), ps (the PowerShell one: deprecated on Windows, the default
    /// elsewhere), or shadow (this collector beside the PowerShell one)
    pub host: String,
    /// `usageAt`: config usage.at as the usage thresholds are read
    /// ([crate::host::extras::thresholds]), else [90]; a list even for one
    pub usage_at: Vec<i64>,
}

/// What a PowerShell pipeline makes of a value it outputs: a list of one
/// is its item, more stay a list, and a list of none is no output at all
/// (None) - which `[int]`, `[double]` and `[bool]` read as `$null`, but
/// `[string]` turns into `$null`, not "", so a method called on it
/// throws. `& $get` outputs `$o.$n`, and a field read `return`s it, so
/// both hand on this.
fn unrolled(v: &Value) -> Option<Value> {
    match v {
        Value::Array(a) if a.is_empty() => None,
        Value::Array(a) if a.len() == 1 => Some(a[0].clone()),
        v => Some(v.clone()),
    }
}

/// The settings over config.json's whole object as
/// [chatq_core::config::read_config] gives it: its `overlay` block clamped
/// and defaulted, and the top-level auto settings. None where PowerShell
/// throws: a cast it refuses, or a method called on the `$null` an empty
/// list gives. Every caller has a `try` on the stack (the collect loop's,
/// the hosts'), so that is an error out of the function, never a half
/// object.
pub fn overlay_config(cfg: &Value, plat: Plat, fl: Flavour) -> Option<OverlayConfig> {
    // `$o = if (... -and $Cfg.overlay) { $Cfg.overlay } else { @{} }`: the
    // if's output, so a list of one is its item
    let o = match json::get(Some(cfg), "overlay") {
        Some(v) if json::truthy(Some(v)) => unrolled(v).unwrap_or(Value::Null),
        _ => Value::Object(Map::new()),
    };
    // `$get`: present and not null, else the default
    let get = |n: &str, d: Value| match json::get(Some(&o), n) {
        Some(v) if !v.is_null() => unrolled(v),
        _ => Some(d),
    };
    let int = |n: &str, d: i32, lo: i32, hi: i32| -> Option<i32> {
        let v = get(n, Value::from(d)).unwrap_or(Value::Null);
        Some(ps_int_round(&v, fl)?.clamp(lo, hi))
    };
    let dbl = |n: &str, d: f64, lo: f64, hi: f64| -> Option<f64> {
        let d = Number::from_f64(d).map_or(Value::Null, Value::Number);
        let v = ps_double(&get(n, d).unwrap_or(Value::Null), fl)?;
        Some(net_max(lo, net_min(hi, v)))
    };
    let flag = |n: &str, d: bool| json::truthy(get(n, Value::Bool(d)).as_ref());
    let text = |n: &str, d: &str| get(n, Value::from(d)).map(|v| json::to_ps_string(Some(&v)));
    // `([string](& $get ...)).ToLowerInvariant()`, then `-in` its words:
    // Some(None) when it is none of them, None when the call throws
    let word = |n: &str, d: &str, words: &[&str]| -> Option<Option<String>> {
        Some(one_of(&text(n, d)?, words, fl))
    };
    let panel = word("panel", "", &["ps", "native"])?;
    let d = if plat.windows || plat.mac {
        "rust"
    } else {
        "ps"
    };
    Some(OverlayConfig {
        width: int("width", 380, 260, 800)?,
        max_rows: int("maxRows", 8, 1, 30)?,
        opacity: dbl("opacity", 0.94, 0.3, 1.0)?,
        hud_size: int("hudSize", 150, 50, 200)?,
        character_size: int("characterSize", 150, 50, 200)?,
        animations: word("animations", "on", &["on", "off", "windows"])?
            .unwrap_or_else(|| "on".into()),
        panel_lines: word("panelLines", "off", &["on", "off"])?.unwrap_or_else(|| "off".into()),
        theme: word("theme", "vscode", &["dark", "light", "system", "vscode"])?
            .unwrap_or_else(|| "dark".into()),
        prompts: flag("prompts", true),
        chip_delay_ms: int("chipDelayMs", 400, 100, 3000)?,
        hotkey: text("hotkey", "Ctrl+Alt+Shift+O"),
        console_hotkey: text("consoleHotkey", "Ctrl+Alt+Shift+Q"),
        next_hotkey: text("nextHotkey", "Ctrl+Alt+Shift+U"),
        auto_start: flag("autoStart", plat.windows),
        live_usage: flag("liveUsage", !plat.mac),
        usage_seconds: int("usageSeconds", 300, 60, 3600)?,
        usage_view: word("usageView", "lines", &["lines", "bars"])?
            .unwrap_or_else(|| "lines".into()),
        copilot_usage: flag("copilotUsage", true),
        codex_usage: flag("codexUsage", true),
        antigravity_usage: flag("antigravityUsage", true),
        cut_off: flag("cutOff", true),
        recent: int("recent", 5, 0, 20)?,
        auto_continue: auto_continue(cfg, fl)?.into(),
        auto_continue_crash: auto_continue_crash(cfg, fl)?,
        ask_auto_seconds: int("askAutoSeconds", 0, 0, 3600)?,
        memory_warn: int("memoryWarn", 95, 0, 99)?,
        leak_gb: dbl("leakGB", 2.0, 0.0, 64.0)?,
        restart_mb: int("restartMB", 300, 0, 4096)?,
        panel_chosen: panel.is_some(),
        panel: panel.unwrap_or_else(|| "native".into()),
        host: word("host", d, &["ps", "shadow", "rust"])?.unwrap_or_else(|| d.into()),
        usage_at: crate::host::extras::thresholds(cfg),
    })
}

/// `$w = $text.ToLowerInvariant()` and `$w -in $words`: `$w` when it is one
/// of them. `-in` compares case-blind, which only matters on 5.1, whose
/// lowering leaves the Kelvin sign as it is: `DAR<Kelvin>` lowers to
/// `dar<Kelvin>`, which is `dark` to `-in`, and is what the theme then
/// holds. `İ` lowers to no plain `i` and `ſ` matches no `s` in either.
fn one_of(text: &str, words: &[&str], fl: Flavour) -> Option<String> {
    let w = lower_invariant(text, fl);
    words.contains(&w.to_lowercase().as_str()).then_some(w)
}

/// [overlay_config] of data/config.json as [chatq_core::config::read_config]
/// reads it.
pub fn read_overlay_config(path: &Path, plat: Plat, fl: Flavour) -> Option<OverlayConfig> {
    overlay_config(&chatq_core::config::read_config(path, fl), plat, fl)
}

/// `overlay.diskWarnGB` and `overlay.diskUrgentGB` of config.json's whole
/// object, as `(warn, urgent)` in GB: read as `leakGB` is ([0, 100000], text
/// parsed as `fl`'s PowerShell would), 5 and 1 where unset, null or not a
/// number - a bad value must not stop the host's passes, as a bad `leakGB`
/// does. 0 is off. They are the Rust host's own and PowerShell has no such
/// keys, so they are no part of [OverlayConfig] or the snapshot's `config`,
/// which are pinned to PowerShell's.
pub fn disk_limits(cfg: &Value, fl: Flavour) -> (f64, f64) {
    let o = match json::get(Some(cfg), "overlay") {
        Some(v) if json::truthy(Some(v)) => unrolled(v).unwrap_or(Value::Null),
        _ => Value::Null,
    };
    let gb = |name: &str, default: f64| match json::get(Some(&o), name) {
        Some(v) if !v.is_null() => unrolled(v)
            .and_then(|v| ps_double(&v, fl))
            .map(|x| net_max(0.0, net_min(100_000.0, x)))
            .filter(|x| !x.is_nan())
            .unwrap_or(default),
        _ => default,
    };
    (gb("diskWarnGB", 5.0), gb("diskUrgentGB", 1.0))
}

/// A top-level field: a missing member is `$null`, a list of none
/// no output (None, on which `([string]$v).Trim()` throws).
fn top_field(cfg: &Value, name: &str) -> Option<Value> {
    json::get(Some(cfg), name).map_or(Some(Value::Null), unrolled)
}

/// `autoContinue`: a bool is ask (true) or off; else the text trimmed and
/// lowercased: off and false are off, on is on, anything else (missing too) is
/// ask. None where it throws.
pub(crate) fn auto_continue(cfg: &Value, fl: Flavour) -> Option<&'static str> {
    let v = top_field(cfg, "autoContinue")?;
    if let Value::Bool(b) = v {
        return Some(if b { "ask" } else { "off" });
    }
    let w = json::to_ps_string(Some(&v));
    Some(if one_of(w.trim(), &["off", "false"], fl).is_some() {
        "off"
    } else if one_of(w.trim(), &["on"], fl).is_some() {
        "on"
    } else {
        "ask"
    })
}

/// `autoContinueCrash`: a bool as it is, else the text trimmed and lowercased:
/// on and true are on, off and false are off; anything else (missing too) is
/// on unless `autoContinue` is off. None where it throws.
pub(crate) fn auto_continue_crash(cfg: &Value, fl: Flavour) -> Option<bool> {
    let v = top_field(cfg, "autoContinueCrash")?;
    if let Value::Bool(b) = v {
        return Some(b);
    }
    let w = json::to_ps_string(Some(&v));
    if one_of(w.trim(), &["on", "true"], fl).is_some() {
        return Some(true);
    }
    if one_of(w.trim(), &["off", "false"], fl).is_some() {
        return Some(false);
    }
    Some(auto_continue(cfg, fl)? != "off")
}

/// `.ToLowerInvariant()`: pwsh 7's ICU lowers the Kelvin sign to `k`, 5.1's
/// NLS leaves it. Other characters differ too, but none that could lower to
/// a word [one_of] looks for.
fn lower_invariant(s: &str, fl: Flavour) -> String {
    match fl {
        Flavour::Core => s.to_lowercase(),
        Flavour::Desktop => s
            .split('\u{212A}')
            .map(str::to_lowercase)
            .collect::<Vec<_>>()
            .join("\u{212A}"),
    }
}

/// `[Math]::Min` on doubles: NaN wins, in both .NETs.
fn net_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// `[Math]::Max` on doubles: NaN wins.
fn net_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// The snapshot's `config`: every key in [OverlayConfig]'s order. A
/// NaN opacity or leakGB is the string pwsh 7's ConvertTo-Json writes
/// (5.1 writes a bare `NaN`, which is no JSON).
pub fn config_value(c: &OverlayConfig) -> Value {
    let dbl = |f: f64| Number::from_f64(f).map_or_else(|| Value::from("NaN"), Value::Number);
    let mut m = Map::new();
    m.insert("width".into(), c.width.into());
    m.insert("maxRows".into(), c.max_rows.into());
    m.insert("opacity".into(), dbl(c.opacity));
    m.insert("hudSize".into(), c.hud_size.into());
    m.insert("characterSize".into(), c.character_size.into());
    m.insert("animations".into(), c.animations.clone().into());
    m.insert("panelLines".into(), c.panel_lines.clone().into());
    m.insert("theme".into(), c.theme.clone().into());
    m.insert("prompts".into(), c.prompts.into());
    m.insert("chipDelayMs".into(), c.chip_delay_ms.into());
    m.insert("hotkey".into(), c.hotkey.clone().into());
    m.insert("consoleHotkey".into(), c.console_hotkey.clone().into());
    m.insert("nextHotkey".into(), c.next_hotkey.clone().into());
    m.insert("autoStart".into(), c.auto_start.into());
    m.insert("liveUsage".into(), c.live_usage.into());
    m.insert("usageSeconds".into(), c.usage_seconds.into());
    m.insert("usageView".into(), c.usage_view.clone().into());
    m.insert("copilotUsage".into(), c.copilot_usage.into());
    m.insert("codexUsage".into(), c.codex_usage.into());
    m.insert("antigravityUsage".into(), c.antigravity_usage.into());
    m.insert("cutOff".into(), c.cut_off.into());
    m.insert("recent".into(), c.recent.into());
    m.insert("autoContinue".into(), c.auto_continue.clone().into());
    m.insert("autoContinueCrash".into(), c.auto_continue_crash.into());
    m.insert("askAutoSeconds".into(), c.ask_auto_seconds.into());
    m.insert("memoryWarn".into(), c.memory_warn.into());
    m.insert("leakGB".into(), dbl(c.leak_gb));
    m.insert("restartMB".into(), c.restart_mb.into());
    m.insert("panel".into(), c.panel.clone().into());
    m.insert("panelChosen".into(), c.panel_chosen.into());
    m.insert("host".into(), c.host.clone().into());
    m.insert("usageAt".into(), c.usage_at.clone().into());
    Value::Object(m)
}

/// `[int]$v` of a value a JSON read gave PowerShell `fl`: `$null` is 0, a
/// bool 0 or 1, a fraction rounded half to even, a string parsed as that
/// edition parses it; None where PowerShell throws (out of range, a list,
/// an object, text that is no number).
pub fn ps_int_round(v: &Value, fl: Flavour) -> Option<i32> {
    match v {
        Value::Null => Some(0),
        Value::Bool(b) => Some(i32::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i32::try_from(i).ok(),
            None if n.as_u64().is_some() => None,
            None => round_int(n.as_f64()?),
        },
        Value::String(s) => str_int(s, fl),
        _ => None,
    }
}

/// `[double]$v`, as [ps_int_round] takes it.
pub(crate) fn ps_double(v: &Value, fl: Flavour) -> Option<f64> {
    match v {
        Value::Null => Some(0.0),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => str_double(s, fl),
        _ => None,
    }
}

/// A double to Int32 as .NET converts it: half to even, None past the range
/// or for NaN and the infinities.
fn round_int(f: f64) -> Option<i32> {
    let r = f.round_ties_even();
    (r >= f64::from(i32::MIN) && r <= f64::from(i32::MAX)).then_some(r as i32)
}

/// A number PowerShell parsed out of a string: an integer exactly, or a
/// double (a pwsh 7 decimal literal is held as one).
#[derive(Clone, Copy, Debug)]
enum Num {
    Int(i128),
    Real(f64),
}

impl Num {
    fn to_int(self) -> Option<i32> {
        match self {
            Num::Int(i) => i32::try_from(i).ok(),
            Num::Real(f) => round_int(f),
        }
    }

    fn to_f64(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Real(f) => f,
        }
    }
}

/// What `Double.Parse` skips around a number: on 5.1 the ASCII white space
/// only, on pwsh 7 any.
fn trim_for(s: &str, fl: Flavour) -> &str {
    match fl {
        Flavour::Desktop => s.trim_matches(|c: char| matches!(c, ' ' | '\t'..='\r')),
        Flavour::Core => s.trim(),
    }
}

/// `[int]"text"`. The empty string is 0; then Int32Converter's hex (`0x`,
/// `&h`, `#`), `Int32.Parse`, pwsh 7's own number literals, and
/// `Double.Parse` rounded, in turn.
fn str_int(s: &str, fl: Flavour) -> Option<i32> {
    if s.is_empty() {
        return Some(0);
    }
    // Int32Converter trims any white space on both
    let t = s.trim();
    if t.is_empty() {
        return (fl == Flavour::Core).then_some(0);
    }
    if let Some(rest) = ["0x", "0X", "&h", "&H", "#"]
        .iter()
        .find_map(|p| t.strip_prefix(p))
    {
        if let Some(n) = converter_hex(rest) {
            return Some(n);
        }
        if fl == Flavour::Desktop {
            return None;
        }
    }
    if let Some(n) = integer_style(t) {
        return i32::try_from(n).ok();
    }
    if fl == Flavour::Core
        && let Some(n) = ps_literal(t)
    {
        return n.to_int();
    }
    round_int(net_double(trim_for(s, fl), fl)?)
}

/// `[double]::Parse(text, InvariantCulture)`: not the cast - no empty string,
/// no hex, no pwsh 7 literal. None where it throws.
pub(crate) fn parse_double(s: &str, fl: Flavour) -> Option<f64> {
    let t = trim_for(s, fl);
    if t.is_empty() {
        return None;
    }
    net_double(t, fl)
}

/// `[double]"text"`: the empty string is 0; `Double.Parse`, then on pwsh 7
/// its number literals.
fn str_double(s: &str, fl: Flavour) -> Option<f64> {
    if s.is_empty() {
        return Some(0.0);
    }
    let t = trim_for(s, fl);
    if t.is_empty() {
        return (fl == Flavour::Core).then_some(0.0);
    }
    net_double(t, fl).or_else(|| match fl {
        Flavour::Core => ps_literal(t).map(Num::to_f64),
        Flavour::Desktop => None,
    })
}

/// `Convert.ToInt32(rest, 16)` after Int32Converter took the prefix: an
/// optional second `0x`, then hex digits to 32 bits, wrapping to negative.
fn converter_hex(rest: &str) -> Option<i32> {
    let d = rest
        .strip_prefix("0x")
        .or_else(|| rest.strip_prefix("0X"))
        .unwrap_or(rest);
    if d.is_empty() || !d.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u64::from_str_radix(d.trim_start_matches('0'), 16)
        .ok()
        .or_else(|| d.chars().all(|c| c == '0').then_some(0))?;
    Some(u32::try_from(v).ok()? as i32)
}

/// `Int32.Parse(t, NumberStyles.Integer)` past the white space: a sign and
/// ASCII digits, as a wide integer (the caller checks the range).
fn integer_style(t: &str) -> Option<i128> {
    let (neg, d) = match t.as_bytes().first()? {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, t),
    };
    if d.is_empty() || d.len() > 30 || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i128 = d.parse().ok()?;
    Some(if neg { -n } else { n })
}

/// `Double.Parse(t, Float | AllowThousands, Invariant)`: a sign, digits
/// with commas anywhere after the first, a point, an exponent. 5.1 takes
/// `Infinity`, `-Infinity` and `NaN` exactly and refuses an overflow;
/// pwsh 7 takes them in any case, signed, and overflows to infinity.
fn net_double(t: &str, fl: Flavour) -> Option<f64> {
    let b = t.as_bytes();
    let mut i = 0;
    let neg = match b.first() {
        Some(b'-') => {
            i = 1;
            true
        }
        Some(b'+') => {
            i = 1;
            false
        }
        _ => false,
    };
    let mut digits = String::new();
    let mut int_digits = 0;
    while i < b.len() && (b[i].is_ascii_digit() || (b[i] == b',' && int_digits > 0)) {
        if b[i] != b',' {
            digits.push(b[i] as char);
            int_digits += 1;
        }
        i += 1;
    }
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        digits.push('.');
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            digits.push(b[i] as char);
            frac_digits += 1;
            i += 1;
        }
    }
    if int_digits + frac_digits == 0 {
        return special_double(t, fl);
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        let mut exp = String::from("e");
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            exp.push(b[j] as char);
            j += 1;
        }
        let start = j;
        while j < b.len() && b[j].is_ascii_digit() {
            exp.push(b[j] as char);
            j += 1;
        }
        if j == start {
            return None;
        }
        digits.push_str(&exp);
        i = j;
    }
    if i != b.len() {
        return None;
    }
    let f: f64 = digits.parse().ok()?;
    if f.is_infinite() && fl == Flavour::Desktop {
        return None;
    }
    Some(if neg { -f } else { f })
}

/// The infinities and NaN `Double.Parse` reads by name.
fn special_double(t: &str, fl: Flavour) -> Option<f64> {
    match fl {
        Flavour::Desktop => match t {
            "Infinity" => Some(f64::INFINITY),
            "-Infinity" => Some(f64::NEG_INFINITY),
            "NaN" => Some(f64::NAN),
            _ => None,
        },
        Flavour::Core => {
            let (neg, w) = match t.as_bytes().first() {
                Some(b'-') => (true, &t[1..]),
                Some(b'+') => (false, &t[1..]),
                _ => (false, t),
            };
            if w.eq_ignore_ascii_case("infinity") {
                Some(if neg {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                })
            } else if w.eq_ignore_ascii_case("nan") {
                Some(f64::NAN)
            } else {
                None
            }
        }
    }
}

/// A pwsh 7 number literal, as its tokenizer reads one out of a string
/// being cast: a sign; `0x` hex digits (none is 0), `0b` binary digits or
/// a decimal with a point and an exponent; a type suffix (`y uy s us n u l
/// ul d`); a multiplier (`kb mb gb tb pb`). The sign and the multiplier
/// come first, then the suffix's range.
///
/// Hex and binary are two's complement only when their digits fill a
/// width exactly, else positive: hex fills 8 or 16 digits with no suffix
/// or `n`, 2 with `y`, 4 with `s`, 16 with `l` (`0xFFFFFFFFl` is
/// 4294967295, `0xFFy` -1, `0x0FFy` 255 and so refused); binary fills 8,
/// 16, 32 or 64 digits whatever its signed suffix (`0b11111111s` is -1).
/// An unsigned suffix never wraps. Hex or binary with no suffix past 64
/// bits is refused. A fraction with an integer suffix is rounded half to
/// even after the multiplier (`0.3lkb` is 307, `2.5u` 2). Probed on pwsh
/// 7.6.
fn ps_literal(t: &str) -> Option<Num> {
    let b = t.as_bytes();
    let mut i = 0;
    let neg = match b.first() {
        Some(b'-') => {
            i = 1;
            true
        }
        Some(b'+') => {
            i = 1;
            false
        }
        _ => false,
    };
    let radix = match (b.get(i), b.get(i + 1)) {
        (Some(b'0'), Some(b'x' | b'X')) => 16,
        (Some(b'0'), Some(b'b' | b'B')) => 2,
        _ => 10,
    };
    let mut real = false;
    // hex and binary: the digits, read once the suffix is known
    let mut based: Option<&str> = None;
    let mut num = if radix == 10 {
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let mut digits = i - start;
        if i < b.len() && b[i] == b'.' {
            real = true;
            i += 1;
            let f = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            digits += i - f;
        }
        if digits == 0 {
            return None;
        }
        if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
            real = true;
            i += 1;
            if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                i += 1;
            }
            let e = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i == e {
                return None;
            }
        }
        let text = &t[start..i];
        if real {
            Num::Real(text.parse().ok()?)
        } else {
            match text.parse::<i128>() {
                Ok(n) => Num::Int(n),
                Err(_) => Num::Real(text.parse().ok()?),
            }
        }
    } else {
        i += 2;
        let start = i;
        while i < b.len() && (b[i] as char).is_digit(radix) {
            i += 1;
        }
        if radix == 2 && i == start {
            return None;
        }
        based = Some(&t[start..i]);
        Num::Int(0)
    };
    let rest = t[i..].to_ascii_lowercase();
    let (suffix, rest) = ["ul", "uy", "us", "u", "y", "s", "l", "n", "d"]
        .iter()
        .find_map(|s| rest.strip_prefix(s).map(|r| (Some(*s), r.to_string())))
        .unwrap_or((None, rest));
    let mult: i128 = match rest.as_str() {
        "" => 1,
        "kb" => 1 << 10,
        "mb" => 1 << 20,
        "gb" => 1 << 30,
        "tb" => 1 << 40,
        "pb" => 1 << 50,
        _ => return None,
    };
    if let Some(d) = based {
        num = based_value(d, radix, suffix)?;
    }
    if neg {
        num = match num {
            Num::Int(n) => Num::Int(-n),
            Num::Real(f) => Num::Real(-f),
        };
    }
    num = match num {
        Num::Int(n) => Num::Int(n.checked_mul(mult)?),
        Num::Real(f) => Num::Real(f * mult as f64),
    };
    // a fraction under an integer suffix: rounded, then ranged
    if let (Some(s), Num::Real(f)) = (suffix, num)
        && s != "d"
    {
        let r = f.round_ties_even();
        if !r.is_finite() || r.abs() >= 2f64.powi(126) {
            return (s == "n").then_some(num);
        }
        num = Num::Int(r as i128);
    }
    match (suffix, num) {
        (Some("d" | "n"), n) => Some(n),
        (None, Num::Int(n)) if based.is_some() => i64::try_from(n).is_ok().then_some(num),
        (None, n) => Some(n),
        (Some(_), Num::Real(_)) => None,
        (Some(s), Num::Int(n)) => {
            let (lo, hi): (i128, i128) = match s {
                "y" => (i8::MIN.into(), i8::MAX.into()),
                "uy" => (0, u8::MAX.into()),
                "s" => (i16::MIN.into(), i16::MAX.into()),
                "us" => (0, u16::MAX.into()),
                "u" | "ul" => (0, u64::MAX.into()),
                "l" => (i64::MIN.into(), i64::MAX.into()),
                _ => (i128::MIN, i128::MAX),
            };
            (lo..=hi).contains(&n).then_some(Num::Int(n))
        }
    }
}

/// Hex or binary digits `d` under `suffix`, before the sign: two's
/// complement where the digits fill one of the widths [ps_literal] lists,
/// else positive. None (no digits) is 0. Past 128 bits it is refused here
/// (pwsh's `n` takes any size).
fn based_value(d: &str, radix: u32, suffix: Option<&str>) -> Option<Num> {
    let v = if d.is_empty() {
        0
    } else {
        u128::from_str_radix(d, radix).ok()?
    };
    let bits = d.len() as u32 * if radix == 16 { 4 } else { 1 };
    let widths: &[u32] = match (radix, suffix) {
        (_, Some("uy" | "us" | "u" | "ul")) => &[],
        (2, _) => &[8, 16, 32, 64],
        (_, Some("y")) => &[8],
        (_, Some("s")) => &[16],
        (_, Some("l")) => &[64],
        _ => &[32, 64],
    };
    if widths.contains(&bits) && v >> (bits - 1) & 1 == 1 {
        return Some(Num::Int(v as i128 - (1i128 << bits)));
    }
    match i128::try_from(v) {
        Ok(n) => Some(Num::Int(n)),
        Err(_) if suffix == Some("n") => Some(Num::Real(v as f64)),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn usage_at(cfg: Value) -> Vec<i64> {
        let plat = Plat {
            windows: true,
            mac: false,
        };
        overlay_config(&cfg, plat, Flavour::Core).unwrap().usage_at
    }

    #[test]
    fn the_chips_delay_is_held_to_100_to_3000() {
        let plat = Plat {
            windows: true,
            mac: false,
        };
        let held = |ms: i32| {
            let cfg = json!({ "overlay": { "chipDelayMs": ms } });
            overlay_config(&cfg, plat, Flavour::Core)
                .unwrap()
                .chip_delay_ms
        };
        assert_eq!([held(5), held(250), held(90_000)], [100, 250, 3000]);
    }

    /// The disk limits default to 5 and 1, are clamped to [0, 100000] and
    /// read as `leakGB` is, and ride in no snapshot: a bad one falls back.
    #[test]
    fn the_disk_limits_are_read_like_leak_gb_and_stay_out_of_the_snapshot() {
        let read = |cfg: Value| disk_limits(&cfg, Flavour::Core);
        assert_eq!(read(json!({})), (5.0, 1.0));
        assert_eq!(read(json!({ "overlay": null })), (5.0, 1.0));
        assert_eq!(
            read(json!({ "overlay": { "diskWarnGB": 10, "diskUrgentGB": 2.5 } })),
            (10.0, 2.5)
        );
        assert_eq!(
            read(json!({ "overlay": { "diskWarnGB": "8", "diskUrgentGB": null } })),
            (8.0, 1.0)
        );
        assert_eq!(
            read(json!({ "overlay": { "diskWarnGB": 0, "diskUrgentGB": 0 } })),
            (0.0, 0.0)
        );
        assert_eq!(
            read(json!({ "overlay": { "diskWarnGB": -3, "diskUrgentGB": 1e9 } })),
            (0.0, 100_000.0)
        );
        // text that is no number, a list of none: the defaults
        assert_eq!(
            read(json!({ "overlay": { "diskWarnGB": "lots", "diskUrgentGB": [] } })),
            (5.0, 1.0)
        );
        // the snapshot's `config` is PowerShell's keys alone
        let plat = Plat {
            windows: true,
            mac: false,
        };
        let c = overlay_config(
            &json!({ "overlay": { "diskWarnGB": 9 } }),
            plat,
            Flavour::Core,
        );
        let v = config_value(&c.unwrap());
        assert!(v.get("diskWarnGB").is_none() && v.get("diskUrgentGB").is_none());
    }

    /// The snapshot's `usageAt` is config usage.at as the heads-ups read
    /// it (the character's u75 and u90 lines follow it), last in the
    /// object, a list even for one.
    #[test]
    fn usage_at_rides_in_the_overlay_config() {
        assert_eq!(usage_at(json!({})), [90]);
        assert_eq!(usage_at(json!({ "usage": { "at": [75, 90] } })), [75, 90]);
        assert_eq!(usage_at(json!({ "usage": { "at": "90, 75" } })), [75, 90]);
        assert_eq!(usage_at(json!({ "usage": { "at": 60 } })), [60]);
        // a bad value reads as the default, as PowerShell reads it
        assert_eq!(usage_at(json!({ "usage": { "at": "x" } })), [90]);
        assert_eq!(usage_at(json!({ "usage": { "at": [1, 2, 3, 4] } })), [90]);
        assert_eq!(usage_at(json!({ "usage": { "at": 100 } })), [90]);
        let cfg = overlay_config(
            &json!({ "usage": { "at": [75, 90] } }),
            Plat {
                windows: true,
                mac: false,
            },
            Flavour::Core,
        )
        .unwrap();
        let v = config_value(&cfg);
        assert_eq!(v["usageAt"], json!([75, 90]));
        assert_eq!(
            v.as_object().unwrap().keys().next_back().unwrap(),
            "usageAt"
        );
    }
}
