//! The cut-off look in Rust: [Get-ChatqCutOffChats](src/queue.ps1) and what it
//! calls - [Get-ChatqLastTurn](src/queue.ps1), the claude `Describe` of
//! [src/providers.ps1] for a title, [Get-ChatqCutKey](src/queue.ps1) - and
//! the 12 h keep of [Invoke-ChatOverlayCycle](src/overlay-data.ps1). The
//! Rust host's pass runs it where the shadow is told to ([crate::cycle::PsInputs::native_look]);
//! the cadence is [crate::host::look::Cadence]'s. Vector:
//! native/vectors/overlay-cutoff.json.
//!
//! A whole-number `timestamp` is no time, as in PowerShell. Not ported: a
//! fractional one such as 1.5, which PowerShell parses as 5 January of the
//! year the clock is in ([chatq_core::time::date_of_in] reads strings only),
//! and a top-level list as a record on 5.1. A [CutOff] holds epoch ms, and the
//! ticks of its time too ([CutOff::at_ticks]) where the scan made it: the
//! key of an old record without a uuid is made from the ticks.

use crate::host::look::{Cadence, Due};
use crate::recent::{self, unescape_json};
use crate::tail::{
    get_string, json_lines_back_in, json_lines_in, open_read, read_chunk_in, read_claude_prompt_in,
    wide_bom_text,
};
use crate::types::{CiMap, CiSet, CutOff, Env, wall_of_ms};
use chatq_core::json::ieq;
use chrono::{Duration, NaiveDateTime};
use std::io::Read;
use std::path::Path;

/// How far back the look reads: a week, for a weekly limit still ahead.
pub const SCAN_HOURS: i64 = 168;
/// A magenta row stays while its reset or the cut-off itself is this young.
pub const KEEP_HOURS: i64 = 12;
/// `$script:ChatPreview`: titles are taken from this many prompts.
const PREVIEW: usize = 3;
/// The ticks of 1970-01-01: the one constant lives in chatq-core.
pub(crate) use chatq_core::autoscan::read::EPOCH_TICKS;

// ---------------------------------------------------------------- state

/// What the cache keeps for one transcript: its `Sig` and the `Row` it made.
pub use chatq_core::autoscan::cutoff::Entry;

/// `$Ctx.CutScan`, `CutCache` and the look's cadence.
#[derive(Clone, Debug, Default)]
pub struct CutState {
    /// `CutCache`, by transcript path
    pub cache: CiMap<Entry>,
    /// `CutScan`: the last look's rows
    pub scan: Vec<CutOff>,
    /// `CutSig`, `CutAt`, `CutAgain`
    pub cadence: Cadence,
    /// `$script:ChatqCutOffReads`: transcripts read
    pub reads: u64,
}

// ---------------------------------------------------------------- last turn

/// What [Get-ChatqLastTurn](src/queue.ps1) answers the scan needs: chatq-core's
/// one reader's ([chatq_core::transcript::last_turn]). `resets_at` is an
/// instant there, where [CutOff] holds epoch ms.
pub use chatq_core::transcript::Last;

// moved to chatq-core ([chatq_core::live::index]) with the index, which casts too
pub(crate) use chatq_core::live::index::to_int;

/// [Get-ChatqLastTurn](src/queue.ps1): the last record carrying a message,
/// looked for in a 64 KB, a 256 KB and a 4 MB window from the end. None
/// where there is none or the file will not open; Err where a value in the
/// record cannot be cast (which PowerShell lets throw out of the scan).
/// chatq-core's reader, which chatqd's post-run calls too.
pub fn last_turn(path: &Path, env: &Env) -> Result<Option<Last>, String> {
    chatq_core::transcript::last_turn(path, env.fl, env.zone)
}

// ---------------------------------------------------------------- title

/// [Get-ChatJsonString](src/core.ps1): the raw text of the last `"key":"`
/// (either spacing) up to its closing quote. chatq-core's.
pub use chatq_core::transcript::get_json_string;

/// The claude `Describe`'s title ([src/providers.ps1]): the rename or
/// the AI's title in the head or tail, else the panel's sidecar, else the
/// first prompt, as [Format-ChatTitle](src/core.ps1) words it. None where
/// the file will not read (the caller falls back to the id).
/// Deferred: DEFERRED.md "The transcript readers' copies kept apart"
pub fn describe_title(path: &Path, base: &str, env: &Env) -> Option<String> {
    const MARK: &str = "\"type\":\"user\"";
    let (fl, zone) = (env.fl, env.zone);
    let chunk = read_chunk_in(path, 524_288, fl)?;
    let mut split = chunk.split;
    let mut head_text = chunk.head;
    let mut tail_text = chunk.tail;
    let mut tail = if split {
        tail_text.clone()
    } else {
        head_text.clone()
    };
    let mut head = head_text.clone();
    let scan = PREVIEW * 4;
    let mut first: Option<String> = None;
    for pass in 1..=2 {
        let prompts = |lines: Vec<String>| -> Vec<String> {
            lines
                .iter()
                .filter_map(|l| read_claude_prompt_in(l, fl, zone))
                .collect()
        };
        let heads = prompts(json_lines_in(&head, MARK, scan, fl));
        let tails = prompts(json_lines_back_in(&tail, MARK, scan, fl));
        first = heads.into_iter().next();
        if !split || (first.is_some() && !tails.is_empty()) {
            break;
        }
        if pass == 1 {
            let mut bytes = Vec::new();
            open_read(path).ok()?.read_to_end(&mut bytes).ok()?;
            if let Some(t) = wide_bom_text(&bytes, fl) {
                head = t;
            } else {
                if bytes.starts_with(b"\xEF\xBB\xBF") {
                    bytes.drain(..3);
                }
                head = get_string(&bytes, fl);
            }
            tail = head.clone();
            head_text = head.clone();
            tail_text = String::new();
            split = false;
        }
    }
    let mut title = String::new();
    for key in ["customTitle", "aiTitle"] {
        for t in [&tail_text, &head_text] {
            if title.is_empty() {
                title = get_json_string(t, key).unwrap_or_default();
            }
        }
    }
    if !title.is_empty() {
        title = unescape_json(&title, fl);
    }
    if title.is_empty()
        && let Some((s, true)) = recent::sidecar_raw(path, base, env)
    {
        title = s;
    }
    if title.is_empty() {
        title = first.unwrap_or_default();
    }
    Some(crate::words::format_title(&title, 60))
}

// ---------------------------------------------------------------- the scan

pub(crate) use chatq_core::autoscan::cutoff::ticks_of_instant;

/// [Get-ChatqCutOffChats](src/queue.ps1) with no jobs: the chats the limit
/// or a 529 stopped mid-task, among the transcripts touched in the last
/// `hours` hours before the wall time `now`, newest first. `skip` the ids
/// working now. A transcript is read again only once its length or time
/// moved (`cache`); what fell out of the window is forgotten - but not when
/// a read throws, which ends the scan with its message, the cache as it
/// stood (the PowerShell throw leaves the same).
pub fn scan(
    env: &Env,
    now: NaiveDateTime,
    hours: i64,
    skip: &CiSet,
    cache: &mut CiMap<Entry>,
    reads: &mut u64,
) -> Result<Vec<CutOff>, String> {
    let core = chatq_core::autoscan::Env {
        fl: env.fl,
        zone: env.zone,
        claude_home: env.claude_home.clone(),
    };
    chatq_core::autoscan::cutoff::scan_with(
        &core,
        now,
        hours,
        skip,
        cache,
        &mut |full, base, group, key| {
            *reads += 1;
            let last = last_turn(full, env)?;
            Ok(last.filter(|l| l.limit || l.overloaded).map(|l| {
                let title = describe_title(full, base, env)
                    .filter(|t| !ieq(t, "(empty)") && !t.is_empty())
                    .unwrap_or_else(|| base.to_string());
                CutOff {
                    id: base.to_string(),
                    title,
                    why: if l.limit { "limit" } else { "overloaded" }.into(),
                    resets_at: l.resets_at.map(|t| t.timestamp_millis()),
                    at: l.at.map(|t| t.timestamp_millis()),
                    cwd: chatq_core::autoscan::cutoff::own_folder(full, group, l.cwd, env.fl),
                    path: key.to_string(),
                    cause: String::new(),
                    group: group.to_string(),
                    limit_uuid: l.uuid,
                    at_ticks: l.at.map(ticks_of_instant),
                    ..CutOff::default()
                }
            }))
        },
    )
}

/// `Sort-Object At -Descending`: a null is the smallest. pwsh 7 keeps the
/// order of ties up to 16 rows (its introsort is an insertion sort there),
/// Windows PowerShell 5.1's quicksort never does. The restart
/// look's rows ([crate::restarts]) are sorted the same way.
pub(crate) fn sort_newest(out: &mut [CutOff], env: &Env) {
    sort_newest_by(out, |c| c.at, env);
}

/// [sort_newest] over anything that has an `At` (epoch ms): the reset ask
/// sorts its items, a row with its key and reset, the same way.
pub(crate) fn sort_newest_by<T: Clone>(out: &mut [T], at: impl Fn(&T) -> Option<i64>, env: &Env) {
    chatq_core::autoscan::cutoff::sort_newest_by(out, at, env.fl, env.zone);
}

// ---------------------------------------------------------------- keep

/// The 12 h keep of the cycle: a row stays while its reset is under 12 hours
/// behind - or still ahead - or the cut-off itself is under 12 hours old.
pub fn keep(scan: &[CutOff], now: NaiveDateTime, env: &Env) -> Vec<CutOff> {
    let floor = now - Duration::hours(KEEP_HOURS);
    let young = |ms: Option<i64>| {
        ms.and_then(|m| wall_of_ms(m, env.zone))
            .is_some_and(|w| w > floor)
    };
    scan.iter()
        .filter(|c| young(c.resets_at) || young(c.at))
        .cloned()
        .collect()
}

/// Step 12's cut-off look ([Test-ChatOverlayLookDue](src/overlay-data.ps1)
/// and what the cycle does on its answer): `sig` and `on` as the cadence
/// takes them, `working` the chats busy or waiting (left out of the scan),
/// `wall` the pass's wall time, which the cadence counts a minute by, and
/// `clock` the clock at the scan, which the 168 h reach is counted from.
/// Off empties the scan and keeps the cache; a wait leaves both; a look
/// replaces the scan, or - where a read throws - leaves it as it was and
/// answers the `cut off: ` error. CutAgain is the restart look's: the cycle
/// sets it through `st.cadence` where that look has a note waiting for VS
/// Code's log ([crate::cycle]).
pub fn look(
    st: &mut CutState,
    sig: &str,
    on: bool,
    working: &CiSet,
    wall: &NaiveDateTime,
    clock: NaiveDateTime,
    env: &Env,
) -> Option<String> {
    look_due(st, sig, on, working, wall, clock, env).1
}

/// [look], and what the cadence said: the restart look runs on a
/// [Due::Look] alone, and is dropped on a [Due::Off].
pub fn look_due(
    st: &mut CutState,
    sig: &str,
    on: bool,
    working: &CiSet,
    wall: &NaiveDateTime,
    clock: NaiveDateTime,
    env: &Env,
) -> (Due, Option<String>) {
    let due = st.cadence.step(sig, on, false, wall_ms(wall));
    let err = match due {
        Due::Off => {
            st.scan.clear();
            None
        }
        Due::Wait => None,
        Due::Look => {
            match scan(
                env,
                clock,
                SCAN_HOURS,
                working,
                &mut st.cache,
                &mut st.reads,
            ) {
                Ok(rows) => {
                    st.scan = rows;
                    None
                }
                Err(e) => Some(format!("cut off: {e}")),
            }
        }
    };
    (due, err)
}

/// `now` as the cadence counts it: the wall clock's ms, whose difference
/// two passes apart is what `$Now - $Ctx.CutAt` takes.
pub fn wall_ms(now: &NaiveDateTime) -> i64 {
    now.and_utc().timestamp_millis()
}

/// [Get-ChatqCutKey](src/queue.ps1): the chat and the limit record that
/// stopped it, else the time standing in for the record's uuid; None where
/// it would not make a file name. chatq-core's, which chatqd's auto scan
/// names its markers by.
pub use chatq_core::autoscan::cutoff::cut_key;

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::time::{Flavour, Zone};
    use serde_json::Value;

    #[test]
    fn a_json_string_is_the_last_anchor_up_to_its_unescaped_quote() {
        let t = r#"{"customTitle":"a"} {"customTitle": "b \" c"} x"#;
        assert_eq!(
            get_json_string(t, "customTitle").as_deref(),
            Some(r#"b \" c"#)
        );
        assert_eq!(get_json_string(t, "aiTitle"), None);
        assert_eq!(get_json_string(r#""k":"open"#, "k"), None);
        assert_eq!(get_json_string("", "k"), None);
    }

    #[test]
    fn a_title_file_with_a_mark_is_read_whole_by_it() {
        use chatq_core::culture::Culture;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-cutoff")
            .join("title-marks");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a sandbox");
        let env = Env {
            fl: Flavour::Core,
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("an offset")),
            culture: Culture::invariant(),
            claude_home: dir.join("claude"),
            codex_home: dir.join("codex"),
            copilot_home: dir.join("copilot"),
            user_home: dir.clone(),
        };
        // past two chunks, so the head and tail reads fail and the whole file
        // is read
        let text = format!(
            "{{\"customTitle\":\"Wide Title\"}}\n{}\n",
            "x".repeat(600_000)
        );
        let bom_utf8: Vec<u8> = [&b"\xEF\xBB\xBF"[..], text.as_bytes()].concat();
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        for (name, bytes) in [("utf8", bom_utf8), ("le", le), ("be", be)] {
            let f = dir.join(format!("{name}.jsonl"));
            std::fs::write(&f, bytes).expect("a transcript");
            assert_eq!(
                describe_title(&f, name, &env).as_deref(),
                Some("Wide Title"),
                "{name}"
            );
        }
    }

    /// The collector's scan and chatqd's are one walk ([chatq_core::autoscan::cutoff::scan_with]):
    /// over the same folder they find the same chats, in the same order,
    /// with the same time, reset, limit record and ticks.
    #[test]
    fn the_collectors_scan_and_the_auto_scan_find_the_same_cut_offs() {
        use chatq_core::autoscan::cutoff as core;
        use chatq_core::culture::Culture;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-cutoff")
            .join("parity");
        let _ = std::fs::remove_dir_all(&dir);
        let proj = dir.join("claude").join("projects").join("grp");
        std::fs::create_dir_all(&proj).expect("a sandbox");
        let zone = Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("an offset"));
        let env = Env {
            fl: Flavour::Core,
            zone,
            culture: Culture::invariant(),
            claude_home: dir.join("claude"),
            codex_home: dir.join("codex"),
            copilot_home: dir.join("copilot"),
            user_home: dir.clone(),
        };
        let now = chrono::Utc::now().naive_utc();
        let stamp = |m: i64| (now - Duration::minutes(m)).format("%Y-%m-%dT%H:%M:%S%.3fZ");
        // three cut off (two at the same minute), one that is not
        for (n, ago) in [(1, 30), (2, 10), (3, 10)] {
            let at = stamp(ago);
            let resets = (now + Duration::minutes(60)).and_utc().timestamp();
            let line = format!(
                "{{\"type\":\"assistant\",\"uuid\":\"u{n}\",\"timestamp\":\"{at}\",\"cwd\":\"/p\",\"error\":\"rate_limit\",\"quotaLimits\":{{\"resetsAt\":{resets}}},\"message\":{{\"role\":\"assistant\",\"content\":\"limit\"}}}}\n"
            );
            std::fs::write(
                proj.join(format!("0000000{n}-0000-0000-0000-000000000000.jsonl")),
                line,
            )
            .expect("a transcript");
        }
        let fine = format!(
            "{{\"type\":\"assistant\",\"uuid\":\"u9\",\"timestamp\":\"{}\",\"message\":{{\"role\":\"assistant\",\"content\":\"ok\"}}}}\n",
            stamp(5)
        );
        std::fs::write(
            proj.join("00000009-0000-0000-0000-000000000000.jsonl"),
            fine,
        )
        .expect("a transcript");
        let a_env = chatq_core::autoscan::Env {
            fl: env.fl,
            zone,
            claude_home: env.claude_home.clone(),
        };
        let skip = CiSet::new();
        let (mut c1, mut c2) = (CiMap::new(), CiMap::new());
        let mut reads = 0;
        let mine = scan(&env, now, SCAN_HOURS, &skip, &mut c1, &mut reads).expect("a scan");
        let theirs = core::scan(&a_env, now, SCAN_HOURS, &skip, &mut c2).expect("a scan");
        assert_eq!(mine.len(), 3);
        assert_eq!(reads, 4);
        let key = |c: &CutOff| {
            (
                c.id.clone(),
                c.at,
                c.resets_at,
                c.limit_uuid.clone(),
                c.at_ticks,
                c.why.clone(),
                c.cwd.clone(),
                c.path.clone(),
            )
        };
        assert_eq!(
            mine.iter().map(key).collect::<Vec<_>>(),
            theirs.iter().map(key).collect::<Vec<_>>()
        );
        // what the collector adds: a title and the project folder
        assert!(mine.iter().all(|c| c.group == "grp" && !c.title.is_empty()));
    }

    #[test]
    fn a_key_is_the_id_and_the_limit_record_or_the_time() {
        let c = |id: &str, u: &str, at: Option<i64>| CutOff {
            id: id.into(),
            limit_uuid: u.into(),
            at,
            ..CutOff::default()
        };
        assert_eq!(cut_key(&c("a-b", "u-1", None)).as_deref(), Some("a-b_u-1"));
        assert_eq!(
            cut_key(&c("a", "", Some(0))).as_deref(),
            Some("a_621355968000000000")
        );
        assert_eq!(cut_key(&c("a", "", None)), None);
        assert_eq!(cut_key(&c("", "u", Some(0))), None);
        assert_eq!(cut_key(&c("a", "u u", None)), None);
        assert_eq!(cut_key(&c("a", "u\n", None)).as_deref(), Some("a_u\n"));
    }

    #[test]
    fn a_key_without_a_uuid_keeps_the_ticks_of_the_time() {
        let c = CutOff {
            id: "a".into(),
            at: Some(0),
            at_ticks: Some(621_355_968_001_234_567),
            ..CutOff::default()
        };
        assert_eq!(cut_key(&c).as_deref(), Some("a_621355968001234567"));
    }

    #[test]
    fn the_newest_sort_puts_a_null_last_and_keeps_up_to_16_ties_on_core() {
        let env = Env {
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            ..Env::real(Flavour::Core)
        };
        // (name, at): three tied at 5, an older one, a newer one, a null
        let mut rows: Vec<(u8, Option<i64>)> = vec![
            (0, Some(5_000)),
            (1, None),
            (2, Some(5_000)),
            (3, Some(1_000)),
            (4, Some(5_000)),
            (5, Some(9_000)),
        ];
        sort_newest_by(&mut rows, |r| r.1, &env);
        let order: Vec<u8> = rows.iter().map(|r| r.0).collect();
        assert_eq!(order, [5, 0, 2, 4, 3, 1]);
        // 16 tied rows keep their order
        let mut tied: Vec<(u8, Option<i64>)> = (0..16).map(|n| (n, Some(7_000))).collect();
        sort_newest_by(&mut tied, |r| r.1, &env);
        let order: Vec<u8> = tied.iter().map(|r| r.0).collect();
        assert_eq!(order, (0..16).collect::<Vec<u8>>());
    }

    #[test]
    fn casts_follow_powershell() {
        let int = |v: Value| {
            to_int(
                &v,
                "System.Int32",
                i32::MIN as i64,
                i32::MAX as i64,
                Flavour::Core,
            )
        };
        assert_eq!(int(serde_json::json!(499.5)), Ok(500));
        assert_eq!(int(serde_json::json!(500.5)), Ok(500));
        assert_eq!(int(serde_json::json!("0x1F4")), Ok(500));
        assert_eq!(int(serde_json::json!(true)), Ok(1));
        assert!(int(serde_json::json!("abc")).is_err());
        assert!(int(serde_json::json!(1e12)).is_err());
        assert!(int(serde_json::json!([600])).is_err());
    }
}
