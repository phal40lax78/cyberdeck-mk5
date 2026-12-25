//! What the ask hook reads of config.json besides the reply block's
//! [crate::replyconfig::read]: the ask block ([Get-ChatqAskConfig](src/ask.ps1)),
//! the mode ladder ([Get-ChatqModeRank](src/phone.ps1)) and `reply.maxMode`
//! as [Get-ChatqReplyConfig](src/phone.ps1) reads it. Vector:
//! native/vectors/ask-hook.json.

use crate::gates::unroll;
use crate::jobs::ps_int;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::replyconfig::reply_block;
use crate::time::Flavour;
use serde_json::Value;

/// `$script:ChatqModeLadder`, loosest first.
pub const LADDER: [&str; 7] = [
    "plan",
    "default",
    "manual",
    "acceptEdits",
    "auto",
    "dontAsk",
    "bypassPermissions",
];

/// `$script:ChatqKeepMode`: as a cap, no cap at all.
pub const KEEP: &str = "keep";

/// [Get-ChatqAskConfig](src/ask.ps1)'s answer, as far as the hook goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskConfig {
    /// `On`: `ask.on -ne $false`, so on unless switched off
    pub on: bool,
    /// `WaitMinutes`: 5 to 720, 240 unset
    pub wait_minutes: i32,
    /// `MaxOpen`: 1 to 20, 5 unset: the questions held at once
    pub max_open: i32,
    /// `Manual`: `ask.manual -eq $true`, the user's own settings hold the hook
    pub manual: bool,
}

/// `$v -eq $true` of one item: as [is_false], the left side's type decides,
/// so a 1 and the text `true` in any case are true too.
fn is_true(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() == Some(1.0),
        Value::String(s) => ieq(s, "true"),
        _ => false,
    }
}

/// `$v -eq $false` of one item: the left side's type decides the compare,
/// so a number 0 and the text `false` in any case are false too.
fn is_false(v: &Value) -> bool {
    match v {
        Value::Bool(b) => !*b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => ieq(s, "false"),
        _ => false,
    }
}

/// [Get-ChatqAskConfig](src/ask.ps1) of config.json's value `cfg`: the `ask`
/// block with its defaults, a list of one read as its item (as the `if`
/// hands it on). A number is read as `-as [int]` reads it; one out of range,
/// or one that does not read, is the default.
pub fn ask_config(cfg: &Value, fl: Flavour) -> AskConfig {
    let a = unroll(get(Some(cfg), "ask").filter(|v| truthy(Some(v))));
    // `& $g` hands a list on as its items: none is null, one is that item
    let g = |n: &str| {
        get(a, n).and_then(|v| match v {
            Value::Array(l) if l.len() <= 1 => l.first(),
            v => Some(v),
        })
    };
    let num = |n: &str, lo: i32, hi: i32, dflt: i32| {
        g(n).and_then(|v| ps_int(Some(v), fl))
            .filter(|k| (lo..=hi).contains(k))
            .unwrap_or(dflt)
    };
    // `$x -ne $false`: on a list of two or more `-ne` keeps the items that
    // differ, and the result is read as a value: none is false, one is its
    // own truth
    let on = match g("on") {
        Some(Value::Array(l)) => {
            let kept: Vec<&Value> = l.iter().filter(|x| !is_false(x)).collect();
            match kept.as_slice() {
                [] => false,
                [one] => truthy(Some(one)),
                _ => true,
            }
        }
        Some(v) => !is_false(v),
        None => true,
    };
    // `-eq $true` on a list of two or more keeps the items that equal it:
    // any one makes the result true
    let manual = match g("manual") {
        Some(Value::Array(l)) => l.iter().any(is_true),
        Some(v) => is_true(v),
        None => false,
    };
    AskConfig {
        on,
        wait_minutes: num("waitMinutes", 5, 720, 240),
        max_open: num("maxOpen", 1, 20, 5),
        manual,
    }
}

/// [Get-ChatqModeRank](src/phone.ps1): where a Claude permission mode stands
/// on the ladder, compared exactly. None is `default`, as a run with none
/// goes; `keep` as a cap is above everything and so is a mode that is not on
/// the ladder, though below it. Ordinal; PowerShell's `-ceq` is
/// culture-sensitive, so `plan` plus U+00AD ranks as `plan` there and 99
/// here. Claude sends its modes plain.
pub fn mode_rank(mode: &str) -> i32 {
    let mode = if mode.is_empty() { "default" } else { mode };
    if mode == KEEP {
        return 1000;
    }
    LADDER
        .iter()
        .position(|m| *m == mode)
        .map_or(99, |i| i as i32)
}

/// `MaxMode` of [Get-ChatqReplyConfig](src/phone.ps1): the mode `reply.maxMode`
/// names, trimmed, its case and spaces forgiven, as the ladder spells it. Unset
/// or `keep` keeps the chat's own (`keep`); a word not on the ladder is the
/// strictest step that still lets an edit through, `acceptEdits`.
pub fn max_mode(cfg: &Value) -> String {
    let rp = reply_block(cfg);
    let mm = match get(rp, "maxMode").filter(|v| !v.is_null() && truthy(Some(v))) {
        Some(v) => to_ps_string(Some(v)).trim().to_string(),
        None => String::new(),
    };
    if mm.is_empty() || ieq(&mm, KEEP) {
        return KEEP.to_string();
    }
    match LADDER.iter().find(|m| ieq(m, &mm)) {
        Some(m) => (*m).to_string(),
        None => "acceptEdits".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_defaults_and_the_ranges() {
        let c = ask_config(&json!({}), Flavour::Desktop);
        assert_eq!(
            c,
            AskConfig {
                on: true,
                wait_minutes: 240,
                max_open: 5,
                manual: false
            }
        );
        let c = ask_config(
            &json!({"ask": {"on": false, "waitMinutes": 4, "maxOpen": 21}}),
            Flavour::Core,
        );
        assert_eq!((c.on, c.wait_minutes, c.max_open), (false, 240, 5));
        let c = ask_config(
            &json!({"ask": {"on": "False", "waitMinutes": "720", "maxOpen": 20}}),
            Flavour::Core,
        );
        assert_eq!((c.on, c.wait_minutes, c.max_open), (false, 720, 20));
    }

    #[test]
    fn a_mode_is_ranked_exactly() {
        assert_eq!(mode_rank(""), 1);
        assert_eq!(mode_rank("plan"), 0);
        assert_eq!(mode_rank("Plan"), 99);
        assert_eq!(mode_rank("bypassPermissions"), 6);
        assert_eq!(mode_rank("keep"), 1000);
    }

    #[test]
    fn a_cap_is_forgiven_its_case_and_spaces() {
        let m = |v: Value| max_mode(&json!({"reply": {"maxMode": v}}));
        assert_eq!(m(json!(" ACCEPTedits ")), "acceptEdits");
        assert_eq!(m(json!("Keep")), "keep");
        assert_eq!(m(json!("weird")), "acceptEdits");
        assert_eq!(m(json!(null)), "keep");
        assert_eq!(max_mode(&json!({})), "keep");
    }
}
