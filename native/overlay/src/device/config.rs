// The `device` block of data/config.json as the link reads it
// (docs/desk-device-spec.md 5.5): `on`, `id`, `key`, `carrier`, `skin`,
// `chatter`, `rest`, `addr` and `logins`, and nothing else.
//
// `answerKey` is never named here, so a fault in parsing the network's bytes
// can never reach it (design decision D14: the link has no use for the key
// that signs answers, and what the code cannot name it cannot leak). The
// test below holds that: a block whose `answerKey` is junk reads the same.
//
// The key is a `{value, protected}` secret as `reply.key` is: the lowercase
// hex of a DPAPI blob (this user, no entropy) over the UTF-16LE bytes of the
// key's b64url text, which decodes to exactly 32 bytes.

use std::collections::HashMap;

use chatq_core::time::Flavour;
use chatq_core::wire::b64url_decode;
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::Value;
use zeroize::Zeroizing;

use super::addr::OtherAddr;
use super::relay;
use super::seal::Key;
use crate::look::{self, Look};
use crate::pick::Chatter;
use crate::{skin, vstheme, win32};

/// `^[a-z2-7]{10}$`, the host's own rule (it starts the link by it).
pub use chatq_overlay_collect::host::device::valid_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carrier {
    Auto,
    Wifi,
    Ble,
}

pub struct DeviceCfg {
    pub on: bool,
    pub id: String,
    /// the link key L; None when it is absent, will not open here, or is not
    /// 32 bytes
    pub key: Option<Key>,
    pub carrier: Carrier,
    /// `follow` or a pack id
    pub skin: String,
    /// the lines' level; None is the overlay's own
    pub chatter: Option<Chatter>,
    /// minutes of rest, 0 to 120; 0 means never
    pub rest: u32,
    /// more addresses to try ([OtherAddr])
    pub addr: Vec<OtherAddr>,
    /// the user's sign-in name on a computer of `addr`, where SSH's own guess
    /// is not it
    pub logins: HashMap<String, String>,
}

impl DeviceCfg {
    /// Whether the link has anything to do: on, a valid id, a key that opens.
    pub fn runs(&self) -> bool {
        self.on && self.key.is_some() && valid_id(&self.id)
    }
}

/// The pack the device is to wear as the files say now (spec 5.5): the `skin`
/// setting, or with `follow` the one the PC's overlay wears, which is the
/// built-in while it is disguised; `default` for one that is unknown or does
/// not load. None while overlay-state.json is there and will not read: the
/// caller keeps what it had.
pub fn worn(setting: &str, paths: &OverlayPaths, fl: Flavour) -> Option<String> {
    let id = if setting == "follow" {
        let state = overlay_state(paths, fl)?;
        match state["skin"].as_str() {
            Some(pick) if !crate::app::disguised(&state) => pick.to_string(),
            _ => skin::DEFAULT.to_string(),
        }
    } else {
        setting.to_string()
    };
    Some(
        if valid_skin(&id) && skin::load(&paths.data(), &id).is_ok() {
            id
        } else {
            skin::DEFAULT.to_string()
        },
    )
}

/// The look the panel has by the Theme setting, whose colours Panel view on the
/// device takes. None while config.json is there and will not read, as [worn].
pub fn look(paths: &OverlayPaths, fl: Flavour) -> Option<&'static Look> {
    let path = paths.core.config();
    let file = chatq_core::fsx::read_json(&path, fl);
    if file.is_none() && path.exists() {
        return None;
    }
    let theme = file
        .as_ref()
        .and_then(|c| c["overlay"]["theme"].as_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    Some(match theme.as_str() {
        "" | "vscode" => vstheme::read(&paths.data()).look,
        "system" if !win32::system_dark() => look::look("light"),
        t => look::look(t),
    })
}

/// overlay-state.json, null with no file; None while it will not read.
fn overlay_state(paths: &OverlayPaths, fl: Flavour) -> Option<Value> {
    let path = paths.state();
    let state = chatq_core::fsx::read_json(&path, fl);
    if state.is_none() && path.exists() {
        return None;
    }
    Some(state.unwrap_or_default())
}

/// How many skins `cfg` lists, and the length of a name (spec 6.4).
const SKINS: usize = 8;
const SKIN_NAME: usize = 16;

/// The packs the device may ask for, `(id, name)` as the Skin menu orders
/// them, the one it is to wear (`worn`) always among them. None at all unless
/// the device follows an overlay that wears its skin openly: a tap changes the
/// overlay's own. None while overlay-state.json will not read, as [worn].
pub fn choices(
    setting: &str,
    worn: &str,
    paths: &OverlayPaths,
    fl: Flavour,
) -> Option<Vec<(String, String)>> {
    if setting != "follow" || crate::app::disguised(&overlay_state(paths, fl)?) {
        return Some(Vec::new());
    }
    let mut packs = skin::scan(&paths.data());
    packs.retain(|p| p.broken.is_none() && valid_skin(&p.id));
    if let Some(at) = packs.iter().position(|p| p.id == worn)
        && at >= SKINS
    {
        packs.swap(SKINS - 1, at);
    }
    packs.truncate(SKINS);
    let name = |p: skin::Pack| (p.id, super::snap::cut(&p.name, SKIN_NAME));
    Some(packs.into_iter().map(name).collect())
}

/// `^[a-z0-9_-]{1,32}$`: a pack id (spec 6.4, Files).
pub fn valid_skin(id: &str) -> bool {
    (1..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
}

/// The block (config.json's `device`) as a [DeviceCfg]. `open` opens a
/// `{value, protected}` secret: chatq_core::secret::unprotect for real, a
/// stand-in in a test.
pub fn from_value(
    cfg: Option<&Value>,
    open: &dyn Fn(Option<&Value>) -> Option<Zeroizing<String>>,
) -> DeviceCfg {
    let get = |k: &str| cfg.and_then(|c| c.get(k));
    let text = |k: &str| get(k).and_then(Value::as_str);
    DeviceCfg {
        // JSON true only: the string "true" is off
        on: get("on") == Some(&Value::Bool(true)),
        id: text("id").unwrap_or_default().to_string(),
        key: get("key").and_then(|k| key_of(open(Some(k)))),
        carrier: match text("carrier") {
            Some("wifi") => Carrier::Wifi,
            Some("ble") => Carrier::Ble,
            _ => Carrier::Auto,
        },
        skin: text("skin").unwrap_or("follow").to_string(),
        chatter: text("chatter")
            .filter(|c| matches!(*c, "normal" | "low" | "off"))
            .map(Chatter::parse),
        rest: get("rest")
            .and_then(Value::as_i64)
            .filter(|r| (0..=120).contains(r))
            .map_or(10, |r| r as u32),
        addr: text("addr").and_then(OtherAddr::list).unwrap_or_default(),
        logins: logins(get("logins")),
    }
}

/// `{"<computer>": "<name>"}`, without the names SSH would not take.
pub fn logins(v: Option<&Value>) -> HashMap<String, String> {
    v.and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(at, name)| Some((at.clone(), name.as_str()?.to_string())))
        .filter(|(_, name)| relay::valid_login(name))
        .collect()
}

/// The b64url text of a key, which must decode to exactly 32 bytes.
fn key_of(text: Option<Zeroizing<String>>) -> Option<Key> {
    let bytes = Zeroizing::new(b64url_decode(text?.trim())?);
    let key: [u8; 32] = bytes.as_slice().try_into().ok()?;
    Some(Zeroizing::new(key))
}

/// config.json's block, the key opened by DPAPI. A missing or unreadable file
/// is off.
pub fn read(paths: &OverlayPaths, fl: Flavour) -> DeviceCfg {
    let file = chatq_core::fsx::read_json(&paths.core.config(), fl);
    from_value(
        file.as_ref().and_then(|c| c.get("device")),
        &chatq_core::secret::unprotect,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;
    use chatq_core::wire::b64url_encode;
    use serde_json::json;

    /// A stand-in opener: the secret's `value` as it is.
    fn plain(s: Option<&Value>) -> Option<Zeroizing<String>> {
        s?.get("value")?
            .as_str()
            .map(|v| Zeroizing::new(v.to_string()))
    }

    fn key_text() -> String {
        b64url_encode(&[7u8; 32])
    }

    fn block(extra: Value) -> Value {
        let mut b = json!({"on": true, "id": "abcdefghij", "key": {"value": key_text()}});
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    }

    #[test]
    fn an_absent_block_is_off() {
        let c = from_value(None, &plain);
        assert!(!c.on && !c.runs());
        assert!(c.key.is_none());
        assert_eq!(c.id, "");
    }

    #[test]
    fn the_defaults_are_auto_follow_and_10_minutes() {
        let c = from_value(Some(&block(json!({}))), &plain);
        assert!(c.runs());
        assert_eq!(c.carrier, Carrier::Auto);
        assert_eq!(c.skin, "follow");
        assert_eq!(c.rest, 10);
        assert_eq!(**c.key.as_ref().unwrap(), [7u8; 32]);
    }

    #[test]
    fn each_field_is_read_as_the_spec_says() {
        let c = from_value(
            Some(&block(
                json!({"carrier": "ble", "skin": "ink-2", "rest": 0}),
            )),
            &plain,
        );
        assert_eq!(
            (c.carrier, c.skin.as_str(), c.rest),
            (Carrier::Ble, "ink-2", 0)
        );
        let c = from_value(
            Some(&block(json!({"carrier": "wifi", "rest": 120}))),
            &plain,
        );
        assert_eq!((c.carrier, c.rest), (Carrier::Wifi, 120));
        // out of range, a text or a fraction: the default
        for rest in [json!(121), json!(-1), json!("5"), json!(5.5), json!(null)] {
            let c = from_value(Some(&block(json!({ "rest": rest }))), &plain);
            assert_eq!(c.rest, 10, "{rest}");
        }
        // an unknown carrier is auto
        let c = from_value(Some(&block(json!({"carrier": "usb"}))), &plain);
        assert_eq!(c.carrier, Carrier::Auto);
    }

    #[test]
    fn the_other_address_is_one_of_ours_a_name_or_none() {
        let read = |v: Value| from_value(Some(&block(json!({ "addr": v }))), &plain).addr;
        assert_eq!(
            read(json!("192.168.0.31")),
            [OtherAddr::Ip([192, 168, 0, 31].into())]
        );
        assert_eq!(
            read(json!("100.64.0.7")),
            [OtherAddr::Ip([100, 64, 0, 7].into())]
        );
        assert_eq!(
            read(json!("Other-PC.example.ts.net")),
            [OtherAddr::Name("other-pc.example.ts.net".into())]
        );
        assert_eq!(read(json!("other-pc, third-pc")).len(), 2);
        for junk in [
            json!("8.8.8.8"),
            json!("chatq-abcde.local"),
            json!("192.168.0.31:47216"),
            json!(""),
            json!(5),
            json!(null),
        ] {
            assert!(read(junk.clone()).is_empty(), "{junk}");
        }
        assert!(from_value(Some(&block(json!({}))), &plain).addr.is_empty());
    }

    #[test]
    fn a_login_is_kept_by_computer_and_only_if_ssh_takes_it() {
        let read = |v: Value| from_value(Some(&block(json!({ "logins": v }))), &plain).logins;
        let got = read(json!({"other-pc": "me", "third-pc": "-oX=y", "fourth-pc": 5}));
        assert_eq!(got, HashMap::from([("other-pc".into(), "me".into())]));
        assert!(read(json!("me")).is_empty());
    }

    #[test]
    fn on_is_json_true_only() {
        for on in [json!("true"), json!(1), json!(null), json!("yes")] {
            let c = from_value(Some(&block(json!({ "on": on }))), &plain);
            assert!(!c.on && !c.runs(), "{on}");
        }
        assert!(!from_value(Some(&block(json!({"on": false}))), &plain).runs());
    }

    #[test]
    fn a_bad_id_or_key_does_not_run() {
        for id in [
            "",
            "ABCDEFGHIJ",
            "abcdefghi",
            "abcdefghijk",
            "abcdefghi1",
            "abcde fghi",
        ] {
            let c = from_value(Some(&block(json!({ "id": id }))), &plain);
            assert!(!c.runs(), "{id:?}");
        }
        // 31 and 33 bytes, not b64url, and not text
        for bad in [
            b64url_encode(&[7u8; 31]),
            b64url_encode(&[7u8; 33]),
            "!!!".to_string(),
            String::new(),
        ] {
            let b = json!({"on": true, "id": "abcdefghij", "key": {"value": bad}});
            let c = from_value(Some(&b), &plain);
            assert!(c.key.is_none() && !c.runs(), "{bad:?}");
        }
        let b = json!({"on": true, "id": "abcdefghij", "key": "plain text"});
        assert!(from_value(Some(&b), &plain).key.is_none());
    }

    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn the_skin_to_wear_is_the_setting_or_the_overlays_own() {
        let data = testkit::data_dir("config-worn");
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        crate::device::fake::small_skin(&data, "mine");
        let worn = |setting: &str| worn(setting, &paths, Flavour::Desktop);
        let is = |id: &str| Some(id.to_string());
        assert_eq!(worn("mine"), is("mine"));
        // unknown, not an id, too long
        for bad in ["nope", "Mine", "", "../x", &"a".repeat(33)] {
            assert_eq!(worn(bad), is("default"), "{bad:?}");
        }
        // follow with no state file: the overlay starts disguised
        assert_eq!(worn("follow"), is("default"));
        let state = |v: Value| std::fs::write(paths.state(), v.to_string()).unwrap();
        state(json!({"skin": "mine", "disguise": false}));
        assert_eq!(worn("follow"), is("mine"));
        state(json!({"skin": "mine", "disguise": true}));
        assert_eq!(worn("follow"), is("default"));
        state(json!({"skin": "nope", "disguise": false}));
        assert_eq!(worn("follow"), is("default"));
        // a pack that no longer loads
        state(json!({"skin": "mine", "disguise": false}));
        std::fs::remove_file(data.join("skins/mine/skin.json")).unwrap();
        assert_eq!(worn("follow"), is("default"));
        // half written: no answer
        std::fs::write(paths.state(), "{").unwrap();
        assert_eq!(worn("follow"), None);
    }

    #[test]
    fn the_look_is_the_theme_settings() {
        let data = testkit::data_dir("config-look");
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        let is = |want: &'static Look| {
            look(&paths, Flavour::Desktop).is_some_and(|got| std::ptr::eq(got, want))
        };
        let theme = |v: Value| {
            let cfg = json!({"overlay": {"theme": v}}).to_string();
            std::fs::write(paths.core.config(), cfg).unwrap();
        };
        // no config.json, then no theme file: VS Code's, which is the stock dark
        assert!(is(&look::DARK));
        theme(json!("Light"));
        assert!(is(&look::LIGHT));
        for dark in [json!("dark"), json!("blue"), json!("vscode"), json!(null)] {
            theme(dark.clone());
            assert!(is(&look::DARK), "{dark}");
        }
        let file = data.join("vscode-theme.json");
        std::fs::write(
            file,
            r##"{"kind": "light", "colors": {"background": "#fdf6e3", "foreground": "#586e75"}}"##,
        )
        .unwrap();
        assert!(is(vstheme::read(&data).look) && !is(&look::DARK) && !is(&look::LIGHT));
        theme(json!("VSCode"));
        assert!(is(vstheme::read(&data).look));
        // half written: no answer
        std::fs::write(paths.core.config(), "{").unwrap();
        assert!(look(&paths, Flavour::Desktop).is_none());
    }

    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn the_skins_to_choose_from_are_the_overlays_eight_at_most() {
        let data = testkit::data_dir("config-choices");
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        let ids = |setting: &str, worn: &str| -> Option<Vec<String>> {
            let got = choices(setting, worn, &paths, Flavour::Desktop)?;
            assert!(got.iter().all(|(_, n)| n.chars().count() <= SKIN_NAME));
            Some(got.into_iter().map(|(id, _)| id).collect())
        };
        crate::device::fake::small_skin(&data, "a");
        // no state file: the overlay starts disguised
        assert_eq!(ids("follow", "default"), Some(vec![]));
        let state = |v: Value| std::fs::write(paths.state(), v.to_string()).unwrap();
        state(json!({"disguise": false}));
        assert_eq!(
            ids("follow", "default"),
            Some(vec!["default".into(), "a".into()])
        );
        // the device's own skin set: no choice there
        assert_eq!(ids("a", "a"), Some(vec![]));
        // one that does not load is not offered
        std::fs::create_dir_all(data.join("skins/bad")).unwrap();
        assert_eq!(ids("follow", "default").unwrap().len(), 2);
        // more than eight: the worn one is still there
        for id in ["b", "c", "d", "e", "f", "g", "h", "i"] {
            crate::device::fake::small_skin(&data, id);
        }
        let got = ids("follow", "i").unwrap();
        assert_eq!(got.len(), SKINS);
        assert!(got.contains(&"i".to_string()), "{got:?}");
        assert!(!ids("follow", "a").unwrap().contains(&"i".to_string()));
        state(json!({"disguise": true}));
        assert_eq!(ids("follow", "default"), Some(vec![]));
        std::fs::write(paths.state(), "{").unwrap();
        assert_eq!(ids("follow", "default"), None);
    }

    #[test]
    fn the_answer_key_is_never_read() {
        // junk where the answer key goes: an array, a number, a megabyte
        let want = from_value(Some(&block(json!({}))), &plain);
        for junk in [
            json!([1, 2, 3]),
            json!(42),
            json!({"value": "x".repeat(1_000_000), "protected": true}),
            json!(null),
        ] {
            let c = from_value(Some(&block(json!({ "answerKey": junk }))), &plain);
            assert_eq!(c.runs(), want.runs());
            assert_eq!(c.id, want.id);
            assert_eq!(c.key.as_deref(), want.key.as_deref());
        }
        // and the opener is asked for the link key and no other secret
        let asked = std::cell::RefCell::new(Vec::new());
        let spy = |s: Option<&Value>| {
            asked.borrow_mut().push(s.cloned());
            plain(s)
        };
        from_value(Some(&block(json!({"answerKey": {"value": "zzz"}}))), &spy);
        let asked = asked.borrow();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].as_ref().unwrap()["value"], json!(key_text()));
    }

    #[test]
    fn a_key_sealed_by_dpapi_opens_as_the_link_opens_it() {
        let data = testkit::data_dir("config");
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        let cfg = json!({"device": {
            "on": true, "id": "abcdefghij",
            "key": {"value": testkit::protect(&key_text()), "protected": true},
            "answerKey": {"value": testkit::protect("another"), "protected": true},
        }});
        std::fs::write(paths.core.config(), cfg.to_string()).unwrap();
        let c = read(&paths, Flavour::Desktop);
        assert!(c.runs());
        assert_eq!(**c.key.as_ref().unwrap(), [7u8; 32]);
        // a missing file is off
        std::fs::remove_file(paths.core.config()).unwrap();
        assert!(!read(&paths, Flavour::Desktop).runs());
    }
}
