// data/device.json, the link's state file (docs/desk-device-spec.md 5.6):
// swapped in whole, at most once a second, with an immediate `off` as the
// link exits. The window of M7 and the ops of M2 read it; nothing here is
// secret (an address, a firmware, a pack list).
//
// Every change marks the state dirty and `write_due` writes it once a second
// has passed since the last write, so a flip from `searching` to `up` lands
// within a second and a flapping link writes no more than once. `up` is set
// only after the first valid `stat`: until the device has said what it is, the
// link is not up.

use std::path::Path;
use std::time::{Duration, Instant};

use chatq_core::time::Flavour;
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};

use super::addr::kept_ip;
use super::frame::End;
use super::update::Ui;

const WRITE_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    Off,
    Searching,
    Up,
    Refused,
}

impl LinkState {
    pub fn word(self) -> &'static str {
        match self {
            LinkState::Off => "off",
            LinkState::Searching => "searching",
            LinkState::Up => "up",
            LinkState::Refused => "refused",
        }
    }
}

/// What the first sealed `stat` (and each after it) says of the device. The
/// PC keeps it only from there (spec 7.3), so it is empty until then.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub fw: String,
    /// which of the two firmwares; None where the device does not say (before
    /// 0.5.0)
    pub ui: Option<Ui>,
    pub proto: i64,
    pub free: i64,
    pub battery: Option<i64>,
    /// `(id, src)`: a pack's id and the first 16 hex of its hash
    pub packs: Vec<(String, String)>,
}

/// At most this many packs are kept from a `stat`.
const PACKS: usize = 16;

pub struct State {
    state: LinkState,
    why: String,
    since: Option<DateTime<Utc>>,
    ip: String,
    /// the computer the session goes through, empty for none
    via: String,
    /// the computers that did not bring the device in the last round, and why
    /// ([super::relay::Why::word])
    tried: Vec<(String, &'static str)>,
    bt: String,
    carrier: &'static str,
    rssi: Option<i64>,
    /// `(what, id, say)` of the last request taken or pack sent
    work: (String, String, String),
    /// its transfer's bytes, sent and in all
    bytes: (usize, usize),
    /// kept across sessions: what the device last said, until it says again
    info: DeviceInfo,
    dirty: bool,
    written: Option<Instant>,
}

impl State {
    /// `ip` and `bt` as [State::read_back] gave them.
    pub fn new(ip: String, bt: String, carrier: &'static str) -> State {
        State {
            state: LinkState::Off,
            why: String::new(),
            since: None,
            ip,
            via: String::new(),
            tried: Vec::new(),
            bt,
            carrier,
            rssi: None,
            work: Default::default(),
            bytes: (0, 0),
            info: DeviceInfo::default(),
            dirty: true,
            written: None,
        }
    }

    /// The `ip` and `bt` the last run wrote, read back at the start: the ip
    /// again through the address rule (a hand-edited file must not send the
    /// link anywhere the rule forbids), the bt as plain text.
    pub fn read_back(path: &Path, fl: Flavour) -> (String, String) {
        let file = chatq_core::fsx::read_json(path, fl);
        let link = file.as_ref().and_then(|f| f.get("link"));
        let text = |k: &str| link.and_then(|l| l.get(k)).and_then(Value::as_str);
        let ip = text("ip")
            .and_then(kept_ip)
            .map(|ip| ip.to_string())
            .unwrap_or_default();
        let bt = super::snap::cut(text("bt").unwrap_or_default(), 32);
        (ip, bt)
    }

    pub fn state(&self) -> LinkState {
        self.state
    }

    /// The address the last proven session reported, for the next dial.
    pub fn ip(&self) -> &str {
        &self.ip
    }

    /// The Bluetooth address of the last session proven over it.
    pub fn bt(&self) -> &str {
        &self.bt
    }

    pub fn set_bt(&mut self, bt: String) {
        self.dirty |= self.bt != bt;
        self.bt = bt;
    }

    pub fn info(&self) -> &DeviceInfo {
        &self.info
    }

    /// A new state or a new reason. `since` moves only when the state does.
    pub fn set(&mut self, st: LinkState, why: &str, now: DateTime<Utc>) {
        if st != self.state || self.since.is_none() {
            self.state = st;
            self.since = Some(now);
            self.dirty = true;
        }
        if self.why != why {
            self.why = why.to_string();
            self.dirty = true;
        }
    }

    /// What became of a request: the op that left it reads this.
    pub fn work(&mut self, what: &str, id: &str, say: &str) {
        self.work = (what.to_string(), id.to_string(), say.to_string());
        self.bytes = (0, 0);
        self.dirty = true;
    }

    /// How far the transfer of the work under way has got.
    pub fn progress(&mut self, sent: usize, total: usize) {
        self.dirty |= self.bytes != (sent, total);
        self.bytes = (sent, total);
    }

    pub fn set_carrier(&mut self, carrier: &'static str) {
        self.dirty |= self.carrier != carrier;
        self.carrier = carrier;
    }

    /// A session began: the computer it goes through, or empty. The ip its
    /// `stat` names is then the device's on the other network, and does not
    /// replace the one kept.
    pub fn set_via(&mut self, via: &str) {
        self.dirty |= self.via != via;
        self.via = via.to_string();
    }

    pub fn set_tried(&mut self, tried: Vec<(String, &'static str)>) {
        self.dirty |= self.tried != tried;
        self.tried = tried;
    }

    /// A `stat` from the device. `proto` must be the integer 1 and `fw` a text
    /// of 1 to 32 characters, else `Version` (the caller says `bye` and sets
    /// `refused`). An `ip` that fails the address rule is dropped and logged
    /// and the session goes on; packs that fail their rules are left out.
    pub fn stat(&mut self, stat: &Value) -> Result<(), End> {
        if stat.get("proto").and_then(Value::as_i64) != Some(1) {
            return Err(End::Version);
        }
        let fw = match stat.get("fw").and_then(Value::as_str) {
            Some(fw) if (1..=32).contains(&fw.chars().count()) => fw,
            _ => return Err(End::Version),
        };
        // "" while its WiFi is not joined: the last address stays
        if let Some(ip) = stat
            .get("ip")
            .and_then(Value::as_str)
            .filter(|ip| !ip.is_empty() && self.via.is_empty())
        {
            match kept_ip(ip) {
                Some(ip) => self.ip = ip.to_string(),
                None => crate::selflog::line(&format!(
                    "device: dropped the address the device reported ({:?}): not a private IPv4 address",
                    super::snap::cut(ip, 40)
                )),
            }
        }
        let info = DeviceInfo {
            fw: super::snap::cut(fw, 32),
            ui: stat.get("ui").and_then(Value::as_str).and_then(Ui::of),
            proto: 1,
            free: stat
                .get("free")
                .and_then(Value::as_i64)
                .filter(|f| *f >= 0)
                .unwrap_or(0),
            battery: stat
                .get("battery")
                .and_then(Value::as_i64)
                .filter(|b| (0..=100).contains(b)),
            packs: packs(stat),
        };
        let rssi = stat
            .get("rssi")
            .and_then(Value::as_i64)
            .filter(|r| (-127..=0).contains(r));
        // a `stat` comes every 60 s: a rewrite then is cheap, and the address
        // or the rssi may have moved with no field of `info` showing it
        self.info = info;
        self.rssi = rssi;
        self.dirty = true;
        Ok(())
    }

    /// The file's content for process `pid` as of `at`.
    pub fn to_value(&self, pid: u32, at: DateTime<Utc>) -> Value {
        let iso = |t: DateTime<Utc>| t.to_rfc3339_opts(SecondsFormat::Secs, true);
        let packs: Vec<Value> = self
            .info
            .packs
            .iter()
            .map(|(id, src)| json!({ "id": id, "src": src }))
            .collect();
        let mut link = json!({
            "state": self.state.word(),
            "carrier": self.carrier,
            "since": iso(self.since.unwrap_or(at)),
            "ip": self.ip,
            "bt": self.bt,
            "rssi": self.rssi,
        });
        if !self.via.is_empty() {
            link["via"] = json!(self.via);
        }
        if !self.tried.is_empty() {
            let one = |(at, why): &(String, &str)| json!({ "at": at, "why": why });
            link["tried"] = self.tried.iter().map(one).collect();
        }
        json!({
            "v": 1,
            "at": iso(at),
            "pid": pid,
            "link": link,
            "device": {
                "fw": self.info.fw,
                "ui": self.info.ui.map_or("", Ui::word),
                "proto": self.info.proto,
                "free": self.info.free,
                "battery": self.info.battery,
                "packs": packs,
            },
            "work": {"what": self.work.0, "id": self.work.1, "sent": self.bytes.0,
                     "total": self.bytes.1, "say": self.work.2},
            "why": self.why,
        })
    }

    /// Written when something changed and a second has passed since the last
    /// write. A write that fails (the disk full) is tried again at the next
    /// call: the state is still dirty.
    pub fn write_due(&mut self, path: &Path, now: Instant) {
        if !self.dirty {
            return;
        }
        if self
            .written
            .is_some_and(|w| now.saturating_duration_since(w) < WRITE_EVERY)
        {
            return;
        }
        self.write_now(path);
        self.written = Some(now);
    }

    /// At once (the exit's `off`).
    pub fn write_now(&mut self, path: &Path) {
        let text = self.to_value(std::process::id(), Utc::now()).to_string();
        match chatq_core::fsx::save_text(path, &text) {
            Ok(()) => self.dirty = false,
            Err(e) => crate::selflog::line(&format!("device: device.json not written: {e}")),
        }
    }
}

fn packs(stat: &Value) -> Vec<(String, String)> {
    let id_ok = |id: &str| {
        (1..=32).contains(&id.len())
            && id
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
    };
    let src_ok = |s: &str| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit());
    stat.get("packs")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let id = p.get("id")?.as_str()?;
                    let src = p.get("src")?.as_str()?;
                    (id_ok(id) && src_ok(src)).then(|| (id.to_string(), src.to_ascii_lowercase()))
                })
                .take(PACKS)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn good() -> Value {
        json!({"t": "stat", "id": "abcdefghij", "fw": "0.1.0", "proto": 1,
               "ip": "192.168.0.31", "free": 17301504, "battery": null, "rssi": -52,
               "packs": [{"id": "default", "src": "9f2c0a7e41b3d5c8"}]})
    }

    #[test]
    fn the_file_has_the_specs_shape() {
        let mut s = State::new(String::new(), String::new(), "wifi");
        s.set(LinkState::Up, "", at("2026-12-22T10:00:00Z"));
        s.stat(&good()).unwrap();
        let v = s.to_value(1234, at("2026-12-22T10:00:05Z"));
        assert_eq!(
            v,
            json!({"v": 1, "at": "2026-12-22T10:00:05Z", "pid": 1234,
              "link": {"state": "up", "carrier": "wifi", "since": "2026-12-22T10:00:00Z",
                       "ip": "192.168.0.31", "bt": "", "rssi": -52},
              "device": {"fw": "0.1.0", "ui": "", "proto": 1, "free": 17301504, "battery": null,
                         "packs": [{"id": "default", "src": "9f2c0a7e41b3d5c8"}]},
              "work": {"what": "", "id": "", "sent": 0, "total": 0, "say": ""},
              "why": ""})
        );
    }

    #[test]
    fn since_moves_only_when_the_state_does() {
        let mut s = State::new(String::new(), String::new(), "wifi");
        s.set(LinkState::Searching, "", at("2026-12-22T10:00:00Z"));
        s.set(LinkState::Searching, "blocked", at("2026-12-22T10:01:00Z"));
        let v = s.to_value(1, at("2026-12-22T10:02:00Z"));
        assert_eq!(v["link"]["since"], "2026-12-22T10:00:00Z");
        assert_eq!(v["why"], "blocked");
        s.set(LinkState::Refused, "proof", at("2026-12-22T10:03:00Z"));
        let v = s.to_value(1, at("2026-12-22T10:04:00Z"));
        assert_eq!(v["link"]["since"], "2026-12-22T10:03:00Z");
        assert_eq!(
            (v["link"]["state"].as_str(), v["why"].as_str()),
            (Some("refused"), Some("proof"))
        );
    }

    #[test]
    fn a_write_waits_a_second_after_the_last() {
        let data = testkit::data_dir("state");
        let path = data.join("device.json");
        let t0 = Instant::now();
        let mut s = State::new(String::new(), String::new(), "wifi");
        s.set(LinkState::Searching, "", Utc::now());
        // the first write at once
        s.write_due(&path, t0);
        assert!(path.exists());
        let first = std::fs::read_to_string(&path).unwrap();
        assert!(first.contains(r#""state":"searching""#));
        // a change inside the second waits, and lands once it is up
        s.set(LinkState::Up, "", Utc::now());
        s.write_due(&path, t0 + Duration::from_millis(900));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
        s.write_due(&path, t0 + Duration::from_millis(1000));
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains(r#""state":"up""#)
        );
        // nothing changed, nothing written
        std::fs::remove_file(&path).unwrap();
        s.write_due(&path, t0 + Duration::from_secs(10));
        assert!(!path.exists());
        // the exit's `off` is at once
        s.set(LinkState::Off, "", Utc::now());
        s.write_now(&path);
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains(r#""state":"off""#)
        );
    }

    #[test]
    fn a_stat_is_checked_before_it_is_kept() {
        let mut s = State::new(String::new(), String::new(), "wifi");
        // proto 2, no proto, a text proto: Version
        for proto in [json!(2), json!(0), json!("1"), json!(1.5), Value::Null] {
            let mut bad = good();
            bad["proto"] = proto.clone();
            assert_eq!(s.stat(&bad), Err(End::Version), "{proto}");
        }
        let mut no_proto = good();
        no_proto.as_object_mut().unwrap().remove("proto");
        assert_eq!(s.stat(&no_proto), Err(End::Version));
        // fw: 1 to 32 characters of text
        for fw in [json!(""), json!("x".repeat(33)), json!(1), Value::Null] {
            let mut bad = good();
            bad["fw"] = fw.clone();
            assert_eq!(s.stat(&bad), Err(End::Version), "{fw}");
        }
        let mut ok = good();
        ok["fw"] = json!("x".repeat(32));
        assert_eq!(s.stat(&ok), Ok(()));
        // a device that names its firmware, and one that names none known
        for (ui, kept) in [("panel", "panel"), ("character", "character"), ("x", "")] {
            ok["ui"] = json!(ui);
            assert_eq!(s.stat(&ok), Ok(()));
            assert_eq!(s.to_value(1, Utc::now())["device"]["ui"], kept);
        }
        // nothing a refused stat said was kept
        let mut fresh = State::new(String::new(), String::new(), "wifi");
        let mut bad = good();
        bad["proto"] = json!(2);
        let _ = fresh.stat(&bad);
        assert_eq!(fresh.info(), &DeviceInfo::default());
        assert_eq!(fresh.ip(), "");
    }

    #[test]
    fn an_ip_outside_the_rule_is_dropped_and_the_session_goes_on() {
        let mut s = State::new("10.0.0.5".into(), String::new(), "wifi");
        for bad in ["8.8.8.8", "127.0.0.1", "not an ip", "::1"] {
            let mut st = good();
            st["ip"] = json!(bad);
            assert_eq!(s.stat(&st), Ok(()), "{bad}");
            // the address of the last proven session stays
            assert_eq!(s.ip(), "10.0.0.5", "{bad}");
        }
        s.stat(&good()).unwrap();
        assert_eq!(s.ip(), "192.168.0.31");
    }

    #[test]
    fn a_forwarded_session_leaves_the_kept_ip_and_says_via() {
        let mut s = State::new("10.0.0.5".into(), String::new(), "wifi");
        let link = |s: &State| s.to_value(1, at("2026-12-22T10:00:00Z"))["link"].clone();
        s.set_via("other-pc");
        s.stat(&good()).unwrap();
        assert_eq!(s.ip(), "10.0.0.5");
        assert_eq!(link(&s)["ip"], "10.0.0.5");
        assert_eq!(link(&s)["via"], "other-pc");
        s.set_tried(vec![("third-pc".into(), "login")]);
        assert_eq!(
            link(&s)["tried"],
            json!([{"at": "third-pc", "why": "login"}])
        );
        s.set_tried(Vec::new());
        assert_eq!(link(&s).get("tried"), None);
        // the next one is dialled straight
        s.set_via("");
        s.stat(&good()).unwrap();
        assert_eq!(s.ip(), "192.168.0.31");
        assert_eq!(link(&s).get("via"), None);
    }

    #[test]
    fn the_packs_are_filtered_and_capped() {
        let mut s = State::new(String::new(), String::new(), "wifi");
        let mut st = good();
        let mut packs = vec![
            json!({"id": "ok_1-x", "src": "0123456789ABCDEF"}),
            json!({"id": "Bad", "src": "0123456789abcdef"}),
            json!({"id": "", "src": "0123456789abcdef"}),
            json!({"id": "a".repeat(33), "src": "0123456789abcdef"}),
            json!({"id": "short", "src": "0123456789abcde"}),
            json!({"id": "nothex", "src": "0123456789abcdeg"}),
            json!({"id": "nosrc"}),
            json!("junk"),
        ];
        st["packs"] = json!(packs);
        s.stat(&st).unwrap();
        assert_eq!(
            s.info().packs,
            vec![("ok_1-x".to_string(), "0123456789abcdef".to_string())]
        );
        packs = (0..20)
            .map(|i| json!({"id": format!("p{i}"), "src": "0123456789abcdef"}))
            .collect();
        st["packs"] = json!(packs);
        s.stat(&st).unwrap();
        assert_eq!(s.info().packs.len(), PACKS);
        assert_eq!(s.info().packs[0].0, "p0");
    }

    #[test]
    fn the_last_ip_is_read_back_through_the_rule() {
        let data = testkit::data_dir("state-back");
        let path = data.join("device.json");
        let write = |ip: &str| {
            std::fs::write(
                &path,
                json!({"link": {"ip": ip, "bt": "aa:bb"}}).to_string(),
            )
            .unwrap();
        };
        write("192.168.0.31");
        assert_eq!(
            State::read_back(&path, Flavour::Desktop),
            ("192.168.0.31".to_string(), "aa:bb".to_string())
        );
        // a hand-edited file naming an outside address: dropped
        write("8.8.8.8");
        assert_eq!(State::read_back(&path, Flavour::Desktop).0, "");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            State::read_back(&path, Flavour::Desktop),
            (String::new(), String::new())
        );
    }
}
