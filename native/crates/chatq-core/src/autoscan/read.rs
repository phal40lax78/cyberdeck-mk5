//! What the auto scan reads that the rest of the core does not: the transcript
//! text readers the collector's [Describe](src/providers.ps1) of a chat uses
//! (over this crate's own [crate::transcript] ones), the sidecar title file,
//! and the sort PowerShell's `Sort-Object` runs.
//!
//! These are the one copy: the overlay collector (a separate workspace that
//! links this crate) re-exports them from its `tail` and `recent` modules
//! under their own names, so the two cannot drift. Public for that reason.
//! Its `recent` module keeps its own, differing, readers of a recent
//! chat's item (pinned by overlay-recent.json); those are not these.

use super::Env;
use crate::json::{self, parse_tolerant_in, ps_dates_in, to_ps_string, truthy};
use crate::time::{Flavour, Instant, Zone};
use crate::transcript::{
    Rec, json_lines_back, kept, lf_back, lf_fwd, like_fold, like_has, member, net_trim, squash,
    step, typed_parts,
};
use crate::utf8::{BOM_WINDOW, Encoding, detect_bom, read_text};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::Value;
use std::cmp::Ordering;
use std::path::Path;

/// The ticks of 1970-01-01.
pub const EPOCH_TICKS: i64 = 621_355_968_000_000_000;

// ---------------------------------------------------------------- text

/// `$Text -like "$needle*"`, for an ASCII needle with no wildcard.
pub fn like_starts(hay: &str, needle: &str, fl: Flavour) -> bool {
    let mut h = hay.chars();
    needle.chars().all(|n| {
        h.next()
            .is_some_and(|c| like_fold(c, fl) == n.to_ascii_lowercase())
    })
}

/// What a culture compare passes over as if it were not there, before or
/// inside the text it looks for: the soft hyphen, the zero-width joiners,
/// the word joiner and the BOM in both; NUL and the zero-width space only
/// in pwsh 7's (the overlay-text vectors).
fn ignorable(c: char, fl: Flavour) -> bool {
    matches!(
        c,
        '\u{AD}' | '\u{200C}' | '\u{200D}' | '\u{2060}' | '\u{FEFF}'
    ) || (fl == Flavour::Core && matches!(c, '\0' | '\u{200B}'))
}

/// A combining mark, which a culture compare takes as part of the
/// character before it (the common combining blocks only).
fn combining(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

/// `$Text.StartsWith($needle)`: a culture compare with case; a combining
/// mark after the match makes another character of its last.
fn culture_starts(text: &str, needle: &str, fl: Flavour) -> bool {
    let mut h = text.chars().filter(|&c| !ignorable(c, fl));
    needle.chars().all(|n| h.next() == Some(n)) && !h.next().is_some_and(combining)
}
/// A whole file as [Read-ChatAllText](src/core.ps1)'s `StreamReader` reads
/// it, where its first bytes are a UTF-16 or UTF-32 mark: the mark dropped
/// and the rest decoded as that mark names. None for any other file, which
/// the caller reads as it always did (a UTF-8 mark and none alike).
pub fn wide_bom_text(bytes: &[u8], fl: Flavour) -> Option<String> {
    let (enc, _) = detect_bom(&bytes[..bytes.len().min(BOM_WINDOW)]);
    (enc != Encoding::Utf8).then(|| read_text(bytes, fl).0)
}
/// `$x -ne 'word'` as an `if` sees it: on a list, the items unlike it.
pub fn ne_word(v: Option<&Value>, word: &str) -> bool {
    match v {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => !json::ieq(s, word),
        // the word made a bool: any non-empty string is $true
        Some(Value::Bool(b)) => !*b,
        Some(Value::Array(a)) => {
            let rest: Vec<Value> = a
                .iter()
                .filter(|x| ne_word(Some(x), word))
                .cloned()
                .collect();
            truthy(Some(&Value::Array(rest)))
        }
        Some(_) => true,
    }
}
/// Test-ChatNoise under the PowerShell `fl`: its `-like` folds case as
/// that edition's does.
pub fn is_noise_in(text: &str, fl: Flavour) -> bool {
    culture_starts(text, "<", fl)
        || culture_starts(text, "Caveat", fl)
        || like_has(text, "system-reminder", fl)
        || like_starts(text, "[Request interrupted", fl)
}
/// Read-ClaudePrompt with pwsh 7's dates made in `zone`.
pub fn read_claude_prompt_in(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    if like_has(line, "\"tool_result\"", fl)
        || like_has(line, "\"isMeta\":true", fl)
        || like_has(line, "system-reminder", fl)
    {
        return None;
    }
    let mut o = Rec::parse(line.as_bytes(), fl, zone)?;
    let v = o.v.clone();
    if ne_word(member(&v, "type").map(|(_, t)| t), "user") {
        return None;
    }
    let (mk, msg) = member(&v, "message")?;
    let (ck, c) = member(msg, "content")?;
    let ptr = format!("{}{}", step(mk), step(ck));
    let c = if o.is_string_at(&ptr, c) {
        c.as_str().unwrap_or_default().to_string()
    } else {
        content_parts(&mut o, &ptr, c)
    };
    if c.is_empty() {
        return None;
    }
    let c = net_trim(&c);
    if is_noise_in(c, fl) {
        return None;
    }
    Some(squash(c))
}
/// `($c | Where-Object { $_.type -eq 'text' } | ForEach-Object { $_.text }) -join ' '`
pub fn content_parts(o: &mut Rec, ptr: &str, c: &Value) -> String {
    typed_parts(o, ptr, c, "text")
}
/// Get-ChatJsonLines under the PowerShell `fl`: its line ends are a culture
/// search (pwsh 7 takes no LF of a CRLF), its skip words `-like`.
pub fn json_lines_in(text: &str, marker: &str, max: usize, fl: Flavour) -> Vec<String> {
    let mut out = Vec::new();
    if text.is_empty() || !text.contains(marker) {
        return out;
    }
    let mut pos = 0;
    while out.len() < max {
        let Some(j) = text[pos..].find(marker).map(|n| pos + n) else {
            break;
        };
        let s = lf_back(text, j).map_or(0, |n| n + 1);
        let e = lf_fwd(text, j).unwrap_or(text.len());
        let line = &text[s..e];
        if kept(line, &SKIP, fl) {
            out.push(line.to_string());
        }
        pos = e + 1;
        if pos >= text.len() {
            break;
        }
    }
    out
}

/// Get-ChatJsonLines' own `-Skip` words.
const SKIP: [&str; 3] = ["\"tool_result\"", "\"isMeta\":true", "system-reminder"];

/// Get-ChatJsonLines `-FromEnd`: the last `max` whole lines holding
/// `marker`, kept in file order, found back from the end.
pub fn json_lines_back_in(text: &str, marker: &str, max: usize, fl: Flavour) -> Vec<String> {
    json_lines_back(text, &[marker], max, &SKIP, fl)
}

/// `*.jsonl`, `Name.Length -eq 42`, `BaseName -match '^[0-9a-fA-F-]{36}$'`.
pub fn is_transcript_name(name: &str) -> bool {
    name.len() == 42
        && name.is_ascii()
        && name[36..].eq_ignore_ascii_case(".jsonl")
        && name[..36]
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// A file time as .NET `DateTime` ticks (UTC).
pub fn ticks_of(t: std::time::SystemTime) -> i64 {
    let hundreds = match t.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => (d.as_nanos() / 100) as i64,
        Err(e) => -((e.duration().as_nanos() / 100) as i64),
    };
    EPOCH_TICKS + hundreds
}

/// The instant of .NET `DateTime` ticks (UTC); [ticks_of] the other way.
pub fn instant_of_ticks(ticks: i64) -> Option<Instant> {
    let h = ticks - EPOCH_TICKS;
    DateTime::<Utc>::from_timestamp(
        h.div_euclid(10_000_000),
        (h.rem_euclid(10_000_000) * 100) as u32,
    )
}
/// A line as `$l | ConvertFrom-Json` gives it: pwsh 7 unrolls a list of one
/// into its item. With the JSON pointers of the strings that edition made
/// `[datetime]`s, and their `.ToString('o')`.
pub struct PsLine {
    pub v: Value,
    base: &'static str,
    dates: Vec<(String, String)>,
}

impl PsLine {
    /// A line as `$l | ConvertFrom-Json` gives it, its `[datetime]`s made at
    /// `zone`'s offset of now (one fixed offset, no per-date DST). None where
    /// that throws; a string led by U+FEFF (a BOM GetString kept) does not
    /// parse in either edition, where the byte parser would strip it.
    pub fn parse(line: &str, fl: Flavour, zone: Zone) -> Option<PsLine> {
        if line.starts_with('\u{FEFF}') {
            return None;
        }
        let b = line.as_bytes();
        let mut v = parse_tolerant_in(b, fl).value?;
        let mut base = "";
        if fl == Flavour::Core
            && let Value::Array(a) = &mut v
            && a.len() == 1
        {
            v = a.pop().unwrap_or(Value::Null);
            base = "/0";
        }
        let off = FixedOffset::east_opt(zone.offset_at(Utc::now()))?;
        let dates = ps_dates_in(b, fl, off);
        Some(PsLine { v, base, dates })
    }

    /// the `[datetime]` at a pointer under the value, as its 'o'
    pub fn date(&self, ptr: &str) -> Option<&str> {
        let full = format!("{}{ptr}", self.base);
        self.dates
            .iter()
            .find(|(p, _)| *p == full)
            .map(|(_, o)| o.as_str())
    }

    /// `[string]$v` of the value at `ptr`: a `[datetime]` as
    /// InvariantCulture writes it, `MM/dd/yyyy HH:mm:ss`
    pub fn text(&self, ptr: &str, v: &Value) -> String {
        match self.date(ptr) {
            Some(o) if o.len() >= 19 => {
                format!("{}/{}/{} {}", &o[5..7], &o[8..10], &o[0..4], &o[11..19])
            }
            _ => to_ps_string(Some(v)),
        }
    }
}
/// [sidecar_raw_in] with the scan's `env`.
pub(crate) fn sidecar_raw(path: &Path, sid: &str, env: &Env) -> Option<(String, bool)> {
    sidecar_raw_in(path, sid, env.fl, env.zone)
}

/// The rename the panel writes beside the transcript,
/// `<dir>/<sid>/custom-title.json`: `[string](... | ConvertFrom-Json).customTitle`,
/// and whether `if ($title)` takes what it read (a `0`, a `false` or an empty
/// list is none). None for any error. Takes only the edition and zone it
/// reads, so the overlay collector's own `Env` can call it too.
pub fn sidecar_raw_in(path: &Path, sid: &str, fl: Flavour, zone: Zone) -> Option<(String, bool)> {
    let side = path.parent()?.join(sid).join("custom-title.json");
    if !side.exists() {
        return None;
    }
    let bytes = std::fs::read(&side).ok()?;
    let v = parse_tolerant_in(&bytes, fl).value?;
    let off = FixedOffset::east_opt(zone.offset_at(Utc::now()))?;
    let dates = ps_dates_in(&bytes, fl, off);
    let line = PsLine { v, base: "", dates };
    // [json::get], with the name as the file spells it
    let one = |base: &str, o: &Value| -> Option<(String, Value)> {
        member(o, "customTitle").map(|(k, v)| (format!("{base}{}", step(k)), v.clone()))
    };
    // `.customTitle` of a list: each item's, by member enumeration
    let found: Vec<(String, Value)> = match &line.v {
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, o)| one(&format!("/{i}"), o).unwrap_or((String::new(), Value::Null)))
            .collect(),
        o => one("", o).into_iter().collect(),
    };
    let (s, truthy) = match found.as_slice() {
        [] => (String::new(), false),
        [(p, v)] => (line.text(p, v), line.date(p).is_some() || truthy(Some(v))),
        many => (
            many.iter()
                .map(|(p, v)| line.text(p, v))
                .collect::<Vec<_>>()
                .join(" "),
            true,
        ),
    };
    Some((s, truthy))
}
// ---------------------------------------------------------------- sorting

/// `[Array]::Sort` and `List.Sort` as each edition's .NET runs them. pwsh 7:
/// the introsort. Windows PowerShell 5.1: powershell.exe names no target
/// framework, so .NET Framework keeps its 4.0 sort, the depth-limited
/// quicksort (native TrySZSort's for `[int64[]]` keys alike) - ties come out
/// in another order, as the vectors' tied cases show.
pub fn ps_sort<T: Clone>(v: &mut [T], fl: Flavour, cmp: &dyn Fn(&T, &T) -> Ordering) {
    match fl {
        Flavour::Core => intro_sort(v, cmp),
        Flavour::Desktop => {
            if v.len() > 1 {
                quick(v, 0, v.len() as isize - 1, 32, cmp);
            }
        }
    }
}

/// .NET Framework's `ArraySortHelper.DepthLimitedQuickSort` over
/// `left..=right`.
fn quick<T: Clone>(
    v: &mut [T],
    mut left: isize,
    mut right: isize,
    mut depth: u32,
    cmp: &dyn Fn(&T, &T) -> Ordering,
) {
    loop {
        if depth == 0 {
            heap_sort(&mut v[left as usize..=right as usize], cmp);
            return;
        }
        let (mut i, mut j) = (left, right);
        let mid = i + ((j - i) >> 1);
        swap_if_greater(v, i as usize, mid as usize, cmp);
        swap_if_greater(v, i as usize, j as usize, cmp);
        swap_if_greater(v, mid as usize, j as usize, cmp);
        let x = v[mid as usize].clone();
        loop {
            while cmp(&v[i as usize], &x) == Ordering::Less {
                i += 1;
            }
            while cmp(&x, &v[j as usize]) == Ordering::Less {
                j -= 1;
            }
            if i > j {
                break;
            }
            if i < j {
                v.swap(i as usize, j as usize);
            }
            i += 1;
            j -= 1;
            if i > j {
                break;
            }
        }
        depth -= 1;
        if j - left <= right - i {
            if left < j {
                quick(v, left, j, depth, cmp);
            }
            left = i;
        } else {
            if i < right {
                quick(v, i, right, depth, cmp);
            }
            right = j;
        }
        if left >= right {
            return;
        }
    }
}

/// .NET's `ArraySortHelper` introsort (.NET Core's `List.Sort` and
/// `[Array]::Sort` of keys and items): insertion sort at 16 or fewer, a
/// median-of-three quicksort above, a heap sort past `2 * (log2 n + 1)`
/// levels. Not stable, and ties come out where .NET leaves them.
fn intro_sort<T: Clone>(v: &mut [T], cmp: &dyn Fn(&T, &T) -> Ordering) {
    if v.len() < 2 {
        return;
    }
    let depth = 2 * (v.len().ilog2() as usize + 1);
    intro(v, depth, cmp);
}

fn intro<T: Clone>(v: &mut [T], mut depth: usize, cmp: &dyn Fn(&T, &T) -> Ordering) {
    let mut size = v.len();
    while size > 1 {
        if size <= 16 {
            if size == 2 {
                swap_if_greater(v, 0, 1, cmp);
                return;
            }
            if size == 3 {
                swap_if_greater(v, 0, 1, cmp);
                swap_if_greater(v, 0, 2, cmp);
                swap_if_greater(v, 1, 2, cmp);
                return;
            }
            insertion(&mut v[..size], cmp);
            return;
        }
        if depth == 0 {
            heap_sort(&mut v[..size], cmp);
            return;
        }
        depth -= 1;
        let p = partition(&mut v[..size], cmp);
        intro(&mut v[p + 1..size], depth, cmp);
        size = p;
    }
}

fn swap_if_greater<T>(v: &mut [T], i: usize, j: usize, cmp: &dyn Fn(&T, &T) -> Ordering) {
    if i != j && cmp(&v[i], &v[j]) == Ordering::Greater {
        v.swap(i, j);
    }
}

fn partition<T: Clone>(v: &mut [T], cmp: &dyn Fn(&T, &T) -> Ordering) -> usize {
    let hi = v.len() - 1;
    let mid = hi >> 1;
    swap_if_greater(v, 0, mid, cmp);
    swap_if_greater(v, 0, hi, cmp);
    swap_if_greater(v, mid, hi, cmp);
    let pivot = v[mid].clone();
    v.swap(mid, hi - 1);
    let (mut left, mut right) = (0, hi - 1);
    while left < right {
        loop {
            left += 1;
            if cmp(&v[left], &pivot) != Ordering::Less {
                break;
            }
        }
        loop {
            right -= 1;
            if cmp(&pivot, &v[right]) != Ordering::Less {
                break;
            }
        }
        if left >= right {
            break;
        }
        v.swap(left, right);
    }
    if left != hi - 1 {
        v.swap(left, hi - 1);
    }
    left
}

fn insertion<T: Clone>(v: &mut [T], cmp: &dyn Fn(&T, &T) -> Ordering) {
    for i in 0..v.len() - 1 {
        let t = v[i + 1].clone();
        let mut j = i as isize;
        while j >= 0 && cmp(&t, &v[j as usize]) == Ordering::Less {
            v[(j + 1) as usize] = v[j as usize].clone();
            j -= 1;
        }
        v[(j + 1) as usize] = t;
    }
}

fn heap_sort<T: Clone>(v: &mut [T], cmp: &dyn Fn(&T, &T) -> Ordering) {
    let n = v.len();
    for i in (1..=n >> 1).rev() {
        down_heap(v, i, n, cmp);
    }
    for i in (2..=n).rev() {
        v.swap(0, i - 1);
        down_heap(v, 1, i - 1, cmp);
    }
}

fn down_heap<T: Clone>(v: &mut [T], mut i: usize, n: usize, cmp: &dyn Fn(&T, &T) -> Ordering) {
    let d = v[i - 1].clone();
    while i <= n >> 1 {
        let mut child = 2 * i;
        if child < n && cmp(&v[child - 1], &v[child]) == Ordering::Less {
            child += 1;
        }
        if cmp(&d, &v[child - 1]) != Ordering::Less {
            break;
        }
        v[i - 1] = v[child - 1].clone();
        i = child;
    }
    v[i - 1] = d;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_introsort_sorts() {
        for n in [0usize, 1, 2, 3, 5, 16, 17, 40, 300] {
            let mut v: Vec<i64> = (0..n as i64).map(|i| (i * 7919) % 101).collect();
            intro_sort(&mut v, &|a, b| a.cmp(b));
            assert!(v.windows(2).all(|w| w[0] <= w[1]), "{n}");
            let mut h = v.clone();
            h.reverse();
            heap_sort(&mut h, &|a, b| a.cmp(b));
            assert_eq!(h, v);
            let mut q: Vec<i64> = (0..n as i64).map(|i| (i * 7919) % 101).collect();
            ps_sort(&mut q, Flavour::Desktop, &|a, b| a.cmp(b));
            assert_eq!(q, v, "{n}");
        }
    }
}
