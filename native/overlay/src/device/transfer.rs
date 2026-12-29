// A skin pack or a firmware on its way to the device (docs/desk-device-spec.md
// 6.4, 9.4, 10.6), one at a time in a session and dropped with it. A pack:
//
//   a worker thread reads the skin, and where the device needs it takes the
//   copy in data/device-pack or converts it anew
//   `rm` of other packs until there is room, one at a time: a `ping` goes
//   after each, and its `pong` says the last `stat` answers that `rm`
//   `file`, `file-go`, the kind 2 frames, `file-end`, `file-ok`
//
// Nothing here blocks: the session's loop calls [Transfer::step] each wake, and
// at most BURST frames go in one. A pack goes by itself after a `stat` or on a
// new skin to wear, once an hour at most; a `sync` request forces it.
//
// A forward between the two (another PC's Tailscale, an ssh channel) takes in
// megabytes at once and hands them on at the device's pace, so a write that
// goes through says nothing of the device. A `ping` goes after every STRETCH
// of the file, and no more than AHEAD of them are left unanswered: the
// `pong`s keep coming, and the silence rule holds as on any other day.
//
// A firmware goes only on an `update` request, with no `rm` before it: its
// `file-go` comes once Install has been tapped on the device.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use chatq_core::fsx::sha256_hex;
use serde_json::{Value, json};

use super::frame::{BODY_FILE_MAX, End};
use super::link::Ctx;
use super::session::{Wire, time_body};
use super::update::Ui;
use super::{pack, req, snap, update};

/// Kind 2 frames in a row before the loop looks at anything else.
const BURST: usize = 8;
/// Bytes of a file between two `ping`s. Small enough that the slowest device
/// link answers well within the 15 s of silence.
const STRETCH: usize = 64 * 1024;
/// Those `ping`s on their way before the sending waits for a `pong`.
const AHEAD: usize = 2;
/// `file-go`, `file-ok` and the `pong` after an `rm` are waited for this long.
const WAIT: Duration = Duration::from_secs(90);
const HOUR: Duration = Duration::from_secs(3600);
/// Left free on the device beside a pack.
const SPARE: i64 = 64 * 1024;
/// The file system of the 16 MB layout (spec 10.5): a device with no more free
/// than that takes packs to 3 MB.
const SMALL_FS: i64 = 0x7E_0000;
const SMALL_MAX: usize = 3 * 1024 * 1024;

const NO_ROOM: &str = "No room on the device for this skin.";
const NO_ANSWER: &str = "The device did not answer.";
/// after an update, or for one it has had
pub(super) const RUNS: &str = "The device runs it.";
/// Megabytes over Bluetooth would hold everything else up for minutes.
const WIFI_ONLY: &str = "The device is on Bluetooth now. This goes over WiFi only.";

/// What the worker hands back: the pack or the firmware to send.
struct Ready {
    src: String,
    sha256: String,
    bytes: Vec<u8>,
}

/// None: there is nothing to send. Err: the `src` as far as it is known, and
/// why the skin cannot be sent.
type Built = Result<Option<Ready>, (String, String)>;

enum Step {
    Build(Receiver<Built>),
    /// an `rm` sent and a `ping` behind it, the number of that `ping`: the
    /// device takes them in order, so its `stat` is in before the `pong`
    Room(u64),
    /// `file` sent
    Offered,
    Sending,
    /// `file-end` sent
    Ended,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Skin,
    Firmware,
}

impl Kind {
    /// device.json's `work.what`
    fn what(self) -> &'static str {
        match self {
            Kind::Skin => "sync",
            Kind::Firmware => "update",
        }
    }
}

struct Job {
    step: Step,
    kind: Kind,
    /// the pack, or the firmware's version
    id: String,
    /// which firmware
    ui: Ui,
    /// the request that asked, removed when the job is over
    request: Option<PathBuf>,
    src: String,
    sha256: String,
    bytes: Vec<u8>,
    /// bytes sent
    at: usize,
    /// the `ping`s sent between them and not answered yet, by their numbers
    marks: VecDeque<u64>,
    /// the `n` of its `file`
    n: u64,
    since: Instant,
    /// ids an `rm` went out for, so none is asked twice
    removed: Vec<String>,
}

#[derive(Default)]
pub struct Transfer {
    job: Option<Job>,
    /// a `stat` came: until then the device's packs and room are not known
    up: bool,
    /// a look at the skin to wear is due
    due: bool,
    n: u64,
}

impl Transfer {
    /// The next frames of a file are due now: with too much of it on its way
    /// the `pong` that lets it go on is what the loop waits for.
    pub fn sending(&self) -> bool {
        matches!(&self.job, Some(j) if matches!(j.step, Step::Sending) && j.marks.len() < AHEAD)
    }

    /// The skin to wear changed.
    pub fn changed(&mut self) {
        self.due = true;
    }

    /// A `stat` came, and `ctx.state` holds it.
    pub(super) fn stat(&mut self, ctx: &mut Ctx) {
        // the first of a session: a device that has restarted since an update
        // says here whether it runs it
        if !self.up {
            ctx.installed();
        }
        self.up = true;
        self.due = true;
        ctx.note_shown();
    }

    /// A `pong` came: the one behind an `rm` goes on with the room, one from
    /// between a file's frames lets more of them go.
    pub(super) fn pong(&mut self, wire: &mut Wire, ctx: &mut Ctx) -> Result<(), End> {
        if let Some(job) = &mut self.job {
            while job.marks.front().is_some_and(|n| *n <= wire.pongs()) {
                job.marks.pop_front();
            }
        }
        if matches!(&self.job, Some(j) if matches!(j.step, Step::Room(n) if wire.pongs() >= n)) {
            self.room(wire, ctx)?;
        }
        Ok(())
    }

    /// A `sync` request: taken once no other pack is on its way.
    pub fn sync(&mut self, r: &req::Request, ctx: &mut Ctx) {
        if self.up && self.job.is_none() {
            let id = match req::id(r) {
                id if id.is_empty() => ctx.skin.clone(),
                id => id,
            };
            if ctx.on_ble {
                return wifi_only(ctx, r, Kind::Skin, &id);
            }
            self.start(ctx, id, Some(r.path.clone()));
        }
    }

    fn start(&mut self, ctx: &mut Ctx, id: String, request: Option<PathBuf>) {
        // the `src`s nothing is to be done for: what the device has, and what
        // went to it within the hour. A `sync` has none.
        let mut have = Vec::new();
        if request.is_none() {
            let packs = ctx.state.info().packs.iter();
            have.extend(packs.filter(|(i, _)| *i == id).map(|(_, s)| s.clone()));
            let sent = ctx.sent.iter();
            have.extend(
                sent.filter(|((i, _), at)| *i == id && at.elapsed() < HOUR)
                    .map(|((_, s), _)| s.clone()),
            );
        } else {
            ctx.state.work("sync", &id, "");
        }
        let (data, dir) = (ctx.opts.paths.data(), ctx.opts.paths.device_pack());
        let of = id.clone();
        self.build(Kind::Skin, id, request, move || {
            prepare(&data, &dir, &of, &have)
        });
    }

    /// An `update` request: taken once nothing else is on its way.
    pub fn update(&mut self, r: &req::Request, ctx: &mut Ctx) {
        if !self.up || self.job.is_some() {
            return;
        }
        let (dir, ui) = (ctx.opts.firmware.clone(), req::ui(r));
        let fw = update::shipped(&dir, ui).unwrap_or_default();
        if ctx.on_ble {
            return wifi_only(ctx, r, Kind::Firmware, &fw);
        }
        ctx.state.work("update", &fw, "");
        self.build(Kind::Firmware, fw, Some(r.path.clone()), move || {
            let image = update::load(&dir, ui).map_err(|e| (String::new(), e))?;
            Ok(Some(Ready {
                src: image.fw,
                sha256: image.sha256,
                bytes: image.bytes,
            }))
        });
        if let Some(job) = &mut self.job {
            job.ui = ui;
        }
    }

    /// The job begun, `work` its worker's.
    fn build(
        &mut self,
        kind: Kind,
        id: String,
        request: Option<PathBuf>,
        work: impl FnOnce() -> Built + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        self.job = Some(Job {
            step: Step::Build(rx),
            kind,
            id,
            ui: Ui::default(),
            request,
            src: String::new(),
            sha256: String::new(),
            bytes: Vec::new(),
            at: 0,
            marks: VecDeque::new(),
            n: 0,
            since: Instant::now(),
            removed: Vec::new(),
        });
    }

    /// Room made for the pack, one `rm` at a time, then the offer.
    fn room(&mut self, wire: &mut Wire, ctx: &mut Ctx) -> Result<(), End> {
        let Some(mut job) = self.job.take() else {
            return Ok(());
        };
        let free = ctx.state.info().free;
        let size = job.bytes.len();
        job.since = Instant::now();
        if free <= SMALL_FS && size > SMALL_MAX {
            let mb = size as f64 / (1024.0 * 1024.0);
            let say = format!("The device pack is {mb:.1} MB, over this device's limit of 3 MB.");
            over(ctx, job, &say);
            return Ok(());
        }
        if free >= size as i64 + SPARE {
            ctx.state.work("sync", &job.id, "");
            ctx.state.progress(0, size);
            let name = format!("skins/{}.cqs", job.id);
            return self.offer(job, json!({ "name": name }), wire);
        }
        // `stat.packs` lists the pack stored longest ago first
        let oldest = ctx.state.info().packs.iter().map(|(id, _)| id).find(|id| {
            **id != job.id && **id != ctx.skin && **id != ctx.shown && !job.removed.contains(id)
        });
        let Some(old) = oldest.cloned() else {
            over(ctx, job, NO_ROOM);
            return Ok(());
        };
        crate::selflog::line(&format!("device: skin {old} removed to make room"));
        wire.send(&json!({"t": "rm", "name": format!("skins/{old}.cqs")}).to_string())?;
        job.removed.push(old);
        job.step = Step::Room(wire.ping()?);
        self.job = Some(job);
        Ok(())
    }

    /// `file`, with what `body` has of its own.
    fn offer(&mut self, mut job: Job, mut body: Value, wire: &mut Wire) -> Result<(), End> {
        self.n += 1;
        job.n = self.n;
        job.step = Step::Offered;
        job.since = Instant::now();
        body["t"] = json!("file");
        body["n"] = json!(job.n);
        body["size"] = json!(job.bytes.len());
        body["sha256"] = json!(job.sha256);
        self.job = Some(job);
        wire.send(&body.to_string())
    }

    /// The firmware read: offered, unless the device runs it already (a session
    /// that ended before the `file-ok` leaves the request behind).
    fn firmware(&mut self, wire: &mut Wire, ctx: &mut Ctx) -> Result<(), End> {
        let Some(mut job) = self.job.take() else {
            return Ok(());
        };
        job.id.clone_from(&job.src);
        let info = ctx.state.info();
        if info.fw == job.id && info.ui.unwrap_or_default() == job.ui {
            over(ctx, job, RUNS);
            return Ok(());
        }
        let body = json!({"name": "firmware", "fw": job.id, "ui": job.ui.word()});
        self.offer(job, body, wire)
    }

    /// The device takes the file.
    pub fn go(&mut self, body: &Value) {
        if let Some(job) = &mut self.job
            && matches!(job.step, Step::Offered)
            && body["n"].as_u64() == Some(job.n)
        {
            job.step = Step::Sending;
        }
    }

    /// The device's end of a transfer: refused, failed or stored.
    pub(super) fn file_ok(
        &mut self,
        body: &Value,
        wire: &mut Wire,
        ctx: &mut Ctx,
    ) -> Result<(), End> {
        let ok = body["ok"] == true;
        let ours = self.job.as_ref().is_some_and(|j| {
            body["n"].as_u64() == Some(j.n)
                && match j.step {
                    Step::Offered | Step::Sending => !ok,
                    Step::Ended => true,
                    _ => false,
                }
        });
        if !ours {
            return Ok(());
        }
        let Some(job) = self.job.take() else {
            return Ok(());
        };
        let went = !matches!(job.step, Step::Offered);
        let why = body["why"].as_str().unwrap_or_default();
        let say = match (job.kind, ok) {
            (Kind::Skin, true) => "Sent.".to_string(),
            (Kind::Skin, false) => refusal(why),
            (Kind::Firmware, true) => {
                ctx.installed = Some((job.id.clone(), job.ui));
                over(ctx, job, "Installed. The device restarts.");
                return Ok(());
            }
            (Kind::Firmware, false) => not_installed(why),
        };
        over(ctx, job, &say);
        if went {
            wire.send(&time_body())?;
        }
        if ok {
            wire.send(&ctx.cfg_body())?;
        }
        Ok(())
    }

    /// What is due on a wake.
    pub(super) fn step(&mut self, wire: &mut Wire, ctx: &mut Ctx) -> Result<(), End> {
        if !self.up {
            return Ok(());
        }
        if self.due && self.job.is_none() && !ctx.on_ble {
            self.due = false;
            let id = ctx.skin.clone();
            self.start(ctx, id, None);
        }
        let Some(job) = &mut self.job else {
            return Ok(());
        };
        match &job.step {
            Step::Build(rx) => match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(None)) => self.job = None,
                Ok(Ok(Some(ready))) => {
                    if job.kind == Kind::Firmware {
                        (job.src, job.sha256, job.bytes) = (ready.src, ready.sha256, ready.bytes);
                        return self.firmware(wire, ctx);
                    }
                    // not the pack the device has: its words may be new too
                    if job.id == ctx.skin {
                        ctx.lines.reload();
                    }
                    (job.src, job.sha256, job.bytes) = (ready.src, ready.sha256, ready.bytes);
                    return self.room(wire, ctx);
                }
                Ok(Err((src, say))) => {
                    job.src = src;
                    if let Some(job) = self.job.take() {
                        over(ctx, job, &say);
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    if let Some(job) = self.job.take() {
                        let say = match job.kind {
                            Kind::Skin => "The skin could not be converted.",
                            Kind::Firmware => "The firmware could not be read.",
                        };
                        over(ctx, job, say);
                    }
                }
            },
            Step::Sending if job.marks.len() >= AHEAD => {}
            Step::Sending => {
                let before = job.at / STRETCH;
                for chunk in job.bytes[job.at..].chunks(BODY_FILE_MAX).take(BURST) {
                    wire.send_file(chunk)?;
                    job.at += chunk.len();
                }
                ctx.state.progress(job.at, job.bytes.len());
                if job.at / STRETCH > before {
                    job.marks.push_back(wire.ping()?);
                }
                if job.at == job.bytes.len() {
                    wire.send(&json!({"t": "file-end", "n": job.n}).to_string())?;
                    job.step = Step::Ended;
                    job.since = Instant::now();
                }
            }
            Step::Room(_) | Step::Offered | Step::Ended => {
                if job.since.elapsed() > WAIT
                    && let Some(job) = self.job.take()
                {
                    over(ctx, job, NO_ANSWER);
                }
            }
        }
        Ok(())
    }
}

/// A request that Bluetooth does not carry, answered.
fn wifi_only(ctx: &mut Ctx, r: &req::Request, kind: Kind, id: &str) {
    ctx.state.work(kind.what(), id, WIFI_ONLY);
    ctx.state.write_now(&ctx.opts.paths.device_json());
    req::done(&r.path);
}

/// The job is over, `say` what came of it: a pack is left alone for an hour,
/// device.json says it, and the request goes.
fn over(ctx: &mut Ctx, job: Job, say: &str) {
    let thing = match job.kind {
        Kind::Skin => "skin",
        Kind::Firmware => "firmware",
    };
    crate::selflog::line(&format!("device: {thing} {}: {say}", job.id));
    ctx.state.work(job.kind.what(), &job.id, say);
    ctx.state.progress(job.at, job.bytes.len());
    if job.kind == Kind::Skin {
        ctx.sent.insert((job.id, job.src), Instant::now());
    }
    if let Some(request) = job.request {
        ctx.state.write_now(&ctx.opts.paths.device_json());
        req::done(&request);
    }
}

/// The same for a firmware.
fn not_installed(why: &str) -> String {
    match why {
        "declined" => "Not installed: Not now was tapped on the device.".into(),
        "timeout" => "Not installed: nobody tapped Install within 60 seconds.".into(),
        "busy" => "The device is busy. Try again in a minute.".into(),
        "room" => "The device could not store the firmware.".into(),
        "size" | "hash" => "The firmware did not arrive whole.".into(),
        "old" => "The device has run a newer firmware and does not go back.".into(),
        "image" => "The device did not take the firmware: it is not one for it.".into(),
        // a firmware from before updates over WiFi knows only skins
        "name" => "This once, update the device over USB: its firmware is too old for WiFi.".into(),
        other => format!(
            "The device refused the firmware ({}).",
            snap::cut(other, 16)
        ),
    }
}

/// The words for a pack's `file-ok` that is not ok.
fn refusal(why: &str) -> String {
    match why {
        "room" => NO_ROOM.into(),
        "busy" => "The device is busy. It takes 6 files an hour.".into(),
        "name" => "The device does not take this skin's name.".into(),
        "size" | "hash" => "The skin did not arrive whole.".into(),
        "image" => "The device could not read the skin.".into(),
        other => format!("The device refused the skin ({}).", snap::cut(other, 16)),
    }
}

/// The worker's work: the pack `id`, unless its `src` is one of `have`; the
/// copy in `dir` where that is still of this `src`, else converted and kept.
fn prepare(data: &Path, dir: &Path, id: &str, have: &[String]) -> Built {
    let src = pack::src_of(data, id).map_err(|e| (String::new(), e))?;
    if have.contains(&src) {
        return Ok(None);
    }
    let path = dir.join(format!("{id}.cqs"));
    let kept = std::fs::read(&path)
        .ok()
        .filter(|b| kept_src(b).as_ref() == Some(&src));
    let (src, bytes) = match kept {
        Some(bytes) => (src, bytes),
        None => {
            let p = pack::build(data, id).map_err(|e| (src, e))?;
            if let Err(e) = keep(&path, &p.bytes) {
                crate::selflog::line(&format!("device: {id}.cqs not kept: {e}"));
            }
            (p.src, p.bytes)
        }
    };
    Ok(Some(Ready {
        src,
        sha256: sha256_hex(&bytes),
        bytes,
    }))
}

/// The `src` of a kept `.cqs`, where its own hash holds.
fn kept_src(b: &[u8]) -> Option<String> {
    pack::manifest_of(b)?["src"].as_str().map(str::to_string)
}

fn keep(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
