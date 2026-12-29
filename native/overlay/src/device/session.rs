// A proven session (docs/desk-device-spec.md 6.3, 6.4): from `ready` to its
// end. The PC sends `time`, `cfg`, `snap` and `cards`, then `snap` on each
// change, `cards` again when they change, `time` now and then, `ack` to each
// `act` and `ans`, `ping` when the line is quiet, a skin pack when the device
// needs one (transfer.rs), a chat's card while the device has it open
// (card.rs), what happened to a chat (ev.rs), and the lines and the question
// menu (talk.rs); the device sends `stat`, `act`, `ans`, `said`, `talk`,
// `pong`, `file-go`, `file-ok` and `crash`.
//
// Two threads: a reader that owns the [Reader] and the [Opener] and sends each
// body (or the reason the session ends) down a channel, and this one, which
// owns the [Sealer] and the write half and wakes every 100 ms, or sooner for
// the talk's clock. The
// connection is shut when the loop ends, which is what lets the reader go.
//
// Ends, none of them with a word to the device except the first four: a stop
// (`bye` `closing`), a `stat` the PC cannot work with (`bye` `version`), a
// `forget` request (`bye` `forgotten`), a `set` request that rules
// out this carrier (`bye` `closing`), WiFi proven beside Bluetooth (no word), the device's `bye`, a closed connection, a broken
// protocol rule, 15 s of silence, and no `stat` within 5 s of `ready`.

use std::io::Write;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use chatq_overlay_collect::chip::{ChipIn, Step};
use chrono::{Local, Utc};
use serde_json::{Value, json};

use super::act::{self, Here, Offer};
use super::card::Cards;
use super::cards::Pending;
use super::conn::Conn;
use super::ev::{self, Events};
use super::frame::{End, From, KIND_FILE, KIND_JSON, Reader};
use super::link::Ctx;
use super::req;
use super::seal::{self, Sealer};
use super::snap;
use super::state::LinkState;
use super::tcp::Keys;
use super::transfer::Transfer;
use super::{Stop, config};
use crate::model;
use crate::skin::Mood;

/// How often the loop wakes: a stop, a message and the clock are seen within
/// this.
const TICK: Duration = Duration::from_millis(100);

/// How often the skins folder is looked through for `cfg.skins`.
const SKINS_EVERY: Duration = Duration::from_secs(30);

/// An open that has said nothing for this long is late.
const OPEN_WAIT: Duration = Duration::from_secs(60);

pub(super) struct Wire {
    s: Conn,
    out: Sealer,
    last_tx: Instant,
    /// spent in writes since anything came: over Bluetooth a long frame takes
    /// seconds, in which nothing is heard
    held: Duration,
    /// `ping`s sent and `pong`s come: the device answers each in turn, so the
    /// two counts say which `ping` a `pong` is for
    pings: u64,
    pongs: u64,
}

impl Wire {
    pub(super) fn send(&mut self, body: &str) -> Result<(), End> {
        self.frame(KIND_JSON, body.as_bytes())
    }

    /// The number of this `ping`: its `pong` has come once `pongs` is that.
    pub(super) fn ping(&mut self) -> Result<u64, End> {
        self.send(r#"{"t":"ping"}"#)?;
        self.pings += 1;
        Ok(self.pings)
    }

    pub(super) fn pongs(&self) -> u64 {
        self.pongs
    }

    /// A chunk of the file offered.
    pub(super) fn send_file(&mut self, chunk: &[u8]) -> Result<(), End> {
        self.frame(KIND_FILE, chunk)
    }

    fn frame(&mut self, kind: u8, body: &[u8]) -> Result<(), End> {
        let frame = self.out.seal(kind, body);
        let begun = Instant::now();
        self.s
            .write_all(&frame)
            .map_err(|e| End::Io(e.to_string()))?;
        self.last_tx = Instant::now();
        self.held += begun.elapsed();
        Ok(())
    }
}

/// Minutes east of UTC, now: what `time.tz` says, and what is polled for a
/// change (a zone moved, summer time begun).
fn local_offset_min() -> i32 {
    Local::now().offset().local_minus_utc() / 60
}

pub(super) fn time_body() -> String {
    json!({
        "t": "time",
        "utc": Utc::now().timestamp_millis(),
        "tz": local_offset_min(),
    })
    .to_string()
}

pub fn run(s: Conn, k: Keys, ctx: &mut Ctx, stop: &Stop) -> End {
    let t = &ctx.opts.timing;
    let Ok(read_half) = s.try_clone() else {
        return End::Io("the connection would not clone".into());
    };
    let (tx, rx) = mpsc::channel::<Result<Value, End>>();
    let (stall, mut inn) = (t.stall, k.inn);
    let reader = std::thread::Builder::new()
        .name("device-read".into())
        .spawn(move || {
            let mut reader = Reader::new(read_half, stall);
            loop {
                let got = reader
                    .next(From::Device, true, None)
                    .and_then(|f| inn.open(&f))
                    .and_then(|b| seal::body(&b));
                let over = got.is_err();
                if tx.send(got).is_err() || over {
                    return;
                }
            }
        });
    let Ok(reader) = reader else {
        return End::Io("the reader thread would not start".into());
    };
    let mut wire = Wire {
        s,
        out: k.out,
        last_tx: Instant::now(),
        held: Duration::ZERO,
        pings: 0,
        pongs: 0,
    };
    let end = drive(&mut wire, &rx, ctx, stop);
    ctx.lines.end(Utc::now().timestamp_millis());
    // the reader is waiting on the connection: shutting it is what ends it
    wire.s.shut();
    let _ = reader.join();
    end
}

/// What a session holds of the chats: what the last `snap` offered, the card
/// the device has open, the permission and question cards, and what its banners
/// wait on.
#[derive(Default)]
struct Chats {
    offer: Offer,
    cards: Cards,
    pending: Pending,
    events: Events,
}

/// What the housekeeping of each wake remembers.
struct Clock {
    begun: Instant,
    last_rx: Instant,
    last_ping: Instant,
    next_read: Instant,
    next_time: Instant,
    next_skins: Instant,
    offset: i32,
}

fn drive(
    wire: &mut Wire,
    rx: &mpsc::Receiver<Result<Value, End>>,
    ctx: &mut Ctx,
    stop: &Stop,
) -> End {
    let opts = ctx.opts;
    let t = &opts.timing;
    let begun = Instant::now();
    let mut clock = Clock {
        begun,
        last_rx: begun,
        last_ping: begun,
        next_read: begun + t.read,
        next_time: begun + t.time_every,
        next_skins: begun + SKINS_EVERY,
        offset: local_offset_min(),
    };
    let mut got_stat = false;
    let mut chats = Chats::default();
    // dropped with the session, a transfer under way with it
    let mut transfer = Transfer::default();

    // time, cfg, snap, cards, in that order (spec 6.3). A new session sends
    // its first `snap` at once, whatever the last one was.
    ctx.fresh.forget_sent();
    ctx.rewear();
    ctx.rechoose();
    ctx.relook();
    // no talk is open: nothing to send
    ctx.lines.wear(&ctx.skin, Utc::now().timestamp_millis());
    let cfg = ctx.cfg_body();
    if let Err(e) = wire
        .send(&time_body())
        .and_then(|()| wire.send(&cfg))
        .and_then(|()| read_snap(wire, ctx, &mut chats))
        .and_then(|()| send_cards(wire, ctx, &mut chats))
    {
        return e;
    }

    loop {
        if stop.fired() {
            // a word on the way out; the host waits for this, at most 5 s
            wire.s.write_limit(t.bye_wait);
            let _ = wire.send(r#"{"t":"bye","why":"closing"}"#);
            return End::Stop;
        }
        // with a file going there is no waiting: the next frames are due
        let wait = if transfer.sending() {
            Duration::ZERO
        } else {
            ctx.lines.wake().map_or(TICK, |t| {
                let ms = t - Utc::now().timestamp_millis();
                TICK.min(Duration::from_millis(ms.max(0) as u64))
            })
        };
        match rx.recv_timeout(wait) {
            Ok(Ok(body)) => {
                clock.last_rx = Instant::now();
                wire.held = Duration::ZERO;
                if let Some(end) =
                    handle(&body, wire, ctx, &mut chats, &mut got_stat, &mut transfer)
                {
                    return end;
                }
            }
            Ok(Err(end)) => return end,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return End::Closed,
        }
        if let Some(end) = requests(wire, rx, ctx, &mut transfer) {
            return end;
        }
        // no word: the device has let this one go for the other already
        if wire.s.is_ble() && ctx.wifi_back() {
            return End::Carrier;
        }
        if let Err(e) = talk_step(wire, ctx) {
            return e;
        }
        let now = Instant::now();
        let ms = Utc::now().timestamp_millis();
        if ctx.demo.look(&opts.paths.data(), ms) {
            clock.next_read = now;
        }
        ctx.state.write_due(&opts.paths.device_json(), now);
        if now.duration_since(clock.last_rx) > t.silence + wire.held {
            return End::Silence;
        }
        if !got_stat && now.duration_since(clock.begun) > t.stat_wait {
            return End::NoStat;
        }
        if let Err(e) = housekeep(wire, ctx, &mut chats, &mut clock, &mut transfer, now)
            .and_then(|()| card_step(wire, ctx, &mut chats, now))
            .and_then(|()| transfer.step(wire, ctx))
        {
            return e;
        }
    }
}

/// The ops' requests (req.rs), oldest first. `Some(end)` ends the session.
fn requests(
    wire: &mut Wire,
    rx: &mpsc::Receiver<Result<Value, End>>,
    ctx: &mut Ctx,
    transfer: &mut Transfer,
) -> Option<End> {
    for r in req::pending(&ctx.opts.paths) {
        match r.op.as_str() {
            "forget" => {
                // told: it heard the word and closed (spec 7.3)
                let told = wire.send(r#"{"t":"bye","why":"forgotten"}"#).is_ok()
                    && closed_within(rx, ctx.opts.timing.forget_wait);
                ctx.forgot(&r, told);
                return Some(End::Forgotten);
            }
            "set" => {
                let changed = ctx.read_again();
                req::done(&r.path);
                if ctx.misplaced(wire.s.is_ble()) {
                    let _ = wire.send(r#"{"t":"bye","why":"closing"}"#);
                    return Some(End::Carrier);
                }
                if changed {
                    transfer.changed();
                    if let Err(e) = wire.send(&ctx.cfg_body()) {
                        return Some(e);
                    }
                }
            }
            // it stays until its pack has gone, or cannot
            "sync" => transfer.sync(&r, ctx),
            "update" => transfer.update(&r, ctx),
            // nothing this version does
            _ => req::done(&r.path),
        }
    }
    None
}

/// Whether the device's side ends within `wait`.
fn closed_within(rx: &mpsc::Receiver<Result<Value, End>>, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    loop {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(Ok(body)) if body["t"] != "bye" => {}
            Ok(_) | Err(RecvTimeoutError::Disconnected) => return true,
            Err(RecvTimeoutError::Timeout) => return false,
        }
    }
}

/// What is due on a wake: the file read, the clock told, a ping.
fn housekeep(
    wire: &mut Wire,
    ctx: &mut Ctx,
    chats: &mut Chats,
    clock: &mut Clock,
    transfer: &mut Transfer,
    now: Instant,
) -> Result<(), End> {
    let t = &ctx.opts.timing;
    if now >= clock.next_read {
        clock.next_read = now + t.read;
        read_snap(wire, ctx, chats)?;
        send_cards(wire, ctx, chats)?;
        // `skin: follow`: the overlay may wear another by now
        let worn = ctx.rewear();
        if worn {
            transfer.changed();
        }
        let mut listed = false;
        if worn || now >= clock.next_skins {
            clock.next_skins = now + SKINS_EVERY;
            listed = ctx.rechoose();
        }
        if ctx.relook() || worn || listed {
            wire.send(&ctx.cfg_body())?;
        }
        lines_tick(wire, ctx, now)?;
    }
    let moved = local_offset_min();
    if now >= clock.next_time || moved != clock.offset {
        clock.next_time = now + t.time_every;
        clock.offset = moved;
        wire.send(&time_body())?;
    }
    // Quiet in either direction: sent nothing, or heard nothing, for 5 s. The
    // spec words only the first, but a PC that sends a `snap` every second
    // would then never ping, and a device that has sent nothing between its
    // 60 s `stat`s would be cut off by the 15 s silence rule while perfectly
    // healthy.
    let quiet =
        now.duration_since(wire.last_tx) >= t.ping || now.duration_since(clock.last_rx) >= t.ping;
    if quiet && now.duration_since(clock.last_ping) >= t.ping {
        clock.last_ping = now;
        wire.ping()?;
    }
    Ok(())
}

/// One read of overlay.json, a `snap` if one is due, and then the `ev`s: one
/// for a chat that has left comes after the `snap` that has it no more. What
/// was sent is what the next `act` is held to.
fn read_snap(wire: &mut Wire, ctx: &mut Ctx, chats: &mut Chats) -> Result<(), End> {
    let now = Instant::now();
    let bytes = std::fs::read(ctx.opts.paths.overlay()).ok();
    let ms = Utc::now().timestamp_millis();
    // a demo's patches let go: the real data back is looked at first and
    // nothing said of it, as in the overlay (App::resnap)
    if ctx.demo.take_quiet() {
        ctx.fresh.take(bytes.as_deref(), now);
        if let Some(file) = ctx.fresh.last() {
            let _ = chats.events.step(file, ms);
            ctx.lines.quiet(file, ms);
        }
    }
    let bytes = bytes.map(|b| ctx.demo.lay(b));
    ctx.fresh.take(bytes.as_deref(), now);
    // the mood moves with time too (spec 9.5), so it is asked at every read
    let mood = ctx.fresh.last().map(|f| ctx.mood.now(f, ms).mood);
    let mood = mood.unwrap_or(Mood::Idle).as_str();
    let held = ctx.demo.scene().and_then(|s| s.mood.clone());
    let mood = held.as_deref().unwrap_or(mood);
    if let Some(snap) = ctx.fresh.due(now, mood) {
        wire.send(&snap.to_string())?;
        chats.offer = Offer::of(&snap);
        ctx.lines.snap_mood = mood.into();
    }
    if !ctx.fresh.stale(now)
        && let Some(file) = ctx.fresh.last()
    {
        chats.events.hear(&ctx.opts.paths.data(), ms);
        for e in chats.events.step(file, ms) {
            ctx.evs += 1;
            wire.send(&e.body(ctx.evs))?;
        }
    }
    Ok(())
}

/// The second's lines, after its read: a stale file feeds nothing.
fn lines_tick(wire: &mut Wire, ctx: &mut Ctx, now: Instant) -> Result<(), End> {
    let Some(file) = ctx.fresh.last().filter(|_| !ctx.fresh.stale(now)) else {
        return Ok(());
    };
    let ms = Utc::now().timestamp_millis();
    ctx.lines.scene = ctx.demo.scene().cloned();
    send_all(wire, &ctx.lines.tick(file, &mut ctx.mood, ms))
}

/// Each wake: a skin worn anew, a line's time up, the talk's clock.
fn talk_step(wire: &mut Wire, ctx: &mut Ctx) -> Result<(), End> {
    let ms = Utc::now().timestamp_millis();
    send_all(wire, &ctx.lines.wear(&ctx.skin, ms))?;
    let file = ctx.fresh.last().unwrap_or(&Value::Null);
    send_all(wire, &ctx.lines.clock(file, ms))
}

fn send_all(wire: &mut Wire, bodies: &[String]) -> Result<(), End> {
    bodies.iter().try_for_each(|b| wire.send(b))
}

/// `cards`, if they are not the ones last sent.
fn send_cards(wire: &mut Wire, ctx: &Ctx, chats: &mut Chats) -> Result<(), End> {
    let data = ctx.opts.paths.data();
    match chats
        .pending
        .due(&data, ctx.opts.fl, ctx.fresh.last(), Utc::now())
    {
        Some(body) => wire.send(&body),
        None => Ok(()),
    }
}

/// The open card, if it has something new to say.
fn card_step(wire: &mut Wire, ctx: &Ctx, chats: &mut Chats, now: Instant) -> Result<(), End> {
    let Some(file) = ctx.fresh.last() else {
        return Ok(());
    };
    let pending = &chats.pending;
    let answered = |key: &str| pending.has_ask(key);
    match chats
        .cards
        .step(ctx.opts, file, &chats.offer, answered, now)
    {
        Some(body) => wire.send(&body),
        None => Ok(()),
    }
}

/// The row of `key` in the last good file.
fn row_of<'a>(ctx: &'a Ctx, key: &str) -> Option<&'a Value> {
    model::list(ctx.fresh.last()?, "rows")
        .into_iter()
        .find(|r| model::s(r, "key") == key)
}

/// The panel's own open (app/opening.rs), on a thread of its own that writes
/// the line the panel would when it ends: `Err` is what the `ack` says.
fn open_chat(ctx: &Ctx, key: &str) -> Result<(), &'static str> {
    let row = row_of(ctx, key).ok_or(act::OUT_OF_DATE)?;
    let home = ctx.fresh.last().map(super::card::claude_home);
    let ask = ChipIn {
        sid: model::s(row, "sessionId"),
        cwd: model::s(row, "cwd"),
        title: model::s(row, "title"),
        config_dir: home.unwrap_or_default(),
        data: ctx.opts.paths.data(),
        watch_job: model::row_watch_job(row),
        pids: model::row_terminal_pids(row),
        transcript: None,
    };
    if ctx.opening.swap(true, Ordering::SeqCst) {
        return Err(act::STILL_OPENING);
    }
    let (start, paths) = (ctx.opts.open, ctx.opts.paths.clone());
    let (busy, key) = (ctx.opening.clone(), key.to_string());
    let began = std::thread::Builder::new()
        .name("device-open".into())
        .spawn(move || {
            let steps = start(ask);
            let until = Instant::now() + OPEN_WAIT;
            let end = loop {
                match steps.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(Step::Judged(_)) => {}
                    Ok(Step::Done(code)) => break format!("{code} none"),
                    Ok(Step::Fallback(_)) | Err(RecvTimeoutError::Disconnected) => {
                        break "nostart".into();
                    }
                    Err(RecvTimeoutError::Timeout) => break "late".into(),
                }
            };
            let line = format!("opened {key} {end}");
            crate::selflog::line(&format!("device: {line}"));
            let now_ms = Utc::now().timestamp_millis();
            if let Err(e) = act::write(&paths, &act::stamped(now_ms, &line)) {
                crate::selflog::line(&format!("device: opened not written: {e}"));
            }
            busy.store(false, Ordering::SeqCst);
        });
    if began.is_err() {
        ctx.opening.store(false, Ordering::SeqCst);
        return Err("");
    }
    Ok(())
}

/// An `act` taken: what it does, and the `ack` to send. None for one with no
/// number.
fn acted(body: &Value, ctx: &mut Ctx, chats: &mut Chats) -> Option<String> {
    let now_ms = Utc::now().timestamp_millis();
    let skins: Vec<&str> = ctx.skins.iter().map(|(id, _)| id.as_str()).collect();
    let reply = act::handle(&chats.offer, &skins, &mut ctx.rate, body, now_ms)?;
    let n = reply.n;
    if let Some(here) = reply.here {
        let done = match here {
            Here::Open(key) if super::demo::made_up(&key) => Err(act::MADE_UP),
            Here::Open(key) => open_chat(ctx, &key),
            Here::Card(key, more) => {
                chats.cards.open(key, more);
                Ok(())
            }
            Here::CardEnd => {
                chats.cards.close();
                Ok(())
            }
        };
        return Some(match done {
            Ok(()) => reply.ack,
            Err(say) => act::ack(n, false, say),
        });
    }
    let Some(line) = reply.line else {
        return Some(reply.ack);
    };
    // listed up to 30 s ago: by now it may not load, or the overlay be disguised
    if let Some(id) = line.strip_prefix("skin ") {
        let now = config::choices(&ctx.setting, &ctx.skin, &ctx.opts.paths, ctx.opts.fl);
        if !now.is_some_and(|packs| packs.iter().any(|(have, _)| have == id)) {
            return Some(act::ack(n, false, act::OUT_OF_DATE));
        }
    }
    let made_up = ctx.demo.act(&ctx.opts.paths.data(), &line);
    if made_up == Some(false) {
        return Some(act::ack(n, false, act::MADE_UP));
    }
    if made_up.is_none()
        && let Err(e) = act::write(&ctx.opts.paths, &act::stamped(now_ms, &line))
    {
        // the words for a person are M7's
        crate::selflog::line(&format!("device: act {n} not written: {e}"));
        return Some(act::ack(n, false, ""));
    }
    crate::selflog::line(&format!("device: act {n}: {line}"));
    if let Some((verb @ ("archive" | "delete"), key)) = line.split_once(' ') {
        let title = row_of(ctx, key).map_or(String::new(), ev::title_of);
        chats.events.tapped(verb == "delete", key, &title, now_ms);
    }
    Some(reply.ack)
}

/// The device's report of a crash (spec 10.3) as lines of device.log: what it
/// was, where, and the last lines the device had logged.
fn crash_lines(body: &Value) -> Vec<String> {
    let text = |k: &str, most: usize| snap::cut(body[k].as_str().unwrap_or_default(), most);
    let mut what = format!(
        "device: it crashed: {}, firmware {}",
        text("why", 32),
        text("fw", 16)
    );
    if let Some(up) = body["up"].as_u64() {
        what.push_str(&format!(", {up} s after its start"));
    }
    for (k, word, most) in [
        ("stage", "during", 16),
        ("task", "task", 16),
        ("pc", "at", 8),
        ("elf", "build", 16),
        ("say", "saying", 96),
    ] {
        let t = text(k, most);
        if !t.is_empty() {
            what.push_str(&format!(", {word} {t}"));
        }
    }
    let mut out = vec![what];
    let calls: Vec<String> = (body["bt"].as_array().into_iter().flatten())
        .filter_map(|a| Some(snap::cut(a.as_str()?, 8)))
        .take(16)
        .collect();
    if !calls.is_empty() {
        out.push(format!("device: its calls: {}", calls.join(" ")));
    }
    let log = body["log"].as_str().unwrap_or_default();
    let said = log.lines().map(|l| snap::cut(l, 200));
    out.extend(
        said.filter(|l| !l.is_empty())
            .take(24)
            .map(|l| format!("device: its log: {l}")),
    );
    out
}

/// Over Bluetooth, what is wrong with the device's WiFi (spec 5.6).
fn wifi_why(stat: &Value, ble: bool) -> String {
    match stat["wifi"].as_str() {
        Some(w @ ("wrong password" | "no such network" | "no address")) if ble => {
            format!("device-wifi:{w}")
        }
        _ => String::new(),
    }
}

/// One body from the device. `Some(end)` ends the session.
fn handle(
    body: &Value,
    wire: &mut Wire,
    ctx: &mut Ctx,
    chats: &mut Chats,
    got_stat: &mut bool,
    transfer: &mut Transfer,
) -> Option<End> {
    match body["t"].as_str().unwrap_or_default() {
        "stat" => match ctx.state.stat(body) {
            Ok(()) => {
                let why = wifi_why(body, wire.s.is_ble());
                ctx.state.set(LinkState::Up, &why, Utc::now());
                if !*got_stat {
                    *got_stat = true;
                    crate::selflog::line(&format!(
                        "device: session up (firmware {})",
                        ctx.state.info().fw
                    ));
                }
                transfer.stat(ctx);
                None
            }
            Err(end) => {
                // too old or too new: a word, and a state that says why
                let _ = wire.send(r#"{"t":"bye","why":"version"}"#);
                ctx.state.set(LinkState::Refused, "version", Utc::now());
                Some(end)
            }
        },
        "act" => {
            let Some(ack) = acted(body, ctx, chats) else {
                crate::selflog::line("device: an act with no number was ignored");
                return None;
            };
            wire.send(&ack).err()
        }
        "ans" => {
            let data = ctx.opts.paths.data();
            let file = ctx.fresh.last();
            let Some(ack) = chats
                .pending
                .answer(&data, ctx.opts.fl, file, body, Utc::now())
            else {
                crate::selflog::line("device: an ans with no number was ignored");
                return None;
            };
            wire.send(&ack).err()
        }
        "said" => {
            ctx.lines.said(body, Utc::now().timestamp_millis());
            None
        }
        "talk" => {
            let file = ctx.fresh.last().unwrap_or(&Value::Null);
            let ms = Utc::now().timestamp_millis();
            send_all(wire, &ctx.lines.talk(body, file, ms)).err()
        }
        // the silence rule counted it; a transfer may be waiting on it too
        "pong" => {
            wire.pongs += 1;
            transfer.pong(wire, ctx).err()
        }
        "file-go" => {
            transfer.go(body);
            None
        }
        "file-ok" => transfer.file_ok(body, wire, ctx).err(),
        "crash" => {
            crash_lines(body)
                .iter()
                .for_each(|l| crate::selflog::line(l));
            wire.send(r#"{"t":"crash-ok"}"#).err()
        }
        "bye" => Some(End::Bye(snap::cut(
            body["why"].as_str().unwrap_or_default(),
            32,
        ))),
        // an unknown `t` is ignored (spec 6.2)
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_is_told_in_plain_lines() {
        let full = json!({"t": "crash", "why": "panic", "fw": "0.2.0", "up": 12, "stage": "update",
            "task": "loopTask", "pc": "4201abcd", "elf": "0123456789abcdef", "say": "abort()",
            "bt": ["4201abcd", "42000001"], "log": "[1.0] one\n\n[2.0] t\u{7}wo\n"});
        assert_eq!(
            crash_lines(&full),
            [
                "device: it crashed: panic, firmware 0.2.0, 12 s after its start, during update, \
                 task loopTask, at 4201abcd, build 0123456789abcdef, saying abort()",
                "device: its calls: 4201abcd 42000001",
                "device: its log: [1.0] one",
                "device: its log: [2.0] two",
            ]
        );
        // nothing but the reason, and a flood
        let flood = json!({"why": "brownout", "log": "x\n".repeat(500)});
        assert_eq!(crash_lines(&flood).len(), 25);
    }
}
