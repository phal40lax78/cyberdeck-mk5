//! native/vectors/overlay-unlisted.json (tests/vectors/overlay-unlisted.ps1):
//! the head check of the chip's native open, as PowerShell does it and the
//! overlay does it itself ([chatq_overlay_collect::unlisted]).
//!
//! The Rust replays Windows PowerShell 5.1 (spec D3): every case is checked
//! against the Desktop answer, and against pwsh 7's too where it is the same.
//! A case's file is made under a folder of its own in CARGO_TARGET_TMPDIR from
//! the case's parts, as the generator makes it.

mod common;

use chatq_core::time::Flavour;
use chatq_overlay_collect::unlisted::{
    Unlisted, entrypoint_in, head_tail, json_string_at, unlisted_why,
};
use common::{Case, Report, hex, load};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

fn has(v: &Value, k: &str) -> bool {
    v.get(k).is_some_and(|x| !x.is_null())
}

/// Set-NvOverlayUnlistedFile: the case's file, or the path of one that is not
/// there.
fn make(inp: &Value, i: usize) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-unlisted")
        .join(i.to_string());
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    let p = d.join("chat.jsonl");
    if inp["missing"].as_bool() == Some(true) {
        return p;
    }
    let mut b = Vec::new();
    for x in inp["parts"].as_array().into_iter().flatten() {
        if let Some(n) = x.get("fill").and_then(Value::as_u64) {
            b.extend(std::iter::repeat_n(b'x', n as usize));
        } else if has(x, "hex") {
            b.extend(hex(s(&x["hex"])));
        } else {
            b.extend(s(&x["text"]).as_bytes());
        }
    }
    fs::write(&p, b).unwrap();
    p
}

/// Get-NvOverlayUnlistedEnds: the first and last 16 chars, whole when shorter.
fn ends(t: &str) -> (String, String) {
    let c: Vec<char> = t.chars().collect();
    let n = c.len().min(16);
    (c[..n].iter().collect(), c[c.len() - n..].iter().collect())
}

fn why(u: Unlisted) -> &'static str {
    match u {
        Unlisted::Listed => "",
        Unlisted::Head => "head",
        Unlisted::Tail => "tail",
    }
}

fn run(case: &Case, i: usize) -> Value {
    let inp = &case.input;
    match s(&inp["kind"]) {
        "jsonAt" => {
            let at = inp["from"].as_u64().unwrap() as usize;
            json!(json_string_at(s(&inp["text"]), at))
        }
        "entrypoint" => json!(entrypoint_in(
            s(&inp["text"]),
            inp["last"].as_bool().unwrap()
        )),
        "why" => json!(why(unlisted_why(s(&inp["head"]), s(&inp["tail"])))),
        "headTail" => {
            let Some(h) = head_tail(&make(inp, i)) else {
                return Value::Null;
            };
            if inp["whyOnly"].as_bool() == Some(true) {
                return json!({ "length": h.len, "why": why(unlisted_why(&h.head, &h.tail)) });
            }
            let (first, _) = ends(&h.head);
            let (_, last) = ends(&h.tail);
            json!({
                "length": h.len,
                "headLen": h.head.encode_utf16().count(),
                "tailLen": h.tail.encode_utf16().count(),
                "headFirst": first,
                "tailLast": last,
            })
        }
        k => panic!("{}: a kind '{k}'", case.name),
    }
}

#[test]
fn overlay_unlisted_matches_powershell() {
    let mut rep = Report::new("overlay-unlisted");
    for (i, case) in load("overlay-unlisted").iter().enumerate() {
        let got = run(case, i);
        rep.check(case, Flavour::Desktop, &got);
        if case.same_for_both() {
            rep.check(case, Flavour::Core, &got);
        }
    }
    rep.finish();
}
