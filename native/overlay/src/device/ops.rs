// `chatq-overlay.exe --device-op <data>` (docs/desk-device-spec.md 5.4, 7.2,
// 7.3): one JSON object on stdin, one JSON line on stdout, then exit. Setup is
// done by these ops, so M7's window holds no logic of its own.
//
// The ops that talk to the device (`status`, `probe`, `pair`, `wifi`) use the
// cable (usb.rs), its own channel with no session; `set` and `forget` change
// config.json and ask a running link for the rest, and `sync` and `update` only
// ask it (req.rs).
//
// Secrets: the WiFi password comes in on stdin and the keys are made here.
// None is an argument, is logged, is answered, or is written to any file but
// config.json (the keys, DPAPI). Nor is a `hello`'s salt or check: the 6-digit
// code could be worked out from them.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chatq_core::time::{Flavour, Zone};
use chatq_core::wire::{b64url_decode, b64url_encode};
use chatq_overlay_collect::actions::{ActEnv, with_config};
use chatq_overlay_collect::paths::OverlayPaths;
use chrono::{SecondsFormat, Utc};
use serde_json::{Map, Value, json};
use zeroize::Zeroizing;

use super::update::Ui;
use super::usb::{Cable, Ports, Usb};
use super::{act, addr, config, link, relay, req, update};

/// The cable's protocol number this PC speaks.
pub(crate) const PROTO: i64 = 1;
/// The longest stdin that is read.
const INPUT_MAX: u64 = 64 * 1024;

#[derive(Clone, Copy)]
pub struct Waits {
    /// a port's answer to `hello`
    pub hello: Duration,
    /// the tap: the device's prompt stands 60 s
    pub prompt: Duration,
    /// the link to take a `forget` request
    pub forget: Duration,
}

impl Waits {
    pub const REAL: Waits = Waits {
        hello: Duration::from_millis(300),
        prompt: Duration::from_secs(65),
        forget: Duration::from_secs(5),
    };
}

pub struct Env<'a> {
    pub paths: OverlayPaths,
    pub fl: Flavour,
    pub ports: &'a dyn Ports,
    pub waits: Waits,
    /// this PC's name, as the device's prompt says it
    pub host: String,
    /// where the firmware this version ships is
    pub firmware: PathBuf,
    pub log: &'a dyn Fn(&str),
}

/// Why an op did not do what was asked: spec 5.4's codes, and two more for
/// what that table has no word for (`usage`, `save`).
enum Fail {
    NoDevice,
    TwoDevices,
    Code,
    NoCode,
    Declined,
    Timeout,
    Busy,
    NotPaired,
    NoLink,
    Port,
    OldFirmware,
    /// this version came without a firmware
    NoImage,
    /// this PC could not keep what it had to keep; the text is no secret
    Save(String),
    Usage(&'static str),
}

impl Fail {
    fn code(&self) -> &'static str {
        match self {
            Fail::NoDevice => "no-device",
            Fail::TwoDevices => "two-devices",
            Fail::Code => "code",
            Fail::NoCode => "no-code",
            Fail::Declined => "declined",
            Fail::Timeout => "timeout",
            Fail::Busy => "busy",
            Fail::NotPaired => "not-paired",
            Fail::NoLink => "no-link",
            Fail::Port => "port",
            Fail::OldFirmware => "old-firmware",
            Fail::NoImage => "no-image",
            Fail::Save(_) => "save",
            Fail::Usage(_) => "usage",
        }
    }

    fn say(&self) -> String {
        match self {
            Fail::NoDevice => {
                "No desk device answers on a USB port. Plug it in and try again.".into()
            }
            Fail::TwoDevices => "More than one desk device is plugged in. Leave one.".into(),
            Fail::Code => "That is not the code on the device.".into(),
            // an unpaired device has no Settings, only its Pair screen
            Fail::NoCode => "Tap the device for a new code, or open Settings, Pair or WiFi.".into(),
            Fail::Declined => "The pairing was declined on the device.".into(),
            Fail::Timeout => "Nobody tapped the device within 60 seconds.".into(),
            // the device says busy for its one prompt a minute too
            Fail::Busy => {
                "The device is not ready for another request. Wait a minute and try again.".into()
            }
            Fail::NotPaired => "No desk device is paired.".into(),
            Fail::NoLink => "The overlay is not running, so nothing can be sent now.".into(),
            Fail::Port => "The device's USB port is in use by another program.".into(),
            Fail::OldFirmware => {
                "The device's firmware is too old for this version. Update it over USB.".into()
            }
            Fail::NoImage => "This version ships no firmware for the device.".into(),
            Fail::Usage(say) => (*say).into(),
            Fail::Save(why) => format!("This PC could not save it: {why}"),
        }
    }

    /// 1 refused, 4 cancelled at the device, 64 usage.
    fn exit(&self) -> i32 {
        match self {
            Fail::Declined => 4,
            Fail::Usage(_) => 64,
            _ => 1,
        }
    }

    fn outcome(&self) -> &'static str {
        match self {
            Fail::Declined => "cancelled",
            Fail::Usage(_) => "usage",
            _ => "refused",
        }
    }
}

struct Done {
    say: String,
    /// `done`, or `queued` for what the link is left to do
    outcome: &'static str,
    /// the op's own fields of the answer, an object
    more: Value,
}

impl Done {
    fn new(say: impl Into<String>, more: Value) -> Result<Done, Fail> {
        Ok(Done {
            say: say.into(),
            outcome: "done",
            more,
        })
    }
}

/// The process: the exit code.
pub fn main(data: String) -> i32 {
    let paths = OverlayPaths::from_data(&data);
    // the link's own log; one that will not open loses its lines, not the op
    let _ = crate::selflog::begin(paths.device_log(), "--device-op");
    let mut input = Zeroizing::new(String::new());
    let _ = std::io::stdin().take(INPUT_MAX).read_to_string(&mut input);
    let env = Env {
        paths,
        fl: Flavour::Desktop,
        ports: &Usb,
        waits: Waits::REAL,
        host: link::host_name(),
        firmware: update::folder(),
        log: &crate::selflog::line,
    };
    let (answer, code) = handle(&env, &input);
    let _ = writeln!(std::io::stdout(), "{answer}");
    code
}

/// One op: the answer and the exit code.
pub fn handle(env: &Env, input: &str) -> (Value, i32) {
    let ask: Value =
        serde_json::from_str(input.trim_start_matches('\u{feff}')).unwrap_or(Value::Null);
    let known = [
        "status", "probe", "pair", "wifi", "set", "forget", "sync", "update",
    ];
    let op = known
        .into_iter()
        .find(|k| ask["op"].as_str() == Some(*k))
        .unwrap_or("");
    let done = match op {
        "status" => status(env),
        "probe" => probe(env),
        "pair" => pair(env, &ask),
        "wifi" => wifi(env, &ask),
        "set" => set(env, &ask),
        "forget" => forget(env),
        "sync" => sync(env, &ask),
        "update" => send_update(env, &ask),
        _ => Err(Fail::Usage(
            "Give one JSON object with an op on standard input.",
        )),
    };
    let (ok, outcome, code, say, more, exit) = match done {
        Ok(d) => (true, d.outcome, "", d.say, d.more, 0),
        Err(f) => (false, f.outcome(), f.code(), f.say(), Value::Null, f.exit()),
    };
    (env.log)(&format!("op {op}: {outcome} {code}"));
    let mut answer = json!({"ok": ok, "op": op, "outcome": outcome, "code": code, "say": say});
    if let (Some(a), Value::Object(more)) = (answer.as_object_mut(), more) {
        a.extend(more);
    }
    (answer, exit)
}

// ---- the cable

/// The one device that answered `hello`, its port still open.
struct Found {
    cable: Cable,
    port: String,
    fw: String,
    proto: i64,
    paired: bool,
    /// the salt and the check of the code on its screen, when one is live
    salted: Option<(Vec<u8>, Vec<u8>)>,
}

fn find(env: &Env) -> Result<Found, Fail> {
    let mut found = Vec::new();
    let mut held = false;
    for port in env.ports.list() {
        let line = match env.ports.open(&port) {
            Ok(l) => l,
            // unplugged since the list
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                // a port that would not be set up reads as held: the log tells
                (env.log)(&format!("{port}: not opened: {e}"));
                held = true;
                continue;
            }
        };
        let mut cable = Cable::new(line);
        if cable.send(&json!({"t": "hello"})).is_err() {
            continue;
        }
        let hello = |v: &Value| v["t"] == "hello" && v["fw"].is_string();
        let Ok(Some(v)) = cable.reply(hello, env.waits.hello) else {
            continue;
        };
        let bytes = |k: &str, n: usize| {
            v[k].as_str()
                .and_then(b64url_decode)
                .filter(|b| b.len() == n)
        };
        found.push(Found {
            port,
            fw: super::snap::cut(v["fw"].as_str().unwrap_or_default(), 32),
            proto: v["proto"].as_i64().unwrap_or(0),
            paired: v["paired"] == true,
            salted: bytes("salt", 16).zip(bytes("check", 32)),
            cable,
        });
    }
    match found.len() {
        0 if held => Err(Fail::Port),
        0 => Err(Fail::NoDevice),
        1 => Ok(found.remove(0)),
        _ => Err(Fail::TwoDevices),
    }
}

/// The device of this protocol, with a code on its screen.
fn find_ready(env: &Env) -> Result<Found, Fail> {
    let found = find(env)?;
    if found.proto != PROTO {
        return Err(Fail::OldFirmware);
    }
    if found.salted.is_none() {
        return Err(Fail::NoCode);
    }
    Ok(found)
}

/// Whether `code` is the one the `hello` was salted for: the keys and the WiFi
/// password go only to the device whose screen the user read.
fn check_code(found: &Found, code: &str) -> Result<(), Fail> {
    let (salt, check) = found.salted.as_ref().ok_or(Fail::NoCode)?;
    let mut both = salt.clone();
    both.extend_from_slice(code.as_bytes());
    let want: String = check.iter().map(|b| format!("{b:02x}")).collect();
    let six = code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit());
    if six && chatq_core::fsx::sha256_hex(&both) == want {
        Ok(())
    } else {
        Err(Fail::Code)
    }
}

/// `body` sent and the tap waited for: `yes` says the reply that accepts it.
/// The log names what happened and nothing that was sent.
fn ask_tap(
    env: &Env,
    cable: &mut Cable,
    what: &str,
    body: &Value,
    yes: impl Fn(&Value) -> bool,
) -> Result<(), Fail> {
    cable.send(body).map_err(|_| Fail::NoDevice)?;
    (env.log)(&format!("{what}: sent"));
    let verdict = |v: &Value| v["t"] == "declined" || v["t"] == "refused" || yes(v);
    let v = cable
        .reply(verdict, env.waits.prompt)
        .map_err(|_| Fail::NoDevice)?
        .ok_or(Fail::Timeout)?;
    match v["t"].as_str() {
        Some("declined") => {
            (env.log)(&format!("{what}: declined"));
            Err(Fail::Declined)
        }
        Some("refused") => Err(match v["why"].as_str() {
            Some("code") => Fail::Code,
            Some("no-code") => Fail::NoCode,
            Some("busy") => Fail::Busy,
            _ => Fail::Declined,
        }),
        _ => {
            (env.log)(&format!("{what}: accepted"));
            Ok(())
        }
    }
}

// ---- what comes in

fn text<'a>(ask: &'a Value, key: &str, missing: &'static str) -> Result<&'a str, Fail> {
    ask[key].as_str().ok_or(Fail::Usage(missing))
}

/// The WiFi name and password, each empty when not given, within what WiFi
/// itself allows (and so within a line of the cable).
fn wifi_of(ask: &Value) -> Result<(&str, &str), Fail> {
    let of = |k: &str| match &ask[k] {
        Value::Null => Ok(""),
        v => v
            .as_str()
            .ok_or(Fail::Usage("The WiFi name and password are texts.")),
    };
    let (ssid, pass) = (of("ssid")?, of("pass")?);
    if ssid.len() > 32 || pass.len() > 64 {
        return Err(Fail::Usage("The WiFi name or password is too long."));
    }
    Ok((ssid, pass))
}

// ---- config.json and the link

fn device_block(env: &Env) -> Value {
    chatq_core::fsx::read_json(&env.paths.core.config(), env.fl)
        .map(|mut c| c["device"].take())
        .unwrap_or(Value::Null)
}

/// The `device` block changed under the config lock, the rest as it was.
fn edit_block(env: &Env, change: impl FnOnce(&mut Map<String, Value>)) -> Result<(), Fail> {
    let acting = ActEnv::new(env.paths.core.clone(), env.fl, Zone::Local);
    with_config(&acting, |cfg| {
        let slot = cfg.entry("device").or_insert(Value::Null);
        let mut block = match slot.take() {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        change(&mut block);
        *slot = Value::Object(block);
        Ok(())
    })
    .map_err(Fail::Save)
}

/// Whether config.json reads as a save needs it, nothing written: the change
/// is turned down, so [with_config] stops before its write.
fn check_config(env: &Env) -> Result<(), Fail> {
    let acting = ActEnv::new(env.paths.core.clone(), env.fl, Zone::Local);
    let mut read = false;
    match with_config(&acting, |_| {
        read = true;
        Err(String::new())
    }) {
        Err(why) if !read => Err(Fail::Save(why)),
        _ => Ok(()),
    }
}

/// The host is told to read the block again.
fn reload(env: &Env) {
    let line = act::stamped(Utc::now().timestamp_millis(), "reload");
    if let Err(e) = act::write(&env.paths, &line) {
        (env.log)(&format!("the reload was not written: {e}"));
    }
}

/// Whether a link runs: it holds its lock for its whole life. device.json's
/// age cannot say, as it is written only when something changes.
fn linked(env: &Env) -> bool {
    chatq_core::fsx::lock_held(&env.paths.device_lock())
}

// ---- the ops

fn status(env: &Env) -> Result<Done, Fail> {
    let block = device_block(env);
    let paired = block["id"].is_string() && block["key"].is_object();
    let (usb, usb_code, usb_say) = match find(env) {
        Ok(f) => (
            json!({"port": f.port, "fw": f.fw, "proto": f.proto, "paired": f.paired}),
            "",
            String::new(),
        ),
        Err(f) => (Value::Null, f.code(), f.say()),
    };
    let say = match block["name"].as_str() {
        Some(name) if paired => format!("Paired with {name}."),
        _ => "No desk device is paired.".to_string(),
    };
    Done::new(
        say,
        json!({
            "paired": paired,
            "id": block["id"].as_str().unwrap_or_default(),
            "name": block["name"].as_str().unwrap_or_default(),
            "running": linked(env),
            "state": chatq_core::fsx::read_json(&env.paths.device_json(), env.fl),
            "usb": usb,
            "usbCode": usb_code,
            "usbSay": usb_say,
        }),
    )
}

fn probe(env: &Env) -> Result<Done, Fail> {
    let f = find_ready(env)?;
    Done::new(
        "Type the code shown on the device.",
        json!({"port": f.port, "fw": f.fw, "paired": f.paired}),
    )
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, Fail> {
    let mut b = Zeroizing::new([0u8; N]);
    getrandom::fill(b.as_mut()).map_err(|_| Fail::Save("Windows gave no random bytes".into()))?;
    Ok(b)
}

/// 10 characters of `[a-z2-7]`, each of 32 equally likely.
fn new_id() -> Result<String, Fail> {
    const SET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    Ok(random::<10>()?
        .iter()
        .map(|b| char::from(SET[usize::from(b & 31)]))
        .collect())
}

/// A new 32-byte key as its b64url text, and that text sealed for config.json.
fn new_key() -> Result<(Zeroizing<String>, Value), Fail> {
    let text = Zeroizing::new(b64url_encode(random::<32>()?.as_ref()));
    let sealed = chatq_core::secret::protect(&text)
        .ok_or_else(|| Fail::Save("Windows would not protect the key".into()))?;
    Ok((text, json!({"value": sealed, "protected": true})))
}

fn pair(env: &Env, ask: &Value) -> Result<Done, Fail> {
    let code = text(ask, "code", "pair needs the code on the device.")?;
    let (ssid, pass) = wifi_of(ask)?;
    let mut found = find_ready(env)?;
    check_code(&found, code)?;
    // before the tap: a device that takes new keys drops its old pairing
    check_config(env)?;
    let id = new_id()?;
    // sealed before anything is sent, so a PC that cannot keep them sends none
    let (key, key_sealed) = new_key()?;
    let (answer_key, answer_sealed) = new_key()?;
    let body = json!({
        "t": "pair", "code": code, "id": id, "key": key.as_str(), "akey": answer_key.as_str(),
        "host": env.host, "ssid": ssid, "pass": pass, "utc": Utc::now().timestamp_millis(),
    });
    // the id is held to the one just sent: a late answer to an earlier try,
    // whose keys are gone, saves nothing
    let yes = |v: &Value| v["t"] == "paired" && v["id"] == id.as_str();
    ask_tap(env, &mut found.cable, "pair", &body, yes)?;
    let name = format!("chatq-{}", &id[..5]);
    edit_block(env, |d| {
        d.insert("on".into(), json!(true));
        d.insert("id".into(), json!(id));
        d.insert("key".into(), key_sealed);
        d.insert("answerKey".into(), answer_sealed);
        d.insert("name".into(), json!(name));
        d.insert(
            "pairedAt".into(),
            json!(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)),
        );
    })?;
    reload(env);
    Done::new(format!("Paired with {name}."), json!({ "name": name }))
}

fn wifi(env: &Env, ask: &Value) -> Result<Done, Fail> {
    let code = text(ask, "code", "wifi needs the code on the device.")?;
    let (ssid, pass) = wifi_of(ask)?;
    if ssid.is_empty() {
        return Err(Fail::Usage("wifi needs the WiFi name."));
    }
    let mut found = find_ready(env)?;
    check_code(&found, code)?;
    let body = json!({"t": "wifi", "code": code, "ssid": ssid, "pass": pass});
    ask_tap(env, &mut found.cable, "wifi", &body, |v| {
        v["t"] == "wifi-ok"
    })?;
    Done::new("The device has the new WiFi settings.", json!({}))
}

/// One key of `set`, checked: the value to keep, or None to remove the key.
fn setting(key: &str, v: &Value) -> Result<Option<Value>, Fail> {
    let word = |of: &[&str]| v.as_str().is_some_and(|s| of.contains(&s));
    let ok = match key {
        "carrier" => word(&["auto", "wifi", "ble"]),
        "skin" => v
            .as_str()
            .is_some_and(|s| s == "follow" || config::valid_skin(s)),
        // absent means the overlay's own level
        "chatter" if v.is_null() || v.as_str() == Some("") => return Ok(None),
        "chatter" => word(&["normal", "low", "off"]),
        "rest" => v.as_i64().is_some_and(|r| (0..=120).contains(&r)),
        "addr" => return other_address(v),
        _ => {
            return Err(Fail::Usage(
                "set takes carrier, skin, chatter, rest, addr and login.",
            ));
        }
    };
    if ok {
        Ok(Some(v.clone()))
    } else {
        Err(Fail::Usage("That is not a value this setting takes."))
    }
}

/// `addr` of `set`: kept in its normal form; null or empty removes it.
fn other_address(v: &Value) -> Result<Option<Value>, Fail> {
    if v.is_null() {
        return Ok(None);
    }
    match v.as_str().and_then(addr::OtherAddr::list) {
        Some(all) if all.is_empty() => Ok(None),
        Some(all) => Ok(Some(json!(addr::OtherAddr::text(&all)))),
        None => Err(Fail::Usage(
            "Each has to be an address of a home or office network, or a Tailscale name or address: four at most, with commas between.",
        )),
    }
}

/// `login` of `set`, `{"at", "name"}`: the computer in the form `addr` keeps it
/// in, and the user's name there, empty to forget it.
fn login(v: &Value) -> Result<(String, String), Fail> {
    let at = v["at"].as_str().and_then(addr::OtherAddr::parse);
    let name = v["name"].as_str().map(str::trim);
    match (at, name) {
        (Some(at), Some(name)) if name.is_empty() || relay::valid_login(name) => {
            Ok((at.to_string(), name.to_string()))
        }
        _ => Err(Fail::Usage("That is not a name SSH can sign in with.")),
    }
}

fn set(env: &Env, ask: &Value) -> Result<Done, Fail> {
    let mut changes = Vec::new();
    let mut signs_in = None;
    for (k, v) in ask.as_object().into_iter().flatten() {
        match k.as_str() {
            "op" => {}
            "login" => signs_in = Some(login(v)?),
            _ => changes.push((k.clone(), setting(k, v)?)),
        }
    }
    if changes.is_empty() && signs_in.is_none() {
        return Err(Fail::Usage(
            "set takes carrier, skin, chatter, rest, addr and login.",
        ));
    }
    edit_block(env, |d| {
        for (k, v) in changes {
            match v {
                Some(v) => d.insert(k, v),
                None => d.remove(&k),
            };
        }
        if let Some((at, name)) = signs_in {
            let mut all = match d.remove("logins") {
                Some(Value::Object(m)) => m,
                _ => Map::new(),
            };
            all.remove(&at);
            if !name.is_empty() {
                all.insert(at, json!(name));
            }
            if !all.is_empty() {
                d.insert("logins".into(), Value::Object(all));
            }
        }
    })?;
    let told = linked(env) && req::put(&env.paths, "set").is_ok();
    reload(env);
    let say = if told {
        "Saved."
    } else {
        "Saved. No device link is running, so it applies when one starts."
    };
    Done::new(say, json!({ "linked": told }))
}

/// `sync`: a request for the link, answered at once. device.json's `work` says
/// what comes of it.
fn sync(env: &Env, ask: &Value) -> Result<Done, Fail> {
    let id = match &ask["id"] {
        Value::Null => "",
        Value::String(s) if config::valid_skin(s) => s,
        _ => return Err(Fail::Usage("sync takes the id of a skin, or none.")),
    };
    if !linked(env) {
        return Err(Fail::NoLink);
    }
    req::put_sync(&env.paths, id).map_err(|e| Fail::Save(e.to_string()))?;
    Ok(Done {
        say: "The skin goes to the device when it is connected.".into(),
        outcome: "queued",
        more: Value::Null,
    })
}

/// `update`: the same, for a firmware this version ships: the `ui` one, or with
/// none the one the device runs. The question goes up on the device, so one at
/// a time.
fn send_update(env: &Env, ask: &Value) -> Result<Done, Fail> {
    let ui = match &ask["ui"] {
        Value::Null => {
            let state = chatq_core::fsx::read_json(&env.paths.device_json(), env.fl);
            let ui = state.and_then(|s| Ui::of(s["device"]["ui"].as_str()?));
            ui.unwrap_or_default()
        }
        v => v.as_str().and_then(Ui::of).ok_or(Fail::Usage(
            "update takes the ui character or panel, or none.",
        ))?,
    };
    let block = device_block(env);
    if block["id"].is_null() || block["key"].is_null() {
        return Err(Fail::NotPaired);
    }
    let fw = update::shipped(&env.firmware, ui).ok_or(Fail::NoImage)?;
    if !linked(env) {
        return Err(Fail::NoLink);
    }
    if req::pending(&env.paths).iter().any(|r| r.op == "update") {
        return Err(Fail::Busy);
    }
    req::put_update(&env.paths, ui).map_err(|e| Fail::Save(e.to_string()))?;
    Ok(Done {
        say: "When the device asks, tap Install on it within 60 seconds.".into(),
        outcome: "queued",
        more: json!({ "fw": fw, "ui": ui.word() }),
    })
}

/// A `forget` request left and waited for: true when the link says the device
/// was told (spec 7.3 step 1).
fn tell_forget(env: &Env) -> bool {
    let request = match req::put(&env.paths, "forget") {
        Ok(r) => r,
        Err(e) => {
            (env.log)(&format!("the forget request was not written: {e}"));
            return false;
        }
    };
    let until = Instant::now() + env.waits.forget;
    while request.path.exists() {
        if Instant::now() >= until {
            req::done(&request.path);
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let state = chatq_core::fsx::read_json(&env.paths.device_json(), env.fl);
    state.is_some_and(|s| s["work"]["id"] == request.stem.as_str() && s["work"]["say"] == "told")
}

fn forget(env: &Env) -> Result<Done, Fail> {
    let block = device_block(env);
    if block["id"].is_null() && block["key"].is_null() {
        return Err(Fail::NotPaired);
    }
    // the device is told first, while the link still has the key
    let told = linked(env) && tell_forget(env);
    edit_block(env, |d| {
        // carrier, skin, chatter and rest stay; addr is this device's own
        for k in [
            "id",
            "key",
            "answerKey",
            "name",
            "pairedAt",
            "addr",
            "logins",
        ] {
            d.remove(k);
        }
        d.insert("on".into(), json!(false));
    })?;
    reload(env);
    let say = if told {
        "Forgotten."
    } else {
        "Forgotten here. The device was not reachable: use Forget this PC in its Settings."
    };
    Done::new(say, json!({ "told": told }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::fake::{Board, FakeCable, Verdict};
    use crate::device::testkit;
    use std::cell::RefCell;

    const PASS: &str = "correct-horse-battery";

    fn paths(test: &str) -> OverlayPaths {
        let data = testkit::data_dir(&format!("ops-{test}"));
        OverlayPaths::from_data(&data.to_string_lossy())
    }

    /// One op over `cable`: the answer, the exit code and the log.
    fn run(paths: &OverlayPaths, cable: &FakeCable, ask: Value) -> (Value, i32, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let sink = |l: &str| log.borrow_mut().push(l.to_string());
        let env = Env {
            paths: paths.clone(),
            fl: Flavour::Desktop,
            ports: cable,
            waits: Waits {
                hello: Duration::from_millis(100),
                prompt: Duration::from_millis(200),
                forget: Duration::from_millis(200),
            },
            host: "TESTPC".into(),
            firmware: paths.data().join("fw"),
            log: &sink,
        };
        let (answer, exit) = handle(&env, &ask.to_string());
        (answer, exit, log.into_inner())
    }

    fn config(paths: &OverlayPaths) -> Option<String> {
        std::fs::read_to_string(paths.core.config()).ok()
    }

    fn block(paths: &OverlayPaths) -> Value {
        config(paths)
            .map(|t| serde_json::from_str::<Value>(&t).unwrap()["device"].take())
            .unwrap_or(Value::Null)
    }

    fn cmd(paths: &OverlayPaths) -> String {
        std::fs::read_to_string(paths.cmd()).unwrap_or_default()
    }

    fn write_config(paths: &OverlayPaths, v: Value) {
        std::fs::write(paths.core.config(), v.to_string()).unwrap();
    }

    fn pair_ask(code: &str) -> Value {
        json!({"op": "pair", "code": code, "ssid": "home", "pass": PASS})
    }

    fn open(secret: &Value) -> String {
        chatq_core::secret::unprotect(Some(secret))
            .expect("opens")
            .to_string()
    }

    #[test]
    fn probe_finds_the_one_device_past_its_boot_log() {
        let p = paths("probe");
        let cable = FakeCable::one(Board::new("123456"));
        let (a, exit, log) = run(&p, &cable, json!({"op": "probe"}));
        assert_eq!(exit, 0);
        assert_eq!(
            a,
            json!({"ok": true, "op": "probe", "outcome": "done", "code": "",
                   "say": "Type the code shown on the device.",
                   "port": "COM7", "fw": "0.1.0", "paired": false})
        );
        assert_eq!(cable.said(), [r#"CQ1 {"t":"hello"}"#]);
        // the salt and the check give the code away: neither is said or logged
        for secret in ["salt", "check", "123456"] {
            assert!(!a.to_string().contains(secret), "{secret}");
            assert!(!log.join("\n").contains(secret), "{secret}");
        }
        assert_eq!(config(&p), None);
    }

    #[test]
    fn every_way_of_finding_nothing_has_its_code() {
        let p = paths("find");
        let mut two = FakeCable::one(Board::new("123456"));
        two.add("COM8", Board::new("654321"));
        let mut held = FakeCable::default();
        held.hold("COM7");
        let mute = FakeCable::one(Board {
            mute: true,
            ..Board::new("123456")
        });
        let old = FakeCable::one(Board {
            proto: 0,
            ..Board::new("123456")
        });
        let shut = FakeCable::one(Board {
            code: None,
            ..Board::new("")
        });
        for (cable, code) in [
            (&FakeCable::default(), "no-device"),
            (&mute, "no-device"),
            (&two, "two-devices"),
            (&held, "port"),
            (&old, "old-firmware"),
            (&shut, "no-code"),
        ] {
            for ask in [json!({"op": "probe"}), pair_ask("123456")] {
                let (a, exit, _) = run(&p, cable, ask);
                assert_eq!((a["code"].as_str(), exit), (Some(code), 1), "{a}");
                assert_eq!((a["ok"] == true, a["outcome"] == "refused"), (false, true));
            }
            assert!(!cable.said().iter().any(|l| l.contains("\"pair\"")));
        }
        // a second port held by another program leaves the one that answers
        let mut one = FakeCable::one(Board::new("123456"));
        one.hold("COM9");
        assert_eq!(run(&p, &one, json!({"op": "probe"})).1, 0);
        let log = run(&p, &held, json!({"op": "probe"})).2;
        assert!(log[0].starts_with("COM7: not opened: "), "{log:?}");
        assert_eq!(config(&p), None);
    }

    #[test]
    fn pair_writes_the_block_and_no_secret_gets_out() {
        let p = paths("pair");
        write_config(
            &p,
            json!({"quietMinutes": 10,
                   "device": {"carrier": "wifi", "rest": 0, "addr": "192.168.0.31"}}),
        );
        let cable = FakeCable::one(Board::new("123456"));
        let (a, exit, log) = run(&p, &cable, pair_ask("123456"));
        assert_eq!(exit, 0, "{a}");
        let d = block(&p);
        let id = d["id"].as_str().unwrap();
        assert!(config::valid_id(id), "{id}");
        let name = format!("chatq-{}", &id[..5]);
        assert_eq!(a["name"], name.as_str());
        assert_eq!(d["name"], name.as_str());
        assert_eq!(d["on"], true);
        assert_eq!((&d["carrier"], &d["rest"]), (&json!("wifi"), &json!(0)));
        assert_eq!(d["addr"], "192.168.0.31", "pairing again keeps it");
        assert!(d["pairedAt"].as_str().unwrap().ends_with('Z'));
        assert_eq!(d["key"]["protected"], true);
        let (key, answer_key) = (open(&d["key"]), open(&d["answerKey"]));
        assert_eq!(b64url_decode(&key).unwrap().len(), 32);
        assert_eq!(b64url_decode(&answer_key).unwrap().len(), 32);
        assert_ne!(key, answer_key);
        assert!(config(&p).unwrap().contains("quietMinutes"));
        assert!(cmd(&p).ends_with(" reload\n"), "{:?}", cmd(&p));

        // what went down the cable is what the device was to get
        let sent = cable.said();
        let sent: Value =
            serde_json::from_str(sent.last().unwrap().strip_prefix("CQ1 ").unwrap()).unwrap();
        assert_eq!(sent["key"], key.as_str());
        assert_eq!(sent["akey"], answer_key.as_str());
        assert_eq!(
            (&sent["pass"], &sent["ssid"], &sent["host"], &sent["id"]),
            (&json!(PASS), &json!("home"), &json!("TESTPC"), &json!(id))
        );
        assert!(sent["utc"].as_i64().unwrap() > 0);

        assert_eq!(log, ["pair: sent", "pair: accepted", "op pair: done "]);
        let written = format!("{a}{}{}{}", log.join("\n"), cmd(&p), config(&p).unwrap());
        for secret in [PASS, key.as_str(), answer_key.as_str()] {
            assert!(!written.contains(secret), "{secret}");
        }
    }

    #[test]
    fn a_wrong_code_sends_no_key() {
        let p = paths("code");
        for code in ["000000", "12345", "1234567", "abcdef", ""] {
            let cable = FakeCable::one(Board::new("123456"));
            let (a, exit, _) = run(&p, &cable, pair_ask(code));
            assert_eq!((a["code"].as_str(), exit), (Some("code"), 1), "{code}");
            assert_eq!(cable.said(), [r#"CQ1 {"t":"hello"}"#], "{code}");
        }
        assert_eq!(config(&p), None);
        assert_eq!(cmd(&p), "");
    }

    #[test]
    fn anything_but_paired_writes_nothing() {
        let p = paths("no");
        let before = json!({"device": {"rest": 5}}).to_string();
        std::fs::write(p.core.config(), &before).unwrap();
        for (verdict, code, outcome, exit) in [
            (Verdict::Decline, "declined", "cancelled", 4),
            (Verdict::Refuse("code"), "code", "refused", 1),
            (Verdict::Refuse("no-code"), "no-code", "refused", 1),
            (Verdict::Refuse("busy"), "busy", "refused", 1),
            (Verdict::Silent, "timeout", "refused", 1),
            (Verdict::StaleOnly, "timeout", "refused", 1),
            (Verdict::Unplug, "no-device", "refused", 1),
        ] {
            let cable = FakeCable::one(Board {
                verdict,
                ..Board::new("123456")
            });
            let (a, got, log) = run(&p, &cable, pair_ask("123456"));
            assert_eq!(
                (a["code"].as_str(), a["outcome"].as_str(), got),
                (Some(code), Some(outcome), exit),
                "{a}"
            );
            assert_eq!(config(&p).as_deref(), Some(before.as_str()), "{code}");
            assert_eq!(cmd(&p), "", "{code}");
            assert!(!format!("{a}{}", log.join("\n")).contains(PASS));
            assert_eq!(log[0], "pair: sent");
        }
    }

    #[test]
    fn a_config_that_cannot_be_read_is_left_as_it_is() {
        let p = paths("broken");
        std::fs::write(p.core.config(), "{ not json").unwrap();
        let cable = FakeCable::one(Board::new("123456"));
        let (a, exit, _) = run(&p, &cable, pair_ask("123456"));
        assert_eq!((a["code"].as_str(), exit), (Some("save"), 1), "{a}");
        // no keys went out: the device keeps the pairing it has
        assert_eq!(cable.said(), [r#"CQ1 {"t":"hello"}"#]);
        assert_eq!(config(&p).as_deref(), Some("{ not json"));
        assert_eq!(cmd(&p), "");
    }

    #[test]
    fn wifi_is_sent_to_the_device_whose_code_was_read() {
        let p = paths("wifi");
        let ask = json!({"op": "wifi", "code": "123456", "ssid": "home", "pass": PASS});
        let cable = FakeCable::one(Board::new("123456"));
        let (a, exit, log) = run(&p, &cable, ask.clone());
        assert_eq!((exit, a["ok"] == true), (0, true), "{a}");
        assert!(cable.said()[1].contains(PASS));
        assert!(!format!("{a}{}", log.join("\n")).contains(PASS));

        let no = FakeCable::one(Board {
            verdict: Verdict::Decline,
            ..Board::new("123456")
        });
        assert_eq!(run(&p, &no, ask.clone()).1, 4);
        let wrong = FakeCable::one(Board::new("999999"));
        assert_eq!(run(&p, &wrong, ask).0["code"], "code");
        assert_eq!(wrong.said().len(), 1);
        assert_eq!(config(&p), None);
    }

    #[test]
    fn what_cannot_be_asked_is_usage() {
        let p = paths("usage");
        let cable = FakeCable::one(Board::new("123456"));
        for ask in [
            json!(null),
            json!([1]),
            json!({}),
            json!({"op": "nope"}),
            json!({"op": "pair"}),
            json!({"op": "pair", "code": 123456}),
            json!({"op": "pair", "code": "123456", "pass": 5}),
            json!({"op": "pair", "code": "123456", "ssid": "x".repeat(33)}),
            json!({"op": "pair", "code": "123456", "pass": "x".repeat(65)}),
            json!({"op": "wifi", "code": "123456"}),
            json!({"op": "set"}),
            json!({"op": "set", "on": true}),
            json!({"op": "set", "carrier": "usb"}),
            json!({"op": "set", "skin": "../x"}),
            json!({"op": "set", "chatter": "loud"}),
            json!({"op": "set", "rest": 121}),
            json!({"op": "set", "rest": "5"}),
            json!({"op": "set", "rest": 5, "key": "x"}),
            json!({"op": "set", "addr": "8.8.8.8"}),
            json!({"op": "set", "addr": "chatq-abcde.local"}),
            json!({"op": "set", "addr": 5}),
            json!({"op": "set", "addr": "other-pc, 8.8.8.8"}),
            json!({"op": "update", "ui": "x"}),
            json!({"op": "update", "ui": 1}),
            json!({"op": "set", "login": "me"}),
            json!({"op": "set", "login": {"at": "other-pc", "name": "-oX=y"}}),
            json!({"op": "set", "login": {"at": "8.8.8.8", "name": "me"}}),
        ] {
            let (a, exit, _) = run(&p, &cable, ask.clone());
            assert_eq!(
                (a["outcome"].as_str(), a["code"].as_str(), exit),
                (Some("usage"), Some("usage"), 64),
                "{ask}"
            );
        }
        assert!(cable.said().is_empty());
        assert_eq!(config(&p), None);
    }

    #[test]
    fn update_is_asked_once_of_a_running_link_that_has_a_firmware() {
        let p = paths("update");
        let cable = FakeCable::default();
        let ask = || {
            let (a, exit, _) = run(&p, &cable, json!({"op": "update"}));
            (a["code"].as_str().unwrap().to_string(), exit)
        };
        assert_eq!(ask(), ("not-paired".into(), 1));
        write_config(&p, json!({"device": {"id": "abcdefghij", "key": {}}}));
        assert_eq!(ask(), ("no-image".into(), 1));
        update::put(&p.data().join("fw"), Ui::Character, "0.2.0", 100);
        assert_eq!(ask(), ("no-link".into(), 1));
        assert!(req::pending(&p).is_empty());
        let _held = chatq_core::fsx::try_lock(&p.device_lock()).expect("device.lock");
        assert_eq!(ask(), (String::new(), 0));
        assert_eq!(ask(), ("busy".into(), 1));
        let left = req::pending(&p);
        assert_eq!((left.len(), req::ui(&left[0])), (1, Ui::Character));
        // the Panel firmware: named, or the one the device runs
        req::clear(&p);
        let of = |ask: Value| run(&p, &cable, ask).0["code"].as_str().unwrap().to_string();
        assert_eq!(of(json!({"op": "update", "ui": "panel"})), "no-image");
        update::put(&p.data().join("fw"), Ui::Panel, "0.2.0", 100);
        assert_eq!(of(json!({"op": "update", "ui": "panel"})), "");
        assert_eq!(req::ui(&req::pending(&p)[0]), Ui::Panel);
        req::clear(&p);
        std::fs::write(p.device_json(), r#"{"device": {"ui": "panel"}}"#).unwrap();
        assert_eq!(of(json!({"op": "update"})), "");
        assert_eq!(req::ui(&req::pending(&p)[0]), Ui::Panel);
    }

    #[test]
    fn sync_is_left_for_a_running_link_and_answered_at_once() {
        let p = paths("sync");
        let cable = FakeCable::default();
        for id in [json!(5), json!("../x"), json!("")] {
            let (a, exit, _) = run(&p, &cable, json!({"op": "sync", "id": id}));
            assert_eq!((a["code"].as_str(), exit), (Some("usage"), 64), "{a}");
        }
        let (a, exit, _) = run(&p, &cable, json!({"op": "sync"}));
        assert_eq!(
            (a["outcome"].as_str(), a["code"].as_str(), exit),
            (Some("refused"), Some("no-link"), 1)
        );
        assert!(req::pending(&p).is_empty());
        std::fs::create_dir_all(p.data()).unwrap();
        let _held = chatq_core::fsx::try_lock(&p.device_lock()).expect("device.lock");
        let (a, exit, _) = run(&p, &cable, json!({"op": "sync"}));
        assert_eq!(
            (a["ok"] == true, a["outcome"].as_str(), exit),
            (true, Some("queued"), 0),
            "{a}"
        );
        run(&p, &cable, json!({"op": "sync", "id": "ink"}));
        let left = req::pending(&p);
        let asked: Vec<(&str, String)> = left.iter().map(|r| (r.op.as_str(), req::id(r))).collect();
        assert_eq!(
            asked,
            [("sync", String::new()), ("sync", "ink".to_string())]
        );
        assert!(cable.said().is_empty());
    }

    #[test]
    fn set_writes_its_keys_and_asks_a_running_link_to_read_them() {
        let p = paths("set");
        write_config(
            &p,
            json!({"device": {"id": "abcdefghij", "chatter": "low"}}),
        );
        let cable = FakeCable::default();
        let (a, exit, _) = run(
            &p,
            &cable,
            json!({"op": "set", "carrier": "wifi", "skin": "ink", "rest": 0, "chatter": null}),
        );
        assert_eq!((exit, a["linked"] == true), (0, false), "{a}");
        assert_eq!(
            block(&p),
            json!({"id": "abcdefghij", "carrier": "wifi", "skin": "ink", "rest": 0})
        );
        // no link: no request left behind for a later one
        assert!(req::pending(&p).is_empty());
        assert!(cmd(&p).ends_with(" reload\n"));

        let _link = chatq_core::fsx::try_lock(&p.device_lock()).unwrap();
        let (a, exit, _) = run(&p, &cable, json!({"op": "set", "chatter": "off"}));
        assert_eq!((exit, a["linked"] == true), (0, true), "{a}");
        assert_eq!(block(&p)["chatter"], "off");
        let ops: Vec<String> = req::pending(&p).into_iter().map(|r| r.op).collect();
        assert_eq!(ops, ["set"]);
    }

    #[test]
    fn set_keeps_another_address_and_removes_it_on_an_empty_one() {
        let p = paths("set-addr");
        write_config(&p, json!({"device": {"id": "abcdefghij"}}));
        let cable = FakeCable::default();
        let set = |v: Value| run(&p, &cable, json!({"op": "set", "addr": v}));
        for none in [json!(null), json!(""), json!("  ")] {
            assert_eq!(set(json!(" 192.168.0.31 ")).1, 0);
            assert_eq!(block(&p)["addr"], "192.168.0.31");
            assert_eq!(set(none.clone()).1, 0, "{none}");
            assert_eq!(block(&p), json!({"id": "abcdefghij"}), "{none}");
        }
        for (typed, kept) in [
            ("100.64.0.7", "100.64.0.7"),
            (" Other-PC.example.ts.net. ", "other-pc.example.ts.net"),
            ("Other-PC,100.64.0.7", "other-pc, 100.64.0.7"),
        ] {
            assert_eq!(set(json!(typed)).1, 0, "{typed}");
            assert_eq!(block(&p)["addr"], kept);
        }
        set(json!("10.1.2.3"));
        let (a, exit, _) = set(json!("other-pc, 8.8.8.8"));
        assert_eq!(exit, 64);
        assert_eq!(
            a["say"],
            "Each has to be an address of a home or office network, or a Tailscale name or address: four at most, with commas between."
        );
        assert_eq!(block(&p)["addr"], "10.1.2.3");
    }

    #[test]
    fn a_sign_in_name_is_kept_by_computer_until_it_is_emptied() {
        let (p, cable) = (paths("op-login"), FakeCable::default());
        write_config(&p, json!({"device": {"id": "abcdefghij"}}));
        let set = |at: &str, name: &str| {
            let ask = json!({"op": "set", "login": {"at": at, "name": name}});
            assert_eq!(run(&p, &cable, ask).1, 0);
            block(&p)["logins"].clone()
        };
        assert_eq!(set("Other-PC", " me "), json!({"other-pc": "me"}));
        let both = json!({"other-pc": "me", "third-pc": "you"});
        assert_eq!(set("third-pc", "you"), both);
        assert_eq!(set("other-pc", ""), json!({"third-pc": "you"}));
        assert_eq!(set("third-pc", ""), Value::Null);
    }

    fn paired_config() -> Value {
        json!({"quietMinutes": 3, "device": {
            "on": true, "id": "abcdefghij", "name": "chatq-abcde", "pairedAt": "x",
            "key": {"value": "00", "protected": true},
            "answerKey": {"value": "00", "protected": true},
            "carrier": "wifi", "skin": "ink", "chatter": "low", "rest": 3,
            "addr": "192.168.0.31",
        }})
    }

    #[test]
    fn forget_with_no_link_forgets_here_and_says_the_device_was_not_told() {
        let p = paths("forget");
        let cable = FakeCable::default();
        let (a, exit, _) = run(&p, &cable, json!({"op": "forget"}));
        assert_eq!((a["code"].as_str(), exit), (Some("not-paired"), 1));
        assert_eq!(config(&p), None);

        write_config(&p, paired_config());
        let (a, exit, _) = run(&p, &cable, json!({"op": "forget"}));
        assert_eq!((exit, a["told"] == true), (0, false), "{a}");
        assert_eq!(
            a["say"],
            "Forgotten here. The device was not reachable: use Forget this PC in its Settings."
        );
        assert_eq!(
            block(&p),
            json!({"on": false, "carrier": "wifi", "skin": "ink", "chatter": "low", "rest": 3})
        );
        assert!(req::pending(&p).is_empty());
        assert!(cmd(&p).ends_with(" reload\n"));
    }

    #[test]
    fn a_request_no_link_takes_is_taken_back() {
        let p = paths("forget-stuck");
        write_config(&p, paired_config());
        let _link = chatq_core::fsx::try_lock(&p.device_lock()).unwrap();
        let (a, exit, _) = run(&p, &FakeCable::default(), json!({"op": "forget"}));
        assert_eq!((exit, a["told"] == true), (0, false), "{a}");
        assert!(req::pending(&p).is_empty());
        assert_eq!(block(&p)["on"], false);
    }

    #[test]
    fn status_says_what_this_pc_holds_and_what_the_cable_says() {
        let p = paths("status");
        let (a, exit, _) = run(&p, &FakeCable::default(), json!({"op": "status"}));
        assert_eq!(exit, 0);
        assert_eq!(
            (&a["paired"], &a["running"], &a["usb"], &a["usbCode"]),
            (
                &json!(false),
                &json!(false),
                &Value::Null,
                &json!("no-device")
            )
        );
        write_config(&p, paired_config());
        std::fs::write(p.device_json(), r#"{"v":1,"link":{"state":"up"}}"#).unwrap();
        let cable = FakeCable::one(Board {
            paired: true,
            ..Board::new("123456")
        });
        let (a, exit, _) = run(&p, &cable, json!({"op": "status"}));
        assert_eq!(exit, 0);
        assert_eq!(a["say"], "Paired with chatq-abcde.");
        assert_eq!(a["state"]["link"]["state"], "up");
        assert_eq!(
            a["usb"],
            json!({"port": "COM7", "fw": "0.1.0", "proto": 1, "paired": true})
        );
        for secret in ["salt", "check", "123456", "answerKey"] {
            assert!(!a.to_string().contains(secret), "{secret}");
        }
    }
}
