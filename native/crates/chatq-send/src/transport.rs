//! The Transport trait with its Request and Reply: the one door the crate's
//! HTTP goes through, so chatqd can hand it ureq and the tests a recording
//! one. The overlay's alerts are sent by `chatqd outbox`, a process of
//! chatqd's, so the collector needs no transport of its own.
//! The crate has no HTTP crate of its own. It first came with down.rs, the
//! first module to send; Join's and ntfy's retries use it too.

use std::time::Duration;

/// The three verbs the channels use: GET is Join's push, POST of JSON is
/// ntfy's publish, POST and PUT of text are the down topic, POST of bytes is
/// Web Push.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
}

impl Method {
    /// The verb's name, as a header line writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
        }
    }
}

/// One request: no retry, no redirect policy of its own.
pub struct Request<'a> {
    pub method: Method,
    pub url: &'a str,
    /// In the order they are sent
    pub headers: &'a [(&'a str, &'a str)],
    pub content_type: Option<&'a str>,
    pub body: &'a [u8],
    pub timeout: Duration,
}

/// What came back: a status in 200..300 and the body as text.
pub struct Reply {
    pub status: u16,
    pub body: String,
}

pub trait Transport {
    /// One request, no retry. Err is the failure's fixed text (D4). A status
    /// outside 200..300 is an Err, as Invoke-RestMethod and Invoke-WebRequest
    /// throw on it.
    fn send(&self, r: &Request) -> Result<Reply, String>;

    /// [Transport::send] that follows no redirect, as a push goes: a 3xx is
    /// an Err.
    fn send_direct(&self, r: &Request) -> Result<Reply, String> {
        self.send(r)
    }
}

/// The loop [Send-ChatqJoin](src/alerts.ps1) and [Send-ChatqNtfy](src/alerts.ps1)
/// share: 3 tries (1 with `quick`), `2 * try` seconds between them, each with
/// the timeout the caller's request gets (8 s with `quick`, else 20 s). `one`
/// makes the request: Ok(None) is sent, Ok(Some) is an answer that is an
/// error and is not tried again (a Join refusal), Err is a failure that is.
/// The last Err is returned after the last try. An empty answer counts as
/// sent, as the caller's `if ($err)` does.
pub fn with_retries(
    quick: bool,
    sleep: &dyn Fn(Duration),
    one: &mut dyn FnMut(Duration) -> Result<Option<String>, String>,
) -> Option<String> {
    let tries: u64 = if quick { 1 } else { 3 };
    let timeout = Duration::from_secs(if quick { 8 } else { 20 });
    let mut last = String::new();
    for t in 1..=tries {
        match one(timeout) {
            Ok(r) => return r.filter(|e| !e.is_empty()),
            Err(e) => {
                last = e;
                if t < tries {
                    sleep(Duration::from_secs(2 * t));
                }
            }
        }
    }
    Some(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(
        quick: bool,
        answers: &[Result<Option<String>, String>],
    ) -> (Option<String>, usize, Vec<u64>, Vec<u64>) {
        let slept = RefCell::new(Vec::new());
        let timeouts = RefCell::new(Vec::new());
        let mut n = 0;
        let r = with_retries(quick, &|d| slept.borrow_mut().push(d.as_secs()), &mut |t| {
            timeouts.borrow_mut().push(t.as_secs());
            n += 1;
            answers[n - 1].clone()
        });
        (r, n, slept.into_inner(), timeouts.into_inner())
    }

    #[test]
    fn a_failure_is_tried_three_times_with_2_then_4_seconds_between() {
        let e = |s: &str| Err(s.to_string());
        let (r, n, slept, timeouts) = run(false, &[e("a"), e("b"), e("c")]);
        assert_eq!(r.as_deref(), Some("c"));
        assert_eq!(n, 3);
        assert_eq!(slept, [2, 4]);
        assert_eq!(timeouts, [20, 20, 20]);
    }

    #[test]
    fn a_try_that_goes_ends_the_loop() {
        let (r, n, slept, _) = run(false, &[Err("a".into()), Ok(None), Err("never".into())]);
        assert_eq!((r, n, slept), (None, 2, vec![2]));
    }

    #[test]
    fn quick_is_one_try_of_8_seconds_and_no_sleep() {
        let (r, n, slept, timeouts) = run(true, &[Err("a".into())]);
        assert_eq!((r.as_deref(), n), (Some("a"), 1));
        assert!(slept.is_empty());
        assert_eq!(timeouts, [8]);
    }

    #[test]
    fn an_answer_that_is_an_error_is_not_tried_again_and_an_empty_one_is_sent() {
        let (r, n, _, _) = run(false, &[Ok(Some("quota".into()))]);
        assert_eq!((r.as_deref(), n), (Some("quota"), 1));
        let (r, n, _, _) = run(false, &[Ok(Some(String::new()))]);
        assert_eq!((r, n), (None, 1));
    }
}
