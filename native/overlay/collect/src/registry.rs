//! What runs: ports the "what runs" block of
//! [Invoke-ChatOverlayCycle](src/overlay-data.ps1) (the registry read, the
//! 10 s liveness refresh, `$alive`, `$live`, `$order`, `$held`). The
//! registry's reader and the liveness test ([Read-ChatqSessionRegistry](src/live-chats.ps1),
//! [Test-ChatqSessionAlive](src/live-chats.ps1), [Test-ChatqClaudeProcess](src/watcher.ps1))
//! moved to [chatq_core::live::registry], so chatqd can use them; each is
//! re-exported here at its old path. Pinned by native/vectors/overlay-registry.json.

use crate::sys::procs::is_claude_or_node;
use crate::types::{CiSet, Entry, Proc, Seams, fold};
use chatq_core::json::{ieq, truthy};
use chatq_core::live::registry::ps_double_text;
use chatq_core::time::{Flavour, Zone};
use chrono::{Duration, NaiveDateTime};
use serde_json::Value;
use std::collections::HashMap;

pub use chatq_core::live::registry::{RegistryCache, core_date, is_claude_process, read_registry};

/// Test-ChatqSessionAlive over the pass's `claude*`/`node*` processes: the
/// core's, with the seam and the machine's name taken from [Seams]
/// (`seams.alive` replaces the whole check, as `$script:ChatqAliveSeam` does).
pub fn is_session_alive(
    e: &Entry,
    procs: &HashMap<u32, Proc>,
    zone: Zone,
    seams: &Seams,
    fl: Flavour,
) -> bool {
    chatq_core::live::registry::is_session_alive(
        e,
        procs,
        zone,
        seams.alive.as_deref(),
        &seams.machine,
        fl,
    )
}

/// `$Ctx.Alive`, `$Ctx.PidSig`, `$Ctx.AliveAt`.
#[derive(Clone, Debug, Default)]
pub struct LiveState {
    /// by [Entry::pid_key], folded as a `@{}` key is ([fold])
    pub alive: HashMap<String, bool>,
    pub pid_sig: Option<String>,
    /// local wall-clock time of the last refresh; None is MinValue
    pub alive_at: Option<NaiveDateTime>,
}

impl LiveState {
    /// `$Ctx.Alive[(& $pk $e)]`: a pk missing is not alive.
    pub fn is_alive(&self, e: &Entry) -> bool {
        self.alive.get(&fold(&e.pid_key())) == Some(&true)
    }
}

/// One pass's view of the registry.
#[derive(Clone, Debug, Default)]
pub struct WhatRuns {
    /// `$entries`, in directory order
    pub entries: Vec<Entry>,
    /// `$alive`: alive with a session id, every kind
    pub alive: Vec<Entry>,
    /// `$live`: `$alive` of kind interactive or none
    pub live: Vec<Entry>,
    /// `$order`: `$live` waiting/busy first, then UpdatedAt descending
    pub order: Vec<Entry>,
    /// `$held`: alive sessions not interactive, or not the VS Code panel
    pub held: CiSet,
    /// `"sessions: <message>"` when the read threw
    pub error: Option<String>,
}

/// `[double]$v` of a value read from JSON, None where it throws.
fn ps_double(v: &Value) -> Option<f64> {
    match v {
        Value::Null => Some(0.0),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Some(0.0);
            }
            if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                if h.is_empty() || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                return u64::from_str_radix(h, 16).ok().map(|u| u as i64 as f64);
            }
            ps_double_text(t)
        }
        _ => None,
    }
}

/// `$pk` of every entry, sorted, joined: `$pidSig`.
fn pid_sig(entries: &[Entry]) -> String {
    let mut keys: Vec<String> = entries.iter().map(Entry::pid_key).collect();
    keys.sort();
    keys.join(",")
}

/// The cycle's block: liveness refreshed when the pid set changed or 10 s
/// passed, then `$alive`, `$live`, `$order` and `$held`.
pub fn what_runs(
    st: &mut LiveState,
    read: Result<Vec<Entry>, String>,
    wall_now: NaiveDateTime,
    zone: Zone,
    seams: &Seams,
    fl: Flavour,
) -> WhatRuns {
    let (entries, error) = match read {
        Ok(e) => (e, None),
        Err(m) => (Vec::new(), Some(format!("sessions: {m}"))),
    };
    let sig = pid_sig(&entries);
    let sig_moved = st.pid_sig.as_deref().is_none_or(|p| !ieq(p, &sig));
    // wall-clock time, as PowerShell subtracts it: a clock gone back (the DST
    // fall-back hour too) waits until it catches up
    let due = match st.alive_at {
        None => true,
        Some(at) => wall_now - at >= Duration::seconds(10),
    };
    if sig_moved || due {
        let mut procs = HashMap::new();
        if seams.alive.is_none() {
            for p in (seams.procs)().unwrap_or_default() {
                if is_claude_or_node(&p.name) {
                    procs.insert(p.pid, p);
                }
            }
        }
        let mut alive = HashMap::new();
        for e in &entries {
            alive.insert(
                fold(&e.pid_key()),
                is_session_alive(e, &procs, zone, seams, fl),
            );
        }
        st.alive = alive;
        st.pid_sig = Some(sig);
        st.alive_at = Some(wall_now);
    }
    // every live entry, print mode too; `live` is the interactive ones
    let alive: Vec<Entry> = entries
        .iter()
        .filter(|e| !e.session_id.is_empty() && st.is_alive(e))
        .cloned()
        .collect();
    let live: Vec<Entry> = alive
        .iter()
        .filter(|e| e.kind.is_empty() || ieq(&e.kind, "interactive"))
        .cloned()
        .collect();
    let order = order_of(&live, fl);
    let mut held = CiSet::new();
    for e in &entries {
        if e.session_id.is_empty() || !st.is_alive(e) {
            continue;
        }
        if (!e.kind.is_empty() && !ieq(&e.kind, "interactive"))
            || (!e.entrypoint.is_empty() && !ieq(&e.entrypoint, "claude-vscode"))
        {
            held.insert(e.session_id.clone(), ());
        }
    }
    WhatRuns {
        entries,
        alive,
        live,
        order,
        held,
        error,
    }
}

/// `$order`: Sort-Object by waiting/busy first, then `[double]UpdatedAt`
/// descending (a falsy one 0; one that throws is `$null`, which
/// LanguagePrimitives.Compare puts above a number below 0 and below any
/// other). Sort-Object is not stable: it is List.Sort, whose algorithm is
/// the edition's own ([ps_sort]).
fn order_of(live: &[Entry], fl: Flavour) -> Vec<Entry> {
    let mut keyed: Vec<(i32, Option<f64>, &Entry)> = live
        .iter()
        .map(|e| {
            let urgent = i32::from(!(ieq(&e.status, "waiting") || ieq(&e.status, "busy")));
            let at = match &e.updated_at {
                Some(v) if truthy(Some(v)) => ps_double(v),
                _ => Some(0.0),
            };
            (urgent, at, e)
        })
        .collect();
    ps_sort(&mut keyed, fl, |x, y| {
        let first = x.0.cmp(&y.0) as i32;
        if first != 0 {
            return first;
        }
        -ps_compare(x.1, y.1)
    });
    keyed.into_iter().map(|(_, _, e)| e.clone()).collect()
}

/// LanguagePrimitives.Compare of two `[double]`s or `$null`s: `$null` is
/// below a number at or above 0 and above one below it.
fn ps_compare(x: Option<f64>, y: Option<f64>) -> i32 {
    match (x, y) {
        (Some(p), Some(q)) => p.partial_cmp(&q).map_or(0, |o| o as i32),
        (Some(p), None) => {
            if p >= 0.0 {
                1
            } else {
                -1
            }
        }
        (None, Some(q)) => {
            if q >= 0.0 {
                -1
            } else {
                1
            }
        }
        (None, None) => 0,
    }
}

/// `List<T>.Sort(comparer)` as each edition's .NET runs it: 5.1 the .NET
/// Framework's legacy depth-limited quicksort (powershell.exe targets a
/// framework before 4.5), pwsh 7 .NET's introsort. Neither is stable, and
/// they place equal keys differently.
/// Deferred: DEFERRED.md "The transcript readers' copies kept apart"
fn ps_sort<T>(v: &mut [T], fl: Flavour, cmp: impl Fn(&T, &T) -> i32) {
    if v.len() < 2 {
        return;
    }
    match fl {
        Flavour::Desktop => {
            let hi = v.len() - 1;
            legacy_quick(v, 0, hi as isize, &cmp, 32);
        }
        Flavour::Core => {
            let depth = 2 * (v.len().ilog2() as i32 + 1);
            intro(v, depth, &cmp);
        }
    }
}

fn swap_if_greater<T>(v: &mut [T], cmp: &impl Fn(&T, &T) -> i32, a: usize, b: usize) {
    if a != b && cmp(&v[a], &v[b]) > 0 {
        v.swap(a, b);
    }
}

/// .NET Framework `ArraySortHelper<T>.DepthLimitedQuickSort`.
fn legacy_quick<T>(
    v: &mut [T],
    mut left: isize,
    mut right: isize,
    cmp: &impl Fn(&T, &T) -> i32,
    mut depth: i32,
) {
    loop {
        if depth == 0 {
            heap_sort(&mut v[left as usize..=right as usize], cmp);
            return;
        }
        let mut i = left;
        let mut j = right;
        let middle = i + ((j - i) >> 1);
        swap_if_greater(v, cmp, i as usize, middle as usize);
        swap_if_greater(v, cmp, i as usize, j as usize);
        swap_if_greater(v, cmp, middle as usize, j as usize);
        let x = middle as usize;
        // the pivot is a copy in .NET; here an index whose item the swaps
        // below may move, so it is tracked
        let mut px = x;
        loop {
            while cmp(&v[i as usize], &v[px]) < 0 {
                i += 1;
            }
            while cmp(&v[px], &v[j as usize]) < 0 {
                j -= 1;
            }
            if i > j {
                break;
            }
            if i < j {
                v.swap(i as usize, j as usize);
                if px == i as usize {
                    px = j as usize;
                } else if px == j as usize {
                    px = i as usize;
                }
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
                legacy_quick(v, left, j, cmp, depth);
            }
            left = i;
        } else {
            if i < right {
                legacy_quick(v, i, right, cmp, depth);
            }
            right = j;
        }
        if left >= right {
            return;
        }
    }
}

/// .NET `ArraySortHelper<T>.IntroSort`.
fn intro<T>(v: &mut [T], mut depth: i32, cmp: &impl Fn(&T, &T) -> i32) {
    let mut size = v.len();
    while size > 1 {
        if size <= 16 {
            match size {
                2 => swap_if_greater(v, cmp, 0, 1),
                3 => {
                    swap_if_greater(v, cmp, 0, 1);
                    swap_if_greater(v, cmp, 0, 2);
                    swap_if_greater(v, cmp, 1, 2);
                }
                _ => insertion_sort(&mut v[..size], cmp),
            }
            return;
        }
        if depth == 0 {
            heap_sort(&mut v[..size], cmp);
            return;
        }
        depth -= 1;
        let p = pick_pivot_and_partition(&mut v[..size], cmp);
        intro(&mut v[p + 1..size], depth, cmp);
        size = p;
    }
}

fn insertion_sort<T>(v: &mut [T], cmp: &impl Fn(&T, &T) -> i32) {
    for i in 0..v.len() - 1 {
        let mut j = i as isize;
        // t = v[i + 1], carried down as .NET moves the others up
        while j >= 0 && cmp(&v[j as usize + 1], &v[j as usize]) < 0 {
            v.swap(j as usize + 1, j as usize);
            j -= 1;
        }
    }
}

fn pick_pivot_and_partition<T>(v: &mut [T], cmp: &impl Fn(&T, &T) -> i32) -> usize {
    let hi = v.len() - 1;
    let middle = hi >> 1;
    swap_if_greater(v, cmp, 0, middle);
    swap_if_greater(v, cmp, 0, hi);
    swap_if_greater(v, cmp, middle, hi);
    v.swap(middle, hi - 1);
    // the pivot now sits at hi - 1, which the scans below never swap
    let pivot = hi - 1;
    let mut left = 0usize;
    let mut right = hi - 1;
    while left < right {
        left += 1;
        while cmp(&v[left], &v[pivot]) < 0 {
            left += 1;
        }
        right -= 1;
        while cmp(&v[pivot], &v[right]) < 0 {
            right -= 1;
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

fn heap_sort<T>(v: &mut [T], cmp: &impl Fn(&T, &T) -> i32) {
    let n = v.len();
    for i in (1..=n >> 1).rev() {
        down_heap(v, i, n, cmp);
    }
    for i in (2..=n).rev() {
        v.swap(0, i - 1);
        down_heap(v, 1, i - 1, cmp);
    }
}

fn down_heap<T>(v: &mut [T], mut i: usize, n: usize, cmp: &impl Fn(&T, &T) -> i32) {
    // d = v[i - 1], carried down as .NET moves the children up
    while i <= n >> 1 {
        let mut child = 2 * i;
        if child < n && cmp(&v[child - 1], &v[child]) < 0 {
            child += 1;
        }
        if cmp(&v[i - 1], &v[child - 1]) >= 0 {
            break;
        }
        v.swap(i - 1, child - 1);
        i = child;
    }
}
