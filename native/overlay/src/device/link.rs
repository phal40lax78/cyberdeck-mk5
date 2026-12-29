// The link's outer loop (docs/desk-device-spec.md 5.1, 6.1): find the device,
// prove it, hold the session, and when it ends, find it again. Nothing here
// ends the link but a [Stop]: a device that is away is a state (`searching`),
// not a failure.
//
// A round tries each candidate address once: the one test address alone under
// CHATQ_DEVICE_ADDR; otherwise the address the last proven session reported,
// then those of config.json's `addr` (an address, or what a name answers in
// Tailscale's range), then what the `.local` name answers. Where none has the
// device, each computer of `addr` is gone through by its SSH ([over_ssh]). With
// `carrier: auto` a round that WiFi did not settle listens for the device over
// Bluetooth, and a session there is left as soon as WiFi proves itself again
// ([Ctx::wifi_back]). Between rounds the link waits at
// the section 6.1 pace (5 s for the first minute, then 15 s); the first
// redial after a session that was up is at once.
//
// What a round says in device.json:
//   searching, no why   the device is away (a refused or timed-out dial), or
//                       it closed after `hello` (not paired to this key, or a
//                       version it does not know: the spec has it say nothing)
//   searching, blocked  every dial failed with PermissionDenied, as a
//                       firewall that denies outbound does it (addr::DialFail)
//   refused, proof      the device answered and its proof failed here: the
//                       keys differ. Only this counts as "wrong key": a close
//                       after `hello` is ambiguous and is not said to be one.
//   refused, version    its `stat` named a protocol or firmware this PC cannot
//                       work with
// A refused link dials again every 60 s, since either side may be fixed.
//
// The ops' requests (req.rs) are taken in a session (session.rs) and between
// rounds. After a `forget` nothing is dialled again: the host stops the link
// when the op has taken the block away.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use chatq_core::time::Flavour;
use chatq_overlay_collect::chip::{ChipIn, Step};
use chatq_overlay_collect::paths::OverlayPaths;
use chrono::Utc;

use super::act::Rate;
use super::addr::{self, DialFail, Lookup, OtherAddr, Pace, Resolver};
use super::config::{Carrier, DeviceCfg};
use super::conn::Conn;
use super::frame::{End, STALL};
use super::relay::{self, Why};
use super::snap::Fresh;
use super::state::{LinkState, State};
use super::talk::Lines;
use super::tcp::Keys;
use super::update::Ui;
use super::{Stop, ble, config, req, session, tcp, transfer, update};
use crate::look::Look;
use crate::{mood, skin};

/// A session that ended after this long was a connection that was up and was
/// lost, and is dialled again at once; a shorter one (a device that says `bye`
/// as soon as it has proved itself) goes by the pace, so it cannot spin.
const UP_AT_LEAST: Duration = Duration::from_millis(500);

/// Over Bluetooth, a device whose proof failed is not tried for this long, and
/// one that failed otherwise for the shorter.
const LEFT_ALONE: Duration = Duration::from_secs(300);
const LEFT_A_WHILE: Duration = Duration::from_secs(20);

/// A computer whose SSH failed is left alone for this long where only a person
/// can mend it ([Why::lasts]; a `set` ends the wait), and for the shorter once
/// the search is older than the pace's first part: each try is a sign-in in
/// that computer's log.
const SSH_MENDED: Duration = Duration::from_secs(300);
const SSH_AGAIN: Duration = Duration::from_secs(60);

/// Every wait of the link, so a test can shorten the ones it is about.
#[derive(Clone)]
pub struct Timing {
    pub pace: Pace,
    /// a dial gives up after this
    pub connect: Duration,
    /// the name's lookup gives up after this. Windows takes 2.7 s to answer a
    /// `.local` name it does not hold, found or not, and forgets the answer
    /// within 16 s, so most rounds wait all of that (measured 2026-12-28): a
    /// limit under it never finds a device whose address changed
    pub resolve: Duration,
    /// `ready` is due this long after the connect
    pub deadline: Duration,
    /// and this long through a computer that forwards, which first has to
    /// find the device by its name
    pub forwarded_deadline: Duration,
    /// and this long through its SSH, which first signs in
    pub ssh_deadline: Duration,
    /// bytes stop coming inside a frame for this long
    pub stall: Duration,
    /// a quiet line is pinged after this
    pub ping: Duration,
    /// nothing received for this long ends the session
    pub silence: Duration,
    /// overlay.json is read this often
    pub read: Duration,
    /// `time` goes this often
    pub time_every: Duration,
    /// no valid `stat` this long after `ready` ends the session
    pub stat_wait: Duration,
    /// a refused link dials again this often
    pub refused_every: Duration,
    /// the `bye` of a stop is given this long to go
    pub bye_wait: Duration,
    /// after a `bye` `forgotten`, the device is given this long to close
    pub forget_wait: Duration,
    /// one listen over Bluetooth
    pub listen: Duration,
    /// with `auto`, from one listen to the next, and once the search is older
    /// than `listen_late`: it takes radio time from this PC's other devices
    pub listen_every: Duration,
    pub listen_slow: Duration,
    pub listen_late: Duration,
    /// on Bluetooth, WiFi is tried again this often
    pub wifi_every: Duration,
}

impl Timing {
    pub const REAL: Timing = Timing {
        pace: Pace::REAL,
        connect: Duration::from_secs(2),
        resolve: Duration::from_secs(5),
        deadline: Duration::from_secs(3),
        forwarded_deadline: Duration::from_secs(8),
        ssh_deadline: Duration::from_secs(10),
        stall: STALL,
        ping: Duration::from_secs(5),
        silence: Duration::from_secs(15),
        read: Duration::from_secs(1),
        time_every: Duration::from_secs(600),
        stat_wait: Duration::from_secs(5),
        refused_every: Duration::from_secs(60),
        bye_wait: Duration::from_secs(1),
        forget_wait: Duration::from_secs(2),
        listen: Duration::from_secs(4),
        listen_every: Duration::from_secs(15),
        listen_slow: Duration::from_secs(60),
        listen_late: Duration::from_secs(300),
        wifi_every: Duration::from_secs(60),
    };

    /// The handshake's bound with `peer` at the other end; None over
    /// Bluetooth.
    pub fn deadline_to(&self, peer: Option<SocketAddr>) -> Duration {
        if peer.is_some_and(|a| addr::tailnet_v4(&a.ip())) {
            self.forwarded_deadline
        } else {
            self.deadline
        }
    }
}

pub struct Opts {
    pub paths: OverlayPaths,
    pub cfg: DeviceCfg,
    /// CHATQ_DEVICE_ADDR: the one address dialled, and nothing else
    pub test_addr: Option<SocketAddr>,
    /// goes through a computer's SSH; None never does
    pub ssh: Option<relay::Caller>,
    pub timing: Timing,
    /// this PC's name, as `cfg.host` says it
    pub host: String,
    pub fl: Flavour,
    /// where the firmware this version ships is ([super::update::folder])
    pub firmware: PathBuf,
    /// opens a chat ([crate::open_native::start]); a test's opens nothing
    pub open: fn(ChipIn) -> Receiver<Step>,
}

/// What lives across sessions: the last good overlay.json (so a session that
/// begins sends its `snap` at once), the state file's content, the rate of
/// taps, the mood, the lines, and what of the packs has gone to the device.
pub struct Ctx<'a> {
    pub opts: &'a Opts,
    pub fresh: Fresh,
    pub state: State,
    pub rate: Rate,
    /// `carrier`, `skin` as set, `rest`, `addr` and `logins`, which a `set`
    /// request changes
    pub carrier: Carrier,
    pub setting: String,
    pub rest: u32,
    pub addr: Vec<OtherAddr>,
    pub logins: HashMap<String, String>,
    /// the computers whose SSH failed: why, and when
    left: HashMap<String, (Why, Instant)>,
    /// the pack the device is to wear ([config::worn])
    pub skin: String,
    /// the packs `cfg` lists, `(id, name)` ([config::choices])
    pub skins: Vec<(String, String)>,
    /// the panel's own ([config::look]); None until config.json was read
    pub look: Option<&'static Look>,
    /// the last one it was told to wear that it had: never removed for room
    pub shown: String,
    /// `(id, src)` of each pack sent or given up on, and when
    pub sent: HashMap<(String, String), Instant>,
    /// the link's own, apart from the panel's (spec 9.5)
    pub mood: mood::State,
    pub lines: Lines,
    /// the overlay's Demo mode, laid over what is read
    pub demo: super::demo::Demo,
    /// the last `ev`'s id
    pub evs: i64,
    /// a chat is being opened for the device: one at a time
    pub opening: Arc<AtomicBool>,
    pub forgotten: bool,
    /// the firmware the device last took, which it restarts into
    pub installed: Option<(String, Ui)>,
    /// the session is over Bluetooth
    pub on_ble: bool,
    pub seek: Seek,
}

/// A connection that has proved itself, its keys, where it is, and the computer
/// it goes through, empty for none.
type Proven = (Conn, Keys, String, String);

/// WiFi tried again beside a Bluetooth session.
#[derive(Default)]
pub struct Seek {
    due: Option<Instant>,
    /// a try under way; it ends without a word when none proved itself
    rx: Option<Receiver<Proven>>,
    found: Option<Proven>,
}

/// The colours `cfg` names (spec 6.4), look.rs's own names.
const LOOK: [&str; 18] = [
    "text",
    "dim",
    "faint",
    "accent",
    "frame",
    "edge",
    "track",
    "ghost",
    "input",
    "inputEdge",
    "waiting",
    "warning",
    "warn",
    "busy",
    "running",
    "idle",
    "queued",
    "cutoff",
];

/// Each colour as AARRGGBB, and how strongly a chat's state tints its box.
fn look_body(look: &Look) -> serde_json::Value {
    let mut body: serde_json::Map<_, _> = LOOK
        .iter()
        .map(|n| (n.to_string(), format!("{:08x}", look.argb(n)).into()))
        .collect();
    body.insert("washNeed".into(), (look.tile_wash("waiting") >> 24).into());
    body.insert("washWork".into(), (look.tile_wash("busy") >> 24).into());
    body.into()
}

impl Ctx<'_> {
    /// The `cfg` body as things stand.
    pub fn cfg_body(&mut self) -> String {
        self.note_shown();
        let skins: Vec<_> = self
            .skins
            .iter()
            .map(|(id, name)| serde_json::json!({ "id": id, "name": name }))
            .collect();
        serde_json::json!({
            "t": "cfg",
            "rest": self.rest,
            "skin": self.skin,
            "host": self.opts.host,
            "skins": skins,
            "look": self.look.map(look_body),
        })
        .to_string()
    }

    /// A session began: whether the firmware last sent is the one that runs. It
    /// may run at first and be gone back from later, so it is kept until then.
    pub fn installed(&mut self) {
        let Some((fw, ui)) = self.installed.take() else {
            return;
        };
        let info = self.state.info();
        let runs = info.fw.clone();
        // one that does not say which it is counts as the one sent
        let same = info.ui.is_none_or(|u| u == ui);
        let it = runs == fw && same;
        let say = if it {
            transfer::RUNS.to_string()
        } else if update::newer(&fw, &runs) || (runs == fw && !same) {
            // the number alone would not tell the two apart
            let kind = info.ui.filter(|_| !same).map_or("", Ui::name);
            let to = format!("{kind} firmware {runs}");
            format!(
                "It did not run well, and the device went back to {}.",
                to.trim_start()
            )
        } else {
            return;
        };
        crate::selflog::line(&format!("device: firmware {fw}: {say}"));
        self.state.work("update", &fw, &say);
        self.installed = it.then_some((fw, ui));
    }

    /// The device wears the skin to wear once it has it.
    pub fn note_shown(&mut self) {
        let packs = &self.state.info().packs;
        if packs.iter().any(|(id, _)| *id == self.skin) {
            self.shown.clone_from(&self.skin);
        }
    }

    /// The skin to wear looked at again: true when it changed.
    pub fn rewear(&mut self) -> bool {
        match config::worn(&self.setting, &self.opts.paths, self.opts.fl) {
            Some(skin) if skin != self.skin => {
                self.skin = skin;
                true
            }
            _ => false,
        }
    }

    /// The panel's look looked at again: true when it changed.
    pub fn relook(&mut self) -> bool {
        match config::look(&self.opts.paths, self.opts.fl) {
            Some(look) if !self.look.is_some_and(|l| std::ptr::eq(l, look)) => {
                self.look = Some(look);
                true
            }
            _ => false,
        }
    }

    /// The packs to choose from looked at again: true when the list changed.
    pub fn rechoose(&mut self) -> bool {
        match config::choices(&self.setting, &self.skin, &self.opts.paths, self.opts.fl) {
            Some(skins) if skins != self.skins => {
                self.skins = skins;
                true
            }
            _ => false,
        }
    }

    /// Whether the setting rules out the carrier a session is on.
    pub fn misplaced(&self, ble: bool) -> bool {
        let ruled_out = if ble { Carrier::Wifi } else { Carrier::Ble };
        self.carrier == ruled_out && self.opts.test_addr.is_none()
    }

    /// Asked each wake of a Bluetooth session: whether WiFi has proved itself,
    /// which [Seek] then holds. With `auto` it is tried every `wifi_every`, on
    /// a thread of its own.
    pub fn wifi_back(&mut self) -> bool {
        let every = self.opts.timing.wifi_every;
        let now = Instant::now();
        if let Some(rx) = &self.seek.rx {
            match rx.try_recv() {
                Ok(p) => (self.seek.rx, self.seek.found) = (None, Some(p)),
                Err(TryRecvError::Disconnected) => self.seek.rx = None,
                Err(TryRecvError::Empty) => {}
            }
        } else if self.carrier == Carrier::Auto && now >= *self.seek.due.get_or_insert(now + every)
        {
            self.seek.due = Some(now + every);
            self.seek.rx = seek(self.opts, self.state.ip(), &self.addr);
        }
        self.seek.found.is_some()
    }

    /// A `set` request: the block read again. True when `cfg` changed. A
    /// block that no longer runs is left to the host's reload, which stops us.
    pub fn read_again(&mut self) -> bool {
        let new = config::read(&self.opts.paths, self.opts.fl);
        if !new.runs() {
            return false;
        }
        let rested = new.rest != self.rest;
        self.lines.set_chatter(new.chatter);
        (self.carrier, self.setting, self.rest) = (new.carrier, new.skin, new.rest);
        (self.addr, self.logins) = (new.addr, new.logins);
        // what kept a computer from being tried may be what was changed
        self.left.clear();
        self.state.set_tried(Vec::new());
        let worn = self.rewear();
        self.rechoose() || worn || rested
    }

    /// A `forget` request taken: what became of it is written before the
    /// request goes, as the op reads it once the file is gone.
    pub fn forgot(&mut self, request: &req::Request, told: bool) {
        self.forgotten = true;
        self.state.set(LinkState::Off, "", Utc::now());
        let say = if told { "told" } else { "" };
        self.state.work("forget", &request.stem, say);
        self.state.write_now(&self.opts.paths.device_json());
        req::done(&request.path);
        crate::selflog::line("device: forgotten");
    }
}

fn word_of(carrier: Carrier) -> &'static str {
    if carrier == Carrier::Ble {
        "ble"
    } else {
        "wifi"
    }
}

/// The requests taken with no session up: a `forget` cannot tell the device.
fn requests(ctx: &mut Ctx) {
    for r in req::pending(&ctx.opts.paths) {
        match r.op.as_str() {
            "forget" => ctx.forgot(&r, false),
            "set" => {
                ctx.read_again();
                req::done(&r.path);
            }
            // waits for a session
            "sync" | "update" => {}
            // nothing this version does
            _ => req::done(&r.path),
        }
    }
}

/// Waits `dur`, writing the state file as it falls due; false if a stop came.
fn nap(ctx: &mut Ctx, dur: Duration, stop: &Stop) -> bool {
    let until = Instant::now() + dur;
    loop {
        requests(ctx);
        let now = Instant::now();
        ctx.state.write_due(&ctx.opts.paths.device_json(), now);
        if stop.fired() {
            return false;
        }
        if now >= until {
            return true;
        }
        std::thread::sleep((until - now).min(Duration::from_millis(100)));
    }
}

/// The host's name for `cfg.host`: COMPUTERNAME, controls dropped, 32 at most.
pub fn host_name() -> String {
    super::snap::cut(&std::env::var("COMPUTERNAME").unwrap_or_default(), 32)
}

/// The link until `stop`. Writes device.json as it goes; the state it ends
/// with is returned, for the caller to write the final `off`.
pub fn run(opts: Opts, stop: &Stop) -> State {
    let now = Instant::now();
    let (ip, bt) = State::read_back(&opts.paths.device_json(), opts.fl);
    let carrier = word_of(opts.cfg.carrier);
    // a request left for an earlier link is not this one's
    req::clear(&opts.paths);
    let mut seed = [0u8; 8];
    // a failed read leaves 0: the lines' order is no secret
    let _ = getrandom::fill(&mut seed);
    let lines = Lines::new(
        opts.paths.data(),
        opts.cfg.chatter,
        u64::from_le_bytes(seed),
        Utc::now().timestamp_millis(),
    );
    let mut ctx = Ctx {
        opts: &opts,
        fresh: Fresh::new(now),
        state: State::new(ip, bt, carrier),
        rate: Rate::default(),
        carrier: opts.cfg.carrier,
        setting: opts.cfg.skin.clone(),
        rest: opts.cfg.rest,
        addr: opts.cfg.addr.clone(),
        logins: opts.cfg.logins.clone(),
        left: HashMap::new(),
        skin: skin::DEFAULT.to_string(),
        skins: Vec::new(),
        look: None,
        shown: String::new(),
        sent: HashMap::new(),
        mood: mood::State::default(),
        lines,
        demo: super::demo::Demo::default(),
        evs: 0,
        opening: Arc::default(),
        forgotten: false,
        installed: None,
        on_ble: false,
        seek: Seek::default(),
    };
    ctx.rewear();
    ctx.state.set(LinkState::Searching, "", Utc::now());
    let Some(key) = opts.cfg.key.as_ref() else {
        // runs() was false: main does not get here
        return ctx.state;
    };
    let resolvers = Resolvers::default();
    let mut radio = Radio::default();
    let mut searching_since = Instant::now();
    // the first round at once, and after a session that was up
    let mut at_once = true;
    // what was said of failed rounds since the last session, so a device that
    // is away for a night is a line per kind of failure, not some per round (a
    // forward that is up while the device is off fails in two ways each round)
    let mut said: HashSet<String> = HashSet::new();
    let log_once = |said: &mut HashSet<String>, line: String| {
        if !said.contains(&line) {
            crate::selflog::line(&line);
            said.insert(line);
        }
    };

    while !stop.fired() {
        if !at_once {
            let gap = if ctx.forgotten || ctx.state.state() == LinkState::Refused {
                opts.timing.refused_every
            } else {
                opts.timing.pace.gap(searching_since.elapsed())
            };
            if !nap(&mut ctx, gap, stop) {
                break;
            }
        }
        at_once = false;
        if ctx.forgotten {
            continue;
        }

        let round = if ctx.misplaced(false) {
            Round::default()
        } else {
            candidates(&opts, ctx.state.ip(), &ctx.addr, &resolvers)
        };
        let mut fails: Vec<DialFail> = Vec::new();
        let mut outcome = None;
        let mut held = false;
        let mut proof_failed = false;
        for (addr, by) in &round.dials {
            if stop.fired() {
                break;
            }
            let mut s = match tcp::dial(*addr, opts.timing.connect) {
                Ok(s) => s,
                Err(e) => {
                    fails.push(addr::classify(&e));
                    continue;
                }
            };
            match tcp::handshake(&mut s, key, &opts.timing) {
                Ok(keys) => {
                    said.clear();
                    let (end, up) = hold((s, keys, addr.to_string(), by.clone()), &mut ctx, stop);
                    (outcome, held) = (Some(end), up);
                    break;
                }
                Err(End::Proof) => {
                    // Something answered with a proof that is not ours. The
                    // other candidates are still tried: a stale address now
                    // held by another chatq device, or any listener on the
                    // port, must not shut out the right device at the next
                    // address. Refused is said only if none of them proves.
                    log_once(
                        &mut said,
                        format!("device: {addr} answered but its proof failed: the keys differ"),
                    );
                    proof_failed = true;
                }
                Err(e) => {
                    // closed after `hello`, a stall, rubbish: not a reason
                    // to say the keys differ
                    log_once(&mut said, format!("device: {addr}: {}", e.word()));
                    fails.push(DialFail::Other);
                }
            }
        }

        let searching = searching_since.elapsed();
        if outcome.is_none() && !stop.fired() {
            let mut log = |line| log_once(&mut said, line);
            match over_ssh(&mut ctx, &round.computers, key, searching, stop, &mut log) {
                Some(Ok((end, up))) => {
                    said.clear();
                    (outcome, held) = (Some(end), up);
                }
                Some(Err(_)) => proof_failed = true,
                None => {}
            }
        }

        if outcome.is_none() && !stop.fired() {
            match over_ble(&mut ctx, &mut radio, key, searching, stop) {
                Some(Ok((end, up))) => {
                    said.clear();
                    (outcome, held) = (Some(end), up);
                }
                Some(Err(End::Proof)) => proof_failed = true,
                Some(Err(e)) => log_once(&mut said, format!("device: ble: {e:?}")),
                None => {}
            }
        }

        if outcome.is_none() && proof_failed {
            ctx.state.set(LinkState::Refused, "proof", Utc::now());
            outcome = Some(End::Proof);
        }

        match outcome {
            Some(End::Stop) => break,
            Some(End::Proof | End::Forgotten) => {}
            Some(End::Version) => {
                // the state was set by the session: refused, version
            }
            Some(_) => {
                // a session that was up: dial again at once, and the pace
                // starts afresh if that finds nothing
                ctx.state.set(LinkState::Searching, "", Utc::now());
                searching_since = Instant::now();
                at_once = held;
            }
            None => {
                let blocked = !fails.is_empty() && fails.iter().all(|f| *f == DialFail::Blocked);
                if blocked {
                    log_once(
                        &mut said,
                        "device: every dial was refused by Windows (a firewall that denies outbound?)"
                            .into(),
                    );
                } else if !fails.is_empty() {
                    log_once(
                        &mut said,
                        format!("device: not answering ({} tried)", round.dials.len()),
                    );
                }
                ctx.state.set(
                    LinkState::Searching,
                    if blocked { "blocked" } else { "" },
                    Utc::now(),
                );
            }
        }
    }
    ctx.state
}

/// A proven connection's session, to its end: why it ended, and whether it was
/// up for long enough to be dialled again at once.
fn hold((conn, keys, at, via): Proven, ctx: &mut Ctx, stop: &Stop) -> (End, bool) {
    crate::selflog::line(&format!("device: proven at {at}"));
    ctx.left.clear();
    ctx.state.set_tried(Vec::new());
    ctx.on_ble = conn.is_ble();
    ctx.state
        .set_carrier(if ctx.on_ble { "ble" } else { "wifi" });
    ctx.state.set_via(&via);
    ctx.seek.due = None;
    let began = Instant::now();
    let end = session::run(conn, keys, ctx, stop);
    crate::selflog::line(&format!("device: session ended ({})", end.word()));
    (end, began.elapsed() >= UP_AT_LEAST)
}

/// Each computer of the user's gone through by its SSH in turn, for one that has
/// no forward set. None: none is due, or none brought the device, which
/// device.json then says of each. The error is a proof that failed, as for a
/// dial: what is there is not this PC's device.
fn over_ssh(
    ctx: &mut Ctx,
    computers: &[(String, Option<Ipv4Addr>)],
    key: &[u8; 32],
    searching: Duration,
    stop: &Stop,
    log: &mut dyn FnMut(String),
) -> Option<Result<(End, bool), End>> {
    let opts = ctx.opts;
    let open = opts.ssh.as_ref()?;
    let mut t = opts.timing.clone();
    t.deadline = t.ssh_deadline;
    let mut tried = Vec::new();
    let mut proof = false;
    for (computer, ip) in computers {
        if stop.fired() {
            return None;
        }
        if let Some((why, at)) = ctx.left.get(computer) {
            let wait = if why.lasts() {
                SSH_MENDED
            } else if searching >= t.pace.first_for {
                SSH_AGAIN
            } else {
                Duration::ZERO
            };
            if at.elapsed() < wait {
                tried.push((computer.clone(), why.word()));
                continue;
            }
        }
        let through = match ip {
            None => Err((Why::Name, String::new())),
            Some(ip) => open(&relay::Call {
                computer: computer.clone(),
                ip: *ip,
                login: ctx.logins.get(computer).cloned(),
                device: addr::name(&opts.cfg.id),
                hosts: opts.paths.data().join("device-ssh-hosts"),
            })
            .map_err(|why| (why, String::new())),
        };
        let (why, last) = match through {
            Err(e) => e,
            Ok(mut r) => match tcp::handshake(&mut r.conn, key, &t) {
                Ok(keys) => {
                    let at = format!("the SSH of {computer}");
                    return Some(Ok(hold((r.conn, keys, at, computer.clone()), ctx, stop)));
                }
                Err(End::Proof) => {
                    log(format!(
                        "device: ssh: what {computer} reaches failed its proof: the keys differ"
                    ));
                    r.conn.shut();
                    proof = true;
                    continue;
                }
                Err(_) => r.failed(),
            },
        };
        log(format!("device: ssh: {computer}: {} {last}", why.word()));
        ctx.left.insert(computer.clone(), (why, Instant::now()));
        tried.push((computer.clone(), why.word()));
    }
    ctx.state.set_tried(tried);
    proof.then_some(Err(End::Proof))
}

/// What the rounds remember of Bluetooth.
#[derive(Default)]
struct Radio {
    /// that there is none was said
    none: bool,
    listened: Option<Instant>,
    /// the devices left alone, and until when
    alone: HashMap<u64, Instant>,
}

/// The Bluetooth half of a round. None: the setting rules it out, it is not due
/// yet, or no device was heard.
fn over_ble(
    ctx: &mut Ctx,
    radio: &mut Radio,
    key: &[u8; 32],
    searching: Duration,
    stop: &Stop,
) -> Option<Result<(End, bool), End>> {
    let opts = ctx.opts;
    let t = &opts.timing;
    let every = match ctx.carrier {
        _ if opts.test_addr.is_some() => return None,
        Carrier::Wifi => return None,
        Carrier::Ble => Duration::ZERO,
        Carrier::Auto if searching < t.listen_late => t.listen_every,
        Carrier::Auto => t.listen_slow,
    };
    if radio.listened.is_some_and(|at| at.elapsed() < every) {
        return None;
    }
    radio.listened = Some(Instant::now());
    if !ble::radio() {
        if !radio.none {
            radio.none = true;
            crate::selflog::line("device: ble: no radio");
        }
        return None;
    }
    radio.none = false;
    radio.alone.retain(|_, until| *until > Instant::now());
    let known = ble::parse(ctx.state.bt());
    let alone = |a| radio.alone.contains_key(&a);
    let io = |e: std::io::Error| End::Io(e.to_string());
    let found = match ble::find(&addr::short(&opts.cfg.id), known, alone, t.listen, stop) {
        Ok(f) => f?,
        Err(e) => return Some(Err(io(e))),
    };
    let proven = ble::connect(found).map_err(io).and_then(|c| {
        let mut conn = Conn::Ble(c);
        let keys = tcp::handshake(&mut conn, key, t).inspect_err(|_| conn.shut())?;
        Ok((conn, keys, "bluetooth".to_string(), String::new()))
    });
    let proven = match proven {
        Ok(p) => p,
        Err(e) => {
            let wait = if e == End::Proof {
                LEFT_ALONE
            } else {
                LEFT_A_WHILE
            };
            radio.alone.insert(found.addr, Instant::now() + wait);
            return Some(Err(e));
        }
    };
    ctx.state.set_bt(ble::text_of(found.addr));
    let mut held = hold(proven, ctx, stop);
    // WiFi proved itself meanwhile. The device ends the Bluetooth session then,
    // which may have been seen here first.
    if !matches!(held.0, End::Stop | End::Forgotten) {
        ctx.wifi_back();
        if let Some(p) = ctx.seek.found.take() {
            held = hold(p, ctx, stop);
        }
    }
    Some(Ok(held))
}

/// One try of WiFi on a thread of its own: the first address that proves itself
/// is sent. SSH is no part of it: a device heard over Bluetooth is beside this
/// PC, not beside another.
fn seek(opts: &Opts, remembered: &str, others: &[OtherAddr]) -> Option<Receiver<Proven>> {
    let key = opts.cfg.key.clone()?;
    let (id, ip) = (opts.cfg.id.clone(), remembered.to_string());
    let others = others.to_vec();
    let t = opts.timing.clone();
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("device-seek".into())
        .spawn(move || {
            let round = private(&id, &ip, &others, &Resolvers::default(), t.resolve);
            for (addr, by) in round.dials {
                let Ok(mut s) = tcp::dial(addr, t.connect) else {
                    continue;
                };
                if let Ok(keys) = tcp::handshake(&mut s, &key, &t) {
                    let _ = tx.send((s, keys, addr.to_string(), by));
                    return;
                }
            }
        })
        .ok()?;
    Some(rx)
}

/// The names' lookups, each apart so that a hung one does not starve another.
#[derive(Default)]
struct Resolvers {
    local: Resolver,
    others: RefCell<HashMap<String, Resolver>>,
}

/// What a round tries.
#[derive(Default)]
struct Round {
    /// the addresses, once each, and the computer an address is of where it is
    /// not the device's own (else empty)
    dials: Vec<(SocketAddr, String)>,
    /// the computers of `addr` that are on Tailscale, and their address there;
    /// None for a name it does not know
    computers: Vec<(String, Option<Ipv4Addr>)>,
}

/// The addresses to try this round.
fn candidates(opts: &Opts, remembered: &str, others: &[OtherAddr], resolvers: &Resolvers) -> Round {
    let Some(a) = opts.test_addr else {
        return private(
            &opts.cfg.id,
            remembered,
            others,
            resolvers,
            opts.timing.resolve,
        );
    };
    let ip = |o: &OtherAddr| match o {
        OtherAddr::Ip(ip) if addr::tailnet_v4(&(*ip).into()) => Some((o.to_string(), Some(*ip))),
        _ => None,
    };
    Round {
        dials: vec![(a, String::new())],
        computers: others.iter().filter_map(ip).collect(),
    }
}

/// The address kept, those of `addr` in config.json, then what the name answers.
fn private(
    id: &str,
    remembered: &str,
    others: &[OtherAddr],
    resolvers: &Resolvers,
    limit: Duration,
) -> Round {
    // every name is asked before any is waited for
    let asked: Vec<Result<Ipv4Addr, Lookup>> = others
        .iter()
        .map(|o| match o {
            OtherAddr::Ip(ip) => Ok(*ip),
            OtherAddr::Name(n) => {
                let mut all = resolvers.others.borrow_mut();
                Err(all.entry(n.clone()).or_default().start_tailnet(n, limit))
            }
        })
        .collect();
    let named = resolvers.local.start(&addr::name(id), limit);
    let mut computers = Vec::new();
    let mut dials = Vec::new();
    for (other, asked) in others.iter().zip(asked) {
        let ips = asked.map_or_else(Lookup::answers, |ip| vec![ip]);
        // an address of a home or office network is the device's own
        let far = ips.iter().all(|ip| addr::tailnet_v4(&(*ip).into()));
        let by = if far {
            other.to_string()
        } else {
            String::new()
        };
        if far {
            computers.push((by.clone(), ips.first().copied()));
        }
        dials.extend(ips.into_iter().map(|ip| (ip, by.clone())));
    }
    Round {
        dials: in_order(remembered, dials, named.answers()),
        computers,
    }
}

/// The three in that order, each address once.
fn in_order(
    remembered: &str,
    others: Vec<(Ipv4Addr, String)>,
    named: Vec<Ipv4Addr>,
) -> Vec<(SocketAddr, String)> {
    let own = |ip| (ip, String::new());
    let mut all: Vec<(Ipv4Addr, String)> = addr::kept_ip(remembered).map(own).into_iter().collect();
    for (ip, by) in others.into_iter().chain(named.into_iter().map(own)) {
        if !all.iter().any(|(have, _)| *have == ip) {
            all.push((ip, by));
        }
    }
    all.into_iter()
        .map(|(ip, by)| (SocketAddr::V4(SocketAddrV4::new(ip, addr::PORT)), by))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kept_address_then_addr_then_the_names_each_once() {
        let ip = |n| Ipv4Addr::new(192, 168, 0, n);
        let got = |kept: &str, other: Option<Ipv4Addr>, named| -> Vec<String> {
            let other = other.map(|ip| (ip, String::new())).into_iter().collect();
            let all = in_order(kept, other, named);
            all.iter().map(|(a, _)| a.ip().to_string()).collect()
        };
        assert_eq!(
            got("192.168.0.31", Some(ip(32)), vec![ip(33)]),
            ["192.168.0.31", "192.168.0.32", "192.168.0.33"]
        );
        assert_eq!(
            got("192.168.0.31", Some(ip(31)), vec![ip(32), ip(31)]),
            ["192.168.0.31", "192.168.0.32"]
        );
        assert_eq!(
            got("", Some(ip(32)), vec![ip(32), ip(33)]),
            ["192.168.0.32", "192.168.0.33"]
        );
        assert_eq!(got("8.8.8.8", None, vec![ip(33)]), ["192.168.0.33"]);
        let far = Ipv4Addr::new(100, 64, 0, 7);
        assert_eq!(
            got("192.168.0.31", Some(far), vec![ip(33)]),
            ["192.168.0.31", "100.64.0.7", "192.168.0.33"]
        );
    }

    #[test]
    fn a_name_is_waited_for_longer_than_windows_takes() {
        assert!(Timing::REAL.resolve > Duration::from_millis(2700 + 1000));
    }

    #[test]
    fn only_a_tailscale_address_is_another_computers() {
        let others = OtherAddr::list("192.168.0.31, 100.64.0.7").unwrap();
        // the lookup of the `.local` name is under way: it asks nothing
        let resolvers = Resolvers::default();
        let _busy = resolvers.local.start("127.0.0.1", Duration::ZERO);
        let round = private("abcdefghij", "", &others, &resolvers, Duration::ZERO);
        let by: Vec<_> = round.dials.iter().map(|(_, by)| by.as_str()).collect();
        assert_eq!(by[..2], ["", "100.64.0.7"]);
        assert_eq!(
            round.computers,
            [("100.64.0.7".into(), Some(Ipv4Addr::new(100, 64, 0, 7)))]
        );
        let t = Timing::REAL;
        let to = |a: &str| t.deadline_to(Some(a.parse().unwrap()));
        assert_eq!(to("100.64.0.7:47216"), Duration::from_secs(8));
        assert_eq!(to("192.168.0.31:47216"), Duration::from_secs(3));
        assert_eq!(t.deadline_to(None), Duration::from_secs(3));
    }
}
