//! config.json's reply block as [Get-ChatqReplyConfig](src/phone.ps1) opens
//! it for the poll, and the pairing's private key as
//! [Get-ChatqPairKey](src/phone.ps1) opens it (SPEC 3.7). What the poll and
//! its triage read, and what the alert sender does:
//! the page, whether alerts carry links, whether the board's acts are taken,
//! the mode a new chat of the phone's starts in and the down settings of
//! [Get-ChatqDownSettings](src/phone-down.ps1). The phone's name, `PairedAt`
//! and the rest of the compose settings stay PowerShell's; the mode cap is
//! read by [max_mode](crate::askhook::config::max_mode). Vector:
//! native/vectors/reply-config.json.
//!
//! The topic, the phone's key and the pairing's key are secrets: held in
//! [Zeroizing], never logged, and left out of every `Debug`.

use crate::askhook::config::LADDER;
use crate::gates::unroll;
use crate::json;
use crate::replystate;
use crate::secret;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use crate::wire::{self, TriageConfig};
use serde_json::Value;
use std::fmt;
use zeroize::Zeroizing;

/// `$script:ChatqReplyServer`: the ntfy server when reply.server is unset.
pub const DEFAULT_SERVER: &str = "https://ntfy.sh";

/// [Get-ChatqReplyConfig](src/phone.ps1)'s answer, as far as the poll goes.
pub struct ReplyConfig {
    /// `On`, worth polling: [ReplyConfig::wanted], a topic that opens to
    /// text, and [ReplyConfig::paired] or a pairing waiting for the phone
    pub on: bool,
    /// `Wanted`: `reply.on -eq $true`
    pub wanted: bool,
    /// `Chosen`: reply.on is there and not null, true or false
    pub chosen: bool,
    /// `Paired`: the phone's key reads back as 32 bytes. A key DPAPI cannot
    /// open is not paired
    pub paired: bool,
    /// `Topic`, opened by [secret::unprotect]; None where
    /// [Unprotect-ChatqSecret](src/alerts.ps1) gives $null
    pub topic: Option<Zeroizing<String>>,
    /// `Key`, the phone's key D in base64url, opened as the topic is
    pub key: Option<Zeroizing<String>>,
    /// `Master`: the key decoded by [wire::b64url_decode], whatever its
    /// length
    pub master: Option<Zeroizing<Vec<u8>>>,
    /// `Server`: reply.server with every final `/` trimmed, else
    /// [DEFAULT_SERVER]
    pub server: String,
    /// `server` is [DEFAULT_SERVER] because config names none: the one a
    /// test's `$script:ChatqReplyServer` stands in for
    pub server_default: bool,
    /// `Relay`: reply.relay, the Worker that keeps what goes to the phone, as
    /// [relay_url] takes it; None without one
    pub relay: Option<String>,
    /// `Keep`: where what goes to the phone is kept - `relay`, unless
    /// reply.pairedRelay says the pairing link carried another one, or none
    pub keep: Option<String>,
    /// `PairId`: the pairing waiting for the phone, until it expires
    pub pair_id: Option<String>,
    /// `PairUntil`: when that pairing expires
    pub pair_until: Option<Instant>,
    /// `Hours`, [replystate::reply_hours]; None where that is
    /// [replystate::Error::PsOnly]
    pub hours: Option<f64>,
    /// `PairQr`: that pairing is shown as a QR code
    pub pair_qr: bool,
    /// `Listen` is `always`, not `alerts`
    pub listen: bool,
    /// `Tunnel`: reply.tunnel where it is a tunnel's name, else empty
    pub tunnel: String,
    /// [Get-ChatqPairKey](src/phone.ps1) gives a text that is not empty
    pub pair_key: bool,
    /// `Page`: reply.page, else [DEFAULT_PAGE]; where an alert's link goes
    pub page: String,
    /// `Links`: [ReplyConfig::on] and [ReplyConfig::paired]; alerts carry a
    /// reply link
    pub links: bool,
    /// `Compose`: the phone's board may act on chats; on unless
    /// reply.compose is false
    pub compose: bool,
    /// `Full`: the whole answer goes down with done, needs input, failed
    /// and limited alerts; on unless reply.full is false
    pub full: bool,
    /// `FullMax`: characters of it, 30000 or reply.fullMax from 2000 to 200000
    pub full_max: i32,
    /// `DownPerDay`: whole answers a day, 150 or reply.downPerDay, at most
    /// [DOWN_PER_DAY_MAX]
    pub down_per_day: i32,
    /// `NewMode`: reply.newMode where it is a word of the ladder as spelled,
    /// else `default`; a new chat from the phone, before the cap
    pub new_mode: String,
    /// `DownTopic`: [down_topic] of the phone's key; a secret, as the key is
    pub down_topic: Option<Zeroizing<String>>,
}

/// `$script:ChatqReplyPage`: the page an alert's reply link opens when
/// reply.page is unset.
pub const DEFAULT_PAGE: &str = "https://phal40lax78.github.io/cyberdeck-mk5/reply.html";

/// [Get-ChatqDownSettings](src/phone-down.ps1)'s cap on `downPerDay`.
pub const DOWN_PER_DAY_MAX: i32 = 200;

impl fmt::Debug for ReplyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReplyConfig")
            .field("on", &self.on)
            .field("wanted", &self.wanted)
            .field("chosen", &self.chosen)
            .field("pair_qr", &self.pair_qr)
            .field("listen", &self.listen)
            .field("tunnel", &self.tunnel)
            .field("paired", &self.paired)
            .field("topic", &redacted(self.topic.is_some()))
            .field("key", &redacted(self.key.is_some()))
            .field("master", &redacted(self.master.is_some()))
            .field("server", &self.server)
            .field("server_default", &self.server_default)
            .field("relay", &self.relay)
            .field("keep", &self.keep)
            .field("pair_id", &self.pair_id)
            .field("pair_until", &self.pair_until)
            .field("hours", &self.hours)
            .field("pair_key", &self.pair_key)
            .field("page", &self.page)
            .field("links", &self.links)
            .field("compose", &self.compose)
            .field("full", &self.full)
            .field("full_max", &self.full_max)
            .field("down_per_day", &self.down_per_day)
            .field("new_mode", &self.new_mode)
            .field("down_topic", &redacted(self.down_topic.is_some()))
            .finish()
    }
}

/// [ConvertTo-ChatqRelayUrl](src/phone.ps1): an https address with no user,
/// query or fragment, as `scheme://host[:port]` in lower case and the path
/// with no final `/`, or None. PowerShell asks .NET's `Uri`; this does what
/// it does to an address a person would write: dot segments are taken out,
/// port 443 is left unsaid, a character a path cannot hold is percent-encoded
/// and an IPv6 host is written out in full by 5.1, short by pwsh 7.
pub(crate) fn relay_url(value: &str, fl: Flavour) -> Option<String> {
    let s = value.trim();
    if s.contains(['?', '#']) {
        return None;
    }
    let head = s.get(..8)?;
    if !head.eq_ignore_ascii_case("https://") {
        return None;
    }
    // past the scheme a `\` is a `/`
    let rest = s[8..].replace('\\', "/");
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    if authority.contains('@') {
        return None;
    }
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (addr, after) = v6.split_once(']')?;
        let addr: std::net::Ipv6Addr = addr.parse().ok()?;
        let port = match after {
            "" => "",
            a => a.strip_prefix(':')?,
        };
        let host = match fl {
            Flavour::Core => format!("[{addr}]"),
            Flavour::Desktop => {
                let groups: Vec<String> =
                    addr.segments().iter().map(|g| format!("{g:04x}")).collect();
                format!("[{}]", groups.join(":"))
            }
        };
        (host, port)
    } else {
        let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
        let fits = |c: char| c.is_alphanumeric() || matches!(c, '-' | '.' | '_');
        if host.is_empty() || !host.chars().all(fits) {
            return None;
        }
        (host.to_lowercase(), port)
    };
    let port = match port {
        "" => None,
        p if p.bytes().all(|b| b.is_ascii_digit()) => Some(p.parse::<u16>().ok()?),
        _ => return None,
    };
    let mut out = format!("https://{host}");
    if let Some(p) = port.filter(|p| *p != 443) {
        out.push_str(&format!(":{p}"));
    }
    let mut segments: Vec<&str> = Vec::new();
    for seg in path.split('/').skip(1) {
        match seg {
            "." => {}
            ".." => {
                segments.pop();
            }
            seg => segments.push(seg),
        }
    }
    let mut clean = String::new();
    for seg in segments {
        clean.push('/');
        for c in seg.chars() {
            if c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '^' | '`' | '{' | '|' | '}') {
                clean.push(c);
            } else {
                for b in c.encode_utf8(&mut [0; 4]).bytes() {
                    clean.push_str(&format!("%{b:02X}"));
                }
            }
        }
    }
    out.push_str(clean.trim_end_matches('/'));
    Some(out)
}

/// What a `Debug` shows of a secret: whether there is one.
pub(crate) fn redacted(set: bool) -> &'static str {
    if set { "<redacted>" } else { "None" }
}

/// `$Cfg.PSObject.Properties['reply'] -and $Cfg.reply`, then that value as
/// an `if` hands it on: a list of one is its item.
pub(crate) fn reply_block(cfg: &Value) -> Option<&Value> {
    unroll(json::get(Some(cfg), "reply").filter(|v| json::truthy(Some(v))))
}

/// [read_in] in this PC's zone.
pub fn read(cfg: &Value, now: Instant, fl: Flavour) -> ReplyConfig {
    read_in(cfg, now, fl, Zone::Local)
}

/// [Get-ChatqReplyConfig](src/phone.ps1) of `cfg`, config.json as
/// [config::read_config](crate::config::read_config) reads it, at `now`,
/// with a zoneless pairing expiry read in `zone` as pwsh 7 reads it. A field
/// counts only when it is there and not null (`$has`). Never fails: a
/// secret that will not open is None, as PowerShell's $null.
pub fn read_in(cfg: &Value, now: Instant, fl: Flavour, zone: Zone) -> ReplyConfig {
    let rp = reply_block(cfg);
    let has = |n: &str| json::get(rp, n).filter(|v| !v.is_null());
    let topic = has("topic").and_then(|v| secret::unprotect(Some(v)));
    let key = has("key").and_then(|v| secret::unprotect(Some(v)));
    // `if ($key)`: an empty text decodes to nothing
    let master = key
        .as_deref()
        .filter(|k| !k.is_empty())
        .and_then(|k| wire::b64url_decode(k))
        .map(Zeroizing::new);
    let (server, server_default) = match has("server") {
        Some(v) if json::truthy(Some(v)) => (
            json::to_ps_string(Some(v))
                .trim_end_matches('/')
                .to_string(),
            false,
        ),
        _ => (DEFAULT_SERVER.to_string(), true),
    };
    let relay = has("relay").and_then(|v| relay_url(&json::to_ps_string(Some(v)), fl));
    // a pairing with no note of its relay is taken to be the relay's
    let keep = relay.clone().filter(|r| {
        has("pairedRelay")
            .is_none_or(|v| relay_url(&json::to_ps_string(Some(v)), fl).as_ref() == Some(r))
    });
    let wanted = has("on").is_some_and(|v| json::eq_true(Some(v)));
    let paired = master.as_ref().is_some_and(|m| m.len() == 32);
    let pairing = has("pairing");
    let id = json::get(pairing, "id").filter(|v| json::truthy(Some(v)));
    let (pair_id, pair_until) = match id {
        Some(id) => match date_of_in(json::get(pairing, "expires"), fl, zone) {
            Some(x) if x > now => (Some(json::to_ps_string(Some(id))), Some(x)),
            _ => (None, None),
        },
        None => (None, None),
    };
    let on =
        wanted && topic.as_ref().is_some_and(|t| !t.is_empty()) && (paired || pair_until.is_some());
    let pair_key = pair_key(cfg, pair_id.as_deref()).is_some_and(|k| !k.is_empty());
    let page = match has("page") {
        Some(v) if json::truthy(Some(v)) => json::to_ps_string(Some(v)),
        _ => DEFAULT_PAGE.to_string(),
    };
    // Get-ChatqDownSettings' own `$has`: there, not null and not ''
    let set = |n: &str| has(n).filter(|v| v.as_str() != Some(""));
    let full_max = set("fullMax")
        .and_then(ps_int)
        .filter(|n| (2000..=200_000).contains(n))
        .unwrap_or(30_000);
    let down_per_day = set("downPerDay")
        .and_then(ps_int)
        .filter(|n| *n >= 1)
        .map_or(150, |n| n.min(DOWN_PER_DAY_MAX));
    let new_mode = set("newMode")
        .map(|v| json::to_ps_string(Some(v)))
        .filter(|m| LADDER.contains(&m.as_str()))
        .unwrap_or_else(|| "default".into());
    let dt = master.as_deref().and_then(|m| down_topic(m));
    ReplyConfig {
        on,
        wanted,
        chosen: has("on").is_some(),
        pair_qr: pair_id.is_some()
            && json::get(pairing, "qr").is_some_and(|v| json::eq_true(Some(v))),
        listen: set("listen").is_some_and(|v| json::ieq(&json::to_ps_string(Some(v)), "always")),
        tunnel: set("tunnel")
            .map(|v| json::to_ps_string(Some(v)))
            .filter(|t| tunnel_name(t))
            .unwrap_or_default(),
        paired,
        topic,
        key,
        master,
        server,
        server_default,
        relay,
        keep,
        pair_id,
        pair_until,
        hours: replystate::reply_hours(cfg).ok(),
        pair_key,
        page,
        links: on && paired,
        compose: !set("compose").is_some_and(eq_false),
        full: !set("full").is_some_and(eq_false),
        full_max,
        down_per_day,
        new_mode,
        down_topic: dt,
    }
}

/// `-cmatch '^[A-Za-z0-9][A-Za-z0-9_-]{0,59}\z'`
fn tunnel_name(t: &str) -> bool {
    t.len() <= 60
        && t.starts_with(|c: char| c.is_ascii_alphanumeric())
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `$v -eq $false` as `-and` takes it, the left side deciding the comparison:
/// false itself, a number that is 0 or the text `False` in any case. On a
/// list `-eq` filters, and the matches are then tested as a value: one match
/// is as true as it is itself (a lone `false` is not), two or more are true.
pub fn eq_false(v: &Value) -> bool {
    fn same(v: &Value) -> bool {
        match v {
            Value::Bool(b) => !*b,
            Value::Number(n) => n.as_f64() == Some(0.0),
            Value::String(s) => json::ieq(s, "false"),
            _ => false,
        }
    }
    match v {
        Value::Array(a) => {
            let mut hits = a.iter().filter(|x| same(x));
            match (hits.next(), hits.next()) {
                (None, _) => false,
                (Some(one), None) => json::truthy(Some(one)),
                _ => true,
            }
        }
        v => same(v),
    }
}

/// `$v -as [int]` as a setting is cast: a number rounded to even, a bool, or
/// text that is a number once trimmed. Text only one PowerShell reads
/// (`0x10`, `1kb`) is None, as is a list or an object: the default stands.
fn ps_int(v: &Value) -> Option<i32> {
    let n = match v {
        Value::Bool(b) => i128::from(*b),
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => i128::from(i),
            (None, Some(u)) => i128::from(u),
            _ => {
                let f = n.as_f64()?;
                f.is_finite().then(|| f.round_ties_even() as i128)?
            }
        },
        Value::String(s) => {
            let t = replystate::num_trim(s);
            let hex = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"));
            if t.is_empty() {
                0
            } else if let Some(h) =
                hex.filter(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                i128::from_str_radix(h, 16).ok()?
            } else if replystate::simple_decimal(t) {
                let f: f64 = t.parse().ok().filter(|f: &f64| f.is_finite())?;
                f.round_ties_even() as i128
            } else {
                return None;
            }
        }
        _ => return None,
    };
    i32::try_from(n).ok()
}

/// [Get-ChatqDownTopic](src/phone-down.ps1): `chatq-` and 24 letters of
/// `HMAC(D, "chatq-down-topic")` mod 32, or None unless D is 32 bytes.
pub fn down_topic(master: &[u8]) -> Option<Zeroizing<String>> {
    if master.len() != 32 {
        return None;
    }
    const ABC: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let h = wire::hmac_sha256(master, b"chatq-down-topic");
    let letters: String = h[..24]
        .iter()
        .map(|b| char::from(ABC[usize::from(b % 32)]))
        .collect();
    Some(Zeroizing::new(format!("chatq-{letters}")))
}

/// [Get-ChatqPairKey](src/phone.ps1): the open pairing's private key (the
/// JSON its RSA answer is opened with), or None: no pairing open
/// (`pair_id`, [ReplyConfig::pair_id]), the pairing in `cfg` no longer the
/// one with that id - compared case-sensitively - or a key DPAPI cannot
/// open here.
pub fn pair_key(cfg: &Value, pair_id: Option<&str>) -> Option<Zeroizing<String>> {
    let pair_id = pair_id.filter(|s| !s.is_empty())?;
    let rp = unroll(json::get(Some(cfg), "reply"));
    let pairing = json::get(rp, "pairing");
    let key = json::get(pairing, "key");
    let same = json::to_ps_string(json::get(pairing, "id")) == pair_id;
    if !(json::truthy(rp) && json::truthy(pairing) && same && json::truthy(key)) {
        return None;
    }
    secret::unprotect(key)
}

impl ReplyConfig {
    /// The [TriageConfig] [wire::triage] and [wire::poll_batch] read: an
    /// unopened topic is empty, as [ReplyConfig::on] keeps such a config
    /// from polling.
    pub fn triage(&self) -> TriageConfig {
        TriageConfig {
            topic: self.topic.clone().unwrap_or_default(),
            master: self.master.clone(),
            pair_id: self.pair_id.clone(),
            pair_key: self.pair_key,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn now() -> Instant {
        crate::time::parse_stamp("2026-10-15T09:00:00.0000000Z", Flavour::Desktop).unwrap()
    }

    fn cfg_with(pair_key: Value) -> Value {
        json!({"reply": {
            "on": true,
            "topic": {"value": "secret-topic-x", "protected": false},
            "key": {"value": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "protected": false},
            "pairing": {"id": "abcdefghij", "expires": "2026-10-15T09:05:00.0000000Z", "key": pair_key},
        }})
    }

    #[test]
    fn debug_shows_no_secret() {
        let rc = read(
            &cfg_with(json!({"value": "secret-pair-key", "protected": false})),
            now(),
            Flavour::Desktop,
        );
        assert!(rc.on && rc.paired && rc.pair_key);
        for shown in [format!("{rc:?}"), format!("{:?}", rc.triage())] {
            for secret in ["secret-topic-x", "AAECAwQF", "secret-pair-key", "[0, 1, 2"] {
                assert!(!shown.contains(secret), "{secret} in {shown}");
            }
            assert!(shown.contains("<redacted>"), "{shown}");
        }
    }

    #[test]
    fn the_triage_config_is_the_reply_config() {
        let rc = read(&cfg_with(json!(null)), now(), Flavour::Desktop);
        let t = rc.triage();
        assert_eq!(t.topic.as_str(), "secret-topic-x");
        assert_eq!(t.master.as_deref().map(Vec::len), Some(32));
        assert_eq!(t.pair_id.as_deref(), Some("abcdefghij"));
        assert!(!t.pair_key);
        let none = read(&json!({}), now(), Flavour::Desktop).triage();
        assert!(none.topic.is_empty() && none.master.is_none() && none.pair_id.is_none());
    }

    #[test]
    fn the_pairing_key_follows_its_id_exactly() {
        let cfg = cfg_with(json!({"value": "k", "protected": false}));
        let key = |id| pair_key(&cfg, id).map(|k| k.as_str().to_owned());
        assert_eq!(key(Some("abcdefghij")).as_deref(), Some("k"));
        for other in [None, Some(""), Some("ABCDEFGHIJ"), Some("abcdefghi")] {
            assert_eq!(key(other), None, "{other:?}");
        }
    }
}
