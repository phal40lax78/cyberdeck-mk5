//! Join URL and say, ntfy URI part (spec 4.4).
//!
//! Here: [uri_part_units] and [uri_part]; the spoken line; the
//! URL ([join_url]) and the push's parameters ([join_push]). The GET itself,
//! its retries and the reading of the reply are [send_join]'s, over the Transport.

use crate::gate::not_false;
use crate::look::{limit_plain, one_line};
use crate::transport::{Method, Request, Transport, with_retries};
use chatq_core::culture::Culture;
use chatq_core::json::{get, ieq, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::secret;
use chatq_core::time::Flavour;
use serde_json::Value;
use std::time::Duration;

/// `%XX` for each byte of `c` as UTF-8.
fn push_escaped(out: &mut String, c: char) {
    let mut buf = [0u8; 4];
    for b in c.encode_utf8(&mut buf).bytes() {
        out.push_str(&format!("%{b:02X}"));
    }
}

fn is_high(u: u16) -> bool {
    (0xD800..0xDC00).contains(&u)
}

/// pwsh 7's `[Uri]::EscapeDataString`: everything but `A-Za-z0-9-._~` is
/// escaped as UTF-8, and half of a surrogate pair is U+FFFD. It never throws.
fn escape_core(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len());
    for c in char::decode_utf16(units.iter().copied()) {
        let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~') {
            out.push(c);
        } else {
            push_escaped(&mut out, c);
        }
    }
    out
}

/// Windows PowerShell 5.1's `[Uri]::EscapeDataString` (.NET Framework's
/// UriHelper.EscapeString): `A-Za-z0-9-._~!*'()` stay as they are, and each
/// run of characters above U+007F, at most 39, is encoded together. A run
/// that ends in a high half is the one case that throws (None): when it is
/// that half alone or reaches the end of the text. Otherwise the next
/// character joins the run, and is escaped too (`%62` for a `b`), and a
/// half left alone is U+FFFD.
fn escape_desktop(units: &[u16]) -> Option<String> {
    let mut out = String::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if u < 0x80 {
            let c = char::from(u as u8);
            if c.is_ascii_alphanumeric()
                || matches!(c, '-' | '.' | '_' | '~' | '!' | '*' | '\'' | '(' | ')')
            {
                out.push(c);
            } else {
                push_escaped(&mut out, c);
            }
            i += 1;
            continue;
        }
        let most = (units.len() - i).min(39);
        let mut count = 1;
        while count < most && units[i + count] > 0x7F {
            count += 1;
        }
        if is_high(units[i + count - 1]) {
            if count == 1 || count == units.len() - i {
                return None;
            }
            count += 1;
        }
        for c in char::decode_utf16(units[i..i + count].iter().copied()) {
            push_escaped(&mut out, c.unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        i += count;
    }
    Some(out)
}

/// [ConvertTo-ChatqUriPart](src/phone.ps1) over a .NET string's UTF-16 code
/// units: `[Uri]::EscapeDataString`. Half of a surrogate pair (an emoji cut
/// in two by a trim) is what the two editions answer differently, so the
/// port follows the Flavour: pwsh 7 escapes it as U+FFFD; Windows PowerShell
/// 5.1 throws on some (see [escape_desktop]) and the function then makes
/// every lone half a `?` before it escapes again, keeping whole pairs, and
/// writes U+FFFD for the halves that did not throw.
pub fn uri_part_units(units: &[u16], fl: Flavour) -> String {
    match fl {
        Flavour::Core => escape_core(units),
        Flavour::Desktop => escape_desktop(units).unwrap_or_else(|| {
            // `[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]`
            let fixed: Vec<u16> = char::decode_utf16(units.iter().copied())
                .flat_map(|c| match c {
                    Ok(c) => {
                        let mut b = [0u16; 2];
                        c.encode_utf16(&mut b).to_vec()
                    }
                    Err(_) => vec![u16::from(b'?')],
                })
                .collect();
            escape_desktop(&fixed).expect("no half is left to throw on")
        }),
    }
}

/// [uri_part_units] of text that is already UTF-8, so has no lone half and
/// no Flavour to ask.
pub fn uri_part(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    escape_core(&units)
}

/// The spoken line's Korean words (`$script:ChatqSayKo`), by their code
/// points as the PowerShell writes them.
mod words {
    pub const NEEDS_INPUT: &str =
        "\u{C785}\u{B825}\u{C744} \u{AE30}\u{B2E4}\u{B9BD}\u{B2C8}\u{B2E4}";
    pub const DONE: &str = "\u{B05D}\u{B0AC}\u{C2B5}\u{B2C8}\u{B2E4}";
    pub const FAILED: &str = "\u{C2E4}\u{D328}\u{D588}\u{C2B5}\u{B2C8}\u{B2E4}";
    pub const LIMITED: &str = "\u{D55C}\u{B3C4}\u{C5D0} \u{AC78}\u{B838}\u{C2B5}\u{B2C8}\u{B2E4}";
    pub const OVERLOADED: &str = "\u{ACFC}\u{BD80}\u{D558}";
    pub const WAITING: &str = "\u{C544}\u{C9C1} \u{C791}\u{C5C5} \u{C911}\u{C785}\u{B2C8}\u{B2E4}";
    pub const STARTED: &str = "\u{C2DC}\u{C791}\u{D588}\u{C2B5}\u{B2C8}\u{B2E4}";
    pub const USAGE: &str = "\u{C0AC}\u{C6A9}\u{B7C9}";
    pub const PERCENT: &str = "\u{D37C}\u{C13C}\u{D2B8}";
    pub const RESET: &str = "\u{D55C}\u{B3C4} \u{CD08}\u{AE30}\u{D654}";
    pub const SOON: &str = "\u{ACE7} \u{CD08}\u{AE30}\u{D654}";
    pub const TEST: &str = "\u{D14C}\u{C2A4}\u{D2B8}";
    pub const CHAT: &str = "\u{CC44}\u{D305}";
}

/// [Test-ChatqHangul](src/phone-extras.ps1): Hangul syllables, or its jamo.
pub fn has_hangul(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}')
    })
}

/// `^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$`, case-sensitive.
fn is_language_code(s: &str) -> bool {
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// [Get-ChatqSayLanguage](src/phone-extras.ps1): `join.sayLanguage` for a
/// spoken line about this title: `auto` (the default) is `ko` when the title
/// holds Hangul, else `en`; another language code is sent as it is; a value
/// that is no language code reads as `auto`.
pub fn say_language(cfg: &Value, title: &str) -> String {
    let join = get(Some(cfg), "join");
    let mut want = "auto".to_string();
    let v = get(join, "sayLanguage");
    if truthy(v) {
        let v = to_ps_string(v).trim().to_string();
        if v == "auto" || is_language_code(&v) {
            want = v;
        }
    }
    if want == "auto" {
        return if has_hangul(title) { "ko" } else { "en" }.to_string();
    }
    want
}

/// `$script:ChatqSayKo`'s `-match '^ko(-|$)'`: the language says it in
/// Korean.
fn is_korean(lang: &str) -> bool {
    lang.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("ko"))
        && lang
            .get(2..)
            .is_some_and(|r| r.is_empty() || r.starts_with('-'))
}

/// .NET's `\w`, for the `\b` of the usage patterns below.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `^(Claude|Codex)\b`, case-blind: the provider the text starts with, as
/// the text wrote it.
fn leading_provider(text: &str) -> Option<&str> {
    ["claude", "codex"].iter().find_map(|name| {
        let head = text.get(..name.len())?;
        (head.eq_ignore_ascii_case(name) && !text[name.len()..].starts_with(is_word))
            .then_some(head)
    })
}

/// `\b(\d{1,3})%`: the first run of one to three digits that stands on its
/// own (no word character before) and is followed by a percent sign.
fn percent_in(text: &str) -> Option<&str> {
    let mut prev_word = false;
    for (i, c) in text.char_indices() {
        if c.is_ascii_digit() && !prev_word {
            let run = text[i..].bytes().take_while(u8::is_ascii_digit).count();
            if run <= 3 && text[i + run..].starts_with('%') {
                return Some(&text[i..i + run]);
            }
        }
        prev_word = is_word(c);
    }
    None
}

/// `\blimit reset\b`, case-blind.
fn has_limit_reset(text: &str) -> bool {
    // ASCII lower case keeps every byte offset
    let low = text.to_ascii_lowercase();
    low.match_indices("limit reset")
        .any(|(i, m)| !low[..i].ends_with(is_word) && !low[i + m.len()..].starts_with(is_word))
}

/// What [Get-ChatqSayText](src/phone-extras.ps1) returns: `Say` and
/// `Language`.
#[derive(Debug, PartialEq, Eq)]
pub struct Say {
    pub say: String,
    pub language: String,
}

/// [Get-ChatqSayText](src/phone-extras.ps1): the spoken line for one alert,
/// or None for an event that has none. The title is the job's, 40 characters
/// at most; Korean words for language `ko` (`ko-KR` too), English for any
/// other. `text` is read for usage only, for its percent: the text Join gets,
/// footer included. 100 characters at most.
pub fn say_text(
    event: &str,
    job: Option<&Value>,
    text: &str,
    cfg: &Value,
    culture: &Culture,
    fl: Flavour,
) -> Option<Say> {
    let raw = get(job, "title");
    let title = if truthy(raw) {
        limit_plain(&one_line(&to_ps_string(raw)), 40)
    } else {
        String::new()
    };
    let lang = say_language(cfg, &title);
    let ko = is_korean(&lang);
    let t = if !title.is_empty() {
        title
    } else if ko {
        words::CHAT.to_string()
    } else {
        "a chat".to_string()
    };
    let pv = get(job, "provider");
    let pv = if truthy(pv) {
        to_ps_string(pv)
    } else {
        "claude".to_string()
    };
    // `(Get-Culture).TextInfo.ToTitleCase($pv.ToLower())`
    let prov = culture.title_case(&pv.to_lowercase(), fl);
    let pick = |ko_words: &str, en: &str| {
        if ko {
            format!("{t} {ko_words}")
        } else {
            format!("{t} {en}")
        }
    };
    // `switch -Exact` is case-blind
    let say = match event.to_ascii_lowercase().as_str() {
        "needs input" => pick(words::NEEDS_INPUT, "needs input"),
        "done" => pick(words::DONE, "is done"),
        "failed" => pick(words::FAILED, "failed"),
        "limited" => pick(words::LIMITED, "hit the limit"),
        "overloaded" if ko => format!("{prov} {}", words::OVERLOADED),
        "overloaded" => format!("{prov} is overloaded"),
        "waiting" => pick(words::WAITING, "is still busy"),
        "started" => pick(words::STARTED, "started"),
        "test" if ko => format!("chatq {}", words::TEST),
        "test" => "chatq test".to_string(),
        "usage" => {
            let who = leading_provider(text).unwrap_or("Claude");
            if let Some(n) = percent_in(text) {
                if ko {
                    format!("{who} {} {n}{}", words::USAGE, words::PERCENT)
                } else {
                    format!("{who} usage at {n} percent")
                }
            } else if has_limit_reset(text) {
                if ko {
                    format!("{who} {}", words::RESET)
                } else {
                    format!("{who} limit reset")
                }
            } else if ko {
                format!("{who} {}", words::SOON)
            } else {
                format!("{who} limit resets soon")
            }
        }
        _ => return None,
    };
    Some(Say {
        say: limit_plain(&say, 100),
        language: lang,
    })
}

/// [Get-ChatqJoinSay](src/phone-extras.ps1): the spoken line Send-ChatqJoin
/// adds, or None: only an event named in `join.say`, never the summary, a
/// reply or the pairing push.
pub fn join_say(
    cfg: &Value,
    event: &str,
    job: Option<&Value>,
    text: &str,
    culture: &Culture,
    fl: Flavour,
) -> Option<Say> {
    if event.is_empty() || ["summary", "reply", "pair"].iter().any(|e| ieq(event, e)) {
        return None;
    }
    let say = match get(get(Some(cfg), "join"), "say") {
        None | Some(Value::Null) => return None,
        Some(v) => v,
    };
    // `@($j.say)` makes a lone value a list of one
    let named = match say {
        Value::Array(a) => a.iter().any(|x| ieq(&to_ps_string(Some(x)), event)),
        v => ieq(&to_ps_string(Some(v)), event),
    };
    if !named {
        return None;
    }
    say_text(event, job, text, cfg, culture, fl)
}

/// `$script:ChatqJoinIcon`: the icon a Join push carries unless `join.icon`
/// says otherwise.
pub const JOIN_ICON: &str = "https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/extension/icon.png?v=00d8423a";

const JOIN_BASE: &str = "https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?";

/// The longest URL Join's push is sent as; past it [join_url] shrinks it.
const URL_MAX: usize = 1900;

/// [Get-ChatqJoinUrl](src/alerts.ps1)'s parameters: `-Key`, `-Device`,
/// `-Title`, `-Text`, `-Priority`, `-Url` (`link`), `-NotificationId`,
/// `-Icon`, `-DismissOnTouch`, `-Say` and `-Language`. An empty string is
/// what PowerShell's unset parameter is.
#[derive(Clone, Copy, Default)]
pub struct JoinUrl<'a> {
    pub key: &'a str,
    pub device: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    pub priority: i32,
    pub link: &'a str,
    pub notification_id: &'a str,
    pub icon: &'a str,
    pub dismiss_on_touch: bool,
    pub say: &'a str,
    pub language: &'a str,
}

/// `^[0-9a-fA-F]{32}$` or `^group\.`, both case-blind as `-match` is.
fn is_join_id(p: &str) -> bool {
    (p.len() == 32 && p.bytes().all(|b| b.is_ascii_hexdigit()))
        || p.get(..6).is_some_and(|h| h.eq_ignore_ascii_case("group."))
}

/// `$link -match '[#&]c=[^&]'` then `$link -replace '([#&]c=)[^&]*', '$1'`:
/// the link with every `c=` value emptied, or None when none has a value.
fn blank_c(link: &str) -> Option<String> {
    let b = link.as_bytes();
    let mut out = String::with_capacity(link.len());
    let mut changed = false;
    let mut i = 0;
    while i < b.len() {
        // `-match` and `-replace` ignore case, so `C=` counts as `c=`
        if matches!(b[i], b'#' | b'&')
            && b[i + 1..].len() >= 2
            && b[i + 1].eq_ignore_ascii_case(&b'c')
            && b[i + 2] == b'='
        {
            out.push_str(&link[i..i + 3]);
            let start = i + 3;
            let end = link[start..].find('&').map_or(link.len(), |k| start + k);
            changed |= end > start;
            i = end;
        } else {
            let c = link[i..].chars().next().expect("i is on a char boundary");
            out.push(c);
            i += c.len_utf8();
        }
    }
    changed.then_some(out)
}

/// [Get-ChatqJoinUrl](src/alerts.ps1): Join's push is one GET. Hangul is nine
/// bytes per syllable once escaped, so the URL is shrunk until it fits 1900
/// characters, one change per round: the text to 85 % (banker's rounding, no
/// emoji split, trimmed, then `…`) while it is over 20 UTF-16 units; then
/// the spoken line; the icon; the chat's title in the reply link (its `c=`);
/// then the URL goes as it is. The values are escaped as the edition's
/// `ConvertTo-ChatqUriPart` escapes them.
pub fn join_url(p: &JoinUrl, fl: Flavour) -> String {
    let parts: Vec<&str> = p
        .device
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let ids: Vec<&str> = parts.iter().copied().filter(|s| is_join_id(s)).collect();
    let names: Vec<&str> = parts.iter().copied().filter(|s| !is_join_id(s)).collect();
    let mut to: Vec<(&str, String)> = Vec::new();
    match ids.len() {
        0 => {}
        1 => to.push(("deviceId", ids[0].to_string())),
        _ => to.push(("deviceIds", ids.join(","))),
    }
    if !names.is_empty() {
        to.push(("deviceNames", names.join(",")));
    }
    let mut text = p.text.to_string();
    let mut link = p.link.to_string();
    let mut say = p.say;
    let mut icon = p.icon;
    loop {
        let mut q: Vec<(&str, String)> = vec![("apikey", p.key.to_string())];
        q.extend(to.iter().cloned());
        q.push(("title", p.title.to_string()));
        q.push(("text", text.clone()));
        if !say.is_empty() {
            q.push(("say", say.to_string()));
            if !p.language.is_empty() {
                q.push(("language", p.language.to_string()));
            }
        }
        q.push(("priority", p.priority.to_string()));
        q.push(("group", "chatq".to_string()));
        if !link.is_empty() {
            q.push(("url", link.clone()));
        }
        if !icon.is_empty() {
            q.push(("icon", icon.to_string()));
        }
        if !p.notification_id.is_empty() {
            q.push(("notificationId", p.notification_id.to_string()));
        }
        if p.dismiss_on_touch {
            q.push(("dismissOnTouch", "true".to_string()));
        }
        let query: Vec<String> = q
            .iter()
            .map(|(k, v)| {
                let u: Vec<u16> = v.encode_utf16().collect();
                format!("{k}={}", uri_part_units(&u, fl))
            })
            .collect();
        let url = format!("{JOIN_BASE}{}", query.join("&"));
        if url.len() <= URL_MAX {
            return url;
        }
        let tu: Vec<u16> = text.encode_utf16().collect();
        if tu.len() > 20 {
            let mut cut = (tu.len() as f64 * 0.85).round_ties_even() as usize;
            // never between the two halves of an emoji
            if is_high(tu[cut - 1]) {
                cut -= 1;
            }
            text = String::from_utf16_lossy(&tu[..cut]).trim_end().to_string() + "\u{2026}";
            continue;
        }
        if !say.is_empty() {
            say = "";
            continue;
        }
        if !icon.is_empty() {
            icon = "";
            continue;
        }
        if let Some(blank) = blank_c(&link) {
            link = blank;
            continue;
        }
        return url;
    }
}

/// What [Send-ChatqJoin](src/alerts.ps1) is given besides the config: its
/// `-Title`, `-Text`, `-Priority`, the `-Reply`'s link (empty for none),
/// `-Job`, `-Quick`, `-Event`, `-NoSay` and `-Tag` (empty for none).
#[derive(Clone, Copy, Default)]
pub struct JoinPush<'a> {
    pub title: &'a str,
    pub text: &'a str,
    pub priority: i32,
    pub link: &'a str,
    pub job: Option<&'a Value>,
    pub quick: bool,
    pub event: &'a str,
    pub no_say: bool,
    pub tag: &'a str,
}

/// [Send-ChatqJoin](src/alerts.ps1) up to its request: the URL to GET, or
/// the error it returns when no key or device is set. The icon is
/// `join.icon` when that property exists (even empty), else
/// [JOIN_ICON]; the notification id is `chatq-` and the chat's first 12
/// session id characters unless `join.perChat` is false, or the tag; the
/// spoken line only with an event and neither `quick` nor `no_say`. The
/// request itself (8 s with `quick`, else 20 s, 3 tries, `success`) is
/// [send_join]'s.
pub fn push_url(
    cfg: &Value,
    p: &JoinPush,
    culture: &Culture,
    fl: Flavour,
) -> Result<String, String> {
    let join = get(Some(cfg), "join");
    let key = secret::unprotect(get(join, "apiKey")).filter(|k| !k.is_empty());
    let device = get(join, "device");
    let (Some(key), true) = (key, truthy(device)) else {
        return Err("no key or device set".to_string());
    };
    let icon = match get(join, "icon") {
        None => JOIN_ICON.to_string(),
        v => to_ps_string(v),
    };
    let sid = get(p.job, "sessionId");
    let mut nid = if not_false(get(join, "perChat")) && truthy(p.job) && truthy(sid) {
        // `Substring(0, Min(12, Length))`; a session id is ASCII
        format!("chatq-{}", limit_plain(&to_ps_string(sid), 12))
    } else {
        String::new()
    };
    if !p.tag.is_empty() {
        nid = p.tag.to_string();
    }
    let spoken = if !p.event.is_empty() && !p.quick && !p.no_say {
        join_say(cfg, p.event, p.job, p.text, culture, fl)
    } else {
        None
    };
    let (say, language) = spoken
        .as_ref()
        .map_or(("", ""), |s| (s.say.as_str(), s.language.as_str()));
    Ok(join_url(
        &JoinUrl {
            key: &key,
            device: &to_ps_string(device),
            title: p.title,
            text: p.text,
            priority: p.priority,
            link: p.link,
            notification_id: &nid,
            icon: &icon,
            dismiss_on_touch: !p.link.is_empty(),
            say,
            language,
        },
        fl,
    ))
}

/// [Send-ChatqJoin](src/alerts.ps1) whole: None when it was sent, else what
/// went wrong. The GET is tried 3 times (once with `quick`, 8 s instead of 20),
/// `sleep` between, a failure of the request retried and the last returned. A
/// reply whose JSON has a truthy `success` is sent; any other is
/// `[string]` of its `errorMessage` and not retried, and an empty or missing
/// one, like a reply that is not JSON, reads as sent (PowerShell's
/// `if ($err)`).
// Deferred: DEFERRED.md "Alerts by Web Push in place of Join"
pub fn send_join(
    cfg: &Value,
    p: &JoinPush,
    culture: &Culture,
    fl: Flavour,
    transport: &dyn Transport,
    sleep: &dyn Fn(Duration),
) -> Option<String> {
    let url = match push_url(cfg, p, culture, fl) {
        Ok(u) => u,
        Err(e) => return Some(e),
    };
    with_retries(p.quick, sleep, &mut |timeout| {
        let r = transport.send(&Request {
            method: Method::Get,
            url: &url,
            headers: &[],
            content_type: None,
            body: &[],
            timeout,
        })?;
        let v = parse_tolerant_in(r.body.as_bytes(), fl).value;
        if truthy(get(v.as_ref(), "success")) {
            return Ok(None);
        }
        Ok(Some(to_ps_string(get(v.as_ref(), "errorMessage"))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn what_is_not_unreserved_is_escaped_as_utf8() {
        assert_eq!(uri_part("abc-._~XYZ019"), "abc-._~XYZ019");
        assert_eq!(
            uri_part("a b&c=d/e?f#g!*'()"),
            "a%20b%26c%3Dd%2Fe%3Ff%23g%21%2A%27%28%29"
        );
        assert_eq!(uri_part("\u{d55c}"), "%ED%95%9C");
        assert_eq!(uri_part("\u{1F600}"), "%F0%9F%98%80");
        assert_eq!(uri_part(""), "");
    }

    /// Windows PowerShell 5.1 leaves `!*'()` as they are; pwsh 7 does not.
    #[test]
    fn the_editions_differ_on_the_marks() {
        let u = units("!*'() ");
        assert_eq!(uri_part_units(&u, Flavour::Desktop), "!*'()%20");
        assert_eq!(uri_part_units(&u, Flavour::Core), "%21%2A%27%28%29%20");
    }

    /// Each expectation is what the two PowerShells answered (the vector's
    /// cases hold the same).
    #[test]
    fn half_a_pair_follows_the_edition() {
        let ko = "%ED%95%9C";
        let mut cases: Vec<(Vec<u16>, String, String)> = vec![
            // a lone high half alone in its run: 5.1 throws, so a ?
            (
                vec![0x61, 0xD83D, 0x62],
                "a%3Fb".into(),
                "a%EF%BF%BDb".into(),
            ),
            // at the end of the text: throws
            (vec![0x61, 0xD83D], "a%3F".into(), "a%EF%BF%BD".into()),
            // after Hangul, not at the end: no throw, and the b is escaped
            (
                vec![0xD55C, 0xD83D, 0x62],
                format!("{ko}%EF%BF%BD%62"),
                format!("{ko}%EF%BF%BDb"),
            ),
            // a lone low half never throws
            (
                vec![0x61, 0xDE00, 0x62],
                "a%EF%BF%BDb".into(),
                "a%EF%BF%BDb".into(),
            ),
            // high, high, low: the first is lone, in a run ending in the low
            (
                vec![0xD83D, 0xD83D, 0xDE00],
                "%EF%BF%BD%F0%9F%98%80".into(),
                "%EF%BF%BD%F0%9F%98%80".into(),
            ),
            // a whole pair
            (
                vec![0xD83D, 0xDE00],
                "%F0%9F%98%80".into(),
                "%F0%9F%98%80".into(),
            ),
        ];
        // a run of 39 before a lone high half: the half starts its own run
        let long = [vec![0xD55C; 39], vec![0xD83D, 0x62]].concat();
        cases.push((
            long,
            format!("{}%3Fb", ko.repeat(39)),
            format!("{}%EF%BF%BDb", ko.repeat(39)),
        ));
        for (u, desktop, core) in cases {
            assert_eq!(uri_part_units(&u, Flavour::Desktop), desktop, "{u:x?}");
            assert_eq!(uri_part_units(&u, Flavour::Core), core, "{u:x?}");
        }
    }

    fn say(event: &str, job: Option<&Value>, text: &str, cfg: &Value) -> Option<Say> {
        say_text(event, job, text, cfg, &Culture::invariant(), Flavour::Core)
    }

    fn line(event: &str, job: Option<&Value>, text: &str, cfg: &Value) -> String {
        say(event, job, text, cfg)
            .expect("an event with a line")
            .say
    }

    #[test]
    fn the_english_lines_name_the_chat_and_what_happened() {
        let job = json!({ "title": "  Release \n notes ", "provider": "CODEX" });
        let cfg = json!({});
        assert_eq!(line("done", Some(&job), "", &cfg), "Release notes is done");
        assert_eq!(
            line("needs input", Some(&job), "", &cfg),
            "Release notes needs input"
        );
        assert_eq!(line("failed", Some(&job), "", &cfg), "Release notes failed");
        assert_eq!(
            line("limited", Some(&job), "", &cfg),
            "Release notes hit the limit"
        );
        assert_eq!(
            line("waiting", Some(&job), "", &cfg),
            "Release notes is still busy"
        );
        assert_eq!(
            line("started", Some(&job), "", &cfg),
            "Release notes started"
        );
        assert_eq!(
            line("overloaded", Some(&job), "", &cfg),
            "Codex is overloaded"
        );
        assert_eq!(line("test", Some(&job), "", &cfg), "chatq test");
        // the switch is case-blind
        assert_eq!(line("DONE", Some(&job), "", &cfg), "Release notes is done");
        // no job: a chat, and Claude
        assert_eq!(line("done", None, "", &cfg), "a chat is done");
        assert_eq!(line("overloaded", None, "", &cfg), "Claude is overloaded");
        // an event with no line
        for ev in ["summary", "reply", "pair", "permission", "nonsense", ""] {
            assert_eq!(say(ev, Some(&job), "x", &cfg), None, "{ev}");
        }
        let l = say("done", Some(&job), "", &cfg).unwrap();
        assert_eq!(l.language, "en");
    }

    #[test]
    fn a_title_is_cut_at_40_and_not_trimmed_after() {
        let job = json!({ "title": format!("{} {}", "a".repeat(39), "b".repeat(20)) });
        let l = line("done", Some(&job), "", &json!({}));
        assert_eq!(l, format!("{} is done", "a".repeat(39) + " "));
        // no emoji split
        let job = json!({ "title": format!("{}\u{1F600}x", "a".repeat(39)) });
        assert_eq!(
            line("done", Some(&job), "", &json!({})),
            format!("{} is done", "a".repeat(39))
        );
    }

    #[test]
    fn hangul_in_the_title_makes_the_line_korean() {
        let job = json!({ "title": "\u{D55C}\u{AE00}", "provider": "codex" });
        let cfg = json!({});
        let s = say("done", Some(&job), "", &cfg).unwrap();
        assert_eq!(s.language, "ko");
        assert_eq!(
            s.say,
            "\u{D55C}\u{AE00} \u{B05D}\u{B0AC}\u{C2B5}\u{B2C8}\u{B2E4}"
        );
        assert_eq!(
            line("overloaded", Some(&job), "", &cfg),
            "Codex \u{ACFC}\u{BD80}\u{D558}"
        );
        assert_eq!(
            line("test", Some(&job), "", &cfg),
            "chatq \u{D14C}\u{C2A4}\u{D2B8}"
        );
        // no title in Korean says "chat" in Korean
        let cfg = json!({ "join": { "sayLanguage": "ko-KR" } });
        assert_eq!(
            line("started", None, "", &cfg),
            "\u{CC44}\u{D305} \u{C2DC}\u{C791}\u{D588}\u{C2B5}\u{B2C8}\u{B2E4}"
        );
    }

    #[test]
    fn say_language_takes_a_code_or_reads_as_auto() {
        let lang =
            |v: Value, title: &str| say_language(&json!({ "join": { "sayLanguage": v } }), title);
        assert_eq!(lang(json!("ja"), "x"), "ja");
        assert_eq!(lang(json!(" de-DE "), "x"), "de-DE");
        assert_eq!(lang(json!("en"), "\u{D55C}"), "en");
        assert_eq!(lang(json!("auto"), "\u{D55C}"), "ko");
        // case-sensitive: not a code, so auto
        assert_eq!(lang(json!("EN"), "x"), "en");
        assert_eq!(lang(json!("Auto"), "\u{D55C}"), "ko");
        assert_eq!(lang(json!("e"), "x"), "en");
        assert_eq!(lang(json!("english"), "x"), "en");
        assert_eq!(lang(json!("de-D"), "x"), "en");
        assert_eq!(lang(json!(""), "\u{D55C}"), "ko");
        assert_eq!(say_language(&json!({}), "\u{3131}"), "ko");
        assert_eq!(say_language(&json!({ "join": {} }), "plain"), "en");
        // another code speaks English words under its own language tag
        let cfg = json!({ "join": { "sayLanguage": "ja" } });
        let s = say("done", Some(&json!({ "title": "t" })), "", &cfg).unwrap();
        assert_eq!((s.say.as_str(), s.language.as_str()), ("t is done", "ja"));
        // "ko" alone and "ko-" with a region are Korean; "kok" is not
        assert!(is_korean("ko") && is_korean("ko-KR") && !is_korean("kok") && !is_korean("k"));
    }

    #[test]
    fn a_usage_line_reads_the_provider_and_the_percent_from_the_text() {
        let cfg = json!({});
        let u = |t: &str| line("usage", None, t, &cfg);
        assert_eq!(
            u("Claude 5h 100% \u{b7} week 3%"),
            "Claude usage at 100 percent"
        );
        assert_eq!(u("Codex 5h 85%"), "Codex usage at 85 percent");
        // case-blind match, the text's own spelling
        assert_eq!(u("claude 5h 95%"), "claude usage at 95 percent");
        assert_eq!(u("Codex limit reset"), "Codex limit reset");
        assert_eq!(u("Claude resets soon"), "Claude limit resets soon");
        // no leading provider: Claude
        assert_eq!(u("5h limit reached"), "Claude limit resets soon");
        assert_eq!(u("Codexa 10%"), "Claude usage at 10 percent");
        // four digits, or a digit after a letter, is no percent
        assert_eq!(u("Claude 1234%"), "Claude limit resets soon");
        assert_eq!(u("Claude x12%"), "Claude limit resets soon");
        assert_eq!(u("Claude 12 %"), "Claude limit resets soon");
        assert_eq!(u("Claude 1234% then 56%"), "Claude usage at 56 percent");
        // the percent wins over a limit reset; a limit reset needs both edges
        assert_eq!(
            u("Claude limit reset \u{b7} 5h 40%"),
            "Claude usage at 40 percent"
        );
        assert_eq!(u("unlimit reset"), "Claude limit resets soon");
        assert_eq!(u("limit resetting"), "Claude limit resets soon");
        let ko = json!({ "join": { "sayLanguage": "ko" } });
        let k = |t: &str| line("usage", None, t, &ko);
        assert_eq!(
            k("Codex 5h 85%"),
            "Codex \u{C0AC}\u{C6A9}\u{B7C9} 85\u{D37C}\u{C13C}\u{D2B8}"
        );
        assert_eq!(
            k("Codex limit reset"),
            "Codex \u{D55C}\u{B3C4} \u{CD08}\u{AE30}\u{D654}"
        );
        assert_eq!(k("soon"), "Claude \u{ACE7} \u{CD08}\u{AE30}\u{D654}");
    }

    #[test]
    fn the_title_cases_the_provider_by_the_culture() {
        let job = json!({ "provider": "cLaUdE" });
        let s = say_text(
            "overloaded",
            Some(&job),
            "",
            &json!({}),
            &Culture::invariant(),
            Flavour::Desktop,
        );
        assert_eq!(s.unwrap().say, "Claude is overloaded");
    }

    #[test]
    fn join_says_only_what_join_say_names() {
        let job = json!({ "title": "T" });
        let say = |cfg: Value, ev: &str| {
            join_say(
                &cfg,
                ev,
                Some(&job),
                "",
                &Culture::invariant(),
                Flavour::Core,
            )
            .map(|s| s.say)
        };
        let named = json!({ "join": { "say": ["done", "Failed"] } });
        assert_eq!(say(named.clone(), "done").as_deref(), Some("T is done"));
        assert_eq!(say(named.clone(), "DONE").as_deref(), Some("T is done"));
        assert_eq!(say(named.clone(), "failed").as_deref(), Some("T failed"));
        assert_eq!(say(named.clone(), "started"), None);
        // never the summary, a reply or the pairing push, even when named
        let all = json!({ "join": { "say": ["summary", "reply", "pair", "done"] } });
        for ev in ["summary", "reply", "pair", ""] {
            assert_eq!(say(all.clone(), ev), None, "{ev}");
        }
        // absent, null, empty, or no join at all: nothing is read aloud
        assert_eq!(say(json!({}), "done"), None);
        assert_eq!(say(json!({ "join": {} }), "done"), None);
        assert_eq!(say(json!({ "join": { "say": null } }), "done"), None);
        assert_eq!(say(json!({ "join": { "say": [] } }), "done"), None);
        // a lone string is a list of one
        assert_eq!(
            say(json!({ "join": { "say": "done" } }), "done").as_deref(),
            Some("T is done")
        );
    }

    #[test]
    fn hangul_is_the_syllables_and_the_jamo() {
        assert!(has_hangul("a\u{AC00}") && has_hangul("\u{D7A3}") && has_hangul("\u{1100}"));
        assert!(has_hangul("\u{11FF}") && has_hangul("\u{3130}") && has_hangul("\u{318F}"));
        assert!(!has_hangul("\u{D7A4}") && !has_hangul("\u{3190}") && !has_hangul("plain"));
    }

    const ID: &str = "0123456789abcdef0123456789ABCDEF";

    fn url_of(p: &JoinUrl) -> String {
        join_url(p, Flavour::Core)
    }

    #[test]
    fn the_query_is_in_the_functions_order() {
        let p = JoinUrl {
            key: "K",
            device: ID,
            title: "T 1",
            text: "hi there",
            priority: 1,
            link: "https://x.y/r.html#a=1&c=T",
            notification_id: "chatq-abc",
            icon: "https://i/c.png",
            dismiss_on_touch: true,
            say: "T is done",
            language: "en",
        };
        assert_eq!(
            url_of(&p),
            format!(
                "{JOIN_BASE}apikey=K&deviceId={ID}&title=T%201&text=hi%20there\
                 &say=T%20is%20done&language=en&priority=1&group=chatq\
                 &url=https%3A%2F%2Fx.y%2Fr.html%23a%3D1%26c%3DT\
                 &icon=https%3A%2F%2Fi%2Fc.png&notificationId=chatq-abc&dismissOnTouch=true"
            )
        );
        // nothing optional: only the six always there
        let p = JoinUrl {
            key: "K",
            device: ID,
            title: "t",
            text: "x",
            ..Default::default()
        };
        assert_eq!(
            url_of(&p),
            format!("{JOIN_BASE}apikey=K&deviceId={ID}&title=t&text=x&priority=0&group=chatq")
        );
        // a say with no language goes without one
        let p = JoinUrl { say: "s", ..p };
        assert!(url_of(&p).contains("&text=x&say=s&priority=0"));
    }

    #[test]
    fn the_device_list_splits_into_ids_groups_and_names() {
        let url = |d: &str| {
            url_of(&JoinUrl {
                key: "K",
                device: d,
                title: "t",
                text: "x",
                ..Default::default()
            })
        };
        let head = |s: String| s[JOIN_BASE.len()..].split('&').nth(1).unwrap().to_string();
        assert_eq!(head(url(&format!(" {ID} , "))), format!("deviceId={ID}"));
        assert_eq!(
            head(url(&format!("{ID}, Group.All ,Pixel 8"))),
            format!("deviceIds={ID}%2CGroup.All")
        );
        assert!(url(&format!("{ID},Group.All,Pixel 8")).contains("&deviceNames=Pixel%208&title="));
        // names alone; a 31-digit id and a longer one are names too
        let short = &ID[..31];
        assert_eq!(head(url("Pixel 8,Tab")), "deviceNames=Pixel%208%2CTab");
        assert_eq!(head(url(short)), format!("deviceNames={short}"));
        assert_eq!(head(url(&format!("{ID}0"))), format!("deviceNames={ID}0"));
        // no target at all: the query goes on to the title
        assert_eq!(head(url(" , ")), "title=t");
    }

    #[test]
    fn the_editions_escape_the_marks_in_the_url_differently() {
        let p = JoinUrl {
            key: "K",
            device: ID,
            title: "a (b)!",
            text: "x",
            ..Default::default()
        };
        assert!(join_url(&p, Flavour::Desktop).contains("&title=a%20(b)!&"));
        assert!(join_url(&p, Flavour::Core).contains("&title=a%20%28b%29%21&"));
    }

    /// The length a URL has, with a title of `n` letters.
    fn len_with(p: &JoinUrl, n: usize) -> usize {
        let title = "b".repeat(n);
        url_of(&JoinUrl {
            title: &title,
            ..*p
        })
        .len()
    }

    #[test]
    fn a_long_text_shrinks_by_85_percent_a_round() {
        let text = "a".repeat(3000);
        let p = JoinUrl {
            key: "K",
            device: ID,
            title: "t",
            text: &text,
            ..Default::default()
        };
        let url = url_of(&p);
        assert!(url.len() <= URL_MAX);
        let shown = url
            .split("&text=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        let body = shown
            .strip_suffix("%E2%80%A6")
            .expect("cut text ends in the ellipsis");
        assert!(body.bytes().all(|b| b == b'a'));
        // the lengths the rounds pass through: 3000 -> 2551 -> ... (a round's
        // cut, then the ellipsis); the round before the last one did not fit
        let mut units = 3000usize;
        let mut before = text.clone();
        loop {
            let cut = (units as f64 * 0.85).round_ties_even() as usize;
            if cut == body.len() {
                break;
            }
            assert!(cut > body.len(), "{} is not a round's cut", body.len());
            units = cut + 1;
            before = format!("{}\u{2026}", "a".repeat(cut));
        }
        let none = url_of(&JoinUrl { text: "", ..p }).len();
        assert!(none + uri_part(&before).len() > URL_MAX);
    }

    #[test]
    fn a_cut_never_lands_between_the_halves_of_an_emoji() {
        // 22 units: "ab" and ten emoji; 0.85 * 22 = 18.7, so 19 units, and the
        // unit before the cut (index 18) is a high half: the cut backs off to 18
        let text = format!("ab{}", "\u{1F600}".repeat(10));
        let p = JoinUrl {
            key: "K",
            device: ID,
            text: &text,
            ..Default::default()
        };
        // a title that makes this text's URL one character too long
        let title = "b".repeat(URL_MAX + 1 - len_with(&p, 0));
        let p = JoinUrl { title: &title, ..p };
        let want = format!("ab{}\u{2026}", "\u{1F600}".repeat(8));
        let shrunk = url_of(&JoinUrl { text: &want, ..p });
        assert!(shrunk.len() < URL_MAX);
        assert_eq!(url_of(&p), shrunk);
    }
    #[test]
    fn the_rounds_after_the_text_drop_say_then_icon_then_the_title_in_the_link() {
        let link = "https://x/r.html#a=1&c=Some%20chat&p=2";
        let blank = "https://x/r.html#a=1&c=&p=2";
        let full = JoinUrl {
            key: "K",
            device: ID,
            text: "short",
            link,
            icon: "https://i/c.png",
            say: "T is done",
            language: "en",
            ..Default::default()
        };
        let variants = [
            full,
            JoinUrl {
                say: "",
                language: "",
                ..full
            },
            JoinUrl {
                say: "",
                language: "",
                icon: "",
                ..full
            },
            JoinUrl {
                say: "",
                language: "",
                icon: "",
                link: blank,
                ..full
            },
        ];
        for (k, v) in variants.iter().enumerate() {
            // a title that makes variant k exactly fit, and the ones before it not
            let title = "b".repeat(URL_MAX - len_with(v, 0));
            let want = url_of(&JoinUrl {
                title: &title,
                ..*v
            });
            assert_eq!(want.len(), URL_MAX, "variant {k}");
            assert_eq!(
                url_of(&JoinUrl {
                    title: &title,
                    ..full
                }),
                want,
                "variant {k}"
            );
        }
        // still too long after the last round: the URL goes as it is
        let title = "b".repeat(URL_MAX - len_with(&variants[3], 0) + 50);
        let got = url_of(&JoinUrl {
            title: &title,
            ..full
        });
        assert_eq!(got.len(), URL_MAX + 50);
        assert!(!got.contains("&say=") && !got.contains("&icon="));
        assert!(got.contains(&uri_part(blank)));
    }

    #[test]
    fn blanking_c_takes_every_value_and_only_when_one_has_text() {
        assert_eq!(
            blank_c("h#v=2&c=Title&p=1").as_deref(),
            Some("h#v=2&c=&p=1")
        );
        assert_eq!(blank_c("h#c=Title").as_deref(), Some("h#c="));
        assert_eq!(blank_c("h#c=a&c=b").as_deref(), Some("h#c=&c="));
        assert_eq!(blank_c("h#c=&p=1"), None);
        assert_eq!(blank_c("h#c="), None);
        assert_eq!(blank_c("h#abc=1&p=1"), None);
        assert_eq!(blank_c("no fragment"), None);
        // `[^&]*` runs over a `#`
        assert_eq!(blank_c("h#c=a#c=b").as_deref(), Some("h#c="));
        assert_eq!(blank_c("h#c=\u{D55C}\u{AE00}&x").as_deref(), Some("h#c=&x"));
        // `-match` and `-replace` ignore case; `$1` keeps the link's own
        assert_eq!(
            blank_c("h#v=2&C=Title&p=1").as_deref(),
            Some("h#v=2&C=&p=1")
        );
        assert_eq!(blank_c("h#C=a&c=b").as_deref(), Some("h#C=&c="));
        assert_eq!(blank_c("h#C=&p=1"), None);
        // a lone `&c` at the very end is no `c=`
        assert_eq!(blank_c("h&c"), None);
    }

    fn cfg(join: Value) -> Value {
        json!({ "join": join })
    }

    fn pushed(cfg: &Value, p: &JoinPush) -> Result<String, String> {
        push_url(cfg, p, &Culture::invariant(), Flavour::Core)
    }

    #[test]
    fn a_push_needs_a_key_and_a_device() {
        let p = JoinPush::default();
        let no = Err("no key or device set".to_string());
        assert_eq!(pushed(&json!({}), &p), no);
        assert_eq!(pushed(&cfg(json!({ "device": "d" })), &p), no);
        assert_eq!(
            pushed(
                &cfg(json!({ "apiKey": { "value": "k", "protected": false } })),
                &p
            ),
            no
        );
        assert_eq!(
            pushed(
                &cfg(json!({ "apiKey": { "value": "", "protected": false }, "device": "d" })),
                &p
            ),
            no
        );
        assert_eq!(
            pushed(
                &cfg(json!({ "apiKey": { "value": "k", "protected": false }, "device": "" })),
                &p
            ),
            no
        );
    }

    fn open_cfg(extra: Value) -> Value {
        let mut j = json!({ "apiKey": { "value": "KEY", "protected": false }, "device": "Pixel" });
        j.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        cfg(j)
    }

    #[test]
    fn the_icon_is_chatqs_unless_the_property_exists() {
        let p = JoinPush {
            title: "t",
            text: "x",
            ..Default::default()
        };
        let icon = format!("&icon={}", uri_part(JOIN_ICON));
        assert!(pushed(&open_cfg(json!({})), &p).unwrap().contains(&icon));
        assert!(
            pushed(&open_cfg(json!({ "icon": "https://e/i.png" })), &p)
                .unwrap()
                .contains("&icon=https%3A%2F%2Fe%2Fi.png")
        );
        // an empty or null icon is no icon, not the default
        for v in [json!(""), Value::Null] {
            let url = pushed(&open_cfg(json!({ "icon": v })), &p).unwrap();
            assert!(!url.contains("icon="), "{url}");
        }
        assert!(pushed(&open_cfg(json!({})), &p).unwrap().starts_with(&format!(
            "{JOIN_BASE}apikey=KEY&deviceNames=Pixel&title=t&text=x&priority=0&group=chatq&icon="
        )));
    }

    #[test]
    fn the_notification_id_is_per_chat_unless_off_or_tagged() {
        let job = json!({ "sessionId": "0123456789abcdefXYZ" });
        let p = JoinPush {
            job: Some(&job),
            ..Default::default()
        };
        let has = |c: &Value, p: &JoinPush, want: &str| pushed(c, p).unwrap().contains(want);
        assert!(has(
            &open_cfg(json!({})),
            &p,
            "&notificationId=chatq-0123456789ab"
        ));
        // a shorter id is whole
        let short = json!({ "sessionId": "abc" });
        let ps = JoinPush {
            job: Some(&short),
            ..Default::default()
        };
        assert!(has(&open_cfg(json!({})), &ps, "&notificationId=chatq-abc"));
        for off in [json!(false), json!("False"), json!(0)] {
            let c = open_cfg(json!({ "perChat": off }));
            assert!(!has(&c, &p, "notificationId"));
        }
        for on in [json!(true), json!("no"), json!(1), Value::Null] {
            let c = open_cfg(json!({ "perChat": on }));
            assert!(has(&c, &p, "&notificationId=chatq-0123456789ab"));
        }
        // no job, or one with no session: none; a tag wins over everything
        assert!(!has(
            &open_cfg(json!({})),
            &JoinPush::default(),
            "notificationId"
        ));
        let nosid = json!({ "title": "t" });
        let pn = JoinPush {
            job: Some(&nosid),
            ..Default::default()
        };
        assert!(!has(&open_cfg(json!({})), &pn, "notificationId"));
        let tagged = JoinPush { tag: "perm-1", ..p };
        assert!(has(&open_cfg(json!({})), &tagged, "&notificationId=perm-1"));
        let c = open_cfg(json!({ "perChat": false }));
        assert!(has(&c, &tagged, "&notificationId=perm-1"));
    }

    #[test]
    fn a_link_makes_the_push_dismiss_on_touch() {
        let c = open_cfg(json!({}));
        let none = pushed(&c, &JoinPush::default()).unwrap();
        assert!(!none.contains("&url=") && !none.contains("dismissOnTouch"));
        let p = JoinPush {
            link: "https://r/p.html#a=1",
            ..Default::default()
        };
        let url = pushed(&c, &p).unwrap();
        assert!(url.contains("&url=https%3A%2F%2Fr%2Fp.html%23a%3D1&"));
        assert!(url.ends_with("&dismissOnTouch=true"));
    }

    #[test]
    fn the_spoken_line_needs_an_event_and_no_quick_and_no_no_say() {
        let c = open_cfg(json!({ "say": ["done"] }));
        let job = json!({ "title": "T" });
        let base = JoinPush {
            job: Some(&job),
            event: "done",
            ..Default::default()
        };
        let say = pushed(&c, &base).unwrap();
        assert!(say.contains("&say=T%20is%20done&language=en&"), "{say}");
        for p in [
            JoinPush { event: "", ..base },
            JoinPush {
                quick: true,
                ..base
            },
            JoinPush {
                no_say: true,
                ..base
            },
            JoinPush {
                event: "failed",
                ..base
            },
        ] {
            assert!(!pushed(&c, &p).unwrap().contains("&say="));
        }
        // the text join_say reads is the one the push carries
        let usage = JoinPush {
            event: "usage",
            text: "Claude 5h 95%",
            ..Default::default()
        };
        let c = open_cfg(json!({ "say": ["usage"] }));
        assert!(
            pushed(&c, &usage)
                .unwrap()
                .contains("&say=Claude%20usage%20at%2095%20percent&")
        );
    }

    // send_join over a scripted transport

    use crate::testing::Scripted;

    fn send(c: &Value, p: &JoinPush, t: &Scripted) -> (Option<String>, Vec<Duration>) {
        let slept = std::cell::RefCell::new(Vec::new());
        let r = send_join(c, p, &Culture::invariant(), Flavour::Core, t, &|d| {
            slept.borrow_mut().push(d)
        });
        (r, slept.into_inner())
    }

    #[test]
    fn a_reply_with_success_is_sent_on_the_first_try() {
        let t = Scripted::default();
        t.reply(None, r#"{"success":true,"userAuthError":false}"#);
        let (r, slept) = send(&open_cfg(json!({})), &JoinPush::default(), &t);
        assert_eq!(r, None);
        assert!(slept.is_empty());
        let calls = t.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].method, Method::Get);
        assert!(calls[0].url.starts_with(JOIN_BASE));
        assert_eq!(calls[0].timeout, Duration::from_secs(20));
    }

    /// A refusal is the service's own words, and is not asked again.
    #[test]
    fn a_refusal_is_its_error_message_and_not_retried() {
        let t = Scripted::default();
        t.reply(
            None,
            r#"{"success":false,"errorMessage":"Device not found"}"#,
        );
        let (r, slept) = send(&open_cfg(json!({})), &JoinPush::default(), &t);
        assert_eq!(r.as_deref(), Some("Device not found"));
        assert_eq!(t.calls().len(), 1);
        assert!(slept.is_empty());
    }

    /// `if ($err)`: a refusal with no words, and a reply that is not JSON,
    /// read as sent.
    #[test]
    fn an_empty_error_or_a_reply_that_is_not_json_reads_as_sent() {
        for body in [r#"{"success":false}"#, "<html>ok</html>", ""] {
            let t = Scripted::default();
            t.reply(None, body);
            let (r, _) = send(&open_cfg(json!({})), &JoinPush::default(), &t);
            assert!(r.is_none_or(|e| e.is_empty()), "{body}");
        }
    }

    #[test]
    fn a_failing_request_is_tried_three_times_with_2_and_4_seconds_between() {
        let t = Scripted::default();
        t.fail(None, "no answer in 20 s");
        t.fail(None, "no answer in 20 s");
        t.fail(None, "the connection was refused");
        let (r, slept) = send(&open_cfg(json!({})), &JoinPush::default(), &t);
        assert_eq!(r.as_deref(), Some("the connection was refused"));
        assert_eq!(t.calls().len(), 3);
        assert_eq!(slept, [Duration::from_secs(2), Duration::from_secs(4)]);
    }

    #[test]
    fn a_second_try_that_answers_ends_the_loop() {
        let t = Scripted::default();
        t.fail(None, "x");
        t.reply(None, r#"{"success":true}"#);
        let (r, slept) = send(&open_cfg(json!({})), &JoinPush::default(), &t);
        assert_eq!(r, None);
        assert_eq!(t.calls().len(), 2);
        assert_eq!(slept, [Duration::from_secs(2)]);
    }

    #[test]
    fn quick_is_one_try_of_8_seconds() {
        let t = Scripted::default();
        t.fail(None, "x");
        let p = JoinPush {
            quick: true,
            ..Default::default()
        };
        let (r, slept) = send(&open_cfg(json!({})), &p, &t);
        assert_eq!(r.as_deref(), Some("x"));
        assert_eq!(t.calls().len(), 1);
        assert_eq!(t.calls()[0].timeout, Duration::from_secs(8));
        assert!(slept.is_empty());
    }

    #[test]
    fn no_key_is_no_request() {
        let t = Scripted::default();
        let (r, _) = send(&json!({}), &JoinPush::default(), &t);
        assert_eq!(r.as_deref(), Some("no key or device set"));
        assert!(t.calls().is_empty());
    }
}
