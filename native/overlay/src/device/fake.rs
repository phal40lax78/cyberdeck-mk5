// The fake device (test-only): the device's side of the link on a loopback
// listener (127.0.0.1:0, as chatqd's own HTTP tests do; loopback raises no
// firewall prompt). It plays the device as the spec states it, so the L
// checks can hold the real link to it:
//
//   - the handshake: it holds the link key, answers `hello` with `welcome`
//     and `proof`, and checks `ready`; a wrong key, a silent close and an
//     unpaired device are each one option away;
//   - the 3 s deadline to `ready` and the 512 bytes of a connection that has
//     not proved itself (frame::Reader does both, the PC's own code);
//   - the waiting room (spec 6.3): beside the proven session the device holds
//     up to `room` connections that have not proved themselves; one more takes
//     the place of the oldest, but not of one younger than `young`, and is
//     shut instead; a proven session is replaced only by a newer one that
//     proves itself;
//   - after `ready` a sealed `stat`, `pong` for each `ping` (if told to), and a
//     record of every sealed body it receives, each kind 2 frame as `chunk`;
//   - files as spec 6.4 has a device take them: `file`, `file-go`, the kind 2
//     frames (one with no transfer open, or past its size, ends the session),
//     `file-end`, `file-ok`, then `stat`; `rm`, but not of the pack it wears;
//     its packs and room are kept across sessions; a `firmware` the same way,
//     `hold` being the time before Install is tapped, and it runs from then on;
//   - `send` (an `act`, a `stat`...) and `cut` (the connection drops) for the
//     tests to drive it.
//
// Its cable side ([FakeCable]) is a fake serial end behind the ops' port seam:
// a board that answers the `CQ1 ` lines of spec 7.2 as its [Board] says, with
// boot log around them.
//
// It reuses the link's own frame and seal code with `From::Pc` on what it
// reads: the vectors in native/vectors/device-link.json are what hold that
// code to the spec, not this file.

use std::io::{self, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use chatq_core::wire::{b64url_encode, same_bytes};
use serde_json::{Value, json};

use super::frame::{End, From, KIND_FILE, KIND_JSON, Reader, STALL, clear};
use super::pack;
use super::seal::{self, Opener, Sealer};
use super::usb::{Line, Ports};

#[derive(Clone)]
pub struct FakeOpts {
    /// the link key L it holds
    pub key: [u8; 32],
    /// what it says of itself after `ready`, without `free` and `packs`
    pub stat: Value,
    /// the packs it has at the start, the one stored longest ago first:
    /// `(id, src, size)`
    pub packs: Vec<(String, String, u64)>,
    /// the room it has at the start
    pub free: u64,
    /// every `file` is refused with this `why`
    pub refuse: Option<&'static str>,
    /// a firmware taken is not the one it runs next: it went back
    pub back: bool,
    /// no file's hash holds
    pub spoil: bool,
    /// no `file-go`: the test sends it
    pub hold: bool,
    /// the time each kind 2 frame takes it
    pub slow: Duration,
    /// once, after this many kind 2 frames, it reads nothing for this long
    pub nap: Option<(usize, Duration)>,
    /// answers `ping` with `pong`
    pub pong: bool,
    /// holds each `pong` until the first `rm`, and sends them then behind a
    /// `stat` from before it: what the PC sees when they cross on the way
    pub crossed: bool,
    /// closes right after `hello`: not paired to this key
    pub unpaired: bool,
    /// a connection that has not proved itself in this long is shut
    pub deadline: Duration,
    /// connections it holds beside the proven one
    pub room: usize,
    /// a waiting connection this young is not replaced
    pub young: Duration,
}

impl FakeOpts {
    pub fn new(key: [u8; 32]) -> FakeOpts {
        FakeOpts {
            key,
            stat: json!({
                "t": "stat", "id": "abcdefghij", "fw": "0.1.0", "proto": 1,
                "ip": "192.168.0.31", "battery": null, "rssi": -52,
            }),
            // the built-in as this exe would send it: nothing to send
            packs: vec![(
                "default".into(),
                pack::src_of(Path::new("."), "default").expect("the built-in's src"),
                810_000,
            )],
            free: 17_301_504,
            refuse: None,
            back: false,
            spoil: false,
            hold: false,
            slow: Duration::ZERO,
            nap: None,
            pong: true,
            crossed: false,
            unpaired: false,
            deadline: Duration::from_secs(3),
            room: 2,
            young: Duration::from_secs(1),
        }
    }
}

/// The name of the one file that is no pack.
pub const FIRMWARE: &str = "firmware";

/// The proven session's write half: sealing and writing under one lock, so
/// the counters and the bytes keep one order whichever thread sends.
type Wire = Arc<Mutex<(Sealer, TcpStream)>>;

#[derive(Default)]
struct Shared {
    received: Vec<Value>,
    waiting: Vec<(u64, Instant, TcpStream)>,
    proven: Option<(u64, Wire)>,
    /// every connection taken, to be shut when the fake is dropped
    all: Vec<TcpStream>,
    accepted: usize,
    hellos: usize,
    readies: usize,
    refused: usize,
    silent: usize,
    /// kind 2 frames taken, over all sessions
    chunks: usize,
    /// a `ready` read that ended any other way than the PC closing: bytes
    /// came, or the wait ran out. Nothing may be written after a failed proof.
    stray: usize,
    /// `(id, src, size)`, the one stored longest ago first
    packs: Vec<(String, String, u64)>,
    free: u64,
    /// the firmware it took and runs since
    fw: Option<String>,
    ui: Option<String>,
    /// the last `cfg`'s skin, and the pack on show
    wanted: String,
    wears: String,
    /// each file stored, as it came
    stored: Vec<(String, Vec<u8>)>,
}

impl Shared {
    fn stat(&self, o: &FakeOpts) -> String {
        let mut stat = o.stat.clone();
        stat["free"] = json!(self.free);
        if let Some(fw) = &self.fw {
            stat["fw"] = json!(fw);
        }
        if let Some(ui) = &self.ui {
            stat["ui"] = json!(ui);
        }
        stat["packs"] = self
            .packs
            .iter()
            .map(|(id, src, _)| json!({"id": id, "src": src}))
            .collect();
        stat.to_string()
    }

    fn wear(&mut self) {
        if self.packs.iter().any(|(id, _, _)| *id == self.wanted) {
            self.wears.clone_from(&self.wanted);
        }
    }
}

pub struct Fake {
    addr: SocketAddr,
    opts: FakeOpts,
    shared: Arc<Mutex<Shared>>,
    down: Arc<AtomicBool>,
}

fn lock(s: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

impl Fake {
    pub fn start(o: FakeOpts) -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        listener.set_nonblocking(true).expect("a polling listener");
        let addr = listener.local_addr().expect("its address");
        let shared = Arc::new(Mutex::new(Shared {
            packs: o.packs.clone(),
            free: o.free,
            wears: "default".into(),
            ..Shared::default()
        }));
        let opts = o.clone();
        let down = Arc::new(AtomicBool::new(false));
        let (sh, dn) = (shared.clone(), down.clone());
        thread::spawn(move || {
            let mut next_id = 0u64;
            while !dn.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((s, _)) => {
                        next_id += 1;
                        if let Some(s) = admit(&sh, &o, next_id, s) {
                            let (o, sh) = (o.clone(), sh.clone());
                            thread::spawn(move || serve(next_id, s, &o, &sh));
                        }
                    }
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        Fake {
            addr,
            opts,
            shared,
            down,
        }
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The first sealed body of type `t` it received, waited for up to
    /// `within`.
    pub fn wait_for(&self, t: &str, within: Duration) -> Option<Value> {
        let until = Instant::now() + within;
        loop {
            if let Some(v) = self.received().into_iter().find(|v| v["t"] == t) {
                return Some(v);
            }
            if Instant::now() >= until {
                return None;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Every sealed body it received, in order.
    pub fn received(&self) -> Vec<Value> {
        lock(&self.shared).received.clone()
    }

    /// Connections it took in (not the ones the waiting room refused).
    pub fn sessions(&self) -> usize {
        lock(&self.shared).accepted
    }

    /// `ready` frames whose proof was right: proven sessions.
    pub fn readies(&self) -> usize {
        lock(&self.shared).readies
    }

    pub fn hellos(&self) -> usize {
        lock(&self.shared).hellos
    }

    /// Connections shut at once because the waiting room was full of
    /// younger ones.
    pub fn refused(&self) -> usize {
        lock(&self.shared).refused
    }

    /// Handshakes that ended with the PC closing and not a byte more: what a
    /// PC does with a proof that does not match.
    pub fn silent_closes(&self) -> usize {
        lock(&self.shared).silent
    }

    /// Handshakes whose wait for `ready` ended in anything but a close.
    pub fn stray_ends(&self) -> usize {
        lock(&self.shared).stray
    }

    /// A sealed body to the PC, on the proven session.
    pub fn send(&self, body: &Value) {
        let wire = lock(&self.shared)
            .proven
            .as_ref()
            .map(|(_, w)| w.clone())
            .expect("a proven session to send on");
        send_on(&wire, &body.to_string());
    }

    /// Its `stat` again, as at any time.
    pub fn send_stat(&self) {
        let stat = lock(&self.shared).stat(&self.opts);
        let body = serde_json::from_str(&stat).expect("a stat");
        self.send(&body);
    }

    /// The last file stored for the pack `id`, or [FIRMWARE], as it came.
    pub fn stored(&self, id: &str) -> Option<Vec<u8>> {
        let g = lock(&self.shared);
        let found = g.stored.iter().rev().find(|(i, _)| i == id);
        found.map(|(_, b)| b.clone())
    }

    /// The proven session's connection drops.
    pub fn cut(&self) {
        let proven = lock(&self.shared).proven.take();
        if let Some((_, w)) = proven {
            let _ = w
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .1
                .shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.down.store(true, Ordering::SeqCst);
        for s in &lock(&self.shared).all {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
}

fn send_on(wire: &Wire, body: &str) {
    let mut g = wire.lock().unwrap_or_else(|e| e.into_inner());
    let frame = g.0.seal(KIND_JSON, body.as_bytes());
    let _ = g.1.write_all(&frame);
}

/// The waiting room: a new connection is let in, taking the oldest one's place
/// if the room is full and that one is old enough, else it is shut.
fn admit(sh: &Mutex<Shared>, o: &FakeOpts, id: u64, s: TcpStream) -> Option<TcpStream> {
    let _ = s.set_nonblocking(false);
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_millis(50)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
    let mut g = lock(sh);
    if g.waiting.len() >= o.room {
        let oldest = g
            .waiting
            .iter()
            .enumerate()
            .min_by_key(|(_, (_, at, _))| *at)
            .map(|(i, (_, at, _))| (i, at.elapsed()));
        match oldest {
            Some((i, age)) if age >= o.young => {
                let (_, _, old) = g.waiting.remove(i);
                let _ = old.shutdown(Shutdown::Both);
            }
            _ => {
                g.refused += 1;
                let _ = s.shutdown(Shutdown::Both);
                return None;
            }
        }
    }
    g.accepted += 1;
    g.waiting.push((id, Instant::now(), s.try_clone().ok()?));
    g.all.push(s.try_clone().ok()?);
    Some(s)
}

fn serve(id: u64, s: TcpStream, o: &FakeOpts, sh: &Mutex<Shared>) {
    let _ = run(id, &s, o, sh);
    let mut g = lock(sh);
    g.waiting.retain(|(w, _, _)| *w != id);
    if g.proven.as_ref().is_some_and(|(p, _)| *p == id) {
        g.proven = None;
    }
    let _ = s.shutdown(Shutdown::Both);
}

/// One connection, from accept to its end: the handshake and then the
/// session. Any `Err` is the end; the caller closes.
fn run(id: u64, s: &TcpStream, o: &FakeOpts, sh: &Mutex<Shared>) -> Result<(), End> {
    let io = |e: std::io::Error| End::Io(e.to_string());
    let mut out = s.try_clone().map_err(io)?;
    let mut reader = Reader::new(s.try_clone().map_err(io)?, STALL);
    let deadline = Instant::now() + o.deadline;

    let hello = reader.next(From::Pc, false, Some(deadline))?;
    seal::read_hello(&hello.rest)?;
    lock(sh).hellos += 1;
    if o.unpaired {
        return Ok(());
    }
    let welcome = seal::welcome(&seal::nonce());
    let d = seal::derive(&o.key, &hello.rest, welcome.as_bytes());
    out.write_all(&clear(welcome.as_bytes())).map_err(io)?;
    out.write_all(&clear(seal::proof(&d.dev_proof).as_bytes()))
        .map_err(io)?;

    let ready = match reader.next(From::Pc, false, Some(deadline)) {
        Ok(f) => f,
        // a FIN, or a reset when the PC closes with bytes of ours unread:
        // either way it closed and said nothing
        Err(End::Closed) => {
            lock(sh).silent += 1;
            return Ok(());
        }
        // 10054 reset, 10053 aborted: Windows' words for the same close
        Err(End::Io(e)) if e.contains("10054") || e.contains("10053") => {
            lock(sh).silent += 1;
            return Ok(());
        }
        Err(e) => {
            lock(sh).stray += 1;
            return Err(e);
        }
    };
    let theirs = seal::read_proof(&ready.rest, "ready")?;
    if !same_bytes(&theirs, &d.pc_proof) {
        return Err(End::Proof);
    }

    // proven: a newer proven session replaces the older
    let wire: Wire = Arc::new(Mutex::new((Sealer::new(d.dev), out)));
    let mut opener = Opener::new(d.pc);
    {
        let mut g = lock(sh);
        g.waiting.retain(|(w, _, _)| *w != id);
        if let Some((_, old)) = g.proven.replace((id, wire.clone())) {
            let _ = old
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .1
                .shutdown(Shutdown::Both);
        }
        g.readies += 1;
    }
    let stat = lock(sh).stat(o);
    send_on(&wire, &stat);
    // the transfer open: its `file` and what has come of it
    let mut file: Option<(Value, Vec<u8>)> = None;
    // the `pong`s held back, with [FakeOpts::crossed]
    let mut held = o.crossed.then_some(0);
    loop {
        let frame = reader.next(From::Pc, true, None)?;
        let plain = opener.open(&frame)?;
        if frame.kind == KIND_FILE {
            let Some((offer, got)) = &mut file else {
                return Err(End::Kind);
            };
            got.extend_from_slice(&plain);
            if got.len() as u64 > offer["size"].as_u64().unwrap_or(0) {
                return Err(End::Limit);
            }
            thread::sleep(o.slow);
            let chunks = {
                let mut g = lock(sh);
                g.received.push(json!({"t": "chunk"}));
                g.chunks += 1;
                g.chunks
            };
            if let Some((at, long)) = o.nap
                && chunks == at
            {
                let began = Instant::now();
                // cut short by the session's end: a newer one takes its place
                while began.elapsed() < long && lock(sh).proven.as_ref().is_some_and(|p| p.0 == id)
                {
                    thread::sleep(Duration::from_millis(20));
                }
            }
            continue;
        }
        let body = seal::body(&plain)?;
        let t = body["t"].as_str().unwrap_or_default().to_string();
        lock(sh).received.push(body.clone());
        match t.as_str() {
            "ping" => match &mut held {
                Some(n) => *n += 1,
                None if o.pong => send_on(&wire, r#"{"t":"pong"}"#),
                None => {}
            },
            "bye" => return Ok(()),
            "cfg" => {
                let mut g = lock(sh);
                g.wanted = body["skin"].as_str().unwrap_or_default().to_string();
                g.wear();
            }
            "file" => {
                let n = body["n"].clone();
                match refusal(&body, file.is_some(), o, &lock(sh)) {
                    Some(why) => send_on(
                        &wire,
                        &json!({"t": "file-ok", "n": n, "ok": false, "why": why}).to_string(),
                    ),
                    None => {
                        file = Some((body, Vec::new()));
                        if !o.hold {
                            send_on(&wire, &json!({"t": "file-go", "n": n}).to_string());
                        }
                    }
                }
            }
            "file-end" => {
                let Some((offer, got)) = file.take() else {
                    return Err(End::Kind);
                };
                let why = store(&offer, got, o, &mut lock(sh));
                let ok = json!({"t": "file-ok", "n": offer["n"], "ok": why.is_empty(), "why": why});
                send_on(&wire, &ok.to_string());
                let stat = lock(sh).stat(o);
                send_on(&wire, &stat);
            }
            "rm" => {
                if let Some(n) = held.take() {
                    let before = lock(sh).stat(o);
                    send_on(&wire, &before);
                    for _ in 0..n {
                        send_on(&wire, r#"{"t":"pong"}"#);
                    }
                }
                let stat = {
                    let mut g = lock(sh);
                    let id = pack_of(&body["name"]);
                    if id != g.wears
                        && let Some(at) = g.packs.iter().position(|(i, _, _)| *i == id)
                    {
                        let (_, _, size) = g.packs.remove(at);
                        g.free += size;
                    }
                    g.stat(o)
                };
                send_on(&wire, &stat);
            }
            _ => {}
        }
    }
}

/// The id in a pack's file name, `skins/<id>.cqs`; "" for any other.
fn pack_of(name: &Value) -> String {
    let id = name
        .as_str()
        .and_then(|n| n.strip_prefix("skins/")?.strip_suffix(".cqs"));
    id.filter(|id| super::config::valid_skin(id))
        .unwrap_or_default()
        .to_string()
}

/// Why a `file` is not taken.
fn refusal(offer: &Value, open: bool, o: &FakeOpts, g: &Shared) -> Option<&'static str> {
    let hex = offer["sha256"].as_str().is_some_and(|h| {
        h.len() == 64 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    });
    let size = offer["size"].as_u64().unwrap_or(0);
    if o.refuse.is_some() {
        o.refuse
    } else if open {
        Some("busy")
    } else if offer["name"] != FIRMWARE && pack_of(&offer["name"]).is_empty() {
        Some("name")
    } else if !offer["n"].is_u64() || size == 0 || !hex {
        Some("size")
    } else if size + 64 * 1024 > g.free {
        Some("room")
    } else {
        None
    }
}

/// A whole file checked and kept; the `why` it was not, else "".
fn store(offer: &Value, got: Vec<u8>, o: &FakeOpts, g: &mut Shared) -> &'static str {
    if got.len() as u64 != offer["size"].as_u64().unwrap_or(0) {
        return "size";
    }
    if o.spoil || offer["sha256"] != chatq_core::fsx::sha256_hex(&got) {
        return "hash";
    }
    if offer["name"] == FIRMWARE {
        if !o.back {
            g.fw = offer["fw"].as_str().map(str::to_string);
            g.ui = offer["ui"].as_str().map(str::to_string);
        }
        g.stored.push((FIRMWARE.into(), got));
        return "";
    }
    let m = got.get(8..12).and_then(|b| b.try_into().ok());
    let manifest = m
        .map(|b| u32::from_le_bytes(b) as usize)
        .and_then(|m| got.get(16..16 + m))
        .and_then(|j| serde_json::from_slice::<Value>(j).ok());
    let Some(src) = manifest.and_then(|j| j["src"].as_str().map(str::to_string)) else {
        return "image";
    };
    let id = pack_of(&offer["name"]);
    let size = got.len() as u64;
    if let Some(at) = g.packs.iter().position(|(i, _, _)| *i == id) {
        g.free += g.packs.remove(at).2;
    }
    g.free -= size.min(g.free);
    g.packs.push((id.clone(), src, size));
    g.stored.push((id, got));
    g.wear();
    ""
}

/// A skin of 6x4 frames in the data folder, that loads and converts: idle two
/// frames, ready one.
pub fn small_skin(data: &Path, id: &str) {
    let dir = data.join("skins").join(id);
    std::fs::create_dir_all(dir.join("moods")).expect("the skin's folder");
    let manifest = json!({
        "format": 1, "id": id, "name": "Small", "voice": "S",
        "mascot": {"w": 6, "h": 4, "scale": 1},
        "moods": ["idle", "ready"],
    });
    std::fs::write(dir.join("skin.json"), manifest.to_string()).expect("skin.json");
    for (mood, frames) in [("idle", 2u32), ("ready", 1)] {
        let meta = json!({"frames": frames, "fps": 2, "w": 6, "h": 4, "cols": frames});
        std::fs::write(dir.join(format!("moods/{mood}.json")), meta.to_string()).expect("meta");
        let mut png = Vec::new();
        let mut enc = png::Encoder::new(&mut png, 6 * frames, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("a PNG head")
            .write_image_data(&[200, 0, 0, 255].repeat((24 * frames) as usize))
            .expect("its pixels");
        std::fs::write(dir.join(format!("moods/{mood}.png")), png).expect("the sheet");
    }
}

// ---- the cable side

/// What the board's user does with a `pair` or a `wifi` whose code is right.
#[derive(Clone, Copy)]
pub enum Verdict {
    Accept,
    Decline,
    /// `refused` with this `why`, whatever was sent
    Refuse(&'static str),
    Silent,
    /// only a `paired` for an id that was never sent
    StaleOnly,
    /// the port goes away
    Unplug,
}

#[derive(Clone, Copy)]
pub struct Board {
    /// the code on its screen, when one is live
    pub code: Option<&'static str>,
    pub proto: i64,
    pub paired: bool,
    /// answers nothing, as a port whose device is not ours would
    pub mute: bool,
    pub verdict: Verdict,
}

impl Board {
    pub fn new(code: &'static str) -> Board {
        Board {
            code: Some(code),
            proto: 1,
            paired: false,
            mute: false,
            verdict: Verdict::Accept,
        }
    }
}

/// The ports of a PC with these boards plugged in.
#[derive(Default)]
pub struct FakeCable {
    boards: Vec<(String, Board)>,
    /// ports another program holds
    held: Vec<String>,
    /// every line sent down any of them
    said: Arc<Mutex<Vec<String>>>,
}

impl FakeCable {
    pub fn one(board: Board) -> FakeCable {
        let mut c = FakeCable::default();
        c.add("COM7", board);
        c
    }

    pub fn add(&mut self, port: &str, board: Board) {
        self.boards.push((port.to_string(), board));
    }

    pub fn hold(&mut self, port: &str) {
        self.held.push(port.to_string());
    }

    pub fn said(&self) -> Vec<String> {
        self.said.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Ports for FakeCable {
    fn list(&self) -> Vec<String> {
        self.boards
            .iter()
            .map(|(p, _)| p.clone())
            .chain(self.held.iter().cloned())
            .collect()
    }

    fn open(&self, name: &str) -> io::Result<Box<dyn Line>> {
        let Some((_, board)) = self.boards.iter().find(|(p, _)| p == name) else {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        };
        Ok(Box::new(Plug {
            board: *board,
            said: self.said.clone(),
            out: b"ESP-ROM:esp32s3-20210327\r\n".to_vec(),
            gone: false,
        }))
    }
}

struct Plug {
    board: Board,
    said: Arc<Mutex<Vec<String>>>,
    /// what it has yet to say
    out: Vec<u8>,
    gone: bool,
}

impl Plug {
    fn say(&mut self, body: Value) {
        let text = format!("I (812) boot: ok\r\nCQ1 {body}\r\n");
        self.out.extend_from_slice(text.as_bytes());
    }

    fn hear(&mut self, ask: &Value) {
        let b = self.board;
        if b.mute {
            return;
        }
        if ask["t"] == "hello" {
            let mut hello =
                json!({"t": "hello", "fw": "0.1.0", "proto": b.proto, "paired": b.paired});
            if let Some(code) = b.code {
                let salt = seal::nonce();
                let mut both = salt.to_vec();
                both.extend_from_slice(code.as_bytes());
                let hex = chatq_core::fsx::sha256_hex(&both);
                let check: Vec<u8> = (0..32)
                    .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex"))
                    .collect();
                hello["salt"] = json!(b64url_encode(&salt));
                hello["check"] = json!(b64url_encode(&check));
            }
            return self.say(hello);
        }
        let refused = |why: &str| json!({"t": "refused", "why": why});
        match b.code {
            None => return self.say(refused("no-code")),
            Some(code) if ask["code"] != code => return self.say(refused("code")),
            Some(_) => {}
        }
        let paired = |id: &Value| json!({"t": "paired", "id": id, "name": "chatq-fake0"});
        match b.verdict {
            Verdict::Accept if ask["t"] == "wifi" => self.say(json!({"t": "wifi-ok"})),
            Verdict::Accept => {
                self.say(paired(&json!("zzzzzzzzzz")));
                self.say(paired(&ask["id"]));
            }
            Verdict::Decline => self.say(json!({"t": "declined"})),
            Verdict::Refuse(why) => self.say(refused(why)),
            Verdict::Silent => {}
            Verdict::StaleOnly => self.say(paired(&json!("zzzzzzzzzz"))),
            Verdict::Unplug => self.gone = true,
        }
    }
}

impl io::Read for Plug {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.gone {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        }
        let n = self.out.len().min(into.len());
        into[..n].copy_from_slice(&self.out[..n]);
        self.out.drain(..n);
        Ok(n)
    }
}

impl io::Write for Plug {
    /// The cable sends a whole line in one write.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let line = String::from_utf8_lossy(bytes).trim_end().to_string();
        let ask = line
            .strip_prefix("CQ1 ")
            .and_then(|j| serde_json::from_str::<Value>(j).ok());
        self.said
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(line);
        if let Some(ask) = ask {
            self.hear(&ask);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
