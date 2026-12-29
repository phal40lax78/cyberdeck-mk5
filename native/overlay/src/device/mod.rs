// The desk device on the PC (docs/desk-device-spec.md): the ops
// `--device-op <data>` that pair it over the cable, and the link, the process
// `--device <data>` that holds one sealed session with the device, reading
// the host's data/overlay.json and appending to data/overlay-cmd. Only the
// host starts it (collect's host::device), its stdin a pipe the host holds;
// closing the pipe stops it. The bin has no lib, so every part is a unit test
// inside it, and the L checks run the link in-process (and once as a child
// process) against a fake device on loopback.
//
//   frame    the link frame (spec 6.2): the limits on its length field, the
//            stall rule, the kinds, and the Reader that takes a frame in
//   seal     the handshake's bodies, the keys derived from L and the nonces,
//            and the sealed frames (spec 6.3), held to
//            native/vectors/device-link.json
//   snap     overlay.json to the device's `snap` (spec 8.1), and the reading
//            side that says when one is due: native/vectors/device-snapshot.json
//   act      the device's `act` to a line of overlay-cmd (spec 8.4), from
//            what the last `snap` offered: native/vectors/device-acts.json
//   card     one chat's card while the device has it open (spec 6.4)
//   cards    the permission and question cards (spec 8.3) and the device's
//            `ans` to one, written as an answer file (8.5):
//            native/vectors/device-cards.json and device-ans.json
//   talk     the lines and the question menu (spec 9.5, 9.6):
//            native/vectors/device-talk.json
//   demo     Demo mode's scene, from the overlay to the link (spec 9.7)
//   ev       what happened to a chat, for the device's banners (spec 6.4)
//   addr     the address rules, the other address, the test address, the
//            lookups, the pace
//   config   the `device` block of config.json (never `answerKey`)
//   state    data/device.json
//   tcp      the dial and the PC's half of the handshake
//   relay    the link through another computer's SSH
//   ble      the Bluetooth carrier: the device heard and connected to (none
//            on a Mac, mac/ble.rs)
//   btaddr   a Bluetooth address as text
//   packets  a frame as Bluetooth packets: native/vectors/device-ble.json
//   conn     one connection, over either carrier
//   session  one proven session: what is sent and when, what is done with
//            what comes
//   link     the outer loop: find, prove, hold, find again
//   ops      `--device-op`: status, probe, pair, wifi, set, forget, sync,
//            update (spec 5.4)
//   usb      the cable: the devices' serial ports and the `CQ1 ` lines
//   pack     a skin pack turned into the device's `.cqs` (spec 9.1 to 9.3),
//            its container held to native/vectors/device-pack.json
//   transfer a pack or a firmware on its way to the device in a session: a
//            pack converted on a worker, room made, offered and sent (spec
//            6.4, 9.4)
//   update   the firmware this version ships (spec 10.6)
//   req      data/device-req, what an op asks of the running link
//   fake     the device's side, for the tests (test-only)
//   ltests   the L checks and the process test (test-only)
//   testkit  what the tests share (test-only)

pub mod act;
pub mod addr;
// Deferred: DEFERRED.md "The Slint overlay on a Mac"
#[cfg_attr(not(windows), path = "../mac/ble.rs")]
pub mod ble;
pub mod btaddr;
pub mod card;
pub mod cards;
pub mod config;
pub mod conn;
pub mod demo;
pub mod ev;
#[cfg(test)]
pub mod fake;
pub mod frame;
pub mod link;
#[cfg(test)]
mod ltests;
pub mod ops;
pub mod pack;
pub mod packets;
pub mod relay;
pub mod req;
pub mod seal;
pub mod session;
pub mod snap;
pub mod state;
pub mod talk;
pub mod tcp;
#[cfg(test)]
pub mod testkit;
pub mod transfer;
pub mod update;
pub mod usb;

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use chatq_core::time::Flavour;
use chatq_overlay_collect::paths::OverlayPaths;

/// What `--device` (or `--device-op`) is asked to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Argv {
    /// not this flag: the other modes' business
    Not,
    /// the flag and anything but one data folder after it
    Bad,
    Data(String),
}

/// Exactly `--device <data>`, the data folder not empty.
pub fn args(argv: impl Iterator<Item = String>) -> Argv {
    flag_and_data("--device", argv)
}

/// Exactly `--device-op <data>`, the same way.
pub fn op_args(argv: impl Iterator<Item = String>) -> Argv {
    flag_and_data("--device-op", argv)
}

fn flag_and_data(flag: &str, mut argv: impl Iterator<Item = String>) -> Argv {
    if argv.next().as_deref() != Some(flag) {
        return Argv::Not;
    }
    match (argv.next(), argv.next()) {
        (Some(data), None) if !data.is_empty() => Argv::Data(data),
        _ => Argv::Bad,
    }
}

/// The link's stop: the host closing its stdin, or a test.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn fire(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn fired(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// How long after a stop the link is given to end by itself: more than the
/// session's `bye` (1 s), less than the host's 5 s wait.
const STOP_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// The process: the exit code. 0 when the host closes stdin or when there is
/// nothing to do (the device is off, or no key opens); 1 for a failure before
/// the loop (no log, the lock held, a test address that is not loopback). The
/// supervisor in the host starts it again after any exit, after its own wait,
/// so a 1 here (another link still holds the lock for a moment) heals itself.
pub fn main(data: String) -> i32 {
    let paths = OverlayPaths::from_data(&data);
    // the data folder is the host's; made here only so a test's is
    let _ = std::fs::create_dir_all(paths.data());
    if let Err(e) = crate::selflog::begin(paths.device_log(), "--device") {
        // no console to say it on: the exit code is all there is
        eprintln!("device: no log: {e}");
        return 1;
    }
    let lock = match chatq_core::fsx::try_lock(&paths.device_lock()) {
        Ok(l) => l,
        Err(e) => {
            crate::selflog::line(&format!(
                "device: another link holds the lock ({e}) - exiting"
            ));
            return 1;
        }
    };
    let fl = Flavour::Desktop;
    let cfg = config::read(&paths, fl);
    if !cfg.runs() {
        // off, or no key that opens, or no valid id: nothing to link, and the
        // state file says so. 0, as the host started this on a config that
        // has since changed.
        crate::selflog::line("device: off, or no key that opens - nothing to do");
        off(&paths, fl);
        drop(lock);
        return 0;
    }
    let test_addr = match addr::test_addr(std::env::var("CHATQ_DEVICE_ADDR").ok()) {
        Ok(a) => a,
        Err(e) => {
            crate::selflog::line(&format!("device: {e}"));
            return 1;
        }
    };
    let stop = Stop::default();
    // The host's pipe: any return from this read, EOF or an error, stops the
    // link. A run with no pipe ends at once, so a test holds one.
    let stdin_stop = stop.clone();
    std::thread::spawn(move || {
        let mut one = [0u8; 1];
        let _ = std::io::stdin().read(&mut one);
        stdin_stop.fire();
    });
    let opts = link::Opts {
        paths: paths.clone(),
        cfg,
        test_addr,
        ssh: test_addr.is_none().then(relay::real),
        timing: link::Timing::REAL,
        host: link::host_name(),
        fl,
        firmware: update::folder(),
        open: crate::open_native::start,
    };
    // The link runs on a thread, and this one watches for the stop. A stop
    // that lands in a name lookup, a dial or a handshake can take up to
    // resolve + connect + deadline (10 s; 15 s with the forwarded_deadline of a
    // handshake through another computer, 10 s with the ssh_deadline of one
    // through its SSH), past the 5 s the host waits
    // (STOP_WAIT) before it kills this process; it would then die with
    // device.json saying `searching` or `up` and a dead pid. So after
    // STOP_GRACE the `off` is written from here and the process ends, the
    // stuck thread with it.
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let worker_stop = stop.clone();
    let worker_paths = paths.clone();
    let worker = std::thread::spawn(move || {
        let mut last = link::run(opts, &worker_stop);
        // the session's `bye` went (or was given its second): say `off`
        last.set(state::LinkState::Off, "", chrono::Utc::now());
        last.write_now(&worker_paths.device_json());
        let _ = done_tx.send(());
    });
    let mut stopped_at = None;
    // anything but a timeout is the worker done, or dead: either way it is over
    while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
        done_rx.recv_timeout(std::time::Duration::from_millis(100))
    {
        if stop.fired() {
            let since = *stopped_at.get_or_insert_with(std::time::Instant::now);
            if since.elapsed() >= STOP_GRACE {
                crate::selflog::line("device: the link was slow to stop - off written here");
                off(&paths, fl);
                drop(lock);
                return 0;
            }
        }
    }
    let _ = worker.join();
    crate::selflog::line("device: stopped");
    drop(lock);
    0
}

/// device.json as `off`, keeping the address and the Bluetooth address the
/// last run wrote (they are the next start's first dial).
fn off(paths: &OverlayPaths, fl: Flavour) {
    let (ip, bt) = state::State::read_back(&paths.device_json(), fl);
    let mut st = state::State::new(ip, bt, "wifi");
    st.set(state::LinkState::Off, "", chrono::Utc::now());
    st.write_now(&paths.device_json());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Argv {
        args(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn the_argv_is_device_and_one_data_folder() {
        assert_eq!(a(&["--device", "d"]), Argv::Data("d".into()));
        assert_eq!(a(&["--device"]), Argv::Bad);
        assert_eq!(a(&["--device", "d", "x"]), Argv::Bad);
        assert_eq!(a(&["--device", ""]), Argv::Bad);
        assert_eq!(a(&["--host", "d"]), Argv::Not);
        assert_eq!(a(&[]), Argv::Not);
        assert_eq!(a(&["d", "--device"]), Argv::Not);
    }

    #[test]
    fn the_ops_have_their_own_flag() {
        let op = |v: &[&str]| op_args(v.iter().map(|s| s.to_string()));
        assert_eq!(op(&["--device-op", "d"]), Argv::Data("d".into()));
        assert_eq!(op(&["--device-op"]), Argv::Bad);
        assert_eq!(op(&["--device-op", "d", "x"]), Argv::Bad);
        assert_eq!(op(&["--device", "d"]), Argv::Not);
        assert_eq!(a(&["--device-op", "d"]), Argv::Not);
    }

    #[test]
    fn a_stop_is_seen_by_every_copy() {
        let s = Stop::default();
        let t = s.clone();
        assert!(!t.fired());
        s.fire();
        assert!(t.fired());
    }
}
