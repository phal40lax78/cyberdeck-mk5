//! config.json's `push` block (native/SPEC.md 2.13): Web Push to the phone's
//! browser. `{on, key: <secret>, subs: [{endpoint, p256dh, auth, name, at}]}`,
//! the VAPID private key and each `auth` kept as the other secrets are.
//! config.json is written as [configfile](crate::configfile) does it. The
//! crypto and the sending are chatq-send's (push.rs); here is what the block
//! holds and which endpoints are taken.
//!
//! An endpoint is a capability (anyone holding it and the key can push), so
//! no log line holds one: [endpoint_host] is all that is ever said.

use crate::configfile::{change, protect};
use crate::json::{self, eq_true, get, to_ps_string, truthy};
use crate::paths::Paths;
use crate::secret;
use crate::time::{Flavour, Instant, stamp_utc};
use serde_json::{Map, Value, json};
use zeroize::Zeroizing;

/// The most subscriptions kept; a further one drops the oldest.
pub const MAX_SUBS: usize = 4;
const NAME_MAX: usize = 40;
const ENDPOINT_MAX: usize = 2048;

/// One phone's subscription. No Debug: the endpoint and `auth` are secrets.
#[derive(Clone)]
pub struct Sub {
    pub endpoint: String,
    /// the browser's P-256 public key, base64url
    pub p256dh: String,
    /// the browser's 16 byte secret, base64url
    pub auth: Zeroizing<String>,
    pub name: String,
}

/// The host of an endpoint a push may go to, else None: https, no user info,
/// the default port, and a push service of the browsers we know.
pub fn endpoint_host(url: &str) -> Option<String> {
    if url.len() > ENDPOINT_MAX || !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if authority.contains('@') {
        return None;
    }
    let (host, port) = authority.split_once(':').unwrap_or((authority, "443"));
    let host = host.to_ascii_lowercase();
    let plain = host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let known = ["fcm.googleapis.com", "updates.push.services.mozilla.com"].contains(&&*host)
        || [
            ".push.services.mozilla.com",
            ".push.apple.com",
            ".notify.windows.com",
        ]
        .iter()
        .any(|s| host.strip_suffix(s).is_some_and(|h| !h.is_empty()));
    (port == "443" && plain && known).then_some(host)
}

fn block(cfg: &Value) -> Option<&Value> {
    get(Some(cfg), "push")
}

/// `push.subs` as the file has it: a lone object is a list of one, as
/// PowerShell 5.1 can write it.
fn rows(cfg: &Value) -> Vec<&Value> {
    match get(block(cfg), "subs") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    }
}

fn endpoint_of(row: &Value) -> String {
    to_ps_string(get(Some(row), "endpoint"))
}

/// The VAPID private key, base64url, when it opens.
pub fn key(cfg: &Value) -> Option<Zeroizing<String>> {
    secret::unprotect(get(block(cfg), "key")).filter(|k| !k.is_empty())
}

/// The subscriptions a push can go to.
pub fn subs(cfg: &Value) -> Vec<Sub> {
    rows(cfg)
        .into_iter()
        .filter_map(|r| {
            let endpoint = endpoint_of(r);
            endpoint_host(&endpoint)?;
            Some(Sub {
                p256dh: to_ps_string(get(Some(r), "p256dh")),
                auth: secret::unprotect(get(Some(r), "auth"))?,
                name: to_ps_string(get(Some(r), "name")),
                endpoint,
            })
        })
        .take(MAX_SUBS)
        .collect()
}

/// [Test-ChatqPushReady](src/alerts.ps1): push is on, has its key and a
/// phone to send to. Opens nothing.
pub fn ready(cfg: &Value) -> bool {
    eq_true(get(block(cfg), "on"))
        && truthy(get(get(block(cfg), "key"), "value"))
        && rows(cfg)
            .into_iter()
            .any(|r| endpoint_host(&endpoint_of(r)).is_some())
}

/// `cfg.push` as an object, made where it is not one.
fn push_of(cfg: &mut Map<String, Value>) -> &mut Map<String, Value> {
    let v = cfg.entry("push").or_insert_with(|| json!({}));
    if !v.is_object() {
        *v = json!({});
    }
    v.as_object_mut().expect("made an object")
}

fn take_rows(push: &mut Map<String, Value>) -> Vec<Value> {
    match push.remove("subs") {
        Some(Value::Array(a)) => a,
        Some(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    }
}

/// [Clear-ChatqPushSubs](src/alerts.ps1): every phone push goes to
/// forgotten, in `cfg` - the caller holds the config lock and saves. The key
/// stays. True when there was anything to forget.
pub fn clear_subs(cfg: &mut Map<String, Value>) -> bool {
    let push = cfg.iter_mut().find(|(k, _)| json::ieq(k, "push"));
    let Some(push) = push.and_then(|(_, v)| v.as_object_mut()) else {
        return false;
    };
    let cfg_value = Value::Object(push.clone());
    let on = eq_true(get(Some(&cfg_value), "on"));
    let subs = push.keys().find(|k| json::ieq(k, "subs")).cloned();
    let had = on || subs.is_some();
    if let Some(k) = subs {
        push.shift_remove(&k);
    }
    if had {
        let k = push.keys().find(|k| json::ieq(k, "on")).cloned();
        push.insert(k.unwrap_or_else(|| "on".into()), json!(false));
    }
    had
}

/// The key that opens, else `make`'s, kept.
pub fn ensure_key(
    p: &Paths,
    fl: Flavour,
    make: impl FnOnce() -> Zeroizing<String>,
) -> Result<Zeroizing<String>, String> {
    let mut out = None;
    change(p, fl, |cfg| {
        if let Some(k) = key(&Value::Object(cfg.clone())) {
            out = Some(k);
            return Ok(false);
        }
        let k = make();
        push_of(cfg).insert("key".into(), protect(&k)?);
        out = Some(k);
        Ok(true)
    })?;
    out.ok_or_else(|| "no key".into())
}

/// A phone's subscription kept and push switched on: the same endpoint is
/// replaced, and past [MAX_SUBS] the oldest goes.
pub fn add(p: &Paths, fl: Flavour, sub: &Sub, now: Instant) -> Result<(), String> {
    let auth = protect(&sub.auth)?;
    let name: String = sub.name.chars().take(NAME_MAX).collect();
    change(p, fl, |cfg| {
        let push = push_of(cfg);
        let mut all = take_rows(push);
        all.retain(|r| endpoint_of(r) != sub.endpoint);
        all.push(json!({
            "endpoint": sub.endpoint,
            "p256dh": sub.p256dh,
            "auth": auth,
            "name": name,
            "at": stamp_utc(now),
        }));
        let over = all.len().saturating_sub(MAX_SUBS);
        all.drain(..over);
        push.insert("subs".into(), Value::Array(all));
        push.insert("on".into(), json!(true));
        Ok(true)
    })
    .map_err(String::from)
}

/// The subscription of `endpoint` dropped, and push off with the last one.
/// True when there was one.
pub fn remove(p: &Paths, fl: Flavour, endpoint: &str) -> Result<bool, String> {
    let mut had = false;
    change(p, fl, |cfg| {
        if !cfg.contains_key("push") {
            return Ok(false);
        }
        let push = push_of(cfg);
        let mut all = take_rows(push);
        let before = all.len();
        all.retain(|r| endpoint_of(r) != endpoint);
        had = all.len() < before;
        if all.is_empty() {
            push.insert("on".into(), json!(false));
        }
        push.insert("subs".into(), Value::Array(all));
        Ok(had)
    })?;
    Ok(had)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsx::read_json;

    fn scratch(name: &str) -> Paths {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("pushconf-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        Paths::new(&dir.to_string_lossy())
    }

    fn sub(n: u32) -> Sub {
        Sub {
            endpoint: format!("https://fcm.googleapis.com/fcm/send/{n}"),
            p256dh: "BBBB".into(),
            auth: Zeroizing::new(format!("auth-secret-{n}")),
            name: "n".repeat(60),
        }
    }

    #[test]
    fn only_the_known_push_services_are_taken() {
        for ok in [
            "https://fcm.googleapis.com/fcm/send/abc:def",
            "https://FCM.googleapis.com:443/x",
            "https://updates.push.services.mozilla.com/wpush/v2/x",
            "https://eu.push.services.mozilla.com/x",
            "https://web.push.apple.com/x",
            "https://wns2-par02p.notify.windows.com/w/?token=a",
        ] {
            assert!(endpoint_host(ok).is_some(), "{ok}");
        }
        for no in [
            "http://fcm.googleapis.com/x",
            "https://user@fcm.googleapis.com/x",
            "https://fcm.googleapis.com:8443/x",
            "https://fcm.googleapis.com.evil.example/x",
            "https://evilfcm.googleapis.com/x",
            "https://push.apple.com/x",
            "https://.push.apple.com/x",
            "https://fcm.googleapis.com\\@evil.example/x",
            "https://fcm.googleapis.com/a b",
            "https://127.0.0.1/x",
            "fcm.googleapis.com/x",
        ] {
            assert!(endpoint_host(no).is_none(), "{no}");
        }
    }

    #[test]
    fn subs_are_kept_replaced_capped_and_the_rest_of_config_stays() {
        let p = scratch("subs");
        let fl = Flavour::Desktop;
        std::fs::write(p.config(), r#"{"toast":false,"ntfy":{"topic":"t"}}"#).unwrap();
        let now = crate::time::parse_stamp("2026-12-25T00:00:00Z", fl).unwrap();
        let k = ensure_key(&p, fl, || Zeroizing::new("private-key".into())).unwrap();
        assert_eq!(k.as_str(), "private-key");
        let again = ensure_key(&p, fl, || Zeroizing::new("another".into())).unwrap();
        assert_eq!(again.as_str(), "private-key");
        assert!(!ready(&read_json(&p.config(), fl).unwrap()));
        for n in [1, 2, 3, 4, 5, 3] {
            add(&p, fl, &sub(n), now).unwrap();
        }
        let cfg = read_json(&p.config(), fl).unwrap();
        assert!(ready(&cfg));
        assert_eq!(cfg["toast"], json!(false));
        assert_eq!(cfg["ntfy"]["topic"], json!("t"));
        let kept = subs(&cfg);
        let ends: Vec<&str> = kept
            .iter()
            .map(|s| s.endpoint.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(ends, ["2", "4", "5", "3"]);
        assert_eq!(kept[0].auth.as_str(), "auth-secret-2");
        assert_eq!(kept[0].name.len(), NAME_MAX);
        let text = std::fs::read_to_string(p.config()).unwrap();
        if cfg!(windows) {
            assert!(!text.contains("private-key") && !text.contains("auth-secret"));
        }
        for n in [2, 4, 5] {
            assert!(remove(&p, fl, &sub(n).endpoint).unwrap());
        }
        assert!(ready(&read_json(&p.config(), fl).unwrap()));
        assert!(!remove(&p, fl, &sub(9).endpoint).unwrap());
        assert!(remove(&p, fl, &sub(3).endpoint).unwrap());
        let cfg = read_json(&p.config(), fl).unwrap();
        assert!(!ready(&cfg));
        assert_eq!(cfg["push"]["on"], json!(false));
        assert!(key(&cfg).is_some(), "the key stays for the next phone");
    }

    #[test]
    fn a_config_that_does_not_read_is_left_alone() {
        let p = scratch("broken");
        std::fs::write(p.config(), "{ not json").unwrap();
        assert!(add(&p, Flavour::Desktop, &sub(1), chrono::Utc::now()).is_err());
        assert_eq!(std::fs::read_to_string(p.config()).unwrap(), "{ not json");
    }
}
