//! An alert that can be answered: its registry entry, its link and its
//! sealed card, as [New-ChatqReplyAlert],
//! [Get-ChatqReplyLink] and [Open-ChatqReplyWindow] in src/phone.ps1 make
//! them. Vector: native/vectors/reply-register.json. The whole answer's half
//! of the registration, [Update-ChatqReplyFull](src/phone-down.ps1), is
//! [update_full]: it sends the answer (down.rs) first, its vector is
//! native/vectors/send-down.json. [Get-ChatqPickTag],
//! [New-ChatqRandomName] and the card's seal are seal.rs's.
//!
//! The caller's clock, zone and random bytes are parameters, not an Env:
//! the Env trait comes with the sender, which hands these over.

use crate::down;
use crate::join::uri_part_units;
use crate::seal::{pick_tag, random_name, seal_card};
use chatq_core::checkpoint::limit_text;
use chatq_core::jobs::ps_int;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::paths::Paths;
use chatq_core::replyconfig::ReplyConfig;
use chatq_core::replystate::{self, AlertEntry, Permit};
use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chrono::{TimeDelta, Timelike};
use serde_json::Value;
use std::fs;

/// How many characters of the chat's title the page's heading gets
/// (Format-ChatTitle's 60), marked when cut.
const TITLE_CHARS: usize = 60;

/// What the registry writes need to know of the moment: the data folder, the
/// clock (`Get-Date`), the edition whose JSON grammar reads the file and the
/// zone a zoneless time in it is read in.
pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
}

/// New-ChatqReplyAlert's parameters besides the reply config.
#[derive(Default)]
pub struct NewReply<'a> {
    /// `-Event`
    pub event: &'a str,
    /// `-Job`: the job as read from disk
    pub job: Option<&'a Value>,
    /// `-UsageKind`: "soon" or "reset"
    pub usage_kind: Option<&'a str>,
    /// `-Permit`: kept in the registry entry
    pub permit: Option<Permit>,
    /// `-Card`: the permission card's plaintext, sealed here
    pub card: Option<&'a str>,
    /// `-SeenAt`: when the alert's words are older than the alert
    pub seen_at: Option<Instant>,
    /// `-Status`: the alert's footer
    pub status: Option<&'a str>,
}

/// What New-ChatqReplyAlert returns: `Aid`, `Link`, and the `UsageKind`,
/// `Card` (sealed) and `Status` kept with it, so a link made again after the
/// whole answer went (Update-ChatqReplyFull) keeps its `w=`, `r=` and `s=`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registered {
    pub aid: String,
    pub link: String,
    pub usage_kind: Option<String>,
    pub card: String,
    pub status: Option<String>,
}

/// `[string]$Job.x` where `$Job -and $Job.x`: the field as text when it is
/// there and truthy.
fn field(job: Option<&Value>, name: &str) -> Option<String> {
    let v = get(job, name);
    truthy(v).then(|| to_ps_string(v))
}

/// A job that is no null, as `$Job -and ...` takes it.
fn job_of(job: Option<&Value>) -> Option<&Value> {
    job.filter(|j| !j.is_null())
}

/// `now.AddHours(hours)`: to the millisecond, as [replystate]'s
/// `open_window` adds it. None past the calendar, where PowerShell throws.
fn add_hours(now: Instant, hours: f64) -> Option<Instant> {
    TimeDelta::try_milliseconds((hours * 3_600_000.0).round() as i64)
        .and_then(|d| now.checked_add_signed(d))
}

/// [Get-ChatqJobMark](src/phone.ps1): "attempts|state|ended as epoch ms" of a
/// job as an alert showed it, None for no job or a chat's stand-in for one
/// (no id). Err where `[int]` of its attempts throws.
pub fn job_mark(job: Option<&Value>, fl: Flavour, zone: Zone) -> Result<Option<String>, String> {
    let job = job_of(job);
    if !truthy(get(job, "id")) {
        return Ok(None);
    }
    let attempts = ps_int(get(job, "attempts"), fl).ok_or("the job's attempts is no number")?;
    let state = to_ps_string(get(job, "state"));
    // ConvertTo-ChatOverlayMs of ConvertTo-ChatqDate: a time as epoch ms
    let end = date_of_in(get(job, "endedAt"), fl, zone)
        .map(|t| t.timestamp_millis().to_string())
        .unwrap_or_default();
    Ok(Some(format!("{attempts}|{state}|{end}")))
}

/// Get-ChatqReplyLink's parameters besides the config, the alert and the job.
#[derive(Default)]
pub struct LinkParts<'a> {
    /// `-UsageKind`: "soon" makes `w=1`
    pub usage_kind: Option<&'a str>,
    /// `-Card`: the sealed card, as `r=`
    pub card: &'a str,
    /// `-Full`: the whole answer went to the down topic: `f=1`
    pub full: bool,
    /// `-At`: the alert's time in Unix seconds, as `o=` when above 0 and
    /// `full`
    pub at: i64,
    /// `-Status`: the alert's footer, as `s=`
    pub status: Option<&'a str>,
}

/// [Get-ChatqReplyLink](src/phone.ps1): the page, told which alert this is
/// and what it is about, as `page#v=2&a=...`: nothing secret, since the key
/// is on the phone. `i=` is [pick_tag], left out where there is none. The
/// title is limited to 60 characters; PowerShell's `-TitleChars` has no
/// caller, Join's URL takes `c=` out of the finished link instead.
pub fn link(
    rc: &ReplyConfig,
    aid: &str,
    event: &str,
    job: Option<&Value>,
    p: &LinkParts,
    fl: Flavour,
) -> String {
    let job = job_of(job);
    let said = |name| field(job, name).unwrap_or_default();
    let title = limit_text(&said("title"), TITLE_CHARS);
    let mut q: Vec<(&str, String)> = vec![("v", "2".into()), ("a", aid.into())];
    if let Some(pick) = rc.master.as_ref().and_then(|m| pick_tag(m, aid)) {
        q.push(("i", pick));
    }
    q.push(("e", event.into()));
    q.push(("n", said("seq")));
    q.push(("c", title));
    q.push(("p", said("provider")));
    q.push(("j", said("state")));
    if !truthy(get(job, "sessionId")) {
        q.push(("x", "1".into()));
    }
    if p.usage_kind.is_some_and(|k| ieq(k, "soon")) {
        q.push(("w", "1".into()));
    }
    if !p.card.is_empty() {
        q.push(("r", p.card.into()));
    }
    if p.full {
        q.push(("f", "1".into()));
        if p.at > 0 {
            q.push(("o", p.at.to_string()));
        }
    }
    if let Some(s) = p.status.filter(|s| !s.is_empty()) {
        q.push(("s", s.into()));
    }
    let query: Vec<String> = q
        .iter()
        .map(|(k, v)| {
            let units: Vec<u16> = v.encode_utf16().collect();
            format!("{k}={}", uri_part_units(&units, fl))
        })
        .collect();
    format!("{}#{}", rc.page, query.join("&"))
}

/// The entry New-ChatqReplyAlert builds for the registry, at `ctx.now`.
fn entry(ctx: &Ctx, hours: f64, r: &NewReply, usage: Option<&str>) -> Result<AlertEntry, String> {
    let job = job_of(r.job);
    // Get-Date's resolution is a tick
    let now = ctx.now - TimeDelta::nanoseconds(i64::from(ctx.now.nanosecond() % 100));
    let session_id = field(job, "sessionId");
    let seq = match get(job, "seq") {
        s if truthy(s) => Some(ps_int(s, ctx.fl).ok_or("the job's seq is no number")?),
        _ => None,
    };
    let mut e = AlertEntry {
        at: Some(now),
        expires: Some(add_hours(now, hours).ok_or("reply.hours is past the calendar")?),
        event: r.event.to_string(),
        job_id: field(job, "id"),
        seq,
        session_id: session_id.clone(),
        provider: field(job, "provider"),
        title: field(job, "title"),
        uses: 0,
        path: field(job, "path"),
        cwd: field(job, "cwd"),
        // the chat's config dir, for a prompt sent after its job is gone
        home: session_id.is_some().then(|| field(job, "home")),
        // a chat you run yourself: no job to retry, skip or stop
        live: truthy(get(job, "live")),
        usage: usage.map(str::to_string),
        permit: r.permit.clone(),
        mark: job_mark(job, ctx.fl, ctx.zone)?,
        ..AlertEntry::default()
    };
    // the transcript's length now: what is written after it is the chat going
    // on. Not for words older than the push - the file grew since them
    match r.seen_at {
        Some(s) if s < now => e.seen = Some(s),
        _ => {
            if let Some(p) = &e.path
                && let Ok(m) = fs::metadata(p)
                && m.is_file()
            {
                e.len = i64::try_from(m.len()).ok();
            }
        }
    }
    Ok(e)
}

/// [New-ChatqReplyAlert](src/phone.ps1): one alert that can be answered, a
/// fresh id in the registry with what it is about, and the link to put in
/// it. Ok(None) when replies are off or no phone is paired; Err (as
/// PowerShell's `$null`, D10: the sender logs why) when the registry cannot
/// be written, since a link whose alert is not registered could only ever
/// say "expired". `random` fills the bytes asked of it: the alert's name
/// first (ten), then the card's IV (sixteen) when there is one.
pub fn new_alert(
    ctx: &Ctx,
    rc: &ReplyConfig,
    r: &NewReply,
    random: &dyn Fn(&mut [u8]),
) -> Result<Option<Registered>, String> {
    if !rc.links {
        return Ok(None);
    }
    let mut name = [0u8; 10];
    random(&mut name);
    let aid = random_name(&name);
    let hours = rc.hours.ok_or("reply.hours is one only PowerShell reads")?;
    let usage = r.usage_kind.filter(|k| !k.is_empty());
    let e = entry(ctx, hours, r, usage)?;
    let sealed = match r.card.filter(|c| !c.is_empty()) {
        Some(card) => {
            let master = rc.master.as_ref().ok_or("no phone key to seal the card")?;
            let mut iv = [0u8; 16];
            random(&mut iv);
            seal_card(master, &aid, card, &iv)
        }
        None => String::new(),
    };
    replystate::use_state(ctx.paths, hours, ctx.now, ctx.fl, ctx.zone, |st| {
        st.add_alert(&aid, e)
    })
    .map_err(|e| e.to_string())?;
    let status = r.status.filter(|s| !s.is_empty());
    let parts = LinkParts {
        usage_kind: usage,
        card: &sealed,
        status,
        ..LinkParts::default()
    };
    Ok(Some(Registered {
        link: link(rc, &aid, r.event, r.job, &parts, ctx.fl),
        aid,
        usage_kind: usage.map(str::to_string),
        card: sealed,
        status: status.map(str::to_string),
    }))
}

/// [Open-ChatqReplyWindow](src/phone.ps1): an alert that can be answered
/// went out, so the watcher listens until it expires, or longer when an
/// earlier one is out longer still. Err when the state cannot be saved.
pub fn open_window(ctx: &Ctx, rc: &ReplyConfig) -> Result<(), String> {
    let hours = rc.hours.ok_or("reply.hours is one only PowerShell reads")?;
    replystate::use_state(ctx.paths, hours, ctx.now, ctx.fl, ctx.zone, |st| {
        st.open_window(ctx.now, hours)
    })
    .map_err(|e| e.to_string())
}

/// [Update-ChatqReplyFull](src/phone-down.ps1): Send-ChatqAlert's part once an
/// answerable alert is registered and before its push goes: the whole answer
/// on the down topic ([down::send_reply_text]), then the alert's link made
/// again with `f=1` when it went, so the page waits for it rather than
/// offering to ask, and `o=` the time, which tells the page how far back to
/// look. The link keeps what the first one carried (`w=`, `r=`, `s=`).
pub fn update_full(
    cx: &down::Ctx,
    err_at: &mut Option<Instant>,
    reg: &mut Registered,
    event: &str,
    job: Option<&Value>,
) {
    if reg.aid.is_empty() {
        return;
    }
    let full = down::send_reply_text(cx, err_at, &reg.aid, event, job, false).sent;
    let parts = LinkParts {
        usage_kind: reg.usage_kind.as_deref(),
        card: &reg.card,
        full,
        at: cx.now.timestamp(),
        status: reg.status.as_deref(),
    };
    reg.link = link(cx.rc, &reg.aid, event, job, &parts, cx.fl);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::replyconfig::read_in;
    use chatq_core::time::stamp_utc;
    use chrono::{DateTime, FixedOffset, Utc};
    use serde_json::json;
    use std::cell::Cell;

    const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";

    fn utc(s: &str) -> Instant {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    /// A data folder of this test's own, emptied first.
    fn paths(name: &str) -> Paths {
        let root =
            std::env::temp_dir().join(format!("chatq-send-reply-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        Paths::new(root.to_str().unwrap())
    }

    fn config(more: Value) -> ReplyConfig {
        let mut rp = json!({
            "on": true,
            "topic": {"value": "topic-one", "protected": false},
            "key": {"value": KEY, "protected": false},
        });
        for (k, v) in more.as_object().unwrap() {
            rp[k] = v.clone();
        }
        read_in(
            &json!({ "reply": rp }),
            utc("2026-10-15T12:00:00Z"),
            Flavour::Core,
            zone(),
        )
    }

    fn ctx(p: &Paths) -> Ctx<'_> {
        Ctx {
            paths: p,
            now: utc("2026-10-15T12:00:00Z"),
            fl: Flavour::Core,
            zone: zone(),
        }
    }

    /// Bytes counting up from `start`, handed out as asked.
    fn counting(start: u8) -> impl Fn(&mut [u8]) {
        let next = Cell::new(start);
        move |buf: &mut [u8]| {
            for b in buf {
                *b = next.get();
                next.set(next.get().wrapping_add(1));
            }
        }
    }

    fn saved(p: &Paths) -> Value {
        serde_json::from_str(&fs::read_to_string(p.replies()).unwrap()).unwrap()
    }

    fn job() -> Value {
        json!({
            "id": "j1", "seq": 3, "sessionId": "s1", "provider": "claude",
            "title": "fix the build", "state": "done", "attempts": 2,
            "endedAt": "2026-10-15T11:00:00Z", "cwd": "C:\\w",
        })
    }

    #[test]
    fn a_mark_is_attempts_state_and_the_end_in_ms() {
        let m = job_mark(Some(&job()), Flavour::Core, zone()).unwrap();
        assert_eq!(m.as_deref(), Some("2|done|1792062000000"));
        // no end: the field is empty
        let j = json!({"id": "j", "state": "queued"});
        assert_eq!(
            job_mark(Some(&j), Flavour::Core, zone())
                .unwrap()
                .as_deref(),
            Some("0|queued|")
        );
        // a chat's stand-in for a job has no id; nor does no job
        let chat = json!({"title": "t", "sessionId": "s"});
        assert_eq!(job_mark(Some(&chat), Flavour::Core, zone()), Ok(None));
        assert_eq!(job_mark(None, Flavour::Core, zone()), Ok(None));
        // [int] of a list throws
        let bad = json!({"id": "j", "attempts": [1, 2]});
        assert!(job_mark(Some(&bad), Flavour::Core, zone()).is_err());
    }

    #[test]
    fn the_link_has_its_fields_in_order_and_each_escaped() {
        let rc = config(json!({"page": "https://p.example/reply.html"}));
        let aid = "abcdefghij";
        let pick = pick_tag(rc.master.as_ref().unwrap(), aid).unwrap();
        let got = link(
            &rc,
            aid,
            "needs input",
            Some(&job()),
            &LinkParts::default(),
            Flavour::Core,
        );
        assert_eq!(
            got,
            format!(
                "https://p.example/reply.html#v=2&a=abcdefghij&i={pick}&e=needs%20input&n=3\
                 &c=fix%20the%20build&p=claude&j=done"
            )
        );
        // no session: x=1; soon: w=1 in any case; a card, the whole
        // answer with its time, the footer
        let j = json!({"title": "t"});
        let parts = LinkParts {
            usage_kind: Some("SOON"),
            card: "chatq1c.abc",
            full: true,
            at: 1_760_529_600,
            status: Some("5h 42% \u{B7} 2 chats"),
        };
        let got = link(&rc, aid, "done", Some(&j), &parts, Flavour::Core);
        assert!(got.ends_with(
            "&e=done&n=&c=t&p=&j=&x=1&w=1&r=chatq1c.abc&f=1&o=1760529600&s=5h%2042%25%20%C2%B7%202%20chats"
        ), "{got}");
        // `o` only for a time, and no job: every field empty, x=1
        let parts = LinkParts {
            full: true,
            ..LinkParts::default()
        };
        let got = link(&rc, aid, "test", None, &parts, Flavour::Core);
        assert!(got.ends_with("&e=test&n=&c=&p=&j=&x=1&f=1"), "{got}");
    }

    #[test]
    fn a_long_title_is_cut_at_60_and_marked() {
        let rc = config(json!({}));
        let j = json!({"title": "x".repeat(61)});
        let got = link(
            &rc,
            "abcdefghij",
            "done",
            Some(&j),
            &LinkParts::default(),
            Flavour::Core,
        );
        assert!(
            got.contains(&format!("&c={}%E2%80%A6&", "x".repeat(59))),
            "{got}"
        );
    }

    #[test]
    fn no_pick_tag_for_a_name_that_is_not_ten_letters() {
        let rc = config(json!({}));
        let got = link(
            &rc,
            "ABCDEFGHIJ",
            "done",
            None,
            &LinkParts::default(),
            Flavour::Core,
        );
        assert!(got.contains("#v=2&a=ABCDEFGHIJ&e=done"), "{got}");
    }

    #[test]
    fn an_alert_is_registered_and_its_link_made() {
        let p = paths("registered");
        let t = p.root.clone() + "/data/chat.jsonl";
        fs::write(&t, vec![b'x'; 1200]).unwrap();
        let mut j = job();
        j["path"] = json!(t);
        let rc = config(json!({"hours": 2}));
        let r = NewReply {
            event: "done",
            job: Some(&j),
            status: Some("s"),
            ..NewReply::default()
        };
        let got = new_alert(&ctx(&p), &rc, &r, &counting(0)).unwrap().unwrap();
        // ten bytes 0..9 mod 32 are a to j
        assert_eq!(got.aid, "abcdefghij");
        assert_eq!(got.card, "");
        assert_eq!(got.status.as_deref(), Some("s"));
        assert!(got.link.contains("#v=2&a=abcdefghij&i="), "{}", got.link);
        let f = saved(&p);
        let a = &f["alerts"]["abcdefghij"];
        assert_eq!(a["at"], "2026-10-15T12:00:00.0000000Z");
        assert_eq!(a["expires"], "2026-10-15T14:00:00.0000000Z");
        assert_eq!(a["jobId"], "j1");
        assert_eq!(a["seq"], 3);
        assert_eq!(a["sessionId"], "s1");
        assert_eq!(a["uses"], 0);
        assert_eq!(a["mark"], "2|done|1792062000000");
        assert_eq!(a["len"], 1200);
        // a chat's own: home is there, and null
        assert!(a.get("home").is_some_and(Value::is_null));
        assert!(a.get("live").is_none() && a.get("usage").is_none());
    }

    #[test]
    fn a_seen_time_replaces_the_length_unless_it_is_not_before_now() {
        let p = paths("seen");
        let t = p.root.clone() + "/data/chat.jsonl";
        fs::write(&t, b"abc").unwrap();
        let mut j = job();
        j["path"] = json!(t);
        let rc = config(json!({}));
        let mut r = NewReply {
            event: "done",
            job: Some(&j),
            ..NewReply::default()
        };
        r.seen_at = Some(utc("2026-10-15T11:00:00Z"));
        new_alert(&ctx(&p), &rc, &r, &counting(0)).unwrap();
        let a = &saved(&p)["alerts"]["abcdefghij"];
        assert_eq!(a["seen"], "2026-10-15T11:00:00.0000000Z");
        assert!(a.get("len").is_none());
        // at or after now it is not older than the alert: the length
        r.seen_at = Some(utc("2026-10-15T12:00:00Z"));
        new_alert(&ctx(&p), &rc, &r, &counting(1)).unwrap();
        let a = &saved(&p)["alerts"]["bcdefghijk"];
        assert!(a.get("seen").is_none());
        assert_eq!(a["len"], 3);
    }

    #[test]
    fn a_card_is_sealed_under_the_alerts_own_id_with_the_next_sixteen_bytes() {
        let p = paths("card");
        let rc = config(json!({}));
        let r = NewReply {
            event: "permission",
            card: Some("{\"v\":1}"),
            usage_kind: Some("soon"),
            ..NewReply::default()
        };
        let got = new_alert(&ctx(&p), &rc, &r, &counting(0)).unwrap().unwrap();
        let iv: Vec<u8> = (10..26).collect();
        let want = seal_card(
            rc.master.as_ref().unwrap(),
            "abcdefghij",
            "{\"v\":1}",
            &iv.try_into().unwrap(),
        );
        assert_eq!(got.card, want);
        assert!(got.link.contains(&format!("&w=1&r={want}")), "{}", got.link);
        assert_eq!(got.usage_kind.as_deref(), Some("soon"));
        assert_eq!(saved(&p)["alerts"]["abcdefghij"]["usage"], "soon");
    }

    #[test]
    fn no_link_where_replies_are_off_or_no_phone_is_paired() {
        let p = paths("off");
        let r = NewReply {
            event: "done",
            ..NewReply::default()
        };
        for more in [json!({"on": false}), json!({"key": null})] {
            let rc = config(more);
            assert_eq!(new_alert(&ctx(&p), &rc, &r, &counting(0)), Ok(None));
        }
        assert!(!p.replies().exists());
    }

    #[test]
    fn a_registry_that_cannot_be_written_is_an_error_and_no_link() {
        let p = paths("broken");
        fs::write(p.replies(), "{not json").unwrap();
        let rc = config(json!({}));
        let r = NewReply {
            event: "done",
            ..NewReply::default()
        };
        let got = new_alert(&ctx(&p), &rc, &r, &counting(0));
        assert!(got.is_err(), "{got:?}");
        // the file is as it was
        assert_eq!(fs::read_to_string(p.replies()).unwrap(), "{not json");
    }

    #[test]
    fn a_job_whose_seq_is_no_number_is_an_error_before_anything_is_written() {
        let p = paths("badseq");
        let rc = config(json!({}));
        let j = json!({"id": "j", "seq": "abc"});
        let r = NewReply {
            event: "done",
            job: Some(&j),
            ..NewReply::default()
        };
        assert!(new_alert(&ctx(&p), &rc, &r, &counting(0)).is_err());
        assert!(!p.replies().exists());
    }

    #[test]
    fn a_live_chat_with_no_job_id_keeps_no_job_and_no_mark() {
        let p = paths("live");
        let rc = config(json!({}));
        let j = json!({"sessionId": "s1", "live": true, "title": "t"});
        let r = NewReply {
            event: "needs input",
            job: Some(&j),
            ..NewReply::default()
        };
        new_alert(&ctx(&p), &rc, &r, &counting(0)).unwrap();
        let a = &saved(&p)["alerts"]["abcdefghij"];
        assert_eq!(a["live"], true);
        assert!(a["jobId"].is_null() && a["seq"].is_null());
        assert!(a.get("mark").is_none());
    }

    #[test]
    fn the_window_opens_for_the_hours_and_not_shorter_than_one_already_open() {
        let p = paths("window");
        let rc = config(json!({"hours": 1.5}));
        open_window(&ctx(&p), &rc).unwrap();
        let f = saved(&p);
        assert_eq!(f["openUntil"], stamp_utc(utc("2026-10-15T13:30:00Z")));
        // a smaller reply.hours set since must not cut an older link off
        let rc = config(json!({"hours": 0.5}));
        open_window(&ctx(&p), &rc).unwrap();
        assert_eq!(
            saved(&p)["openUntil"],
            stamp_utc(utc("2026-10-15T13:30:00Z"))
        );
    }
}
