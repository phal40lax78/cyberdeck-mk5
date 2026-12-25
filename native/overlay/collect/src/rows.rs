//! The rows: ports [Get-ChatOverlayRows](src/overlay-data.ps1) and the
//! header's counts from [Invoke-ChatOverlayCycle](src/overlay-data.ps1).
//!
//! A row is the pscustomobject PowerShell builds, its keys in their written
//! order; keys added later (`background`, `auto`, `resetsAt`, `stop`,
//! `stateWords`)
//! go at the end, as Set-ChatqProp adds them, and a key set again keeps its
//! place. Pinned by native/vectors/overlay-rows.json.

use crate::types::{
    AutoState, BgInfo, CiMap, CiSet, CutOff, Entry, Env, JobView, OpenTab, PENDING_TEXT, Row,
    TextState,
};
use crate::words::{
    background_words, cap_prompt, cut_off_reset, cut_off_words, deferral, field, format_title,
    overlay_ms, project_leaf, ps_int, state_text, state_words, stop_of, text, where_of,
};
use chatq_core::json::{eq_str, get, ieq, truthy};
use chatq_core::provider::Cli;
use chatq_core::time::{Flavour, Instant, date_of_in};
use serde_json::{Value, json};
use std::cmp::Ordering;

/// What Get-ChatOverlayRows reads.
#[derive(Clone, Copy)]
pub struct RowsIn<'a> {
    /// `-Sessions`: `$live`, the alive interactive registry entries in
    /// registry (file-name) order
    pub sessions: &'a [Entry],
    /// `-Texts`: `$Ctx.Text`
    pub texts: &'a TextState,
    /// `-Jobs`: `$Ctx.Jobs`
    pub jobs: &'a [JobView],
    /// `-Eta`, by job id
    pub eta: &'a CiMap<String>,
    /// `-Now`: the pass's
    pub now: Instant,
    /// `-CutOff`
    pub cutoff: &'a [CutOff],
    /// `-Unread`
    pub unread: &'a CiSet,
    /// `-Auto`, by session id
    pub auto: &'a CiMap<AutoState>,
    /// `-Background`, by session id
    pub background: &'a CiMap<BgInfo>,
    /// `-Tabs`
    pub tabs: &'a [OpenTab],
    /// `-SendAt`, by job id
    pub send_at: &'a CiMap<Instant>,
}

/// `$rankOf`, case-blind: None for a state with no rank.
pub fn rank_of(state: &str) -> Option<f64> {
    Some(match state.to_lowercase().as_str() {
        "waiting" | "needs-input" => 0.0,
        "cutoff" => 0.5,
        "busy" => 1.0,
        "running" => 2.0,
        "idle" => 3.0,
        "queued" => 4.0,
        _ => return None,
    })
}

/// A rank as the row holds it: Int32, but the cut-off's Double 0.5.
fn rank_value(r: f64) -> Value {
    if r.fract() == 0.0 {
        Value::from(r as i64)
    } else {
        Value::from(r)
    }
}

fn num(row: &Row, k: &str) -> f64 {
    field(row, k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn opt<T: Into<Value>>(v: Option<T>) -> Value {
    v.map_or(Value::Null, Into::into)
}

fn some_text(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|t| !t.is_empty())
}

/// Get-ChatOverlayRows. `age_now` is the instant the stateText ages are
/// told from: PowerShell's Get-ChatAge reads `[datetime]::Now`, not -Now.
pub fn rows(i: &RowsIn, age_now: Instant, env: &Env) -> Vec<Row> {
    let zone = env.zone;
    // A local DateTime made by ToLocalTime (Get-Date, ConvertTo-ChatqDate,
    // a SendAt) keeps .NET's repeated-hour bit, so its ms are the instant's
    // own, as a text's Mtime (an instant) does.
    let now_ms = i.now.timestamp_millis();
    let mut rows: Vec<Row> = Vec::new();
    // $bySid: a session id's row, by its place in `rows`
    let mut by_sid: CiMap<usize> = CiMap::new();

    for s in i.sessions {
        if s.session_id.is_empty() {
            continue;
        }
        let st = if ieq(&s.status, "waiting") || ieq(&s.status, "busy") {
            s.status.clone()
        } else {
            "idle".to_string()
        };
        let rank = rank_of(&st).expect("a session state has a rank");
        let mut since = None;
        for v in [&s.status_updated_at, &s.updated_at, &s.started_at] {
            if truthy(v.as_ref()) {
                since = overlay_ms(v.as_ref());
                break;
            }
        }
        let wf = s.waiting_for.as_ref();
        let detail = if !ieq(&st, "waiting") || !truthy(wf) {
            Value::Null
        } else if let Some(Value::String(w)) = wf {
            Value::from(w.clone())
        } else {
            Value::from("needs you")
        };
        let where_ = where_of(&s.entrypoint);
        if let Some(&ix) = by_sid.get(&s.session_id) {
            let row = &mut rows[ix];
            let mut pids = row["pids"].as_array().cloned().unwrap_or_default();
            pids.push(Value::from(s.pid));
            row.insert("pids".into(), Value::Array(pids));
            if !truthy(row.get("where")) || where_ == "run" {
                row.insert("where".into(), Value::from(where_));
            }
            if rank < num(row, "rank") {
                row.insert("status".into(), Value::from(st.clone()));
                row.insert("chat".into(), Value::from(st.clone()));
                row.insert("rank".into(), rank_value(rank));
                row.insert("detail".into(), detail);
                row.insert("since".into(), opt(since));
            }
            continue;
        }
        let t = i.texts.text.get(&s.session_id);
        let has_path = |t: &crate::types::TextEntry| {
            t.path.as_ref().is_some_and(|p| !p.as_os_str().is_empty())
        };
        let idle = ieq(&st, "idle");
        if idle && t.is_some_and(|t| !has_path(t)) {
            continue;
        }
        if idle && let Some(a) = t.and_then(|t| t.active_at).filter(|&a| a != 0) {
            since = Some(a);
        }
        let title = t
            .and_then(|t| {
                [&t.custom_title, &t.sidecar, &t.ai_title, &t.first]
                    .into_iter()
                    .find_map(some_text)
            })
            .unwrap_or(&s.name)
            .to_string();
        if since.is_none_or(|v| v == 0)
            && let Some(m) = t.and_then(|t| t.mtime)
        {
            since = Some(m.timestamp_millis());
        }
        let leaf = project_leaf(&s.cwd, env.fl);
        let mut prompt = t.and_then(|t| some_text(&t.prompt)).map(str::to_string);
        let mut kind = opt(t.and_then(|t| t.prompt_kind).map(|k| k.as_str()));
        // working on something sent that has left no record for 3 s
        // Deferred: DEFERRED.md "Naming a command while it runs"
        if ieq(&st, "busy")
            && let Some(p) = t.and_then(|t| t.pending).filter(|&p| p != 0)
            && now_ms - p >= 3000
        {
            prompt = Some(PENDING_TEXT.to_string());
            kind = Value::from("pending");
        }
        let prompt = prompt.map(|p| cap_prompt(&p));
        let mode = t.and_then(|t| some_text(&t.mode)).map(str::to_string);
        let row = json!({
            "key": format!("s:{}", s.session_id), "kind": "session", "provider": "claude",
            "status": st, "chat": st, "rank": rank_value(rank),
            "project": leaf, "title": format_title(&title, 80), "prompt": prompt, "promptKind": kind,
            "detail": detail, "since": since, "sessionId": s.session_id, "pids": [s.pid],
            "cwd": s.cwd, "job": null, "order": 0, "stateText": "",
            "where": where_, "unread": i.unread.contains_key(&s.session_id),
            "mode": mode,
            // false while the title is still the first prompt: the NEW
            // QUEST banner waits for the AI's (card::titled)
            "titled": t.is_none_or(|t| [&t.custom_title, &t.sidecar, &t.ai_title]
                .into_iter()
                .any(|c| some_text(c).is_some())),
        });
        by_sid.insert(s.session_id.clone(), rows.len());
        rows.push(into_row(row));
    }

    // the chats a queued or running job of either provider has a row for:
    // a Codex job's watch tab makes none beside it
    let mut live_job = CiSet::new();
    for jw in i.jobs {
        let j = &jw.job;
        let state = get(Some(j), "state");
        if truthy(get(Some(j), "sessionId"))
            && (eq_str(state, "queued") || eq_str(state, "running"))
        {
            live_job.insert(text(get(Some(j), "sessionId")), ());
        }
    }
    for tb in i.tabs {
        if tb.session_id.is_empty() || by_sid.contains_key(&tb.session_id) {
            continue;
        }
        let sid = &tb.session_id;
        // a job's watch tab says whose job it is and how it ended
        let watch = |row: &mut Row| {
            if !tb.job.is_empty() {
                row.insert("watchJob".into(), tb.job.clone().into());
                row.insert("ended".into(), tb.state.clone().into());
            }
        };
        if Cli::of(&tb.provider) != Cli::Claude {
            // no Claude transcript to wait for: title and time are the
            // tab's own
            if live_job.contains_key(sid) {
                continue;
            }
            let title = if tb.title.is_empty() {
                &tb.label
            } else {
                &tb.title
            };
            let mut row = into_row(json!({
                "key": format!("s:{sid}"), "kind": "session", "provider": tb.provider,
                "status": "idle", "chat": "idle", "rank": 3,
                "project": project_leaf(&tb.cwd, env.fl),
                "title": format_title(title, 80), "prompt": null, "promptKind": null,
                "detail": null, "since": tb.ended_at, "sessionId": sid, "pids": [], "cwd": tb.cwd,
                "job": null, "order": 0, "stateText": "",
                "where": "vscode", "unread": i.unread.contains_key(sid),
                "mode": null,
                "tab": true,
            }));
            watch(&mut row);
            by_sid.insert(sid.clone(), rows.len());
            rows.push(row);
            continue;
        }
        let Some(t) = i.texts.text.get(sid) else {
            continue;
        };
        if !t.path.as_ref().is_some_and(|p| !p.as_os_str().is_empty()) {
            continue;
        }
        let title = [&t.custom_title, &t.sidecar, &t.ai_title, &t.first]
            .into_iter()
            .find_map(some_text)
            .unwrap_or(&tb.label)
            .to_string();
        let prompt = some_text(&t.prompt).map(cap_prompt);
        let since = match t.active_at.filter(|&a| a != 0) {
            Some(a) => Some(a),
            None => t.mtime.map(|m| m.timestamp_millis()),
        };
        let row = json!({
            "key": format!("s:{sid}"), "kind": "session", "provider": "claude",
            "status": "idle", "chat": "idle", "rank": 3,
            "project": project_leaf(&tb.cwd, env.fl),
            "title": format_title(&title, 80), "prompt": prompt,
            "promptKind": opt(t.prompt_kind.map(|k| k.as_str())),
            "detail": null, "since": since, "sessionId": sid, "pids": [], "cwd": tb.cwd,
            "job": null, "order": 0, "stateText": "",
            "where": "vscode", "unread": i.unread.contains_key(sid),
            "mode": some_text(&t.mode),
            "tab": true,
        });
        let mut row = into_row(row);
        watch(&mut row);
        by_sid.insert(sid.clone(), rows.len());
        rows.push(row);
    }

    // background work out on an idle chat
    for &ix in by_sid.values() {
        let r = &mut rows[ix];
        let Some(bg) = i.background.get(&text(r.get("sessionId"))) else {
            continue;
        };
        if !ieq(&text(r.get("status")), "idle") || bg.count <= 0 {
            continue;
        }
        r.insert("status".into(), "busy".into());
        r.insert("chat".into(), "busy".into());
        r.insert("rank".into(), 1.into());
        r.insert("detail".into(), background_words(bg).into());
        if let Some(bs) = bg.since.filter(|&b| b != 0) {
            r.insert("since".into(), bs.into());
        }
        r.insert(
            "background".into(),
            json!({ "count": bg.count, "workflows": bg.workflows, "agents": bg.agents, "shells": bg.shells }),
        );
    }

    // which chats a job takes, and which auto-continue rides on
    let mut taken = CiSet::new();
    let mut auto_waits: CiMap<&Value> = CiMap::new();
    for jw in i.jobs {
        let j = &jw.job;
        let state = get(Some(j), "state");
        if !truthy(get(Some(j), "sessionId"))
            || !(eq_str(state, "queued") || eq_str(state, "running"))
        {
            continue;
        }
        let jsid = text(get(Some(j), "sessionId"));
        let armed = i
            .auto
            .get(&jsid)
            .is_some_and(|a| ieq(&a.state, "armed") || ieq(&a.state, "due"));
        if eq_str(state, "queued") && truthy(get(Some(j), "auto")) && armed {
            auto_waits.insert(jsid, j);
        } else {
            taken.insert(jsid, ());
        }
    }

    let mut on_cut = CiSet::new();
    for c in i.cutoff {
        if c.id.is_empty() || taken.contains_key(&c.id) {
            continue;
        }
        let st = i.auto.get(&c.id);
        let words = cut_off_words(c, st, i.now, zone);
        let aj = auto_waits.get(&c.id).copied();
        let ai = match st {
            Some(a) => json!({
                "state": a.state, "words": a.words, "long": a.long, "why": a.why,
                "seq": a.seq, "jobId": a.job_id, "cutWhy": c.why,
            }),
            None => Value::Null,
        };
        let ji = match aj {
            Some(aj) => json!({
                "seq": ps_int(get(Some(aj), "seq")), "state": "queued",
                "eta": opt(i.eta.get(&text(get(Some(aj), "id"))).cloned()),
            }),
            None => Value::Null,
        };
        let reset = opt(cut_off_reset(c));
        let stop = stop_of(c);
        if let Some(&ix) = by_sid.get(&c.id) {
            let open = &mut rows[ix];
            let status = text(open.get("status"));
            if ieq(&status, "idle") || (ieq(&status, "busy") && truthy(open.get("background"))) {
                open.insert("status".into(), "cutoff".into());
                open.insert("chat".into(), "cutoff".into());
                open.insert("rank".into(), rank_value(0.5));
                open.insert("detail".into(), words.into());
                if let Some(at) = c.at {
                    open.insert("since".into(), at.into());
                }
                open.insert("auto".into(), ai);
                open.insert("resetsAt".into(), reset);
                open.insert("stop".into(), stop.into());
                if let Some(aj) = aj {
                    open.insert("job".into(), ji);
                    on_cut.insert(text(get(Some(aj), "id")), ());
                }
            }
            continue;
        }
        let row = json!({
            "key": format!("c:{}", c.id), "kind": "cutoff", "provider": "claude",
            "status": "cutoff", "chat": "cutoff", "rank": rank_value(0.5),
            "project": project_leaf(&c.cwd, env.fl),
            "title": format_title(&c.title, 80), "prompt": null, "promptKind": null,
            "detail": words, "since": c.at, "sessionId": c.id, "pids": [], "cwd": c.cwd,
            "job": ji, "order": 0, "stateText": "", "path": c.path, "where": "", "unread": false,
            "auto": ai, "resetsAt": reset, "stop": stop,
        });
        rows.push(into_row(row));
        if let Some(aj) = aj {
            on_cut.insert(text(get(Some(aj), "id")), ());
        }
    }

    let mut order = 0;
    for jw in i.jobs {
        let j = &jw.job;
        let id = text(get(Some(j), "id"));
        if on_cut.contains_key(&id) {
            continue;
        }
        let state = text(get(Some(j), "state"));
        let Some(rank) = rank_of(&state) else {
            continue;
        };
        let info = json!({
            "seq": ps_int(get(Some(j), "seq")), "state": state,
            "eta": opt(i.eta.get(&id).cloned()),
            "wait": deferral(j, i.now, env),
        });
        let sid = get(Some(j), "sessionId");
        let hit = if eq_str(get(Some(j), "provider"), "claude") && truthy(sid) {
            by_sid.get(&text(sid)).copied()
        } else {
            None
        };
        if let Some(ix) = hit {
            let h = &mut rows[ix];
            let has_job = truthy(h.get("job"));
            let held = h
                .get("job")
                .and_then(|hj| rank_of(&text(get(Some(hj), "state"))));
            if !has_job || held.is_some_and(|r| rank < r) {
                h.insert("job".into(), info);
            }
            if rank < num(h, "rank") {
                h.insert("rank".into(), rank_value(rank));
                h.insert("status".into(), state.into());
            }
            continue;
        }
        order += 1;
        let lower = state.to_lowercase();
        let when = get(
            Some(j),
            match lower.as_str() {
                "running" => "startedAt",
                "needs-input" => "endedAt",
                _ => "createdAt",
            },
        );
        let since = date_of_in(when, env.fl, zone).map(|t| t.timestamp_millis());
        let result = get(Some(j), "result");
        let reason = get(result, "reason");
        let detail = if lower == "needs-input" && truthy(result) && truthy(reason) {
            Value::from(text(reason))
        } else {
            Value::Null
        };
        let cwd = text(get(Some(j), "cwd"));
        let project = if truthy(get(Some(j), "cwd")) {
            project_leaf(&cwd, env.fl)
        } else {
            String::new()
        };
        let send_at = i.send_at.get(&id).map(|t| t.timestamp_millis());
        let row = json!({
            "key": format!("j:{id}"), "kind": "job", "provider": text(get(Some(j), "provider")),
            "status": state, "rank": rank_value(rank),
            "project": project, "chat": null,
            "title": format_title(&text(get(Some(j), "title")), 80),
            "prompt": jw.first, "promptKind": "job",
            "detail": detail, "since": since, "sessionId": text(sid), "pids": [], "cwd": cwd,
            "job": info, "order": order, "stateText": "", "where": "", "unread": false,
            "sendAt": send_at,
        });
        rows.push(into_row(row));
    }

    // Sort-Object rank, then the oldest first at rank 0, queue order at 4,
    // the newest first at the rest. pwsh 7's is stable; 5.1's is List.Sort,
    // whose ties land where its quicksort puts them ([desktop_sort_by]).
    let key2 = |r: &Row| {
        let rank = num(r, "rank");
        let since = field(r, "since").filter(|v| truthy(Some(v)));
        let s = since.and_then(Value::as_f64).unwrap_or(0.0);
        if rank == 0.0 {
            s
        } else if rank == 4.0 {
            num(r, "order")
        } else {
            -s
        }
    };
    let by = |a: &Row, b: &Row| {
        num(a, "rank")
            .total_cmp(&num(b, "rank"))
            .then(key2(a).total_cmp(&key2(b)))
    };
    match env.fl {
        Flavour::Core => rows.sort_by(by),
        Flavour::Desktop => desktop_sort_by(&mut rows, by),
    }
    for r in &mut rows {
        let st = state_text(r, age_now, zone);
        r.insert("stateText".into(), st.into());
        let sw = state_words(r);
        r.insert("stateWords".into(), sw.into());
    }
    rows
}

/// 5.1's Sort-Object: `List<T>.Sort` on .NET Framework, which (for
/// powershell.exe's target) is ArraySortHelper's DepthLimitedQuickSort, not
/// stable even for a few items; past depth 32 it heap-sorts, which no
/// overlay's rows reach (2^32 of them), so that is left out.
fn desktop_sort_by<T>(v: &mut [T], cmp: impl Fn(&T, &T) -> Ordering) {
    fn swap_if_greater<T>(v: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering, a: usize, b: usize) {
        if a != b && cmp(&v[a], &v[b]) == Ordering::Greater {
            v.swap(a, b);
        }
    }
    fn quick<T>(v: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering, mut left: isize, mut right: isize) {
        loop {
            let (mut i, mut j) = (left, right);
            let middle = i + ((j - i) >> 1);
            swap_if_greater(v, cmp, i as usize, middle as usize);
            swap_if_greater(v, cmp, i as usize, j as usize);
            swap_if_greater(v, cmp, middle as usize, j as usize);
            // the pivot is the middle item at this point, held by index:
            // it moves with each swap below, as .NET holds it by value
            let mut x = middle as usize;
            loop {
                while cmp(&v[i as usize], &v[x]) == Ordering::Less {
                    i += 1;
                }
                while cmp(&v[x], &v[j as usize]) == Ordering::Less {
                    j -= 1;
                }
                if i > j {
                    break;
                }
                if i < j {
                    v.swap(i as usize, j as usize);
                    if x == i as usize {
                        x = j as usize;
                    } else if x == j as usize {
                        x = i as usize;
                    }
                }
                i += 1;
                j -= 1;
                if i > j {
                    break;
                }
            }
            if j - left <= right - i {
                if left < j {
                    quick(v, cmp, left, j);
                }
                left = i;
            } else {
                if i < right {
                    quick(v, cmp, i, right);
                }
                right = j;
            }
            if left >= right {
                break;
            }
        }
    }
    if v.len() > 1 {
        quick(v, &cmp, 0, v.len() as isize - 1);
    }
}

fn into_row(v: Value) -> Row {
    match v {
        Value::Object(m) => m,
        _ => unreachable!("a row is an object"),
    }
}

/// The header's counts (`$counts`), in their order, all Int32.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub waiting: i32,
    pub busy: i32,
    pub idle: i32,
    pub running: i32,
    pub queued: i32,
    pub needs_input: i32,
    pub cut_off: i32,
    pub unread: i32,
    pub auto: i32,
}

impl Counts {
    /// As the header carries them.
    pub fn to_value(&self) -> Value {
        json!({
            "waiting": self.waiting, "busy": self.busy, "idle": self.idle,
            "running": self.running, "queued": self.queued, "needsInput": self.needs_input,
            "cutOff": self.cut_off, "unread": self.unread, "auto": self.auto,
        })
    }
}

/// The header's counts over the rows and `$Ctx.Jobs` (after the
/// answered-jobs filter): the session rows' `chat` (tab rows are session
/// rows; an open cut-off's chat is `cutoff`, counted nowhere), every job
/// of a state, and the rows cut off, unread, and cut off with a continue
/// auto-continue holds (`auto.state` armed or due). A VS Code task is none
/// of these.
pub fn counts(rows: &[Row], jobs: &[JobView]) -> Counts {
    let rows: Vec<&Row> = rows
        .iter()
        .filter(|r| !eq_str(field(r, "kind"), crate::tasks::KIND))
        .collect();
    let chats: Vec<String> = rows
        .iter()
        .filter(|r| eq_str(field(r, "kind"), "session"))
        .map(|r| text(field(r, "chat")))
        .collect();
    let chat = |w: &str| chats.iter().filter(|c| ieq(c, w)).count() as i32;
    let job = |w: &str| {
        jobs.iter()
            .filter(|j| eq_str(get(Some(&j.job), "state"), w))
            .count() as i32
    };
    let cut = |r: &&&Row| eq_str(field(r, "status"), "cutoff");
    Counts {
        waiting: chat("waiting"),
        busy: chat("busy"),
        idle: chat("idle"),
        running: job("running"),
        queued: job("queued"),
        needs_input: job("needs-input"),
        cut_off: rows.iter().filter(cut).count() as i32,
        unread: rows.iter().filter(|r| truthy(field(r, "unread"))).count() as i32,
        auto: rows
            .iter()
            .filter(cut)
            .filter(|r| {
                let a = field(r, "auto");
                truthy(a) && {
                    let s = get(a, "state");
                    eq_str(s, "armed") || eq_str(s, "due")
                }
            })
            .count() as i32,
    }
}
