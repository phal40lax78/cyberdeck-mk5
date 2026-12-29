// The Desk device page (docs/desk-device-spec.md 5.4, 14 M7): pairing over the
// cable, the device's WiFi, its skin, chatter level and rest time, what the
// link goes over, another address to try, and how it is. The
// page holds no logic of the device's: each press is one op of
// `--device-op <data>` (device/ops.rs), run by the shell (shell.rs) as a
// child, and its answer is said in the status line.
//
// The model is pure, as prefs.rs's is: [Device] takes what was read ([Seen])
// and says which op to run. The WiFi password is in the model from its typing
// until the op that takes it has answered well; it goes out on the child's
// stdin alone, and nothing here writes or logs it.

use std::collections::HashMap;
use std::path::Path;

use chatq_core::time::Flavour;
use chatq_overlay_collect::paths::OverlayPaths;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::device::addr::OtherAddr;
use crate::device::config::logins;
use crate::device::ops::PROTO;
use crate::device::update::{self, Ui};
use crate::maint::pages::{Act, Choice, Kind, Row, Tone};
use crate::packcli::{Overlay, overlay_state};
use crate::skin;

/// How long `searching` goes on before the page says the device is away.
const LATE_S: i64 = 60;
/// How long no link holds its lock before the page stops calling it a start:
/// one with no key it can open ends at once, each time the host starts it.
const DOWN_S: i64 = 15;
/// How long config.json does not read before the page says so: a write of it
/// can be in the way of one look.
const BAD_S: i64 = 2;
/// The rest times offered, in minutes; another one in config.json shows as
/// one more.
const RESTS: [u32; 5] = [0, 5, 10, 30, 60];

const CODE_HINT: &str = "Plug the device into this PC by USB. Its screen shows a 6-digit code; tap the screen for a new one.";
const CODE_HINT_PAIRED: &str = "Plug the device into this PC by USB. On it, hold the character, then tap PAIR OR ADD WIFI: it shows a 6-digit code.";
const WIFI_HINT: &str = "2.4 GHz only. The password goes to the device over the cable, and this PC does not keep it. To pair and keep the WiFi the device has, leave both empty. The device keeps the last four and joins the one it finds.";
const ADDR_HINT: &str = "For a device on another network: the Tailscale name of a computer there, which the PC reaches the device through. That computer has to take SSH from this PC, or to forward to the device. Several go with commas between. An address of the device's own works where this PC has a route to it. The guide has the steps.";
const LOGIN_HINT: &str = "The Windows user you are on that computer, which need not be the one you are here. Run whoami there: it is the part after the backslash.";
const BUSY: &str = "Wait for the device to answer first.";

/// What the page reads.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Seen {
    /// an overlay runs on this data folder: it is what starts the link
    pub overlay: bool,
    /// the link runs (it holds device.lock)
    pub linked: bool,
    /// config.json is there and does not read
    pub unreadable: bool,
    pub paired: bool,
    pub name: String,
    /// `follow` or a pack id
    pub skin: String,
    /// `normal`, `low`, `off`, or empty for the overlay's own
    pub chatter: String,
    /// minutes, 0 never
    pub rest: u32,
    /// `auto`, `wifi` or `ble`
    pub carrier: String,
    /// the other addresses to try, empty for none
    pub addr: String,
    /// the sign-in names saved, by computer
    pub logins: HashMap<String, String>,
    /// data/device.json, null with none
    pub state: Value,
    /// `(id, name)` of each pack that loads
    pub packs: Vec<(String, String)>,
    /// the firmwares this version ships, as [Ui::ALL] has them, empty for none
    pub ships: [String; 2],
}

#[derive(Default)]
pub(crate) struct Device {
    panel_only: bool,
    seen: Seen,
    /// `searching` for longer than LATE_S
    late: bool,
    /// since when there is no link, and whether that is longer than DOWN_S
    down_at: Option<DateTime<Utc>>,
    down: bool,
    /// the same for a config.json that does not read, and BAD_S
    bad_at: Option<DateTime<Utc>>,
    bad: bool,
    code: String,
    ssid: String,
    pass: Zeroizing<String>,
    /// the address as typed; None shows the saved one
    addr: Option<String>,
    /// the `set` that is out is the address's
    saving_addr: bool,
    /// a sign-in name as typed, by computer
    logins: HashMap<String, String>,
    /// the computer whose sign-in name the `set` that is out saves
    saving_login: Option<String>,
    /// Forget was pressed and is asked about
    forgetting: bool,
    /// an op is out
    busy: bool,
    /// the footer's status line
    pub status: String,
}

impl Device {
    pub fn new(panel_only: bool) -> Device {
        Device {
            panel_only,
            ..Device::default()
        }
    }

    pub fn seen(&self) -> &Seen {
        &self.seen
    }

    /// What was read, as it is now. True when the rows may have changed.
    pub fn take(&mut self, mut seen: Seen, now: DateTime<Utc>) -> bool {
        // a pick is shown until its op has answered, not what it replaces
        if self.busy {
            seen.skin.clone_from(&self.seen.skin);
            seen.chatter.clone_from(&self.seen.chatter);
            seen.rest = self.seen.rest;
            seen.carrier.clone_from(&self.seen.carrier);
        }
        let past = |at: &mut Option<DateTime<Utc>>, on: bool, s: i64| {
            *at = on.then(|| at.unwrap_or(now));
            at.is_some_and(|t| (now - t).num_seconds() > s)
        };
        let down = past(&mut self.down_at, seen.overlay && !seen.linked, DOWN_S);
        let bad = past(&mut self.bad_at, seen.unreadable, BAD_S);
        let link = &seen.state["link"];
        let late = link["state"] == "searching"
            && link["since"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .is_some_and(|t| (now - t.with_timezone(&Utc)).num_seconds() > LATE_S);
        let changed = self.seen != seen || (self.late, self.down, self.bad) != (late, down, bad);
        (self.seen, self.late, self.down, self.bad) = (seen, late, down, bad);
        self.forgetting &= self.seen.paired;
        changed
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        if self.bad {
            out.push(
                Row::text("data/config.json cannot be read, so nothing can be set here until it is mended.")
                    .tone(Tone::Error),
            );
            return out;
        }
        if self.seen.paired {
            self.link(&mut out);
            self.look(&mut out);
            out.push(Row::head("Add WiFi, or pair again"));
            let hold = "2. Hold the character, tap PAIR OR ADD WIFI";
            out.push(steps(hold, CODE_HINT_PAIRED));
        } else {
            out.push(Row::head("Pair"));
            let read = "2. Its screen shows a 6-digit code; tap the screen for a new one";
            out.push(steps(read, CODE_HINT));
        }
        self.form(&mut out);
        out.push(Row::button("dev-check", "Check the cable", !self.busy));
        out
    }

    /// What the bin by the device's name asks before the device is forgotten.
    fn forget(&self, out: &mut Vec<Row>) {
        out.push(
            Row::text(&format!(
                "Forget {}? It shows no chats until it is paired again.",
                self.seen.name
            ))
            .tone(Tone::Warn),
        );
        let keep = Act {
            id: "dev-forget-no".into(),
            icon: "close",
            tip: "Keep it".into(),
            enabled: true,
        };
        out.push(Row {
            acts: vec![keep],
            ..Row::button("dev-forget-yes", "Forget", !self.busy)
        });
    }

    /// The link: its state in words, what the device last said of itself.
    fn link(&self, out: &mut Vec<Row>) {
        let forget = Act {
            id: "dev-forget".into(),
            icon: "bin",
            tip: "Forget this device...".into(),
            enabled: !self.busy,
        };
        out.push(Row {
            acts: vec![forget],
            ..Row::head(&self.seen.name)
        });
        let (text, tone) = self.link_words();
        // connected and nothing wrong: the mark and the address say it, and
        // the words are their tip. Any other state keeps its words on view
        let fine = tone == Tone::Ok;
        if !fine {
            out.push(Row::text(text).tone(tone));
        }
        if let Some(facts) = self.facts(fine.then_some(text)) {
            out.push(facts);
        }
        for (at, why) in self.tried() {
            out.push(Row::text(&tried_words(at, why)).tone(Tone::Warn));
        }
        if let Some(row) = self.update_row() {
            out.push(row);
        }
        // here, under the bin, so the question is on view when it is pressed
        if self.forgetting {
            self.forget(out);
        }
        let has = self.seen.state["device"]["fw"].as_str().unwrap_or_default();
        let ble = self.seen.state["link"]["carrier"] == "ble";
        let free = !self.busy && !self.updating() && !ble;
        let ui_row = self.ui_row(has, free);
        // the device keeps the firmware it has: this is a newer one of the same
        let ships = &self.seen.ships[self.ui().unwrap_or_default() as usize];
        let newer = self.up() && update::newer(ships, has);
        if ble && (newer || ui_row.is_some()) {
            out.push(Row::dim("A firmware goes over WiFi only."));
        }
        out.extend(ui_row);
        if newer {
            let text = format!("Update firmware to {ships}");
            out.push(Row::button("dev-update", &text, free));
        }
        out.push(Row::gap());
    }

    /// Which of the two firmwares the device runs; None where it does not say.
    fn ui(&self) -> Option<Ui> {
        Ui::of(self.seen.state["device"]["ui"].as_str()?)
    }

    /// The choice of the two: with a device that says which it runs, and both
    /// shipped at a number it takes (it refuses one older than its own).
    fn ui_row(&self, has: &str, free: bool) -> Option<Row> {
        let runs = self.ui().filter(|_| self.up())?;
        let ships = &self.seen.ships;
        if ships.iter().any(|s| s.is_empty() || update::newer(has, s)) {
            return None;
        }
        let one = |ui: Ui| Choice {
            id: format!("dev-ui:{}", ui.word()),
            text: ui.name().into(),
            on: ui == runs,
            ..Choice::default()
        };
        let row = Row {
            id: "dev-ui".into(),
            enabled: free,
            choices: Ui::ALL.map(one).into(),
            ..Row::new(Kind::Choice, "Firmware")
        };
        Some(row.tip("Which view the device is built for. Another one is sent to it, and it asks before it installs. The pairing and the WiFi stay."))
    }

    /// What the device last said of itself: the link's mark and address while
    /// it is connected (`said`, the words for that, then lead the tip), the
    /// battery as a gauge and the version. Every figure is in the tip, the
    /// signal there alone
    fn facts(&self, said: Option<&str>) -> Option<Row> {
        let (d, l) = (&self.seen.state["device"], &self.seen.state["link"]);
        let mut row = Row::new(Kind::Facts, "");
        let mut all = Vec::new();
        if let Some(fw) = d["fw"].as_str().filter(|f| !f.is_empty()) {
            all.push(format!("Firmware {fw}"));
            row.detail = format!("v{fw}");
        }
        if self.up() {
            if let Some(b) = d["battery"].as_i64() {
                all.push(format!("battery {b} %"));
                row.level = Some(b.clamp(0, 100) as u8);
            }
            if let Some(r) = l["rssi"].as_i64() {
                all.push(format!("signal {r} dBm"));
            }
            // through a computer: the kept ip is not where the session goes
            let by = l["via"].as_str().map(|by| format!("through {by}"));
            let at = by.or_else(|| {
                let ip = l["ip"].as_str().filter(|i| !i.is_empty());
                ip.map(str::to_string)
            });
            if let Some(at) = &at {
                all.push(at.clone());
            }
            if said.is_some() {
                row.tone = Tone::Ok;
                // over Bluetooth the address is the device's Bluetooth one
                (row.icon, row.text) = if l["carrier"] == "ble" {
                    let bt = l["bt"].as_str().filter(|b| !b.is_empty());
                    ("bluetooth", bt.unwrap_or("Bluetooth").to_string())
                } else {
                    ("wifi", at.unwrap_or_else(|| "WiFi".into()))
                };
            }
        }
        if row.text.is_empty() && row.detail.is_empty() && row.level.is_none() {
            return None;
        }
        let all = all.join(", ");
        row.tip = match said {
            Some(said) => format!("{said} {all}").trim_end().to_string(),
            None => all,
        };
        Some(row)
    }

    /// The computers that did not bring the device, and why, while it is looked
    /// for.
    fn tried(&self) -> Vec<(&str, &str)> {
        let link = &self.seen.state["link"];
        if !self.seen.overlay || !self.seen.linked || link["state"] != "searching" {
            return Vec::new();
        }
        let all = link["tried"].as_array().into_iter().flatten();
        all.filter_map(|t| Some((t["at"].as_str()?, t["why"].as_str()?)))
            .collect()
    }

    fn up(&self) -> bool {
        self.seen.overlay && self.seen.linked && self.seen.state["link"]["state"] == "up"
    }

    /// An update was asked for and is not over.
    fn updating(&self) -> bool {
        let w = &self.seen.state["work"];
        self.up() && w["what"] == "update" && w["say"] == ""
    }

    /// How the update under way is, or what came of the last one.
    fn update_row(&self) -> Option<Row> {
        let w = &self.seen.state["work"];
        let say = w["say"].as_str().unwrap_or_default();
        if !self.seen.linked || w["what"] != "update" || (say.is_empty() && !self.up()) {
            return None;
        }
        let fw = w["id"].as_str().unwrap_or_default();
        let (sent, total) = (w["sent"].as_u64()?, w["total"].as_u64()?);
        Some(match (say, total) {
            ("", 0) => Row::dim(&format!("Firmware {fw}: tap Install on the device.")),
            ("", _) => sending(&format!("Firmware {fw}"), sent, total),
            (say, _) => Row::dim(&format!("Firmware {fw}: {say}")),
        })
    }

    fn link_words(&self) -> (&'static str, Tone) {
        if !self.seen.overlay {
            return (
                "The overlay is not running, so nothing reaches the device.",
                Tone::Warn,
            );
        }
        // a link that has ended leaves its last device.json
        if !self.seen.linked {
            return if self.down {
                (
                    "The link does not stay up; data/logs/device.log says why. Pairing again gives it a new key.",
                    Tone::Error,
                )
            } else {
                ("The link is starting...", Tone::Dim)
            };
        }
        let s = &self.seen.state;
        let why = s["why"].as_str().unwrap_or_default();
        match (s["link"]["state"].as_str().unwrap_or_default(), why) {
            ("up", "device-wifi:wrong password") => (
                "Connected over Bluetooth: its network does not take the WiFi password it has.",
                Tone::Warn,
            ),
            ("up", "device-wifi:no such network") => (
                "Connected over Bluetooth: it does not find its WiFi network.",
                Tone::Warn,
            ),
            ("up", "device-wifi:no address") => (
                "Connected over Bluetooth: its WiFi gives it no address.",
                Tone::Warn,
            ),
            ("up", _) if s["link"]["carrier"] == "ble" => ("Connected over Bluetooth.", Tone::Ok),
            ("up", _) => ("Connected over WiFi.", Tone::Ok),
            ("refused", "proof") => (
                "The device answered, but this PC's pairing is not the one it has. Pair again.",
                Tone::Error,
            ),
            ("refused", _) => (
                "The device's firmware does not fit this version. Update it over USB.",
                Tone::Error,
            ),
            (_, "blocked") => (
                "Windows stops the overlay from reaching the device. Allow chatq-overlay.exe in the firewall.",
                Tone::Error,
            ),
            _ if self.late => (
                "The device is not answering. Plug it in and press Check the cable to see why.",
                Tone::Warn,
            ),
            _ => ("Looking for the device...", Tone::Dim),
        }
    }

    /// The skin the device wears, how much it talks and its rest time.
    fn look(&self, out: &mut Vec<Row>) {
        // a panel-only build has the built-in skin alone
        if !self.panel_only {
            out.push(self.skin_row());
            if let Some(row) = self.work_row() {
                out.push(row);
            }
        }
        out.push(self.chatter_row());
        out.push(self.carrier_row());
        out.push(self.addr_row());
        for (at, why) in self.tried() {
            if why == "login" {
                out.push(self.login_row(at));
            }
        }
        let mut rests = RESTS.to_vec();
        if !rests.contains(&self.seen.rest) {
            rests.push(self.seen.rest);
        }
        out.push(Row {
            id: "dev-rest".into(),
            choices: rests
                .into_iter()
                .map(|r| Choice {
                    id: format!("dev-rest:{r}"),
                    text: if r == 0 {
                        "Never".into()
                    } else {
                        format!("{r} min")
                    },
                    on: r == self.seen.rest,
                    ..Choice::default()
                })
                .collect(),
            ..Row::new(Kind::Choice, "Rest after").tip("Rest screen when idle for")
        });
        out.push(Row::gap());
    }

    fn chatter_row(&self) -> Row {
        let choices = [
            ("", "The overlay's own"),
            ("normal", "Normal"),
            ("low", "Low"),
            ("off", "Off"),
        ];
        Row {
            id: "dev-chatter".into(),
            choices: choices
                .into_iter()
                .map(|(id, text)| Choice {
                    id: format!("dev-chatter:{id}"),
                    text: text.into(),
                    on: id == self.seen.chatter,
                    ..Choice::default()
                })
                .collect(),
            ..Row::new(Kind::Choice, "Chatter").tip("Chatter on the device")
        }
    }

    fn carrier_row(&self) -> Row {
        let choices = [
            ("auto", "WiFi, or Bluetooth without it"),
            ("wifi", "WiFi only"),
            ("ble", "Bluetooth only"),
        ];
        Row {
            id: "dev-carrier".into(),
            choices: choices
                .into_iter()
                .map(|(id, text)| Choice {
                    id: format!("dev-carrier:{id}"),
                    text: text.into(),
                    on: id == self.seen.carrier,
                    ..Choice::default()
                })
                .collect(),
            ..Row::new(Kind::Choice, "Connect over")
        }
    }

    fn addr_row(&self) -> Row {
        let value = self.addr.as_deref().unwrap_or(&self.seen.addr);
        let save = Act {
            id: "dev-addr-save".into(),
            icon: "send",
            tip: "Save".into(),
            enabled: !self.busy && value.trim() != self.seen.addr,
        };
        Row {
            id: "dev-addr".into(),
            value: value.into(),
            enabled: !self.busy,
            acts: vec![save],
            ..Row::new(Kind::Field, "Address")
        }
        .tip(&format!("Another address to try. {ADDR_HINT}"))
    }

    /// Asked for only where the computer refused the name SSH took.
    fn login_row(&self, at: &str) -> Row {
        let saved = self.seen.logins.get(at).map_or("", String::as_str);
        let value = self.logins.get(at).map_or(saved, String::as_str);
        let save = Act {
            id: format!("dev-login-save:{at}"),
            icon: "send",
            tip: "Save and try".into(),
            enabled: !self.busy && value.trim() != saved,
        };
        Row {
            id: format!("dev-login:{at}"),
            value: value.into(),
            enabled: !self.busy,
            acts: vec![save],
            ..Row::new(Kind::Field, &format!("Sign-in name on {at}"))
        }
        .tip(LOGIN_HINT)
    }

    fn skin_row(&self) -> Row {
        let one = |id: &str, text: &str| Choice {
            id: format!("dev-skin:{id}"),
            text: text.to_string(),
            on: id == self.seen.skin,
            ..Choice::default()
        };
        let mut choices = vec![one("follow", "The overlay's skin")];
        choices.extend(self.seen.packs.iter().map(|(id, name)| one(id, name)));
        if !choices.iter().any(|c| c.on) {
            // a pack that is gone or does not load: the device wears Default
            let gone = format!("{} (not found, wears Default)", self.seen.skin);
            choices.push(one(&self.seen.skin, &gone));
        }
        let again = Act {
            id: "dev-skin".into(),
            icon: "refresh",
            tip: "Send again".into(),
            enabled: !self.busy && self.seen.overlay && self.seen.linked,
        };
        Row {
            id: "dev-skin".into(),
            acts: vec![again],
            choices,
            ..Row::new(Kind::Choice, "Skin").tip("Skin on the device")
        }
    }

    /// How the pack on its way is, or what came of the last one.
    fn work_row(&self) -> Option<Row> {
        let w = &self.seen.state["work"];
        if !self.seen.linked || w["what"] != "sync" {
            return None;
        }
        let id = w["id"].as_str().unwrap_or_default();
        let name = self
            .seen
            .packs
            .iter()
            .find(|(i, _)| i == id)
            .map_or(id, |(_, n)| n.as_str());
        let say = w["say"].as_str().unwrap_or_default();
        // a session that was cut leaves its figures as they were
        if say.is_empty() && !self.up() {
            return None;
        }
        let (sent, total) = (w["sent"].as_u64()?, w["total"].as_u64()?);
        Some(match (say, total) {
            ("", 0) => Row::dim(&format!("{name}: getting it ready...")),
            ("", _) => sending(name, sent, total),
            (say, _) => Row::dim(&format!("{name}: {say}")),
        })
    }

    fn form(&self, out: &mut Vec<Row>) {
        let field = |id: &str, label: &str, value: &str| Row {
            id: id.into(),
            value: value.into(),
            enabled: !self.busy,
            ..Row::new(Kind::Field, label)
        };
        out.push(field("dev-code", "Code on the device", &self.code));
        let ssid = field("dev-ssid", "WiFi name", &self.ssid);
        out.push(ssid.tip(WIFI_HINT));
        let mut pass = Row {
            secret: true,
            ..field("dev-pass", "WiFi password", &self.pass)
        }
        .tip(WIFI_HINT);
        let ready = !self.busy && self.code_ok();
        let pair = |tip: &str| Act {
            id: "dev-pair".into(),
            icon: "pair",
            tip: tip.into(),
            enabled: ready,
        };
        // a paired device's is beside the other thing the form does; else it
        // ends the last box
        if self.seen.paired {
            out.push(pass);
            let wifi = ready && !self.ssid.is_empty();
            out.push(Row {
                acts: vec![pair("Pair again")],
                ..Row::button("dev-wifi", "Add WiFi", wifi)
            });
        } else {
            pass.acts = vec![pair("Pair")];
            out.push(pass);
        }
    }

    fn code_ok(&self) -> bool {
        let code = self.code.trim();
        code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
    }

    pub fn edit(&mut self, id: &str, text: &str) {
        match id {
            "dev-code" => self.code = text.into(),
            "dev-ssid" => self.ssid = text.into(),
            "dev-pass" => self.pass = Zeroizing::new(text.into()),
            "dev-addr" => self.addr = Some(text.into()),
            _ => {
                if let Some(at) = id.strip_prefix("dev-login:") {
                    self.logins.insert(at.into(), text.into());
                }
            }
        }
    }

    /// A button or a choice pressed, by its id: the op to run, if any.
    pub fn press(&mut self, id: &str) -> Option<Value> {
        if self.busy {
            self.status = BUSY.into();
            return None;
        }
        self.status.clear();
        // an icon's own state where the id is an icon's, else the row's
        let can = |id: &str| {
            let rows = self.rows();
            match rows.iter().flat_map(|r| &r.acts).find(|a| a.id == id) {
                Some(a) => a.enabled,
                None => rows.iter().any(|r| r.id == id && r.enabled),
            }
        };
        let ask = match id {
            "dev-check" => json!({"op": "status"}),
            "dev-pair" | "dev-wifi" if can(id) => {
                self.status = "Tap Accept on the device within 60 seconds.".into();
                json!({"op": id.trim_start_matches("dev-"), "code": self.code.trim(),
                       "ssid": self.ssid, "pass": self.pass.as_str()})
            }
            "dev-skin" if can(id) => json!({"op": "sync"}),
            "dev-update" if can(id) => json!({"op": "update"}),
            "dev-addr-save" if can(id) => {
                let typed = self.addr.as_deref().unwrap_or_default().trim();
                let ask = json!({"op": "set", "addr": typed});
                self.saving_addr = true;
                ask
            }
            _ if id.starts_with("dev-login-save:") && can(id) => {
                let at = id.trim_start_matches("dev-login-save:");
                let typed = self.logins.get(at).map_or("", |n| n.trim());
                let ask = json!({"op": "set", "login": {"at": at, "name": typed}});
                self.saving_login = Some(at.into());
                ask
            }
            "dev-forget" => {
                self.forgetting = true;
                return None;
            }
            "dev-forget-no" => {
                self.forgetting = false;
                return None;
            }
            "dev-forget-yes" if self.forgetting => {
                self.forgetting = false;
                json!({"op": "forget"})
            }
            _ => self.pick(id)?,
        };
        self.busy = true;
        Some(ask)
    }

    /// One of a row's choices picked: shown at once, and read back from
    /// config.json when the op has answered.
    fn pick(&mut self, id: &str) -> Option<Value> {
        let known = self
            .rows()
            .iter()
            .any(|r| r.enabled && r.choices.iter().any(|c| c.id == id && !c.on));
        if !known {
            return None;
        }
        match id.split_once(':')? {
            ("dev-skin", skin) => {
                self.seen.skin = skin.into();
                Some(json!({"op": "set", "skin": skin}))
            }
            // the row goes on saying what the device runs
            ("dev-ui", ui) => Some(json!({"op": "update", "ui": ui})),
            ("dev-chatter", level) => {
                self.seen.chatter = level.into();
                Some(json!({"op": "set", "chatter": level}))
            }
            ("dev-carrier", carrier) => {
                self.seen.carrier = carrier.into();
                Some(json!({"op": "set", "carrier": carrier}))
            }
            ("dev-rest", rest) => {
                self.seen.rest = rest.parse().ok()?;
                Some(json!({"op": "set", "rest": self.seen.rest}))
            }
            _ => None,
        }
    }

    /// The op's answer: `out` is its stdout, one JSON line. Err is a child
    /// that did not start.
    pub fn answered(&mut self, op: &str, out: Result<String, String>) {
        self.busy = false;
        // `set` is the choices' op too: a pick leaves a typed address alone
        let addr = std::mem::take(&mut self.saving_addr);
        let login = self.saving_login.take();
        let out = match out {
            Ok(o) => o,
            Err(why) => {
                self.status = format!("Could not ask the device: {why}");
                return;
            }
        };
        let v: Value = serde_json::from_str(out.trim()).unwrap_or(Value::Null);
        let Some(say) = v["say"].as_str() else {
            self.status = "Could not ask the device: device.log says why.".into();
            return;
        };
        self.status = if op == "status" && v["ok"] == true {
            self.cable_words(&v)
        } else {
            say.into()
        };
        if v["ok"] == true && matches!(op, "pair" | "wifi") {
            self.code.clear();
            self.pass = Zeroizing::default();
        }
        if v["ok"] == true && addr {
            self.addr = None;
        }
        if v["ok"] == true
            && let Some(at) = login
        {
            self.logins.remove(&at);
        }
    }

    /// What `status` found on the cable.
    fn cable_words(&self, v: &Value) -> String {
        let usb = &v["usb"];
        let Some(port) = usb["port"].as_str() else {
            return v["usbSay"].as_str().unwrap_or_default().into();
        };
        let fw = usb["fw"].as_str().unwrap_or_default();
        let refused = self.seen.linked && self.seen.state["link"]["state"] == "refused";
        let then = match (usb["paired"] == true, self.seen.paired) {
            _ if usb["proto"].as_i64().is_some_and(|p| p != PROTO) => {
                "Its firmware does not fit this version: update it over USB."
            }
            (true, true) if refused && self.seen.state["why"] == "proof" => {
                "It is paired, but not with this PC as it is now: pair again."
            }
            (true, true) if self.up() => "It is paired and connected.",
            (true, true) => "It is paired; if it is not connected, check its WiFi.",
            (true, false) => "It is paired with a PC, but not with this one as it is now.",
            (false, true) => "It is not paired any more: pair again.",
            (false, false) => "It is ready to pair.",
        };
        format!("The device answers on {port}, firmware {fw}. {then}")
    }
}

/// Why the computer `at` did not bring the device, by [relay::Why]'s word.
/// The pairing in three numbered steps, each with its mark: the second is the
/// one that differs on a paired device. `hint` is the whole of it in words.
fn steps(second: &str, hint: &str) -> Row {
    let step = |mark: &str, text: &str| Choice {
        id: mark.into(),
        text: text.into(),
        ..Choice::default()
    };
    Row {
        choices: vec![
            step("usb", "1. Plug in USB"),
            step("tap", second),
            step("keyboard", "3. Type the 6 digits"),
        ],
        ..Row::new(Kind::Steps, "")
    }
    .tip(hint)
}

/// A transfer on its way: what it is, a bar and the percent; the sentence it
/// stands for is the row's tip.
fn sending(name: &str, sent: u64, total: u64) -> Row {
    let percent = sent.min(total) * 100 / total;
    Row {
        level: Some(percent as u8),
        ..Row::new(Kind::Progress, name)
    }
    .tip(&format!("{name}: sending, {percent} %"))
}

fn tried_words(at: &str, why: &str) -> String {
    match why {
        "name" => format!("{at}: Tailscale on this PC does not know it, or is off."),
        "away" => format!("{at} does not answer. It may be off or asleep, or takes no SSH."),
        "closed" => {
            format!("{at} answers, but takes no SSH and forwards nothing. The guide has the steps.")
        }
        "login" => format!(
            "{at} refuses this PC's sign-in. If you have another user name there, type it in Sign-in name below; else that computer does not have this PC's SSH key."
        ),
        "key" => format!(
            "{at} shows another SSH key than before. If it was set up anew, the guide says how to take the new one."
        ),
        "barred" => format!("{at} lets this PC in, but its SSH passes nothing on."),
        "device" => format!("{at} answers, but does not find the device on its network."),
        "program" => {
            "This PC has no SSH program. Windows has it under Optional features, as OpenSSH Client."
                .into()
        }
        _ => format!("{at} did not bring the device. data/logs/device.log says why."),
    }
}

/// The page's part of config.json, device.json and the two locks, as they are
/// now. `packs` and `ships` are looked up by the caller, on a visit only. A file that does
/// not read this time is as it was in `was`: the next look is half a second
/// away, and `fsx::read_json`'s own tries would hold the window meanwhile.
pub(crate) fn read(
    data: &Path,
    packs: Vec<(String, String)>,
    ships: [String; 2],
    was: &Seen,
) -> Seen {
    let paths = OverlayPaths::from_data(&data.to_string_lossy());
    let overlay = overlay_state(data) != Overlay::Off;
    let linked = chatq_core::fsx::lock_held(&paths.device_lock());
    let state = once(&paths.device_json()).unwrap_or_else(|| was.state.clone());
    let Some(mut config) = once(&paths.core.config()) else {
        return Seen {
            overlay,
            linked,
            unreadable: true,
            state,
            packs,
            ships,
            ..was.clone()
        };
    };
    let block = config["device"].take();
    Seen {
        overlay,
        linked,
        unreadable: false,
        paired: block["id"].is_string() && block["key"].is_object(),
        name: block["name"].as_str().unwrap_or("Desk device").into(),
        skin: block["skin"].as_str().unwrap_or("follow").into(),
        chatter: match block["chatter"].as_str() {
            Some(c @ ("normal" | "low" | "off")) => c.into(),
            _ => String::new(),
        },
        rest: block["rest"]
            .as_u64()
            .and_then(|r| u32::try_from(r).ok())
            .filter(|r| *r <= 120)
            .unwrap_or(10),
        carrier: match block["carrier"].as_str() {
            Some(c @ ("wifi" | "ble")) => c.into(),
            _ => "auto".into(),
        },
        addr: block["addr"]
            .as_str()
            .and_then(OtherAddr::list)
            .map(|all| OtherAddr::text(&all))
            .unwrap_or_default(),
        logins: logins(block.get("logins")),
        state,
        packs,
        ships,
    }
}

/// One look at a JSON file: null for none, None for one that does not read.
fn once(path: &Path) -> Option<Value> {
    match std::fs::read(path) {
        Ok(b) => chatq_core::json::parse_tolerant_in(&b, Flavour::Desktop).value,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Value::Null),
        Err(_) => None,
    }
}

/// The packs the device can be given: those that load, by the id's own rule.
pub(crate) fn packs(data: &Path) -> Vec<(String, String)> {
    skin::scan(data)
        .into_iter()
        .filter(|p| p.broken.is_none() && crate::device::config::valid_skin(&p.id))
        .map(|p| (p.id, p.name))
        .collect()
}

/// One op as a child of `exe`: `ask` on its stdin, its stdout the answer.
pub(crate) fn run(exe: &Path, data: &Path, ask: &str) -> Result<String, String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let mut child = Command::new(exe)
        .arg("--device-op")
        .arg(data)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // CREATE_NO_WINDOW
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        // a child that ended before it read says so by its empty answer
        let _ = stdin.write_all(ask.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const PASS: &str = "correct-horse-battery";

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn state(link: &str, why: &str) -> Value {
        json!({"link": {"state": link, "since": "2026-12-23T10:00:00Z", "rssi": -52,
                        "ip": "192.168.0.31"},
               "device": {"fw": "0.1.0", "battery": 80},
               "work": {"what": "", "id": "", "sent": 0, "total": 0, "say": ""},
               "why": why})
    }

    /// A page as it is with a paired device connected and a pack on its way.
    pub fn paired(late_s: i64) -> Device {
        let mut d = Device::new(false);
        let mut s = state("up", "");
        s["work"] = json!({"what": "sync", "id": "fox", "sent": 430, "total": 1000, "say": ""});
        d.take(
            seen(s),
            at("2026-12-23T10:00:00Z") + chrono::Duration::seconds(late_s),
        );
        d
    }

    fn seen(state: Value) -> Seen {
        Seen {
            overlay: true,
            linked: true,
            unreadable: false,
            paired: true,
            name: "chatq-abcde".into(),
            skin: "follow".into(),
            chatter: String::new(),
            rest: 10,
            carrier: "auto".into(),
            addr: String::new(),
            logins: HashMap::new(),
            state,
            packs: vec![
                ("default".into(), "Default".into()),
                ("fox".into(), "Fox".into()),
            ],
            ships: ["0.1.0".into(), "0.1.0".into()],
        }
    }

    fn row(d: &Device, id: &str) -> Row {
        d.rows()
            .into_iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("no row {id}"))
    }

    /// An icon of the page's rows, by its id.
    fn act(d: &Device, id: &str) -> Act {
        d.rows()
            .into_iter()
            .flat_map(|r| r.acts)
            .find(|a| a.id == id)
            .unwrap_or_else(|| panic!("no icon {id}"))
    }

    fn has(d: &Device, words: &str) -> bool {
        d.rows().iter().any(|r| r.text.contains(words))
    }

    /// The row of what the device last said.
    fn facts(d: &Device) -> Row {
        let mut rows = d.rows().into_iter();
        rows.find(|r| r.kind == Kind::Facts).expect("a facts row")
    }

    /// The row of a transfer on its way, if one is.
    fn bar(d: &Device) -> Option<Row> {
        d.rows().into_iter().find(|r| r.kind == Kind::Progress)
    }

    fn filled(mut d: Device) -> Device {
        d.edit("dev-code", " 123456 ");
        d.edit("dev-ssid", "home net");
        d.edit("dev-pass", PASS);
        d
    }

    #[test]
    fn an_unpaired_page_pairs_once_the_code_is_whole() {
        let mut d = Device::new(false);
        assert!(!act(&d, "dev-pair").enabled);
        // Pair is the icon that ends the last box
        let pass = row(&d, "dev-pass");
        assert_eq!(
            (pass.acts[0].id.as_str(), pass.acts[0].icon),
            ("dev-pair", "pair")
        );
        assert_eq!(pass.acts[0].tip, "Pair");
        assert!(d.rows().iter().all(|r| r.id != "dev-wifi"
            && r.id != "dev-skin"
            && r.id != "dev-chatter"
            && r.id != "dev-rest"
            && r.acts.iter().all(|a| a.id != "dev-forget")));
        assert_eq!(d.press("dev-pair"), None, "no code");
        for bad in ["12345", "1234567", "12a456"] {
            d.edit("dev-code", bad);
            assert!(!act(&d, "dev-pair").enabled, "{bad}");
        }
        let mut d = filled(d);
        assert_eq!(
            d.press("dev-pair"),
            Some(json!({"op": "pair", "code": "123456", "ssid": "home net", "pass": PASS}))
        );
        assert!(d.status.starts_with("Tap Accept"));
        // one op at a time
        assert!(!act(&d, "dev-pair").enabled && !row(&d, "dev-code").enabled);
        assert_eq!(d.press("dev-check"), None);
        assert_eq!(d.status, BUSY);
    }

    /// The password's box is masked, and the code and the password go once the
    /// device has them; a wrong code keeps both, to be typed again.
    #[test]
    fn the_password_goes_when_the_device_has_it_and_stays_on_a_refusal() {
        let mut d = filled(Device::new(false));
        assert!(row(&d, "dev-pass").secret && !row(&d, "dev-ssid").secret);
        d.press("dev-pair").unwrap();
        let no = json!({"ok": false, "code": "code", "say": "That is not the code on the device."});
        d.answered("pair", Ok(no.to_string()));
        assert_eq!(d.status, "That is not the code on the device.");
        assert_eq!(row(&d, "dev-pass").value, PASS);
        assert!(act(&d, "dev-pair").enabled);
        d.press("dev-pair").unwrap();
        let yes = json!({"ok": true, "say": "Paired with chatq-abcde."}).to_string();
        d.answered("pair", Ok(yes + "\r\n"));
        assert_eq!(d.status, "Paired with chatq-abcde.");
        assert_eq!(row(&d, "dev-pass").value, "");
        assert_eq!(row(&d, "dev-code").value, "");
        assert_eq!(row(&d, "dev-ssid").value, "home net");
    }

    /// Connected and fine is a mark, the address, the battery and the version
    /// in one row, with every figure and the words for it in the tip.
    #[test]
    fn a_connected_device_is_said_in_one_row_of_marks_and_figures() {
        let mut d = Device::new(false);
        d.take(seen(state("up", "")), Utc::now());
        let said = facts(&d);
        assert_eq!(
            (said.icon, said.text.as_str(), said.tone),
            ("wifi", "192.168.0.31", Tone::Ok)
        );
        assert_eq!((said.level, said.detail.as_str()), (Some(80), "v0.1.0"));
        assert_eq!(
            said.tip,
            "Connected over WiFi. Firmware 0.1.0, battery 80 %, signal -52 dBm, 192.168.0.31"
        );
        // over Bluetooth it is the Bluetooth address that is being used
        let mut s = seen(state("up", ""));
        s.state["link"]["carrier"] = json!("ble");
        s.state["link"]["bt"] = json!("AA:BB:CC:DD:EE:FF");
        d.take(s, Utc::now());
        let said = facts(&d);
        assert_eq!(
            (said.icon, said.text.as_str()),
            ("bluetooth", "AA:BB:CC:DD:EE:FF")
        );
        // away: the version alone
        d.take(seen(state("searching", "")), Utc::now());
        let said = facts(&d);
        assert_eq!((said.icon, said.text.as_str(), said.level), ("", "", None));
        assert_eq!(said.detail, "v0.1.0");
    }

    /// The pairing is three numbered steps with their marks; the second is the
    /// one a paired device does differently, and the whole is the tip.
    #[test]
    fn the_pairing_is_three_steps() {
        let of = |d: &Device| {
            let row = d.rows().into_iter().find(|r| r.kind == Kind::Steps);
            let row = row.expect("the steps");
            let steps = row.choices.iter();
            let steps: Vec<(String, String)> =
                steps.map(|c| (c.id.clone(), c.text.clone())).collect();
            (steps, row.tip)
        };
        let step = |mark: &str, text: &str| (mark.to_string(), text.to_string());
        for (d, second, hint) in [
            (
                Device::new(false),
                "2. Its screen shows a 6-digit code; tap the screen for a new one",
                CODE_HINT,
            ),
            (
                paired(0),
                "2. Hold the character, tap PAIR OR ADD WIFI",
                CODE_HINT_PAIRED,
            ),
        ] {
            let (steps, tip) = of(&d);
            assert_eq!(
                steps,
                [
                    step("usb", "1. Plug in USB"),
                    step("tap", second),
                    step("keyboard", "3. Type the 6 digits"),
                ]
            );
            assert_eq!(tip, hint);
        }
    }

    /// A label that is already a word has no mark beside it.
    #[test]
    fn no_labelled_row_has_a_mark() {
        let mut login = Device::new(false);
        let mut s = seen(state("searching", ""));
        s.state["link"]["tried"] = json!([{"at": "other-pc", "why": "login"}]);
        login.take(s, Utc::now());
        for d in [Device::new(false), paired(0), login] {
            for r in d.rows() {
                if matches!(r.kind, Kind::Choice | Kind::Field | Kind::Tick) {
                    assert_eq!((r.icon, &r.sign), ("", &None), "{}", r.text);
                }
            }
        }
    }

    #[test]
    fn a_paired_page_changes_the_wifi_only_with_a_name() {
        let mut d = paired(0);
        d.edit("dev-code", "123456");
        assert!(!row(&d, "dev-wifi").enabled && act(&d, "dev-pair").enabled);
        // pairing again is an icon of Add WiFi's button, live without it
        let wifi = row(&d, "dev-wifi");
        assert_eq!(wifi.acts[0].id, "dev-pair");
        assert_eq!(wifi.acts[0].tip, "Pair again");
        assert!(row(&d, "dev-pass").acts.is_empty());
        assert_eq!(d.press("dev-wifi"), None);
        let mut again = filled(paired(0));
        assert_eq!(again.press("dev-pair").unwrap()["op"], "pair");
        let mut d = filled(d);
        assert_eq!(d.press("dev-wifi").unwrap()["op"], "wifi");
    }

    #[test]
    fn another_address_is_typed_and_saved_by_its_icon() {
        let mut d = paired(0);
        let boxed = row(&d, "dev-addr");
        assert_eq!(
            (boxed.kind, boxed.value.as_str(), boxed.tip.as_str()),
            (
                Kind::Field,
                "",
                format!("Another address to try. {ADDR_HINT}").as_str()
            )
        );
        assert_eq!(boxed.acts.len(), 1);
        let save = act(&d, "dev-addr-save");
        assert_eq!((save.icon, save.tip.as_str()), ("send", "Save"));
        assert!(!save.enabled);
        assert_eq!(d.press("dev-addr-save"), None);
        d.edit("dev-addr", "  ");
        assert!(!act(&d, "dev-addr-save").enabled);
        d.edit("dev-addr", " 192.168.0.31 ");
        assert!(act(&d, "dev-addr-save").enabled);
        // a look at config.json, and a skin picked, keep what is typed
        d.take(seen(state("up", "")), Utc::now());
        d.press("dev-skin:fox").unwrap();
        assert!(!act(&d, "dev-addr-save").enabled, "an op is out");
        let saved = json!({"ok": true, "say": "Saved."}).to_string();
        d.answered("set", Ok(saved.clone()));
        assert_eq!(row(&d, "dev-addr").value, " 192.168.0.31 ");
        let ask = json!({"op": "set", "addr": "192.168.0.31"});
        assert_eq!(d.press("dev-addr-save"), Some(ask.clone()));
        d.answered("set", Ok(json!({"ok": false, "say": "No."}).to_string()));
        assert_eq!(row(&d, "dev-addr").value, " 192.168.0.31 ");
        assert_eq!(d.press("dev-addr-save"), Some(ask));
        d.answered("set", Ok(saved.clone()));
        let mut s = seen(state("up", ""));
        s.addr = "192.168.0.31".into();
        d.take(s, Utc::now());
        assert_eq!(row(&d, "dev-addr").value, "192.168.0.31");
        assert!(!act(&d, "dev-addr-save").enabled);
        // emptied: that is a change too
        d.edit("dev-addr", "");
        assert_eq!(
            d.press("dev-addr-save"),
            Some(json!({"op": "set", "addr": ""}))
        );
    }

    #[test]
    fn a_forwarded_session_says_through_what_and_leaves_the_ip_out() {
        let mut d = Device::new(false);
        let mut s = seen(state("up", ""));
        s.addr = "third-pc, other-pc".into();
        d.take(s.clone(), Utc::now());
        assert!(has(&d, "192.168.0.31") && !has(&d, "through"));
        s.state["link"]["via"] = json!("other-pc");
        d.take(s, Utc::now());
        let said = facts(&d);
        assert_eq!(said.text, "through other-pc");
        assert!(said.tip.ends_with("signal -52 dBm, through other-pc"));
        assert!(!has(&d, "192.168.0.31") && !said.tip.contains("192.168.0.31"));
    }

    #[test]
    fn a_refused_sign_in_is_asked_about_by_computer() {
        let mut d = Device::new(false);
        let mut s = seen(state("searching", ""));
        s.state["link"]["tried"] =
            json!([{"at": "third-pc", "why": "device"}, {"at": "other-pc", "why": "login"}]);
        d.take(s.clone(), at("2026-12-23T10:00:05Z"));
        assert!(has(&d, "third-pc answers, but does not find the device"));
        assert!(has(&d, "other-pc refuses this PC's sign-in"));
        assert!(!d.rows().iter().any(|r| r.id == "dev-login:third-pc"));
        let boxed = row(&d, "dev-login:other-pc");
        assert_eq!(
            (
                boxed.text.as_str(),
                boxed.value.as_str(),
                boxed.tip.as_str()
            ),
            ("Sign-in name on other-pc", "", LOGIN_HINT)
        );
        assert!(!act(&d, "dev-login-save:other-pc").enabled);
        assert_eq!(d.press("dev-login-save:other-pc"), None);
        d.edit("dev-login:other-pc", " me ");
        assert_eq!(
            d.press("dev-login-save:other-pc"),
            Some(json!({"op": "set", "login": {"at": "other-pc", "name": "me"}}))
        );
        d.answered("set", Ok(json!({"ok": true, "say": "Saved."}).to_string()));
        // saved and refused again: the box has what was saved
        s.logins.insert("other-pc".into(), "me".into());
        d.take(s.clone(), at("2026-12-23T10:00:06Z"));
        assert_eq!(row(&d, "dev-login:other-pc").value, "me");
        // connected: none of it
        s.state["link"]["state"] = json!("up");
        d.take(s, at("2026-12-23T10:00:07Z"));
        assert!(!has(&d, "other-pc"));
    }

    #[test]
    fn every_reason_a_computer_gives_has_words() {
        use crate::device::relay::Why::*;
        let other = tried_words("x", Other.word());
        for why in [Name, Away, Closed, Login, Key, Barred, Device, Program] {
            assert_ne!(tried_words("x", why.word()), other, "{why:?}");
        }
    }

    /// What the WiFi boxes mean is their tip, not a line under them.
    #[test]
    fn the_wifi_hint_is_the_tip_of_the_wifi_boxes() {
        for d in [Device::new(false), paired(0)] {
            assert_eq!(row(&d, "dev-ssid").tip, WIFI_HINT);
            assert_eq!(row(&d, "dev-pass").tip, WIFI_HINT);
            assert!(!has(&d, WIFI_HINT));
        }
    }

    #[test]
    fn the_links_state_is_said_in_words() {
        let now = at("2026-12-23T10:00:30Z");
        let mut d = Device::new(false);
        for (link, why, words) in [
            ("up", "", "Connected over WiFi."),
            ("searching", "", "Looking for the device..."),
            ("searching", "blocked", "in the firewall"),
            ("refused", "proof", "Pair again."),
            ("refused", "version", "firmware does not fit"),
        ] {
            d.take(seen(state(link, why)), now);
            if link == "up" {
                assert!(facts(&d).tip.starts_with(words) && !has(&d, words));
                assert_eq!(facts(&d).icon, "wifi");
            } else {
                assert!(has(&d, words), "{link} {why}");
            }
        }
        for (why, words) in [
            ("", "Connected over Bluetooth."),
            (
                "device-wifi:wrong password",
                "does not take the WiFi password",
            ),
            ("device-wifi:no such network", "does not find its WiFi"),
            ("device-wifi:no address", "gives it no address"),
        ] {
            let mut s = state("up", why);
            s["link"]["carrier"] = json!("ble");
            d.take(seen(s), now);
            if why.is_empty() {
                assert!(facts(&d).tip.starts_with(words) && !has(&d, words));
                assert_eq!(facts(&d).icon, "bluetooth");
            } else {
                // something to mend: the words stay on view, and no address
                // stands for them
                assert!(has(&d, words), "{why}");
                assert_eq!((facts(&d).icon, facts(&d).text.as_str()), ("", ""));
            }
        }
        // 61 s of searching
        assert!(d.take(seen(state("searching", "")), at("2026-12-23T10:01:01Z")));
        assert!(has(&d, "not answering"));
        assert!(!d.take(seen(state("searching", "")), at("2026-12-23T10:01:02Z")));
        // a link or an overlay that is gone: device.json is an old one
        let mut s = seen(state("up", ""));
        s.linked = false;
        d.take(s.clone(), now);
        assert!(has(&d, "The link is starting"));
        assert_eq!(
            (facts(&d).level, facts(&d).detail.as_str()),
            (None, "v0.1.0")
        );
        // Send again is greyed, the dropdown beside it is not
        let skin = row(&d, "dev-skin");
        assert!(!skin.acts[0].enabled && skin.enabled);
        assert_eq!(d.press("dev-skin"), None);
        // one that ends at once each time it is started
        d.take(s.clone(), now + chrono::Duration::seconds(DOWN_S + 1));
        assert!(has(&d, "does not stay up"));
        s.overlay = false;
        d.take(s, now);
        assert!(has(&d, "The overlay is not running"));
    }

    #[test]
    fn a_pack_on_its_way_shows_how_far_it_is() {
        let mut d = paired(0);
        let said = |d: &Device| bar(d).map(|r| (r.text, r.level, r.tip));
        assert_eq!(
            said(&d),
            Some(("Fox".into(), Some(43), "Fox: sending, 43 %".into()))
        );
        let mut s = state("up", "");
        s["work"] = json!({"what": "sync", "id": "fox", "sent": 0, "total": 0, "say": ""});
        d.take(seen(s.clone()), Utc::now());
        assert!(has(&d, "Fox: getting it ready..."));
        s["work"]["say"] = json!("Sent.");
        d.take(seen(s), Utc::now());
        assert!(has(&d, "Fox: Sent."));
        // cut off half way: the figures stand still, so they are not shown
        let mut s = state("searching", "");
        s["work"] = json!({"what": "sync", "id": "fox", "sent": 430, "total": 1000, "say": ""});
        d.take(seen(s), Utc::now());
        assert!(!has(&d, "Fox: ") && bar(&d).is_none());
        assert_eq!(d.press("dev-skin"), Some(json!({"op": "sync"})));
    }

    #[test]
    fn a_newer_firmware_is_offered_once_and_followed() {
        let mut d = paired(0);
        let no = |d: &Device| d.rows().iter().all(|r| r.id != "dev-update");
        assert!(no(&d), "it has what this version ships");
        assert_eq!(d.press("dev-update"), None);
        let with = |link: &str, work: Value| {
            let mut s = seen(state(link, ""));
            s.ships = ["0.2.0".into(), "0.2.0".into()];
            s.state["work"] = work;
            s
        };
        let none = json!({"what": "", "id": "", "sent": 0, "total": 0, "say": ""});
        d.take(with("searching", none.clone()), Utc::now());
        assert!(no(&d), "nothing to send it over");
        d.take(with("up", none), Utc::now());
        assert_eq!(row(&d, "dev-update").text, "Update firmware to 0.2.0");
        assert_eq!(d.press("dev-update"), Some(json!({"op": "update"})));
        d.answered("update", Ok(json!({"ok": true, "say": "x"}).to_string()));
        let work = |sent: u64, total: u64, say: &str| json!({"what": "update", "id": "0.2.0", "sent": sent, "total": total, "say": say});
        d.take(with("up", work(0, 0, "")), Utc::now());
        assert!(has(&d, "tap Install") && !row(&d, "dev-update").enabled);
        d.take(with("up", work(1, 4, "")), Utc::now());
        let sent = bar(&d).unwrap();
        assert_eq!(
            (sent.text.as_str(), sent.level, sent.tip.as_str()),
            ("Firmware 0.2.0", Some(25), "Firmware 0.2.0: sending, 25 %")
        );
        d.take(with("up", work(4, 4, "Not installed.")), Utc::now());
        assert!(has(&d, "Firmware 0.2.0: Not installed.") && row(&d, "dev-update").enabled);
        let mut s = with("up", work(4, 4, "Not installed."));
        s.state["link"]["carrier"] = json!("ble");
        d.take(s, Utc::now());
        assert!(has(&d, "over WiFi only") && !row(&d, "dev-update").enabled);
    }

    #[test]
    fn the_other_firmware_is_a_choice_of_a_device_that_says_which_it_runs() {
        let mut d = paired(0);
        let no = |d: &Device| d.rows().iter().all(|r| r.id != "dev-ui");
        assert!(no(&d), "it does not say which it runs");
        let with = |ui: &str, ships: [&str; 2]| {
            let mut s = seen(state("up", ""));
            s.state["device"]["ui"] = json!(ui);
            s.ships = ships.map(String::from);
            s
        };
        for ships in [["0.1.0", ""], ["", "0.1.0"], ["0.0.9", "0.0.9"]] {
            d.take(with("character", ships), Utc::now());
            assert!(no(&d), "{ships:?}");
        }
        let mut away = with("character", ["0.1.0", "0.1.0"]);
        away.state["link"]["state"] = json!("searching");
        d.take(away, Utc::now());
        assert!(no(&d), "nothing to send it over");
        d.take(with("character", ["0.1.0", "0.1.0"]), Utc::now());
        assert_eq!(row(&d, "dev-ui").shown(), "Character");
        assert_eq!(d.press("dev-ui:character"), None, "it runs that");
        let panel = json!({"op": "update", "ui": "panel"});
        assert_eq!(d.press("dev-ui:panel"), Some(panel));
        d.answered("update", Ok(json!({"ok": true, "say": "x"}).to_string()));
        assert_eq!(row(&d, "dev-ui").shown(), "Character", "until it runs it");
        // one at a time, and not over Bluetooth
        let mut s = with("panel", ["0.2.0", "0.1.0"]);
        s.state["work"] =
            json!({"what": "update", "id": "0.2.0", "sent": 0, "total": 0, "say": ""});
        d.take(s, Utc::now());
        assert!(!row(&d, "dev-ui").enabled);
        assert_eq!(d.press("dev-ui:character"), None);
        let mut s = with("panel", ["0.2.0", "0.1.0"]);
        s.state["link"]["carrier"] = json!("ble");
        d.take(s, Utc::now());
        assert!(!row(&d, "dev-ui").enabled && has(&d, "over WiFi only"));
        // the update is of the firmware it runs
        assert!(d.rows().iter().all(|r| r.id != "dev-update"));
        d.take(with("panel", ["0.1.0", "0.2.0"]), Utc::now());
        assert_eq!(row(&d, "dev-update").text, "Update firmware to 0.2.0");
    }

    #[test]
    fn a_skin_or_a_rest_time_picked_is_set_and_shown_at_once() {
        let mut d = paired(0);
        assert_eq!(row(&d, "dev-skin").shown(), "The overlay's skin");
        assert_eq!(d.press("dev-skin:follow"), None, "it is that already");
        assert_eq!(d.press("dev-skin:nope"), None);
        assert_eq!(
            d.press("dev-skin:fox"),
            Some(json!({"op": "set", "skin": "fox"}))
        );
        // a look at config.json before the op has saved
        d.take(seen(state("up", "")), Utc::now());
        assert_eq!(row(&d, "dev-skin").shown(), "Fox");
        d.answered("set", Ok(json!({"ok": true, "say": "Saved."}).to_string()));
        for level in ["off", ""] {
            let id = format!("dev-chatter:{level}");
            assert_eq!(d.press(&id), Some(json!({"op": "set", "chatter": level})));
            d.answered("set", Ok(json!({"ok": true, "say": "Saved."}).to_string()));
        }
        assert_eq!(d.press("dev-rest:0"), Some(json!({"op": "set", "rest": 0})));
        d.answered("set", Ok(r#"{"ok": true, "say": ""}"#.into()));
        let ble = json!({"op": "set", "carrier": "ble"});
        assert_eq!(d.press("dev-carrier:ble"), Some(ble));
        d.answered("set", Ok(json!({"ok": true, "say": "Saved."}).to_string()));
        // values from config.json that the page does not offer
        let mut s = seen(Value::Null);
        (s.skin, s.rest) = ("gone".into(), 45);
        d.take(s, Utc::now());
        assert!(row(&d, "dev-skin").shown().starts_with("gone (not found"));
        assert!(
            row(&d, "dev-rest")
                .choices
                .iter()
                .any(|c| c.on && c.text == "45 min")
        );
    }

    #[test]
    fn forget_is_asked_about_first() {
        let mut d = paired(0);
        // the bin is by the device's name, and no section asks until it is
        // pressed
        let head = d.rows().remove(0);
        assert_eq!(head.text, "chatq-abcde");
        assert_eq!(
            (head.acts[0].id.as_str(), head.acts[0].icon),
            ("dev-forget", "bin")
        );
        assert_eq!(head.acts[0].tip, "Forget this device...");
        let asks = |d: &Device| d.rows().iter().any(|r| r.id == "dev-forget-yes");
        assert!(!asks(&d));
        assert_eq!(d.press("dev-forget-yes"), None);
        assert_eq!(d.press("dev-forget"), None);
        assert!(has(&d, "Forget chatq-abcde?") && asks(&d));
        // under the name and what the link says, above all else of the page
        let rows = d.rows();
        let at = |id: &str| rows.iter().position(|r| r.id == id).unwrap();
        let yes = at("dev-forget-yes");
        assert_eq!(
            rows[yes - 1].text,
            "Forget chatq-abcde? It shows no chats until it is paired again."
        );
        assert!(
            rows[1..yes - 1]
                .iter()
                .all(|r| matches!(r.kind, Kind::Text | Kind::Facts) && r.acts.is_empty())
        );
        assert!(yes < at("dev-skin") && yes <= 4, "{yes}");
        let keep = act(&d, "dev-forget-no");
        assert_eq!((keep.icon, keep.tip.as_str()), ("close", "Keep it"));
        assert_eq!(row(&d, "dev-forget-yes").text, "Forget");
        d.press("dev-forget-no");
        assert!(!has(&d, "Forget chatq-abcde?") && !asks(&d));
        d.press("dev-forget");
        assert_eq!(d.press("dev-forget-yes"), Some(json!({"op": "forget"})));
    }

    #[test]
    fn the_cable_check_says_what_it_found() {
        let mut d = paired(0);
        let mut ask = |v: Value| {
            assert_eq!(d.press("dev-check"), Some(json!({"op": "status"})));
            d.answered("status", Ok(v.to_string()));
            d.status.clone()
        };
        let found = json!({"ok": true, "say": "Paired with chatq-abcde.",
            "usb": {"port": "COM7", "fw": "0.1.0", "paired": false}, "usbSay": ""});
        assert_eq!(
            ask(found),
            "The device answers on COM7, firmware 0.1.0. It is not paired any more: pair again."
        );
        let none = json!({"ok": true, "say": "Paired with chatq-abcde.", "usb": null,
            "usbSay": "No desk device answers on a USB port. Plug it in and try again."});
        assert!(ask(none).starts_with("No desk device answers"));
        let old = json!({"ok": true, "say": "", "usb": {"port": "COM7", "fw": "0.2.0",
            "proto": PROTO + 1, "paired": true}, "usbSay": ""});
        assert!(ask(old).ends_with("update it over USB."));
        d.take(seen(state("refused", "proof")), Utc::now());
        d.press("dev-check");
        let paired = json!({"ok": true, "say": "", "usb": {"port": "COM7", "fw": "0.1.0",
            "proto": PROTO, "paired": true}, "usbSay": ""});
        d.answered("status", Ok(paired.to_string()));
        assert!(d.status.ends_with("pair again."), "{}", d.status);
        d.press("dev-check");
        d.answered("status", Ok(String::new()));
        assert!(d.status.contains("device.log"));
        d.press("dev-check");
        d.answered("status", Err("no such file".into()));
        assert!(d.status.ends_with("no such file"));
    }

    #[test]
    fn a_panel_only_build_offers_no_skin() {
        let mut d = Device::new(true);
        d.take(seen(state("up", "")), Utc::now());
        assert!(d.rows().iter().all(|r| r.id != "dev-skin"));
        assert_eq!(row(&d, "dev-rest").choices.len(), RESTS.len());
    }

    #[test]
    fn the_page_reads_config_json_and_never_the_keys() {
        let data = crate::maint::scratch("settings-device", "read").join("data");
        std::fs::create_dir_all(&data).unwrap();
        let none = read(&data, Vec::new(), Default::default(), &Seen::default());
        assert_eq!((none.paired, none.rest), (false, 10));
        let cfg = json!({"device": {"on": true, "id": "abcdefghij", "name": "chatq-abcde",
            "key": {"value": "5ec2e7", "protected": true}, "skin": "fox", "rest": 0,
            "addr": "192.168.0.31"}});
        std::fs::write(data.join("config.json"), cfg.to_string()).unwrap();
        let s = read(&data, Vec::new(), Default::default(), &none);
        assert!(s.paired && !s.linked && !s.overlay);
        assert_eq!((s.skin.as_str(), s.rest), ("fox", 0));
        assert_eq!((s.addr.as_str(), none.addr.as_str()), ("192.168.0.31", ""));
        assert!(!format!("{s:?}").contains("5ec2e7"));

        // one that does not read keeps the page as it was, then says so
        std::fs::write(data.join("config.json"), "{\"device\": ").unwrap();
        let bad = read(&data, Vec::new(), Default::default(), &s);
        assert!(bad.unreadable && bad.paired);
        let (mut d, t) = (Device::new(false), at("2026-12-23T10:00:00Z"));
        d.take(bad.clone(), t);
        assert!(!has(&d, "cannot be read"));
        d.take(bad, t + chrono::Duration::seconds(BAD_S + 1));
        assert!(has(&d, "cannot be read"));
        d.take(s, t + chrono::Duration::seconds(BAD_S + 2));
        assert!(!has(&d, "cannot be read"));
    }
}
