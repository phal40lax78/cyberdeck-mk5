//! The job store as [Get-ChatqJobs](src/queue.ps1) reads it: every job file
//! in the queue folder, in the one queue order (SPEC 2.4), and the lane a
//! job's limits apply to ([Get-ChatqLane](src/watcher.ps1)). Vector:
//! native/vectors/jobs-order.json. And the two writes chatqd makes to a job
//! file (SPEC 2.4): the `-Now` wake's ([clear_defer]) and a failed pick's
//! ([fail_job]).

use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use crate::{fsx, json, log};
use chrono::{NaiveDate, NaiveDateTime};
use serde_json::Value;
use std::cmp::{Ordering, Reverse};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The files [Get-ChatqJobs](src/queue.ps1) reads,
/// `Get-ChildItem <queue> -Filter *.json -File`, in the order Windows
/// PowerShell 5.1 lists them: NTFS's, by name with case folded. pwsh 7 sorts
/// by the culture's collation instead, which agrees for the names chatq
/// gives jobs. The order matters: it is the order ties keep, or lose, in
/// [order_jobs].
/// Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
pub fn job_files(queue_dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(queue_dir) else {
        return Vec::new();
    };
    let mut files: Vec<(Vec<u16>, PathBuf)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.to_ascii_lowercase()
                .ends_with(".json")
                .then(|| (n.to_uppercase().encode_utf16().collect(), e.path()))
        })
        .collect();
    files.sort();
    files.into_iter().map(|(_, p)| p).collect()
}

/// Every job [Get-ChatqJobs](src/queue.ps1) finds, in [job_files]' order and
/// not yet sorted ([get_jobs] sorts). A file holding an object with an id is
/// one job; a file holding an array is as Read-ChatqJson's `return` hands it
/// on (see `jobs_of`); a file that does not parse is left out, as
/// Read-ChatqJson's $null is. Each file is read as the PowerShell `fl` reads
/// it.
pub fn read_jobs(queue_dir: &Path, fl: Flavour) -> Vec<Value> {
    job_files(queue_dir)
        .iter()
        .filter_map(|p| crate::fsx::read_json(p, fl))
        .flat_map(jobs_of)
        .collect()
}

/// [Get-ChatqJobs](src/queue.ps1): [read_jobs] in the queue order
/// ([order_jobs]), a zoneless date read in `zone` as pwsh 7 reads it.
pub fn get_jobs(queue_dir: &Path, fl: Flavour, zone: Zone) -> Vec<Value> {
    order_jobs(read_jobs(queue_dir, fl), fl, zone)
}

/// What `if ($j -and $j.id) { $j }` passes on of one parsed file. A
/// top-level array arrives unrolled: none of it when empty, its one element
/// when it has one, else the array, whose `.id` is PowerShell's member
/// enumeration (`member_ids`) and whose elements all go on, id or not -
/// Sort-Object then drops a $null.
fn jobs_of(v: Value) -> Vec<Value> {
    let j = match v {
        Value::Array(mut a) if a.len() < 2 => match a.pop() {
            Some(one) => one,
            None => return Vec::new(),
        },
        v => v,
    };
    if !json::truthy(Some(&j)) {
        return Vec::new();
    }
    match j {
        Value::Array(items) => {
            let mut ids = Vec::new();
            member_ids(&items, &mut ids);
            let kept = match ids.len() {
                0 => false,
                1 => json::truthy(ids.first()),
                _ => true,
            };
            if kept {
                items.into_iter().filter(|x| !x.is_null()).collect()
            } else {
                Vec::new()
            }
        }
        j if json::truthy(json::get(Some(&j), "id")) => vec![j],
        _ => Vec::new(),
    }
}

/// `$array.id`: each object's id, an array id spread out, an object with
/// none giving $null; a nested array looked into; anything else giving
/// nothing.
fn member_ids(items: &[Value], out: &mut Vec<Value>) {
    for e in items {
        match e {
            Value::Object(_) => match json::get(Some(e), "id") {
                Some(Value::Array(a)) => out.extend(a.iter().cloned()),
                Some(v) => out.push(v.clone()),
                None => out.push(Value::Null),
            },
            Value::Array(a) => member_ids(a, out),
            _ => {}
        }
    }
}

/// The four keys of Get-ChatqJobs' `Sort-Object`, compared in turn.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// 0 put first, 1 a continue (`kind` or `rule`), 2 the rest
    group: u8,
    /// the `first` date, latest ahead
    first: Reverse<NaiveDateTime>,
    /// the `createdAt` date
    created: NaiveDateTime,
    /// `[int]seq` ranked as PowerShell compares it with the $null of a
    /// conversion that threw: below 0, above every negative number
    seq: i64,
}

/// `$job.kind -eq 'continue'` as an `if` sees it, in [Get-ChatqJobs](src/queue.ps1)'s
/// order and [Write-ChatqBoard](src/alerts.ps1)'s texts: the word in any
/// case, `$true` (the word converts to it), or an array holding either.
pub fn is_continue(v: Option<&Value>) -> bool {
    fn one(x: &Value) -> bool {
        match x {
            Value::String(s) => json::ieq(s, "continue"),
            Value::Bool(b) => *b,
            _ => false,
        }
    }
    match v {
        Some(Value::Array(a)) => a.iter().any(one),
        Some(x) => one(x),
        None => false,
    }
}

fn key_of(j: &Value, fl: Flavour, zone: Zone, zero: NaiveDateTime) -> Key {
    let get = |name| json::get(Some(j), name);
    // ConvertTo-ChatqDate, then `if ($d) { $d } else { $zero }`: a time as
    // its local wall-clock ticks, which is what DateTime compares
    let wall = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .and_then(|s| parse_stamp_in(s, fl, zone))
            .map_or(zero, |t| zone.wall(t))
    };
    let group = if json::truthy(get("first")) {
        0
    } else if is_continue(get("kind")) || json::ieq(&json::to_ps_string(get("rule")), "restart") {
        1
    } else {
        2
    };
    Key {
        group,
        first: Reverse(wall(get("first"))),
        created: wall(get("createdAt")),
        seq: ps_int(get("seq"), fl).map_or(-1, |n| 2 * i64::from(n)),
    }
}

/// The order of [Get-ChatqJobs](src/queue.ps1)'s `Sort-Object`: put first
/// (latest `first` ahead), then the continues, then the rest, each oldest
/// `createdAt` first, then by `[int]seq`. Not stable: jobs whose four keys
/// tie come out as .NET's unstable sort leaves them, which differs by
/// PowerShell - 5.1's depth-limited quicksort, which swaps even two equal
/// jobs, and pwsh 7's introsort, stable only up to 16 jobs - so both are
/// done here as each does them.
pub fn order_jobs(jobs: Vec<Value>, fl: Flavour, zone: Zone) -> Vec<Value> {
    let zero = NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("DateTime.MinValue");
    let keys: Vec<Key> = jobs.iter().map(|j| key_of(j, fl, zone, zero)).collect();
    let cmp = |a: usize, b: usize| keys[a].cmp(&keys[b]);
    let mut idx: Vec<usize> = (0..jobs.len()).collect();
    sort_as(fl, &mut idx, &cmp);
    let mut slots: Vec<Option<Value>> = jobs.into_iter().map(Some).collect();
    idx.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// `List<T>.Sort(IComparer<T>)` as each PowerShell's .NET does it.
fn sort_as(fl: Flavour, k: &mut [usize], c: &dyn Fn(usize, usize) -> Ordering) {
    let n = k.len();
    if n < 2 {
        return;
    }
    match fl {
        // .NET Framework's ArraySortHelper for an app that targets 4.0, as
        // powershell.exe does: depth 32, then heapsort
        Flavour::Desktop => quick_sort(k, 0, n as isize - 1, 32, c),
        Flavour::Core => intro_sort(k, 2 * (n.ilog2() + 1), c),
    }
}

fn swap_if_greater(k: &mut [usize], a: usize, b: usize, c: &dyn Fn(usize, usize) -> Ordering) {
    if a != b && c(k[a], k[b]) == Ordering::Greater {
        k.swap(a, b);
    }
}

/// .NET Framework's DepthLimitedQuickSort over `k[left..=right]`.
fn quick_sort(
    k: &mut [usize],
    mut left: isize,
    mut right: isize,
    mut depth: u32,
    c: &dyn Fn(usize, usize) -> Ordering,
) {
    loop {
        if depth == 0 {
            heap_sort(&mut k[left as usize..=right as usize], c);
            return;
        }
        let (mut i, mut j) = (left, right);
        let middle = i + ((j - i) >> 1);
        swap_if_greater(k, i as usize, middle as usize, c);
        swap_if_greater(k, i as usize, j as usize, c);
        swap_if_greater(k, middle as usize, j as usize, c);
        let x = k[middle as usize];
        loop {
            while c(k[i as usize], x) == Ordering::Less {
                i += 1;
            }
            while c(x, k[j as usize]) == Ordering::Less {
                j -= 1;
            }
            if i > j {
                break;
            }
            if i < j {
                k.swap(i as usize, j as usize);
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
                quick_sort(k, left, j, depth, c);
            }
            left = i;
        } else {
            if i < right {
                quick_sort(k, i, right, depth, c);
            }
            right = j;
        }
        if left >= right {
            return;
        }
    }
}

/// .NET's IntroSort, as pwsh 7 runs on it.
fn intro_sort(k: &mut [usize], mut depth: u32, c: &dyn Fn(usize, usize) -> Ordering) {
    let mut size = k.len();
    while size > 1 {
        if size <= 16 {
            match size {
                2 => swap_if_greater(k, 0, 1, c),
                3 => {
                    swap_if_greater(k, 0, 1, c);
                    swap_if_greater(k, 0, 2, c);
                    swap_if_greater(k, 1, 2, c);
                }
                _ => insertion_sort(&mut k[..size], c),
            }
            return;
        }
        if depth == 0 {
            heap_sort(&mut k[..size], c);
            return;
        }
        depth -= 1;
        let p = partition(&mut k[..size], c);
        intro_sort(&mut k[p + 1..size], depth, c);
        size = p;
    }
}

/// IntroSort's PickPivotAndPartition: median of three, the pivot parked at
/// `hi - 1`.
fn partition(k: &mut [usize], c: &dyn Fn(usize, usize) -> Ordering) -> usize {
    let hi = k.len() - 1;
    let middle = hi >> 1;
    swap_if_greater(k, 0, middle, c);
    swap_if_greater(k, 0, hi, c);
    swap_if_greater(k, middle, hi, c);
    let pivot = k[middle];
    k.swap(middle, hi - 1);
    let (mut left, mut right) = (0, hi - 1);
    while left < right {
        left += 1;
        while c(k[left], pivot) == Ordering::Less {
            left += 1;
        }
        right -= 1;
        while c(pivot, k[right]) == Ordering::Less {
            right -= 1;
        }
        if left >= right {
            break;
        }
        k.swap(left, right);
    }
    if left != hi - 1 {
        k.swap(left, hi - 1);
    }
    left
}

fn insertion_sort(k: &mut [usize], c: &dyn Fn(usize, usize) -> Ordering) {
    for i in 0..k.len() - 1 {
        let t = k[i + 1];
        let mut j = i as isize;
        while j >= 0 && c(t, k[j as usize]) == Ordering::Less {
            k[j as usize + 1] = k[j as usize];
            j -= 1;
        }
        k[(j + 1) as usize] = t;
    }
}

/// The heapsort both .NETs fall back on.
fn heap_sort(k: &mut [usize], c: &dyn Fn(usize, usize) -> Ordering) {
    let n = k.len();
    for i in (1..=n / 2).rev() {
        down_heap(k, i, n, c);
    }
    for i in (2..=n).rev() {
        k.swap(0, i - 1);
        down_heap(k, 1, i - 1, c);
    }
}

fn down_heap(k: &mut [usize], mut i: usize, n: usize, c: &dyn Fn(usize, usize) -> Ordering) {
    let d = k[i - 1];
    while i <= n / 2 {
        let mut child = 2 * i;
        if child < n && c(k[child - 1], k[child]) == Ordering::Less {
            child += 1;
        }
        if c(d, k[child - 1]) != Ordering::Less {
            break;
        }
        k[i - 1] = k[child - 1];
        i = child;
    }
    k[i - 1] = d;
}

/// `[int]$x` on a value read from JSON, as [Get-ChatqJobs](src/queue.ps1)
/// ranks `seq` and [Restore-ChatqWatchState](src/watcher.ps1) reads
/// `attempts`, or None where the conversion throws: $null is 0, a bool 0 or 1, a fraction rounds half to even, a
/// string is read as an integer, `0x` hex, or a number with `,` separators,
/// a fraction or an exponent, and arrays and objects never convert. Only
/// pwsh 7 reads a blank string as 0; its other extras ('1kb', '0b101',
/// '5d', '-0x10') are not taken.
/// Deferred: DEFERRED.md "Numbers as a JSON read holds them"
pub fn ps_int(v: Option<&Value>, fl: Flavour) -> Option<i32> {
    match v {
        None | Some(Value::Null) => Some(0),
        Some(Value::Bool(b)) => Some(i32::from(*b)),
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => i32::try_from(i).ok(),
            None => n.as_f64().and_then(round_to_int),
        },
        Some(Value::String(s)) => str_to_int(s, fl),
        Some(_) => None,
    }
}

/// `Convert.ToInt32(double)`: half to even, and out of range throws.
fn round_to_int(f: f64) -> Option<i32> {
    let r = f.round_ties_even();
    (r >= f64::from(i32::MIN) && r <= f64::from(i32::MAX)).then_some(r as i32)
}

fn str_to_int(s: &str, fl: Flavour) -> Option<i32> {
    if s.is_empty() {
        return Some(0);
    }
    let t = s.trim();
    if t.is_empty() {
        return (fl == Flavour::Core).then_some(0);
    }
    if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        if h.is_empty() || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        // Convert.ToInt32(h, 16): eight digits wrap into the negatives
        return u32::from_str_radix(h, 16).ok().map(|u| u as i32);
    }
    if let Ok(i) = t.parse::<i64>() {
        return i32::try_from(i).ok();
    }
    float_text(t)?.parse::<f64>().ok().and_then(round_to_int)
}

/// A number as `[double]` reads one - sign, digits with `,` separators,
/// fraction, exponent - with the separators dropped; None for anything else.
fn float_text(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let mut i = 0;
    let mut out = String::new();
    let mut digits = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        out.push(b[i] as char);
        i += 1;
    }
    if i < b.len() && b[i].is_ascii_digit() {
        while i < b.len() && (b[i].is_ascii_digit() || b[i] == b',') {
            if b[i] != b',' {
                out.push(b[i] as char);
                digits += 1;
            }
            i += 1;
        }
    }
    if i < b.len() && b[i] == b'.' {
        out.push('.');
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            out.push(b[i] as char);
            digits += 1;
            i += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        out.push('e');
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            out.push(b[i] as char);
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            out.push(b[i] as char);
            i += 1;
        }
        if i == start {
            return None;
        }
    }
    (i == b.len()).then_some(out)
}

/// [Get-ChatqLane](src/watcher.ps1): what a limit or an overload applies
/// to - the provider, or `provider|home` when the job names a home - each
/// part as PowerShell makes a string of it.
pub fn lane(job: &Value) -> String {
    let provider = json::to_ps_string(json::get(Some(job), "provider"));
    let home = json::get(Some(job), "home");
    if json::truthy(home) {
        format!("{provider}|{}", json::to_ps_string(home))
    } else {
        provider
    }
}

/// `$job.state -in <states>`, as [Invoke-ChatqJob](src/watcher.ps1) and
/// [Invoke-ChatqWatchLoop](src/watcher.ps1) test a job: case-blind as `-in`
/// is.
pub fn state_in(job: &Value, states: &[&str]) -> bool {
    states
        .iter()
        .any(|s| json::eq_str(json::get(Some(job), "state"), s))
}

/// Any job `queued`: [Invoke-ChatqWatchLoop](src/watcher.ps1)'s `$queued`,
/// `Get-ChatqJobs | Where-Object { $_.state -eq 'queued' }`, not empty.
pub fn any_queued(jobs: &[Value]) -> bool {
    jobs.iter().any(|j| state_in(j, &["queued"]))
}

/// `$j.id` as a string puts it.
fn id_of(job: &Value) -> String {
    json::to_ps_string(json::get(Some(job), "id"))
}

/// [Find-ChatqJob](src/queue.ps1) `-Exact` over `jobs`: the one job whose id
/// is `id` trimmed, a leading `#` taken off, as `-eq` compares; None when no
/// job's is, or more than one's.
pub fn find_exact<'a>(jobs: &'a [Value], id: &str) -> Option<&'a Value> {
    let r = id.trim().trim_start_matches('#');
    if r.is_empty() {
        return None;
    }
    let mut hits = jobs.iter().filter(|j| json::ieq(&id_of(j), r));
    match (hits.next(), hits.next()) {
        (Some(j), None) => Some(j),
        _ => None,
    }
}

/// [Test-ChatqJobFound](src/watcher.ps1): whether `job`'s own id finds it
/// in `jobs`, the whole queue, as the pick will look for it. No when a
/// second job file holds the same id, or the id is blank or finds another
/// job: the pick would find nothing every pass, with no wait between.
pub fn found_by_id(jobs: &[Value], job: &Value) -> bool {
    let id = id_of(job);
    find_exact(jobs, &id).is_some_and(|f| json::ieq(&id_of(f), &id))
}

/// [Get-ChatqJobFiles](src/queue.ps1): the names of the job files holding a
/// job with this id, as `-eq` compares one, in [job_files]' order.
pub fn files_with_id(queue_dir: &Path, id: &str, fl: Flavour) -> Vec<String> {
    job_files(queue_dir)
        .into_iter()
        .filter(|p| {
            fsx::read_json(p, fl)
                .into_iter()
                .flat_map(jobs_of)
                .any(|j| json::ieq(&id_of(&j), id))
        })
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The `why` a pick failure records (SPEC 2.4).
pub const FAIL_WHY: &str = "chatq error";

/// What a write chatqd makes to a job file came to (SPEC 2.4). Each is
/// Update-only: a file removed meanwhile stays removed.
#[derive(Debug, Clone, PartialEq)]
pub enum Written {
    /// Written over its file: the job as it now stands.
    Saved(Value),
    /// Nothing written: no such job in its file (removed, or never there),
    /// or nothing to write.
    Left,
}

/// A job as the one file of the queue that holds it has it now, which is the
/// file [Save-ChatqJob](src/queue.ps1) saves it to: the one it was read
/// from, whatever its name.
struct Reread {
    path: PathBuf,
    raw: Vec<u8>,
    job: Value,
    /// the list the file holds where it is of more than this job, and the
    /// job's place in it
    list: Option<(Vec<Value>, usize)>,
}

/// Every job with id `id` (as [Find-ChatqJob](src/queue.ps1) `-Exact`
/// compares one), each in the file it is saved to, read as `fl` reads it, in
/// [job_files]' order.
fn rereads(p: &Paths, id: &str, fl: Flavour) -> Vec<Reread> {
    job_files(&p.queue_dir())
        .into_iter()
        .filter_map(|path| {
            let (raw, t) = fsx::read_json_raw(&path, fl)?;
            let v = t.value?;
            let mine = |j: &Value| json::ieq(&json::to_ps_string(json::get(Some(j), "id")), id);
            let items = jobs_of(v);
            let at = items.iter().position(mine)?;
            let job = items[at].clone();
            let list = (items.len() > 1).then_some((items, at));
            Some(Reread {
                path,
                raw,
                job,
                list,
            })
        })
        .collect()
}

/// The job with id `id` in the file it is saved to, read as `fl` reads it.
/// None when no file holds such a job, or two do: a write by id could land
/// in the wrong one.
fn reread(p: &Paths, id: &str, fl: Flavour) -> Option<Reread> {
    let mut hits = rereads(p, id, fl);
    if hits.len() == 1 { hits.pop() } else { None }
}

impl Reread {
    /// [Save-ChatqJob](src/queue.ps1) `-Existing` of `job`. A string a 5.1
    /// `ConvertTo-Json` wrote as `"\/Date(...)\/"` is written so again, as
    /// that is the one spelling 5.1 reads as a date (SPEC 2.2 Dates). A list
    /// of the job alone is written as the job, as there; one of more jobs
    /// keeps the others, which PowerShell drops (SPEC 8).
    fn save(self, job: Value) -> io::Result<Written> {
        let whole = match self.list {
            Some((mut items, at)) => {
                items[at] = job.clone();
                Value::Array(items)
            }
            None => job.clone(),
        };
        let mut text = json::to_pretty(&whole);
        let raw = String::from_utf8_lossy(&self.raw);
        let mut dates = Vec::new();
        ms_dates(&whole, &mut dates);
        for s in dates {
            let escaped = format!("\"\\/Date({})\\/\"", &s[6..s.len() - 2]);
            if raw.contains(&escaped) {
                text = text.replace(&format!("\"{s}\""), &escaped);
            }
        }
        Ok(if fsx::update_text(&self.path, &text)? {
            Written::Saved(job)
        } else {
            Written::Left
        })
    }
}

/// Every string in `v` shaped `/Date(...)/`.
fn ms_dates<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) if s.len() >= 8 && s.starts_with("/Date(") && s.ends_with(")/") => {
            out.push(s)
        }
        Value::Array(a) => a.iter().for_each(|x| ms_dates(x, out)),
        Value::Object(m) => m.values().for_each(|x| ms_dates(x, out)),
        _ => {}
    }
}

/// [Set-ChatqProp](src/alerts.ps1): the property of that name, found
/// case-blind and keeping its spelling and place, set; else added at the
/// end.
pub fn set_prop(job: &mut Value, name: &str, v: Value) {
    let Some(m) = job.as_object_mut() else {
        return;
    };
    let key = m
        .keys()
        .find(|k| *k == name)
        .or_else(|| m.keys().find(|k| json::member_eq(k, name)))
        .cloned();
    m.insert(key.unwrap_or_else(|| name.to_string()), v);
}

/// The `-Now` wake's write in [Invoke-ChatqWatchLoop](src/watcher.ps1), on
/// the job as its file holds it now: `if ($j.deferUntil) { Set-ChatqProp $j
/// 'deferUntil' $null; $null = Save-ChatqJob $j -Existing }`.
pub fn clear_defer(p: &Paths, id: &str, fl: Flavour) -> io::Result<Written> {
    let Some(mut f) = reread(p, id, fl) else {
        return Ok(Written::Left);
    };
    if !json::truthy(json::get(Some(&f.job), "deferUntil")) {
        return Ok(Written::Left);
    }
    let mut job = std::mem::take(&mut f.job);
    set_prop(&mut job, "deferUntil", Value::Null);
    f.save(job)
}

/// What [update_job] came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Updated {
    /// Written over its file: the job as it now stands.
    Saved(Value),
    /// Nothing written: no file holds the job, or its file was removed
    /// while the edit was made - [Save-ChatqJob](src/queue.ps1)
    /// `-Existing`'s `$false`, the job not made again.
    Gone,
    /// The id is in this many job files: none is written, as
    /// [Remove-ChatqJob](src/commands.ps1) and
    /// [Set-ChatqJobRunAs](src/commands.ps1) leave it, and the caller says
    /// so.
    Twin(usize),
    /// The edit looked at the job as the file has it now and left it as it
    /// was: the job as read.
    Declined(Value),
}

/// [Save-ChatqJob](src/queue.ps1) `-Existing` of a job edited: found by its
/// id in the file that holds it now (whatever the file is named) and given
/// to `edit` as that file has it - its state now, not the caller's copy,
/// which the watcher may have moved on since - to change as
/// [Set-ChatqProp](src/alerts.ps1) does ([set_prop]). False from `edit`
/// leaves the job unwritten ([Updated::Declined]). The write is over that
/// file only: a job removed meanwhile is not made again ([Updated::Gone]).
/// An id two files hold is refused ([Updated::Twin]).
pub fn update_job(
    p: &Paths,
    id: &str,
    fl: Flavour,
    edit: impl FnOnce(&mut Value) -> bool,
) -> io::Result<Updated> {
    let mut found = rereads(p, id, fl);
    if found.len() > 1 {
        return Ok(Updated::Twin(found.len()));
    }
    let Some(f) = found.pop() else {
        return Ok(Updated::Gone);
    };
    // the edit is made on a copy: a job left as it was is told as read
    let mut job = f.job.clone();
    if !edit(&mut job) {
        return Ok(Updated::Declined(f.job));
    }
    Ok(match f.save(job)? {
        Written::Saved(job) => Updated::Saved(job),
        _ => Updated::Gone,
    })
}

/// A pick failure's end (SPEC 2.4): `{state, why, result}`. `reason` is the
/// whole why, the probe's own text for a probe that threw.
pub fn fail_complete(reason: &str) -> Value {
    serde_json::json!({
        "state": "failed",
        "why": FAIL_WHY,
        "result": {"kind": "failed", "reason": format!("{FAIL_WHY}: {reason}")},
    })
}

/// The pick-failure write (SPEC 2.4 items 2 to 4), as the loop's catch in
/// [Invoke-ChatqWatchLoop](src/watcher.ps1) fails a job through
/// [Complete-ChatqJob](src/watcher.ps1) and
/// [Set-ChatqJobState](src/queue.ps1), but Update-only: the job read again,
/// written only while `queued` or `running`, and then its `jobs.log` line
/// ([Write-ChatqJobLog](src/queue.ps1), a failed append let go). A job with
/// no `history` is not written: Set-ChatqJobState's `$Job.history = ...`
/// throws there before the save.
pub fn fail_job(
    p: &Paths,
    id: &str,
    reason: &str,
    fl: Flavour,
    now: Instant,
) -> io::Result<Written> {
    let done = fail_complete(reason);
    finish_job(
        p,
        id,
        (&["queued", "running"], "failed", FAIL_WHY),
        done["result"].clone(),
        (fl, now, None),
    )
}

/// [Complete-ChatqJob](src/watcher.ps1) of the job `id`, as its file holds it
/// now, to `state` for `why` with `result`: Update-only (a file removed
/// meanwhile stays removed), written only while its state is one of `from`
/// (`(from, state, why)`), and then its `jobs.log` line
/// ([Write-ChatqJobLog](src/queue.ps1), a failed append let go, stamped in
/// `zone` where one is given, else the system's). `(fl, now, zone)` is the
/// edition the file is read as, the clock and that zone. A job with no
/// `history` is not written: Set-ChatqJobState's `$Job.history = ...` throws
/// there before the save.
pub fn finish_job(
    p: &Paths,
    id: &str,
    (from, state, why): (&[&str], &str, &str),
    result: Value,
    (fl, now, zone): (Flavour, Instant, Option<Zone>),
) -> io::Result<Written> {
    let Some(mut f) = reread(p, id, fl) else {
        return Ok(Written::Left);
    };
    if !state_in(&f.job, from) {
        return Ok(Written::Left);
    }
    if json::get(Some(&f.job), "history").is_none() {
        return Ok(Written::Left);
    }
    let mut job = std::mem::take(&mut f.job);
    set_prop(&mut job, "result", result);
    set_prop(&mut job, "endedAt", Value::String(stamp_utc(now)));
    let end_len = end_len(&job);
    set_prop(&mut job, "endLen", end_len);
    set_prop(&mut job, "runnerPid", Value::Null);
    move_to(&mut job, state, why, now);
    let w = f.save(job)?;
    if let Written::Saved(job) = &w {
        state_line(p, job, state, why, now, zone);
    }
    Ok(w)
}

/// [Repair-ChatqInterrupted](src/watcher.ps1)'s write of the job `id`, in
/// each file that holds it `running` under a runner other than `runner`, this
/// chatqd, whose lock says no other can be running it: `failed` for
/// `interrupted`, `retryAs` `continue` where `landed` says its prompt had gone
/// in, no `endLen`, and its `jobs.log` line. Update-only; one entry for each
/// such file, in [job_files]' order. A job with no `history` is not written
/// ([finish_job]).
pub fn interrupt(
    p: &Paths,
    id: &str,
    runner: u32,
    landed: &dyn Fn(&Value) -> bool,
    fl: Flavour,
    now: Instant,
) -> Vec<io::Result<Written>> {
    rereads(p, id, fl)
        .into_iter()
        .filter(|f| left_running(&f.job, runner, fl))
        .map(|mut f| {
            if json::get(Some(&f.job), "history").is_none() {
                return Ok(Written::Left);
            }
            let mut job = std::mem::take(&mut f.job);
            if landed(&job) {
                set_prop(&mut job, "retryAs", Value::from("continue"));
            }
            set_prop(&mut job, "runnerPid", Value::Null);
            let result = interrupted_result(&job);
            set_prop(&mut job, "result", result);
            set_prop(&mut job, "endedAt", Value::String(stamp_utc(now)));
            move_to(&mut job, "failed", INTERRUPTED, now);
            let w = f.save(job)?;
            if let Written::Saved(job) = &w {
                state_line(p, job, "failed", INTERRUPTED, now, None);
            }
            Ok(w)
        })
        .collect()
}

/// The history's why of a job [interrupt] fails.
pub const INTERRUPTED: &str = "interrupted";

/// `running`, and not this chatqd's own.
pub fn left_running(job: &Value, runner: u32, fl: Flavour) -> bool {
    state_in(job, &["running"])
        && ps_int(json::get(Some(job), "runnerPid"), fl).and_then(|n| u32::try_from(n).ok())
            != Some(runner)
}

/// The `result` of a job a dead watcher left running.
pub fn interrupted_result(job: &Value) -> Value {
    let seq = json::to_ps_string(json::get(Some(job), "seq"));
    serde_json::json!({
        "kind": "failed",
        "reason": format!(
            "interrupted - the watcher stopped mid-run; chatqrun {seq} sends it again"
        ),
    })
}

/// [Set-ChatqJobState](src/queue.ps1)'s two sets: `state`, and one more entry
/// of `history`. `@($Job.history)`: a list as it is, anything else (null too)
/// a list of one.
fn move_to(job: &mut Value, state: &str, why: &str, now: Instant) {
    let mut history = match json::get(Some(job), "history") {
        Some(Value::Array(a)) => a.clone(),
        x => vec![x.cloned().unwrap_or(Value::Null)],
    };
    set_prop(job, "state", Value::from(state));
    history.push(serde_json::json!({"at": stamp_utc(now), "state": state, "why": why}));
    set_prop(job, "history", Value::Array(history));
}

/// [Write-ChatqJobLog](src/queue.ps1) of a job just moved, a failed append
/// let go.
fn state_line(p: &Paths, job: &Value, state: &str, why: &str, now: Instant, zone: Option<Zone>) {
    let line = format!(
        "#{} {state}{} {DOT} {}",
        json::to_ps_string(json::get(Some(job), "seq")),
        if why.is_empty() {
            String::new()
        } else {
            format!(" - {why}")
        },
        json::to_ps_string(json::get(Some(job), "title"))
    );
    let _ = match zone {
        Some(z) => log::add_log_line_in(&p.log_dir(), "jobs.log", &line, now, z),
        None => log::add_log_line(&p.log_dir(), "jobs.log", &line, now),
    };
}

/// [Complete-ChatqJob](src/watcher.ps1)'s `endLen`: the length of the file
/// the job's `path` names, or null when it names none.
fn end_len(job: &Value) -> Value {
    let path = json::to_ps_string(json::get(Some(job), "path"));
    if path.is_empty() {
        return Value::Null;
    }
    fs::metadata(&path)
        .ok()
        .filter(|m| m.is_file())
        .map_or(Value::Null, |m| Value::from(m.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tied(fl: Flavour, n: usize) -> Vec<usize> {
        let mut k: Vec<usize> = (0..n).collect();
        sort_as(fl, &mut k, &|_, _| Ordering::Equal);
        k
    }

    #[test]
    fn ties_land_where_each_dotnet_leaves_them() {
        // as Sort-Object left n equal items, under each PowerShell
        assert_eq!(tied(Flavour::Desktop, 2), [1, 0]);
        assert_eq!(tied(Flavour::Desktop, 10), [6, 5, 7, 9, 8, 1, 0, 2, 4, 3]);
        assert_eq!(
            tied(Flavour::Desktop, 16),
            [10, 11, 8, 9, 14, 15, 12, 13, 2, 3, 0, 1, 6, 7, 4, 5]
        );
        assert_eq!(
            tied(Flavour::Desktop, 17),
            [11, 12, 9, 10, 15, 16, 13, 14, 8, 2, 3, 0, 1, 6, 7, 4, 5]
        );
        assert_eq!(
            tied(Flavour::Desktop, 40),
            [
                26, 25, 27, 29, 28, 21, 20, 22, 24, 23, 36, 35, 37, 39, 38, 31, 30, 32, 34, 33, 6,
                5, 7, 9, 8, 1, 0, 2, 4, 3, 16, 15, 17, 19, 18, 11, 10, 12, 14, 13
            ]
        );
        for n in 2..=16 {
            assert_eq!(tied(Flavour::Core, n), (0..n).collect::<Vec<_>>(), "n={n}");
        }
        assert_eq!(
            tied(Flavour::Core, 17),
            [0, 14, 13, 12, 11, 10, 9, 15, 8, 6, 5, 4, 3, 2, 1, 7, 16]
        );
        let mut forty = vec![
            0, 22, 23, 24, 25, 26, 27, 28, 21, 29, 31, 32, 33, 34, 35, 36, 37, 30,
        ];
        forty.extend([20, 19, 18]);
        forty.extend(1..=17);
        forty.extend([38, 39]);
        assert_eq!(tied(Flavour::Core, 40), forty);
    }

    #[test]
    fn both_sorts_sort() {
        // a pseudo-random spread with ties, against a stable sort's keys
        let vals: Vec<u32> = (0..300u32).map(|i| (i * 7919 + 13) % 37).collect();
        for fl in [Flavour::Desktop, Flavour::Core] {
            let mut k: Vec<usize> = (0..vals.len()).collect();
            sort_as(fl, &mut k, &|a, b| vals[a].cmp(&vals[b]));
            let got: Vec<u32> = k.iter().map(|&i| vals[i]).collect();
            let mut want = vals.clone();
            want.sort();
            assert_eq!(got, want);
        }
    }

    #[test]
    fn int_as_powershell_converts() {
        let d = Flavour::Desktop;
        for (v, want) in [
            (json!(2.5), Some(2)),
            (json!(3.5), Some(4)),
            (json!("3"), Some(3)),
            (json!(" 4 "), Some(4)),
            (json!("2.5"), Some(2)),
            (json!("0x1F"), Some(31)),
            (json!("1,000"), Some(1000)),
            (json!("1e3"), Some(1000)),
            (json!("+5"), Some(5)),
            (json!("-0"), Some(0)),
            (json!(""), Some(0)),
            (json!(true), Some(1)),
            (json!(null), Some(0)),
            (json!("abc"), None),
            (json!("1_000"), None),
            (json!("infinity"), None),
            (json!(3_000_000_000u64), None),
            (json!([1]), None),
            (json!({}), None),
        ] {
            assert_eq!(ps_int(Some(&v), d), want, "{v}");
        }
        assert_eq!(ps_int(None, d), Some(0));
        assert_eq!(ps_int(Some(&json!(" ")), d), None);
        assert_eq!(ps_int(Some(&json!(" ")), Flavour::Core), Some(0));
    }

    #[test]
    fn array_files_as_powershell_unrolls_them() {
        let n = |v: Value| jobs_of(v).len();
        assert_eq!(n(json!([])), 0);
        assert_eq!(n(json!([{"id": "a"}])), 1);
        assert_eq!(n(json!([[{"id": "a"}, {"id": "b"}]])), 2);
        assert_eq!(n(json!([{"id": "a"}, null])), 1);
        assert_eq!(n(json!([{"id": "a"}, "s"])), 2);
        assert_eq!(n(json!([{"x": 1}, {"y": 1}])), 2);
        assert_eq!(n(json!([{"id": []}, {"x": 1}])), 0);
        assert_eq!(n(json!(["x", "y"])), 0);
        assert_eq!(n(json!({"id": ""})), 0);
        assert_eq!(n(json!({"Id": "q"})), 1);
        assert_eq!(n(json!("hello")), 0);
    }

    #[test]
    fn lanes() {
        assert_eq!(lane(&json!({"provider": "claude"})), "claude");
        assert_eq!(
            lane(&json!({"provider": "codex", "home": "C:\\h"})),
            "codex|C:\\h"
        );
        assert_eq!(lane(&json!({"provider": "claude", "home": ""})), "claude");
        assert_eq!(lane(&json!("s")), "");
    }

    /// A tool root of its own with these job files in data/queue.
    fn root(name: &str, files: &[(&str, &str)]) -> Paths {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-jobs")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        let p = Paths::new(&d.to_string_lossy());
        fs::create_dir_all(p.queue_dir()).unwrap();
        for (id, text) in files {
            fs::write(p.queue_dir().join(format!("{id}.json")), text).unwrap();
        }
        p
    }

    fn file(p: &Paths, id: &str) -> Option<String> {
        fs::read_to_string(p.queue_dir().join(format!("{id}.json"))).ok()
    }

    fn jobs_log(p: &Paths) -> String {
        fs::read_to_string(p.log_dir().join("jobs.log")).unwrap_or_default()
    }

    fn now() -> Instant {
        "2026-10-18T06:03:29.4847222Z".parse().unwrap()
    }

    const STAMP: &str = "2026-10-18T06:03:29.4847222Z";

    #[test]
    fn a_job_is_found_by_its_id_as_find_chatqjob_exact_finds_it() {
        let jobs = [
            json!({"id": "d", "seq": 1}),
            json!({"id": "D", "seq": 2}),
            json!({"id": " ", "seq": 3}),
            json!({"id": " g", "seq": 4}),
            json!({"id": "g", "seq": 5}),
            json!({"id": "h", "seq": 6}),
        ];
        assert_eq!(find_exact(&jobs, "d"), None);
        assert_eq!(find_exact(&jobs, " "), None);
        assert_eq!(find_exact(&jobs, "#h").unwrap()["seq"], 6);
        assert_eq!(find_exact(&jobs, " g").unwrap()["seq"], 5);
        // twins by case, a blank id, and one that finds another job
        let found: Vec<bool> = jobs.iter().map(|j| found_by_id(&jobs, j)).collect();
        assert_eq!(found, [false, false, false, false, true, true]);
    }

    #[test]
    fn the_files_of_an_id_are_named_in_listing_order() {
        let p = root(
            "files",
            &[
                ("b", r#"{"id":"D"}"#),
                ("a", r#"{"id":"d"}"#),
                ("c", r#"{"id":"e"}"#),
                ("l", r#"[{"id":"x"},{"id":"d"}]"#),
            ],
        );
        let names = files_with_id(&p.queue_dir(), "d", Flavour::Desktop);
        assert_eq!(names, ["a.json", "b.json", "l.json"]);
    }

    #[test]
    fn a_failed_pick_is_written_as_complete_chatqjob_writes_it() {
        // Complete-ChatqJob -Existing over this file, under 5.1 and pwsh 7,
        // gave these keys in this order and these values (the reason 'x')
        let p = root("fail", &[]);
        let transcript = p.queue_dir().join("t.jsonl");
        fs::write(&transcript, "0123456789").unwrap();
        let path = transcript.to_string_lossy().replace('\\', "\\\\");
        let text = format!(
            r#"{{"id":"a","seq":7,"title":"T","state":"running","history":[{{"at":"x","state":"queued","why":null}}],"Result":1,"extra":[1],"n":2,"f":1.5,"path":"{path}","runnerPid":4242}}"#
        );
        fs::write(p.queue_dir().join("a.json"), text).unwrap();
        let w = fail_job(&p, "a", "helper step x", Flavour::Desktop, now()).unwrap();
        let back: Value = serde_json::from_str(&file(&p, "a").unwrap()).unwrap();
        assert_eq!(w, Written::Saved(back.clone()));
        let keys: Vec<&str> = back
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "id",
                "seq",
                "title",
                "state",
                "history",
                "Result",
                "extra",
                "n",
                "f",
                "path",
                "runnerPid",
                "endedAt",
                "endLen"
            ]
        );
        assert_eq!(back["state"], "failed");
        assert_eq!(
            back["history"],
            json!([
                {"at": "x", "state": "queued", "why": null},
                {"at": STAMP, "state": "failed", "why": "chatq error"}
            ])
        );
        assert_eq!(
            back["Result"],
            json!({"kind": "failed", "reason": "chatq error: helper step x"})
        );
        assert_eq!(back["extra"], json!([1]));
        assert_eq!(back["n"], json!(2));
        assert_eq!(back["f"], json!(1.5));
        assert_eq!(back["runnerPid"], Value::Null);
        assert_eq!(back["endedAt"], STAMP);
        assert_eq!(back["endLen"], json!(10));
        assert!(jobs_log(&p).ends_with("  #7 failed - chatq error \u{b7} T\n"));
        assert!(!p.queue_dir().join("a.json.tmp").exists());
    }

    #[test]
    fn a_failed_pick_takes_history_as_powershell_lists_it() {
        let p = root(
            "history",
            &[
                ("b", r#"{"id":"b","seq":8,"state":"queued","history":null}"#),
                ("c", r#"{"id":"c","seq":9,"state":"queued","history":"s"}"#),
                ("e", r#"{"id":"e","seq":11,"state":"QUEUED","history":[]}"#),
                ("d", r#"{"id":"d","seq":10,"state":"queued"}"#),
            ],
        );
        let entry = json!({"at": STAMP, "state": "failed", "why": "chatq error"});
        for (id, want) in [
            ("b", json!([null, entry])),
            ("c", json!(["s", entry])),
            ("e", json!([entry])),
        ] {
            let Written::Saved(j) = fail_job(&p, id, "x", Flavour::Core, now()).unwrap() else {
                panic!("{id} not written");
            };
            assert_eq!(j["history"], want, "{id}");
            assert_eq!(j["endLen"], Value::Null, "{id}");
        }
        // no history: Set-ChatqJobState throws before the save
        let before = file(&p, "d");
        assert_eq!(
            fail_job(&p, "d", "x", Flavour::Core, now()).unwrap(),
            Written::Left
        );
        assert_eq!(file(&p, "d"), before);
        assert_eq!(jobs_log(&p).lines().count(), 3);
        assert!(jobs_log(&p).ends_with("  #11 failed - chatq error \u{b7} \n"));
    }

    #[test]
    fn a_failed_pick_leaves_a_removed_or_ended_job_alone() {
        let done = r#"{"id":"g","seq":1,"state":"done","history":[]}"#;
        let p = root("left", &[("g", done)]);
        for id in ["g", "gone"] {
            assert_eq!(
                fail_job(&p, id, "x", Flavour::Desktop, now()).unwrap(),
                Written::Left
            );
        }
        assert_eq!(file(&p, "g").as_deref(), Some(done));
        assert_eq!(file(&p, "gone"), None);
        assert_eq!(jobs_log(&p), "");
    }

    #[test]
    fn a_file_that_reads_repaired_or_lossy_is_written_as_it_reads() {
        let lossy = r#"{"id":"n","state":"queued","history":[],"deferUntil":"x","v":NaN}"#;
        let lone = r#"{"id":"s","state":"queued","history":[],"deferUntil":"x","title":"\ud800"}"#;
        let list = r#"[{"id":"l","state":"queued","history":[],"deferUntil":"x"}]"#;
        let files = [("n", lossy), ("s", lone), ("l", list)];
        let p = root("repaired", &files);
        for (id, _) in files {
            let w = clear_defer(&p, id, Flavour::Desktop).unwrap();
            assert!(matches!(w, Written::Saved(_)), "{id}: {w:?}");
            let w = fail_job(&p, id, "x", Flavour::Desktop, now()).unwrap();
            let Written::Saved(job) = w else {
                panic!("{id}: {w:?}")
            };
            // one job object, read whole again
            let back: Value = serde_json::from_str(&file(&p, id).unwrap()).unwrap();
            assert_eq!(back, job, "{id}");
            assert_eq!(back["state"], "failed", "{id}");
            assert_eq!(back["deferUntil"], Value::Null, "{id}");
            if id == "n" {
                assert_eq!(back["v"], "NaN", "the number's text (SPEC 8)");
            }
        }
        assert_eq!(jobs_log(&p).lines().count(), 3);
    }

    /// The job alone written over its file would drop the others it lists.
    #[test]
    fn a_file_that_lists_other_jobs_keeps_them() {
        let list = r#"[{"id":"a","state":"queued","history":[],"deferUntil":"x"},{"id":"b","state":"running","history":[]}]"#;
        let p = root("listed", &[("a", list)]);
        let fl = Flavour::Desktop;
        for w in [
            clear_defer(&p, "a", fl),
            fail_job(&p, "a", "x", fl, now()),
            interrupt(&p, "b", 1, &|_| false, fl, now()).remove(0),
        ] {
            assert!(matches!(w.unwrap(), Written::Saved(_)));
        }
        let back: Value = serde_json::from_str(&file(&p, "a").unwrap()).unwrap();
        for (n, id) in ["a", "b"].iter().enumerate() {
            assert_eq!(back[n]["id"], *id);
            assert_eq!(back[n]["state"], "failed");
        }
        assert_eq!(back[0]["deferUntil"], Value::Null);
        assert_eq!(jobs_log(&p).lines().count(), 2);
    }

    #[test]
    fn a_51_date_keeps_the_spelling_51_reads_as_a_date() {
        let text = r#"{"id":"c","state":"queued","history":[],"when":"\/Date(1760490123000)\/","said":"/Date(5)/"}"#;
        let p = root("date", &[("c", text)]);
        assert!(matches!(
            fail_job(&p, "c", "x", Flavour::Desktop, now()).unwrap(),
            Written::Saved(_)
        ));
        let back = file(&p, "c").unwrap();
        assert!(
            back.contains(r#""when": "\/Date(1760490123000)\/""#),
            "{back}"
        );
        assert!(back.contains(r#""said": "/Date(5)/""#), "{back}");
    }

    /// A job is written to the file it was read from, as Save-ChatqJob does,
    /// and never to a twin's: the id shared by two files finds neither.
    #[test]
    fn a_job_is_written_to_its_own_file() {
        let at = r#""state":"queued","history":[],"deferUntil":"2026-10-18T07:00:00.0000000Z""#;
        let misnamed = format!(r#"{{"id":"m",{at}}}"#);
        let twin = format!(r#"{{"id":"t",{at}}}"#);
        let p = root(
            "own-file",
            &[("copy-of-m", &misnamed), ("a", &twin), ("t", &twin)],
        );
        let w = clear_defer(&p, "m", Flavour::Desktop).unwrap();
        assert!(matches!(w, Written::Saved(_)), "{w:?}");
        assert_eq!(file(&p, "m"), None, "no file made by the id");
        let back: Value = serde_json::from_str(&file(&p, "copy-of-m").unwrap()).unwrap();
        assert!(back["deferUntil"].is_null());
        assert_eq!(
            fail_job(&p, "t", "x", Flavour::Desktop, now()).unwrap(),
            Written::Left
        );
        assert_eq!(
            clear_defer(&p, "t", Flavour::Desktop).unwrap(),
            Written::Left
        );
        assert_eq!(file(&p, "a").as_deref(), Some(twin.as_str()));
        assert_eq!(file(&p, "t").as_deref(), Some(twin.as_str()));
    }

    #[test]
    fn the_now_wake_clears_a_set_defer_until_and_nothing_else() {
        let set = r#"{"id":"a","seq":3,"state":"queued","deferUntil":"2026-10-18T07:00:00.0000000Z","tries":[2],"Other":{"k":1}}"#;
        let unset = r#"{"id":"b","state":"queued","deferUntil":null}"#;
        let p = root("now", &[("a", set), ("b", unset)]);
        let w = clear_defer(&p, "a", Flavour::Desktop).unwrap();
        let back: Value = serde_json::from_str(&file(&p, "a").unwrap()).unwrap();
        assert_eq!(w, Written::Saved(back.clone()));
        assert_eq!(
            back,
            json!({"id": "a", "seq": 3, "state": "queued", "deferUntil": null, "tries": [2], "Other": {"k": 1}})
        );
        for id in ["b", "gone"] {
            assert_eq!(
                clear_defer(&p, id, Flavour::Desktop).unwrap(),
                Written::Left
            );
        }
        assert_eq!(file(&p, "b").as_deref(), Some(unset));
        assert_eq!(file(&p, "gone"), None);
        assert_eq!(jobs_log(&p), "");
    }
}
