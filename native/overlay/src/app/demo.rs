// Demo mode's triggers (docs/overlay-demo.md; native/SPEC.md "The scene
// seam"): what a scene's `patch` lines lay over the host's overlay.json,
// and the events `fire` says at once. A patch changes the data, not the
// line: the overlay reads the patched snapshot as it would the host's, so
// the gauges, the quests, NEW QUEST, the card and the skin's events
// (events::Watch) all answer through their own code, and a change to any
// of them shows in a demo with no change here. The host goes on writing
// overlay.json under it; a key no patch names stays the host's.
//
// A patch is a JSON object; every key is optional:
// - `usage`: [{provider, window, percent, limited, severity, resetsIn}] -
//   that window of that provider's gauge (made if missing); resetsIn in
//   minutes from the patch.
// - `rows`: [{key | match, remove, ago, resetsIn, ...row fields}] - the row
//   of that key (a new one, a made-up chat, if none has it), or every row
//   whose title, project or key holds `match` (any case; "" is every row,
//   a `provider` with it narrows to that provider's); its fields laid over,
//   or the row taken out with `remove`. `ago` is seconds before the patch
//   for `since`; a `status` with neither ago nor since starts now, as the
//   host's does, so the change is news.
// - `only`: true - the rows a patch names, and no others (no real chats on
//   show).
// - `header`, `config`: objects laid over the snapshot's, key by key (an
//   `ask`, `reload`, `sys`, `notes`; `hudSize`, `theme`).
// - `pickups`: [{id, key, verb, what, red, ago}] - lines for the pickup log,
//   after the host's (with `only`, in their place). `ago` is seconds before
//   the patch. Each patch's ids are its own, so a take played again shows
//   them again. While a scene is on the log shows `demo:` keys alone.
// Patches lay over each other in order; `unpatch` (or `end`) lets all go.

use serde_json::{Map, Value, json};

use super::App;
use crate::{events, pick, selflog, ui};

/// The events `fire` knows: the ids events::Watch, the clock and the
/// pointer give the picker.
pub(crate) const FIRE: [&str; 33] = [
    "start", "queue", "resume", "perm", "ques", "wait", "done", "o529", "crash", "restart", "cut",
    "del", "m5", "m20", "m30", "reset", "u75", "u90", "weekly", "reload", "allidle", "morning",
    "late", "back", "talk", "poke", "drag", "unmask", "tokfirst", "tokheavy", "tokday", "taskdone",
    "taskfail",
];

fn eq(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn holds(row: &Value, m: &str) -> bool {
    let m = m.to_lowercase();
    ["title", "project", "key"]
        .iter()
        .any(|k| s(row, k).to_lowercase().contains(&m))
}

/// The patch with its times made epoch ms at `now`: ago, resetsIn and a
/// status's start. Done once, as the line comes, so a patch read again
/// each snapshot is the same patch.
pub(super) fn stamp(mut p: Value, now: i64) -> Value {
    if let Some(us) = p.get_mut("usage").and_then(Value::as_array_mut) {
        for u in us {
            if let Some(m) = u.get("resetsIn").and_then(Value::as_f64) {
                u["resetsAt"] = json!(now + (m * 60_000.0) as i64);
            }
        }
    }
    if let Some(rs) = p.get_mut("rows").and_then(Value::as_array_mut) {
        for r in rs {
            if let Some(a) = r.get("ago").and_then(Value::as_f64) {
                r["since"] = json!(now - (a * 1000.0) as i64);
            } else if r.get("status").is_some() && r.get("since").is_none() {
                r["since"] = json!(now);
            }
            if let Some(m) = r.get("resetsIn").and_then(Value::as_f64) {
                r["resetsAt"] = json!(now + (m * 60_000.0) as i64);
            }
        }
    }
    if let Some(ps) = p.get_mut("pickups").and_then(Value::as_array_mut) {
        for (i, x) in ps.iter_mut().enumerate().filter(|(_, x)| x.is_object()) {
            let ago = x.get("ago").and_then(Value::as_f64).unwrap_or(0.0);
            x["at"] = json!(now - (ago * 1000.0) as i64);
            x["id"] = json!(format!("{}@{now}.{i}", s(x, "id")));
        }
    }
    p
}

fn lay(dst: &mut Value, src: &Value, skip: &[&str]) {
    let (Some(d), Some(o)) = (dst.as_object_mut(), src.as_object()) else {
        return;
    };
    for (k, v) in o {
        if !skip.contains(&k.as_str()) {
            d.insert(k.clone(), v.clone());
        }
    }
}

fn obj<'a>(v: &'a mut Value, k: &str) -> &'a mut Map<String, Value> {
    if !v.get(k).is_some_and(Value::is_object) {
        v[k] = json!({});
    }
    v[k].as_object_mut().unwrap()
}

fn arr<'a>(v: &'a mut Value, k: &str) -> &'a mut Vec<Value> {
    if !v.get(k).is_some_and(Value::is_array) {
        v[k] = json!([]);
    }
    v[k].as_array_mut().unwrap()
}

/// The status counts the tray and the HUD read, as the host counts them
/// from the rows.
fn counts(rows: &[Value]) -> Value {
    let mut c: Map<String, Value> = [
        "waiting",
        "needsInput",
        "busy",
        "running",
        "idle",
        "queued",
        "cutOff",
        "unread",
        "auto",
    ]
    .iter()
    .map(|k| (k.to_string(), json!(0)))
    .collect();
    for r in rows.iter().filter(|r| !crate::model::row_task(r)) {
        let k = match s(r, "status") {
            "waiting" => "waiting",
            "needs-input" => "needsInput",
            "busy" => "busy",
            "running" => "running",
            "idle" => "idle",
            "queued" => "queued",
            "cutoff" => "cutOff",
            _ => continue,
        };
        c[k] = json!(c[k].as_i64().unwrap_or(0) + 1);
        if r.get("unread").and_then(Value::as_bool) == Some(true) {
            c["unread"] = json!(c["unread"].as_i64().unwrap_or(0) + 1);
        }
    }
    Value::Object(c)
}

/// The snapshot `base` with the patches laid over it, in order.
pub(crate) fn apply(base: &Value, patches: &[Value]) -> Value {
    if patches.is_empty() {
        return base.clone();
    }
    let mut v = if base.is_object() {
        base.clone()
    } else {
        json!({})
    };
    let mut named: Vec<String> = Vec::new();
    let mut rows_touched = false;
    let mut only = false;
    let mut picks: Vec<Value> = Vec::new();
    for p in patches {
        if let Some(a) = p.get("pickups").and_then(Value::as_array) {
            picks.extend(a.iter().cloned());
        }
        if let Some(h) = p.get("header") {
            let mut hv = Value::Object(obj(&mut v, "header").clone());
            lay(&mut hv, h, &[]);
            v["header"] = hv;
        }
        if let Some(c) = p.get("config") {
            let mut cv = Value::Object(obj(&mut v, "config").clone());
            lay(&mut cv, c, &[]);
            v["config"] = cv;
        }
        for u in p
            .get("usage")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let (prov, win) = (s(u, "provider"), s(u, "window"));
            let mut hv = Value::Object(obj(&mut v, "header").clone());
            let usage = arr(&mut hv, "usage");
            let i = match usage.iter().position(|x| eq(s(x, "provider"), prov)) {
                Some(i) => i,
                None => {
                    usage.push(json!({ "provider": prov, "windows": [] }));
                    usage.len() - 1
                }
            };
            let wins = arr(&mut usage[i], "windows");
            let j = match wins.iter().position(|w| eq(s(w, "label"), win)) {
                Some(j) => j,
                None => {
                    wins.push(json!({ "label": win, "percent": 0, "limited": false }));
                    wins.len() - 1
                }
            };
            lay(&mut wins[j], u, &["provider", "window", "resetsIn"]);
            v["header"] = hv;
        }
        for r in p
            .get("rows")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            rows_touched = true;
            let skip = ["match", "remove", "ago", "resetsIn"];
            let remove = r.get("remove").and_then(Value::as_bool) == Some(true);
            let rows = arr(&mut v, "rows");
            let hit: Vec<usize> = if let Some(m) = r.get("match").and_then(Value::as_str) {
                // a provider given with a match narrows it to that provider's
                let prov = r.get("provider").and_then(Value::as_str);
                (0..rows.len())
                    .filter(|&i| holds(&rows[i], m))
                    .filter(|&i| prov.is_none_or(|p| eq(s(&rows[i], "provider"), p)))
                    .collect()
            } else {
                let key = s(r, "key");
                match rows.iter().position(|x| s(x, "key") == key) {
                    Some(i) => vec![i],
                    None if !key.is_empty() && !remove => {
                        let now = ui::epoch_ms();
                        rows.push(json!({
                            "key": key, "kind": "session", "provider": "claude", "status": "idle",
                            "where": "here", "title": key, "project": key, "prompt": "",
                            "stateText": "", "since": now,
                        }));
                        vec![rows.len() - 1]
                    }
                    None => Vec::new(),
                }
            };
            for &i in hit.iter().rev() {
                if remove {
                    rows.remove(i);
                } else {
                    lay(&mut rows[i], r, &skip);
                    named.push(s(&rows[i], "key").to_string());
                }
            }
        }
        only |= p.get("only").and_then(Value::as_bool) == Some(true);
    }
    if only {
        arr(&mut v, "rows").retain(|r| named.iter().any(|k| k == s(r, "key")));
        // the host's lines are real chats': none of them
        arr(&mut v, "pickups").clear();
    }
    if !picks.is_empty() {
        arr(&mut v, "pickups").append(&mut picks);
    }
    if rows_touched || only {
        let c = counts(arr(&mut v, "rows"));
        v["counts"] = c;
    }
    v
}

/// The usage window or provider `m` names, the first with none.
fn usage_of(look: &events::Look, id: &str, m: &str) -> Option<events::Usage> {
    look.usage
        .iter()
        .find(|u| m.is_empty() || eq(&u.provider, m) || eq(&u.window, m))
        .or_else(|| {
            look.usage
                .iter()
                .find(|u| u.window == "week" || id != "weekly")
        })
        .cloned()
}

/// The event of a `fire <id> [m]` over `look`; the desk device's link says it
/// too (device/talk.rs).
pub(crate) fn fired(id: &'static str, m: &str, look: &events::Look, now: i64) -> events::Ev {
    // a task's end is about a task: one that ended so, or any row's name
    let task = match id {
        "taskdone" | "taskfail" => look
            .tasks
            .iter()
            .find(|(_, code)| (*code == 0) == (id == "taskdone")),
        _ => None,
    };
    let code = task.map_or(1, |t| t.1);
    let chat = task
        .map(|t| &t.0)
        .into_iter()
        .chain(&look.rows)
        .find(|r| {
            m.is_empty()
                || [&r.title, &r.project, &r.key]
                    .iter()
                    .any(|x| x.to_lowercase().contains(&m.to_lowercase()))
        })
        .cloned();
    let usage = usage_of(look, id, m);
    let minutes = match id {
        "m5" => Some(5),
        "m20" => Some(20),
        "m30" => Some(30),
        "done" | "wait" | "perm" | "ques" => chat
            .as_ref()
            .and_then(|r| r.since)
            .map(|s| ((now - s) / events::MIN).max(1)),
        "reload" => Some(1),
        _ => None,
    };
    events::Ev {
        id,
        count: 1,
        chat,
        hours: usage
            .as_ref()
            .and_then(|u| u.window.strip_suffix('h')?.parse().ok())
            .or(Some(2)),
        usage,
        n: Some(look.idle() as i64),
        minutes,
        force: true,
        user: true,
        demo: true,
        // a token event's figures: the sums now, as the host wrote them
        slots: match id {
            "taskfail" => [("code", code.to_string())].into(),
            _ => look
                .tokens
                .as_ref()
                .map(|t| events::token_slots(id, t))
                .unwrap_or_else(|| match id {
                    "reload" => [("window", look.reload_window.clone())].into(),
                    _ => Default::default(),
                }),
        },
        ..events::Ev::default()
    }
}

impl App {
    /// The snapshot as drawn: the host's, under a demo's patches.
    pub(super) fn snap_now(&self) -> Value {
        let base = self
            .hold
            .last
            .as_ref()
            .map_or(Value::Null, |s| (*s.v).clone());
        match self.cue.as_ref() {
            Some(q) if !q.patches.is_empty() => apply(&base, &q.patches),
            _ => base,
        }
    }

    /// The patches changed: the snapshot read anew and drawn. `quiet` (the
    /// patches let go) has the events watch take the real data as said,
    /// so going back is no news.
    pub(super) fn resnap(&mut self, quiet: bool) {
        if self.hold.last.is_none() {
            return;
        }
        self.snap = std::rc::Rc::new(self.snap_now());
        self.put_permits();
        if quiet {
            let look = events::Look::of(&self.snap);
            let _ = self.watch.diff(&look, ui::epoch_ms());
            self.look = look;
        } else {
            self.lines_taken();
        }
        self.redraw();
    }

    /// `fire <id> [match]`: the event said now, past the picker's gates
    /// and its day cap, which it does not count toward (Ev.demo), about the first row holding
    /// `match` (any row with none) and the usage window or provider it
    /// names (the first with none). `weekly` opens the weekly talk.
    pub(super) fn demo_fire(&mut self, id: &'static str, m: &str) {
        let now = ui::epoch_ms();
        if id == "weekly" {
            let usage = usage_of(&self.look, id, m);
            let opened = usage.as_ref().is_some_and(|u| self.talk_weekly(u));
            selflog::line(&format!(
                "ui scene: fire weekly, {}",
                if opened { "talk opened" } else { "no talk" }
            ));
            return;
        }
        let ev = fired(id, m, &self.look, now);
        let at = pick::At {
            ms: now,
            wall: &crate::clock::local_wall,
        };
        let words = pick::Words::of(self.anim.skin(), &self.phrases);
        selflog::line(&format!("ui scene: fire {id}"));
        self.lines.emit(ev, &words, &at);
        self.lines_tick(std::time::Instant::now());
        self.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000_000;

    fn base() -> Value {
        json!({
            "header": { "usage": [ { "provider": "claude", "windows": [
                { "label": "5h", "percent": 40, "limited": false },
                { "label": "week", "percent": 12, "limited": false } ] } ] },
            "counts": { "idle": 2 },
            "rows": [
                { "key": "s:1", "provider": "claude", "title": "Add retry", "project": "billing-api", "status": "idle", "since": T - 60_000 },
                { "key": "s:2", "provider": "claude", "title": "Fix login", "project": "web-app", "status": "idle", "since": T - 60_000 }
            ]
        })
    }

    /// A usage patch moves that window only, makes a window or provider
    /// it does not find, and turns resetsIn into resetsAt at the patch.
    #[test]
    fn a_usage_patch_moves_its_window() {
        let p = stamp(
            json!({ "usage": [
                { "provider": "Claude", "window": "5h", "percent": 91, "resetsIn": 30 },
                { "provider": "codex", "window": "week", "percent": 5 } ] }),
            T,
        );
        let v = apply(&base(), &[p]);
        let w = &v["header"]["usage"][0]["windows"];
        assert_eq!(
            (w[0]["percent"].clone(), w[1]["percent"].clone()),
            (json!(91), json!(12))
        );
        assert_eq!(w[0]["resetsAt"], json!(T + 30 * 60_000));
        assert!(w[0].get("resetsIn").is_none() && w[0].get("window").is_none());
        assert_eq!(v["header"]["usage"][1]["windows"][0]["percent"], json!(5));
        assert_eq!(v["rows"], base()["rows"], "rows untouched");
        assert_eq!(v["counts"], base()["counts"], "counts the host's");
    }

    /// A row patch by match lays its fields over every row it holds, a
    /// status starting now; a new key is a made-up chat; remove takes a row
    /// out; only keeps the named rows; the counts follow the rows.
    #[test]
    fn a_row_patch_changes_adds_and_hides_rows() {
        let p = stamp(
            json!({ "rows": [ { "match": "BILLING", "status": "busy" } ] }),
            T,
        );
        let v = apply(&base(), std::slice::from_ref(&p));
        assert_eq!(
            (s(&v["rows"][0], "status"), v["rows"][0]["since"].clone()),
            ("busy", json!(T))
        );
        assert_eq!(s(&v["rows"][1], "status"), "idle");
        assert_eq!(
            (v["counts"]["busy"].clone(), v["counts"]["idle"].clone()),
            (json!(1), json!(1))
        );
        let fake = stamp(
            json!({ "rows": [ { "key": "demo:1", "title": "Ship it", "status": "waiting", "ago": 120 } ], "only": true }),
            T,
        );
        let v = apply(&base(), &[p, fake]);
        let keys: Vec<&str> = v["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| s(r, "key"))
            .collect();
        assert_eq!(keys, ["s:1", "demo:1"]);
        assert_eq!(v["rows"][1]["since"], json!(T - 120_000));
        // "" is every row; a provider with a match narrows it
        let lim = apply(
            &base(),
            &[json!({ "rows": [ { "match": "", "provider": "codex", "status": "cutoff" } ] })],
        );
        assert_eq!(lim["counts"]["cutOff"], json!(0), "no codex rows");
        let lim = apply(
            &base(),
            &[json!({ "rows": [ { "match": "", "provider": "claude", "status": "cutoff" } ] })],
        );
        assert_eq!(lim["counts"]["cutOff"], json!(2));
        let gone = apply(
            &base(),
            &[json!({ "rows": [ { "key": "s:2", "remove": true } ] })],
        );
        assert_eq!(gone["rows"].as_array().unwrap().len(), 1);
    }

    /// On the App: a `patch` line redraws the snapshot at once with the
    /// gauge moved, and the events watch sees it as news (u90); the host's
    /// next snapshot is patched too; `unpatch` gives the host's back, no
    /// news; `fire` turns the skin's lines on; `end` lets patches go.
    #[test]
    fn patch_lines_drive_the_snapshot_and_the_watch() {
        use std::time::Instant;
        let mut a = super::super::test_app("demo-patch");
        let host = |pct: i64| {
            let mut b = base();
            b["schema"] = json!(1);
            b["at"] = json!(ui::epoch_ms());
            b["header"]["usage"][0]["windows"][0]["percent"] = json!(pct);
            serde_json::to_vec(&b).unwrap()
        };
        assert!(a.hold.take(Some(&host(40)), Instant::now()));
        a.taken(Instant::now());
        let pct = |a: &App| a.snap["header"]["usage"][0]["windows"][0]["percent"].clone();
        let file = a.data.join("scene-in");
        let send = |a: &mut App, l: &str| {
            std::fs::write(&file, format!("{l}\n")).unwrap();
            a.cue_poll();
        };
        send(
            &mut a,
            r#"patch {"usage":[{"provider":"claude","window":"5h","percent":91}]}"#,
        );
        assert_eq!(pct(&a), json!(91));
        assert!(a.scene_mutes(), "lines off until asked");
        // the watch took 91 as news: the same look again says nothing more
        let again = a.watch.diff(&events::Look::of(&a.snap), ui::epoch_ms());
        assert!(again.is_empty(), "u90 said once");
        // the host writes again: still patched
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(a.hold.take(Some(&host(41)), Instant::now()));
        a.taken(Instant::now());
        assert_eq!(pct(&a), json!(91));
        send(&mut a, "unpatch");
        assert_eq!(pct(&a), json!(41));
        send(&mut a, "fire done billing");
        assert!(!a.scene_mutes(), "a fire turns the lines on");
        send(
            &mut a,
            r#"patch {"usage":[{"provider":"claude","window":"5h","percent":75}]}"#,
        );
        send(&mut a, "end");
        assert!(a.cue.is_none());
        assert_eq!(pct(&a), json!(41));
    }

    /// The tray's End demo: `scene ended` goes to the director in
    /// scene-out, and the scene is off, its patch gone. The desk device's
    /// file is there while the scene is, and gone with it.
    #[test]
    fn end_demo_tells_the_director_and_ends_the_scene() {
        let mut a = super::super::test_app("demo-end");
        std::fs::write(
            a.data.join("scene-in"),
            "patch {\"usage\":[{\"provider\":\"claude\",\"window\":\"5h\",\"percent\":91}]}\n",
        )
        .unwrap();
        std::fs::write(a.data.join("device.json"), "{}").unwrap();
        let shared = a.data.join(crate::device::demo::FILE);
        a.cue_poll();
        assert!(a.cue.is_some());
        let v: Value = serde_json::from_slice(&std::fs::read(&shared).unwrap()).unwrap();
        assert_eq!(v["patches"][0]["usage"][0]["percent"], json!(91));
        a.menu_pick("demo", "end");
        assert!(a.cue.is_none());
        assert!(!shared.exists());
        let out = std::fs::read_to_string(a.data.join("scene-out")).unwrap();
        assert!(out.trim_end().ends_with("scene ended"), "{out}");
    }

    /// Pickups go after the host's, or with `only` in their place; each
    /// patch's ids are its own.
    #[test]
    fn a_pickups_patch_adds_lines_and_only_hides_the_hosts() {
        let mut b = base();
        b["pickups"] = json!([{ "id": "real", "key": "s:1" }]);
        let p = stamp(
            json!({ "pickups": [ { "id": "d1", "key": "demo:1", "verb": "pushed", "ago": 2 } ] }),
            T,
        );
        assert_eq!(p["pickups"][0]["at"], json!(T - 2000));
        let ids = |v: &Value| -> Vec<String> {
            v["pickups"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| s(x, "id").to_string())
                .collect()
        };
        let own = format!("d1@{T}.0");
        assert_eq!(
            ids(&apply(&b, std::slice::from_ref(&p))),
            ["real".to_string(), own.clone()]
        );
        assert_eq!(ids(&apply(&b, &[p, json!({ "only": true })])), [own]);
        assert!(ids(&apply(&b, &[json!({ "only": true })])).is_empty());
    }

    /// header and config lay over key by key; no patch is the host's own.
    #[test]
    fn header_and_config_lay_over_and_no_patch_is_the_base() {
        let v = apply(
            &base(),
            &[json!({ "header": { "reload": [1] }, "config": { "hudSize": 200 } })],
        );
        assert_eq!(v["header"]["reload"], json!([1]));
        assert_eq!(v["header"]["usage"], base()["header"]["usage"]);
        assert_eq!(v["config"]["hudSize"], json!(200));
        assert_eq!(apply(&base(), &[]), base());
    }
}
