//! The ntfy push's payload (spec 4.4): the server, the JSON body and the
//! bearer token. The POST, its retries and the 8 s or 20 s timeout are
//! [post_ntfy]'s, over the Transport.

use crate::look::Button;
use crate::transport::{Method, Request, Transport, with_retries};
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::secret;
use serde_json::{Map, Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

/// The most an ntfy publish may be. Its JSON
/// body is read up to twice the server's message limit (4096 by default), so
/// a push past this goes without its buttons.
pub const MAX_BYTES: usize = 8000;

/// What an ntfy push publishes.
pub struct NtfyPush {
    /// `cfg.ntfy.server` without its final slashes, else `https://ntfy.sh`;
    /// the POST goes to it.
    pub server: String,
    /// The JSON body, compact (D5).
    pub body: String,
    /// `Authorization: Bearer <this>`, when `ntfy.token` opens.
    pub bearer: Option<Zeroizing<String>>,
    /// The buttons were dropped for [MAX_BYTES]: the caller adds `ntfy:
    /// buttons left out - the push would pass 8000 bytes` to its report (when
    /// the report already holds a line: spec 4.1 step 12).
    pub buttons_left_out: bool,
}

/// `$server -match '^https://'`, case-blind as `-match` is.
pub fn is_https(server: &str) -> bool {
    server
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

/// An ntfy push up to its request: `Err("no topic set")`
/// without a topic. The push is published as JSON to the server root, not
/// with Title and Priority headers (.NET Framework will not put Hangul into
/// a header). `click` is the reply link a tap opens, kept only over https
/// (the pairing link names the reply topic, and a server reached in the
/// clear would show it to the whole network). `buttons` become ntfy `view`
/// actions, each the click link with `&do=<act>`, only with a click that
/// holds a `#` (without a fragment `&do=` would land in the page's path);
/// never an `http` action, which the ntfy app cannot sign at tap time.
pub fn ntfy_push(
    cfg: &Value,
    title: &str,
    text: &str,
    priority: i32,
    click: &str,
    buttons: &[Button],
) -> Result<NtfyPush, String> {
    let ntfy = get(Some(cfg), "ntfy");
    let topic = secret::unprotect(get(ntfy, "topic")).filter(|t| !t.is_empty());
    let Some(topic) = topic else {
        return Err("no topic set".to_string());
    };
    let server = match get(ntfy, "server") {
        v if truthy(v) => to_ps_string(v).trim_end_matches('/').to_string(),
        _ => "https://ntfy.sh".to_string(),
    };
    let mut msg = Map::new();
    msg.insert("topic".into(), json!(&**topic));
    msg.insert("title".into(), json!(title));
    msg.insert("message".into(), json!(text));
    msg.insert("tags".into(), json!(["robot"]));
    // chatq's 0/1/2 onto ntfy's default/high/urgent
    msg.insert(
        "priority".into(),
        json!([3, 4, 5][priority.clamp(0, 2) as usize]),
    );
    let with_click = !click.is_empty() && is_https(&server);
    if with_click {
        msg.insert("click".into(), json!(click));
    }
    let mut body = Value::Object(msg.clone()).to_string();
    let mut buttons_left_out = false;
    if with_click && click.contains('#') && !buttons.is_empty() {
        let actions: Vec<Value> = buttons
            .iter()
            .map(|b| {
                json!({
                    "action": "view",
                    "label": b.label,
                    "url": format!("{click}&do={}", b.act),
                    "clear": true,
                })
            })
            .collect();
        msg.insert("actions".into(), Value::Array(actions));
        let with_actions = Value::Object(msg).to_string();
        if with_actions.len() <= MAX_BYTES {
            body = with_actions;
        } else {
            buttons_left_out = true;
        }
    }
    // `$Cfg.ntfy.token`: only a property that exists is opened
    let bearer = secret::unprotect(get(ntfy, "token")).filter(|t| !t.is_empty());
    Ok(NtfyPush {
        server,
        body,
        bearer,
        buttons_left_out,
    })
}

/// The request for a push [ntfy_push] made:
/// the POST of its body to the server root, `application/json;
/// charset=utf-8`, a bearer token when one opens, 3 tries (once with `quick`,
/// 8 s instead of 20), `sleep` between, the last failure returned. None when
/// sent.
pub fn post_ntfy(
    push: &NtfyPush,
    quick: bool,
    transport: &dyn Transport,
    sleep: &dyn Fn(Duration),
) -> Option<String> {
    let auth = push
        .bearer
        .as_ref()
        .map(|t| Zeroizing::new(format!("Bearer {}", t.as_str())));
    let headers: Vec<(&str, &str)> = auth.iter().map(|a| ("Authorization", a.as_str())).collect();
    with_retries(quick, sleep, &mut |timeout| {
        transport
            .send(&Request {
                method: Method::Post,
                url: &push.server,
                headers: &headers,
                content_type: Some("application/json; charset=utf-8"),
                body: push.body.as_bytes(),
                timeout,
            })
            .map(|_| None)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::buttons;

    fn cfg(ntfy: Value) -> Value {
        json!({ "ntfy": ntfy })
    }

    fn open(extra: Value) -> Value {
        let mut n = json!({ "topic": { "value": "my-topic", "protected": false } });
        n.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        cfg(n)
    }

    /// Retry and Skip: a failed alert about a chat.
    fn failed_buttons() -> Vec<Button> {
        let job = json!({ "sessionId": "s1", "state": "failed" });
        buttons("failed", Some(&job), "", false)
    }

    fn push(c: &Value, click: &str, b: &[Button]) -> NtfyPush {
        ntfy_push(c, "T", "body", 1, click, b).unwrap()
    }

    #[test]
    fn no_topic_is_no_push() {
        let no = |c: Value| ntfy_push(&c, "T", "x", 0, "", &[]).err();
        let msg = Some("no topic set".to_string());
        assert_eq!(no(json!({})), msg);
        assert_eq!(no(cfg(json!({}))), msg);
        assert_eq!(
            no(cfg(json!({ "topic": { "value": "", "protected": false } }))),
            msg
        );
        assert_eq!(no(cfg(json!({ "topic": "bare" }))), msg);
    }

    #[test]
    fn the_body_is_the_messages_keys_in_order() {
        let p = push(&open(json!({})), "", &[]);
        assert_eq!(p.server, "https://ntfy.sh");
        assert_eq!(
            p.body,
            r#"{"topic":"my-topic","title":"T","message":"body","tags":["robot"],"priority":4}"#
        );
        assert!(p.bearer.is_none() && !p.buttons_left_out);
        // Hangul, an emoji and the middle dot go as they are, not as \u escapes
        let p = ntfy_push(
            &open(json!({})),
            "\u{2705} \u{D55C}\u{AE00}",
            "a \u{b7} b",
            0,
            "",
            &[],
        );
        assert_eq!(
            p.unwrap().body,
            "{\"topic\":\"my-topic\",\"title\":\"\u{2705} \u{D55C}\u{AE00}\",\"message\":\"a \u{b7} b\",\"tags\":[\"robot\"],\"priority\":3}"
        );
    }

    #[test]
    fn the_priority_is_clamped_onto_3_4_5() {
        let p = |n: i32| {
            let b = ntfy_push(&open(json!({})), "T", "x", n, "", &[])
                .unwrap()
                .body;
            b.rsplit_once("\"priority\":")
                .unwrap()
                .1
                .trim_end_matches('}')
                .to_string()
        };
        assert_eq!([p(-5), p(0), p(1), p(2), p(9)], ["3", "3", "4", "5", "5"]);
    }

    #[test]
    fn the_server_loses_its_final_slashes() {
        let server = |s: Value| push(&open(json!({ "server": s })), "", &[]).server;
        assert_eq!(
            server(json!("https://n.example.com///")),
            "https://n.example.com"
        );
        assert_eq!(
            server(json!("http://192.168.0.2:8080/")),
            "http://192.168.0.2:8080"
        );
        // unset, null or empty: ntfy.sh
        for v in [Value::Null, json!("")] {
            assert_eq!(server(v), "https://ntfy.sh");
        }
    }

    #[test]
    fn a_click_goes_only_over_https() {
        let link = "https://r.example/reply.html#a=1";
        let body = |s: Value| push(&open(json!({ "server": s })), link, &[]).body;
        assert!(
            body(json!("https://n.example"))
                .ends_with(&format!("\"priority\":4,\"click\":\"{link}\"}}"))
        );
        assert!(body(json!("HTTPS://n.example")).contains("\"click\""));
        assert!(!body(json!("http://n.example")).contains("click"));
        // an empty click is none
        assert!(!push(&open(json!({})), "", &[]).body.contains("click"));
    }

    #[test]
    fn buttons_are_view_actions_on_the_click_link() {
        let link = "https://r.example/reply.html#a=1&c=T";
        let b = failed_buttons();
        assert!(!b.is_empty());
        let p = push(&open(json!({})), link, &b);
        assert!(!p.buttons_left_out);
        let v: Value = serde_json::from_str(&p.body).unwrap();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "topic", "title", "message", "tags", "priority", "click", "actions"
            ]
        );
        let actions = v["actions"].as_array().unwrap();
        assert_eq!(actions.len(), b.len());
        for (a, b) in actions.iter().zip(&b) {
            assert_eq!(
                a.to_string(),
                format!(
                    "{{\"action\":\"view\",\"label\":\"{}\",\"url\":\"{link}&do={}\",\"clear\":true}}",
                    b.label, b.act
                )
            );
        }
        // no buttons: no actions key
        assert!(!push(&open(json!({})), link, &[]).body.contains("actions"));
    }

    #[test]
    fn no_actions_without_a_fragment_or_an_https_click() {
        let b = failed_buttons();
        let plain = push(&open(json!({})), "https://r.example/reply.html", &b);
        assert!(!plain.body.contains("actions") && !plain.buttons_left_out);
        let http = open(json!({ "server": "http://n.example" }));
        let p = push(&http, "https://r.example/r.html#a=1", &b);
        assert!(!p.body.contains("click") && !p.body.contains("actions"));
    }

    #[test]
    fn a_push_past_8000_bytes_goes_without_its_buttons() {
        // ntfy refuses a JSON publish past twice its 4096-byte message limit
        assert_eq!(MAX_BYTES, 8000);
        let b = failed_buttons();
        let link = "https://r.example/reply.html#a=1";
        let c = open(json!({}));
        let fits = |text: &str| ntfy_push(&c, "T", text, 1, link, &b).unwrap();
        // the body's size is counted in UTF-8 bytes: Hangul is three each
        let with_buttons = |p: &NtfyPush| p.body.contains("actions");
        let small = fits("x");
        assert!(with_buttons(&small));
        let base = small.body.len();
        // exactly 8000 still fits; one byte more does not
        let at = fits(&"x".repeat(MAX_BYTES - base + 1));
        assert!(with_buttons(&at) && at.body.len() == MAX_BYTES && !at.buttons_left_out);
        let over = fits(&"x".repeat(MAX_BYTES - base + 2));
        assert!(!with_buttons(&over) && over.buttons_left_out);
        assert!(!over.body.contains("actions") && over.body.len() < MAX_BYTES);
        let han = fits(&"\u{D55C}".repeat(MAX_BYTES / 3));
        assert!(han.buttons_left_out);
        // the plain body is sent as it is, however long: nothing else is cut
        let long = fits(&"x".repeat(20_000));
        assert!(long.buttons_left_out && long.body.len() > 20_000);
    }

    #[test]
    fn the_token_opens_into_a_bearer_only_when_it_is_there() {
        let tok = |v: Value| push(&open(json!({ "token": v })), "", &[]).bearer;
        let open_tok = tok(json!({ "value": "tk_123", "protected": false }));
        assert_eq!(open_tok.as_deref().map(String::as_str), Some("tk_123"));
        assert!(tok(Value::Null).is_none());
        assert!(tok(json!({ "value": "", "protected": false })).is_none());
        assert!(push(&open(json!({})), "", &[]).bearer.is_none());
    }

    // post_ntfy over a scripted transport

    use crate::testing::Scripted;

    fn post(p: &NtfyPush, quick: bool, t: &Scripted) -> (Option<String>, Vec<Duration>) {
        let slept = std::cell::RefCell::new(Vec::new());
        let r = post_ntfy(p, quick, t, &|d| slept.borrow_mut().push(d));
        (r, slept.into_inner())
    }

    #[test]
    fn the_push_is_one_json_post_to_the_server_root() {
        let t = Scripted::default();
        let p = push(&open(json!({ "server": "https://n.example/" })), "", &[]);
        let (r, slept) = post(&p, false, &t);
        assert_eq!(r, None);
        assert!(slept.is_empty());
        let calls = t.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].method, Method::Post);
        assert_eq!(calls[0].url, "https://n.example");
        assert_eq!(
            calls[0].content_type.as_deref(),
            Some("application/json; charset=utf-8")
        );
        assert_eq!(calls[0].text(), p.body);
        assert_eq!(calls[0].timeout, Duration::from_secs(20));
        // no token, no Authorization
        assert!(calls[0].headers.is_empty());
    }

    #[test]
    fn a_token_goes_as_a_bearer_header() {
        let t = Scripted::default();
        let c = open(json!({ "token": { "value": "tk_123", "protected": false } }));
        post(&push(&c, "", &[]), false, &t);
        assert_eq!(t.calls()[0].header("Authorization"), Some("Bearer tk_123"));
    }

    #[test]
    fn a_failure_is_tried_three_times_and_the_last_is_returned() {
        let t = Scripted::default();
        t.fail(None, "a").fail(None, "b").fail(None, "c");
        let (r, slept) = post(&push(&open(json!({})), "", &[]), false, &t);
        assert_eq!(r.as_deref(), Some("c"));
        assert_eq!(t.calls().len(), 3);
        assert_eq!(slept, [Duration::from_secs(2), Duration::from_secs(4)]);
    }

    #[test]
    fn quick_is_one_try_of_8_seconds() {
        let t = Scripted::default();
        t.fail(None, "a");
        let (r, slept) = post(&push(&open(json!({})), "", &[]), true, &t);
        assert_eq!(r.as_deref(), Some("a"));
        assert_eq!(t.calls().len(), 1);
        assert_eq!(t.calls()[0].timeout, Duration::from_secs(8));
        assert!(slept.is_empty());
    }
}
