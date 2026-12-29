//! The ntfy poll's one HTTPS GET (SPEC 7 "M3: Native listening"), as
//! the reply poll makes it: no Authorization header,
//! the body read whole and decoded once, never a throw. A fresh agent per
//! poll burst, dropped after it, so nothing of TLS stays between polls.

use chatq_send::Method;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// One deadline for the whole call, connect to last body byte: PowerShell's
/// `-TimeoutSec 8`, the loop's reply poll's
/// (`PollArgs::loop_poll`). A run's tick
/// and any other caller bring their own to [get_within].
pub const TIMEOUT: Duration = Duration::from_secs(8);
/// Windows PowerShell 5.1's `MaximumRedirection` default; ureq's own is 10.
const MAX_REDIRECTS: u32 = 5;
/// ureq's own `read_to_vec` limit, kept and named: 10 MiB is about 25,000
/// ntfy lines, far past any poll's `since` window.
const BODY_LIMIT: u64 = 10 * 1024 * 1024;

/// Why a fetch failed, as a fixed text: ureq's own messages may carry the
/// URL, and so the topic, which no log line may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    Timeout,
    HostNotFound,
    Connect,
    /// the system refused this exe the connect itself (WSAEACCES, 10013):
    /// a firewall blocking programs by default, which lets PowerShell out
    Forbidden,
    Tls,
    Proxy,
    ProxyAuth,
    Status(u16),
    TooBig,
    Redirects,
    BadUrl,
    Other,
}

impl Fail {
    pub fn text(self) -> String {
        match self {
            Fail::Timeout => "the request timed out".into(),
            Fail::HostNotFound => "the server's name did not resolve".into(),
            Fail::Connect => "the connection failed".into(),
            Fail::Forbidden if cfg!(windows) => {
                "Windows does not let chatqd connect (a firewall?)".into()
            }
            Fail::Forbidden => "the system does not let chatqd connect (a firewall?)".into(),
            Fail::Tls => "the TLS handshake failed".into(),
            Fail::Proxy => "the proxy refused the connection".into(),
            Fail::ProxyAuth => "proxy needs authentication".into(),
            Fail::Status(code) => format!("the server answered {code}"),
            Fail::TooBig => "the answer was too long".into(),
            Fail::Redirects => "too many redirects".into(),
            Fail::BadUrl => "the address is not usable".into(),
            Fail::Other => "the request failed".into(),
        }
    }

    fn of(e: &ureq::Error) -> Fail {
        use ureq::Error as E;
        match e {
            E::Timeout(_) => Fail::Timeout,
            E::HostNotFound => Fail::HostNotFound,
            // std reads WSAEACCES (and EACCES/EPERM) as PermissionDenied
            E::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied => Fail::Forbidden,
            E::ConnectionFailed | E::Io(_) => Fail::Connect,
            E::Tls(_) | E::NativeTls(_) | E::Der(_) | E::Pem(_) => Fail::Tls,
            E::ConnectProxyFailed(why) if why.starts_with("proxy server responded 407") => {
                Fail::ProxyAuth
            }
            E::ConnectProxyFailed(_) | E::InvalidProxyUrl => Fail::Proxy,
            E::StatusCode(code) => Fail::Status(*code),
            E::BodyExceedsLimit(_) | E::LargeResponseHeader(..) => Fail::TooBig,
            E::TooManyRedirects | E::RedirectFailed => Fail::Redirects,
            E::BadUri(_) | E::Http(_) => Fail::BadUrl,
            _ => Fail::Other,
        }
    }
}

/// The agent for one burst: native TLS (SChannel) with the system's roots,
/// set by hand since ureq's defaults are rustls and WebPki roots; no
/// environment proxy, only `proxy`, the one resolved from the system. Its
/// one deadline is `timeout`.
pub(crate) fn agent(proxy: Option<&str>, timeout: Duration) -> Result<Agent, Fail> {
    agent_with(proxy, timeout, MAX_REDIRECTS)
}

/// [agent] that follows `redirects` at most.
pub(crate) fn agent_with(
    proxy: Option<&str>,
    timeout: Duration,
    redirects: u32,
) -> Result<Agent, Fail> {
    let proxy = match proxy {
        Some(p) => Some(ureq::Proxy::new(p).map_err(|_| Fail::Proxy)?),
        None => None,
    };
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Ok(Agent::config_builder()
        .tls_config(tls)
        .proxy(proxy)
        .timeout_global(Some(timeout))
        .max_redirects(redirects)
        .build()
        .into())
}

/// One GET of `url` through `proxy` (None: direct) within `timeout`, the
/// body decoded as UTF-8 with bad bytes replaced, as .NET's
/// `UTF8Encoding.GetString` does.
pub fn fetch(url: &str, proxy: Option<&str>, timeout: Duration) -> Result<String, Fail> {
    let agent = agent(proxy, timeout)?;
    let mut resp = agent.get(url).call().map_err(|e| Fail::of(&e))?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(BODY_LIMIT)
        .read_to_vec()
        .map_err(|e| Fail::of(&e))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The `connectForbidden` seam's [get]: the connect refused as a firewall
/// refuses it (WSAEACCES on Windows, EACCES elsewhere), read by the same
/// mapping; nothing is sent anywhere.
pub fn get_forbidden(_url: &str) -> Result<String, Fail> {
    let code = if cfg!(windows) { 10013 } else { 13 };
    let e = std::io::Error::from_raw_os_error(code);
    Err(Fail::of(&ureq::Error::Io(e)))
}

/// The system proxy for an origin, cached: resolving it can mean WPAD,
/// seconds long. Resolved again after [PROXY_FOR], so a network change is
/// picked up, and at once after a failure that names the route.
/// One route, keyed by origin: ntfy and the status page are two origins, so
/// they evict each other's route during an outage.
/// Deferred: DEFERRED.md "A proxy route per origin"
static PROXY: Mutex<Option<Route>> = Mutex::new(None);
/// How long a resolved proxy is kept.
const PROXY_FOR: Duration = Duration::from_secs(5 * 60);

struct Route {
    origin: String,
    proxy: Option<String>,
    at: Instant,
}

/// The host of `scheme://[user@]host[:port]/…`.
pub(crate) fn url_host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    if let Some(v6) = auth.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6);
    }
    auth.split(':').next().unwrap_or(auth)
}

/// `Uri.IsLoopback`: `localhost`, 127.0.0.0/8 or `::1`.
pub(crate) fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// `scheme://authority/` of `url`: all the proxy lookup sees, so neither
/// the topic nor `since` reaches a PAC script.
fn origin(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let auth = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    format!("{scheme}://{auth}/")
}

/// Does `fail` through `proxy` say the route is wrong? A proxy refusing,
/// asking for credentials, or not answering; a server's own answer says
/// nothing about the route to it.
fn route_failed(fail: Fail, proxy: bool) -> bool {
    match fail {
        Fail::Proxy | Fail::ProxyAuth => true,
        Fail::Connect | Fail::HostNotFound | Fail::Timeout => proxy,
        _ => false,
    }
}

/// [fetch] through the system's proxy for `url`, within `timeout`. ureq
/// tunnels plain http through CONNECT as well, so a proxy's 407 is a CONNECT
/// failure; a 407 answered through a proxy all the same is
/// [Fail::ProxyAuth] too.
pub fn get_within(url: &str, timeout: Duration) -> Result<String, Fail> {
    let key = origin(url);
    let now = Instant::now();
    let proxy = {
        let mut cache = PROXY.lock().unwrap_or_else(|e| e.into_inner());
        match &*cache {
            Some(r) if r.origin == key && now.duration_since(r.at) < PROXY_FOR => r.proxy.clone(),
            _ => {
                let proxy = crate::sys::system_proxy(&key);
                *cache = Some(Route {
                    origin: key,
                    proxy: proxy.clone(),
                    at: now,
                });
                proxy
            }
        }
    };
    let r = match fetch(url, proxy.as_deref(), timeout) {
        Err(Fail::Status(407)) if proxy.is_some() => Err(Fail::ProxyAuth),
        r => r,
    };
    if matches!(r, Err(f) if route_failed(f, proxy.is_some())) {
        *PROXY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    r
}

/// [send]'s proxy routes, one per origin: one alert can touch three (Join's
/// appspot, the ntfy server, the down topic's server), and with [PROXY]'s
/// single route each switch would be a new `sys::system_proxy` call, seconds
/// under WPAD. [PROXY] and [get_within] are not changed.
static SEND_PROXY: Mutex<Vec<Route>> = Mutex::new(Vec::new());

/// The route for `key` from `routes`, resolved by `resolve` when there is no
/// route or it is [PROXY_FOR] old. Routes past their time are dropped on the
/// way, so the list never holds more than the origins of the last 5 minutes.
fn route_for(
    routes: &mut Vec<Route>,
    key: &str,
    now: Instant,
    resolve: impl FnOnce(&str) -> Option<String>,
) -> Option<String> {
    routes.retain(|r| now.duration_since(r.at) < PROXY_FOR);
    if let Some(r) = routes.iter().find(|r| r.origin == key) {
        return r.proxy.clone();
    }
    let proxy = resolve(key);
    routes.push(Route {
        origin: key.to_string(),
        proxy: proxy.clone(),
        at: now,
    });
    proxy
}

/// One request of chatq-send through the
/// system's proxy for its origin, within `timeout`: the status (always in
/// 200..300, as Invoke-RestMethod throws on the rest) and the body decoded as
/// [fetch] decodes it. `content_type` is sent as a header after `headers`.
/// A proxy's 407 is [Fail::ProxyAuth], as in [get_within], and a failure that
/// names the route drops this origin's route only.
pub fn send(
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    content_type: Option<&str>,
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, String), Fail> {
    send_following(
        method,
        url,
        headers,
        content_type,
        body,
        timeout,
        MAX_REDIRECTS,
    )
}

/// [send] following `redirects` at most: 0 for a push, whose 3xx is then a
/// failure.
pub fn send_following(
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    content_type: Option<&str>,
    body: &[u8],
    timeout: Duration,
    redirects: u32,
) -> Result<(u16, String), Fail> {
    let key = origin(url);
    let proxy = {
        let mut routes = SEND_PROXY.lock().unwrap_or_else(|e| e.into_inner());
        route_for(&mut routes, &key, Instant::now(), crate::sys::system_proxy)
    };
    let r = match call(
        method,
        url,
        headers,
        content_type,
        body,
        proxy.as_deref(),
        timeout,
        redirects,
    ) {
        Err(Fail::Status(407)) if proxy.is_some() => Err(Fail::ProxyAuth),
        r => r,
    };
    if matches!(r, Err(f) if route_failed(f, proxy.is_some())) {
        SEND_PROXY
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|r| r.origin != key);
    }
    r
}

/// [send] without the proxy cache: one request through `proxy`.
#[allow(clippy::too_many_arguments)]
fn call(
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    content_type: Option<&str>,
    body: &[u8],
    proxy: Option<&str>,
    timeout: Duration,
    redirects: u32,
) -> Result<(u16, String), Fail> {
    let agent = agent_with(proxy, timeout, redirects)?;
    let all = headers
        .iter()
        .copied()
        .chain(content_type.map(|c| ("content-type", c)));
    let mut resp = match method {
        Method::Get => {
            let mut b = agent.get(url);
            for (k, v) in all {
                b = b.header(k, v);
            }
            b.call()
        }
        Method::Post | Method::Put => {
            let mut b = match method {
                Method::Put => agent.put(url),
                _ => agent.post(url),
            };
            for (k, v) in all {
                b = b.header(k, v);
            }
            b.send(body)
        }
    }
    .map_err(|e| Fail::of(&e))?;
    let status = resp.status().as_u16();
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(BODY_LIMIT)
        .read_to_vec()
        .map_err(|e| Fail::of(&e))?;
    if !(200..300).contains(&status) {
        return Err(Fail::Status(status));
    }
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_loopback_host_is_never_proxied() {
        for h in ["localhost", "LocalHost", "127.0.0.1", "127.9.8.7", "::1"] {
            assert!(loopback(h), "{h}");
        }
        for h in ["ntfy.sh", "128.0.0.1", "::2", "localhost.example"] {
            assert!(!loopback(h), "{h}");
        }
        assert_eq!(url_host("http://[::1]:8080/"), "::1");
        assert_eq!(url_host("https://u@ntfy.sh:443/t/json?x"), "ntfy.sh");
        assert_eq!(
            origin("https://ntfy.sh/topic/json?poll=1"),
            "https://ntfy.sh/"
        );
    }

    /// A loopback server giving every connection `answer` once its request
    /// head is in (a close with bytes unread is a reset on Windows), or at
    /// once for a TLS hello, which has no head to wait for.
    fn serve(answer: &'static [u8]) -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let (mut head, mut b) = (Vec::new(), [0u8; 1]);
                while !head.ends_with(b"\r\n\r\n")
                    && head.first() != Some(&0x16)
                    && c.read(&mut b).is_ok_and(|n| n == 1)
                {
                    head.push(b[0]);
                }
                let _ = c.write_all(answer);
            }
        });
        at
    }

    #[test]
    fn a_proxy_asking_for_credentials_is_proxy_auth() {
        let proxy = serve(
            b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: NTLM\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        let proxy = format!("http://{proxy}");
        // ureq tunnels a plain-http poll through CONNECT too
        for url in [
            "https://ntfy.invalid/topic/json?poll=1",
            "http://ntfy.invalid/topic/json?poll=1",
        ] {
            assert_eq!(
                fetch(url, Some(&proxy), TIMEOUT),
                Err(Fail::ProxyAuth),
                "{url}"
            );
        }
        assert!(route_failed(Fail::ProxyAuth, true));
    }

    #[test]
    fn a_connect_the_system_refuses_is_forbidden() {
        assert_eq!(get_forbidden("http://127.0.0.1:9/t"), Err(Fail::Forbidden));
        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert_eq!(Fail::of(&ureq::Error::Io(refused)), Fail::Connect);
        assert!(!route_failed(Fail::Forbidden, true), "no proxy is to blame");
        assert!(!Fail::Forbidden.text().contains("http"));
    }

    /// A loopback server that takes every connection and never answers,
    /// holding it open.
    fn silent() -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let held: Vec<_> = l.incoming().flatten().collect();
            drop(held);
        });
        at
    }

    /// The loop's poll still times out at 8 s: reply_tests'
    /// `a_slow_server_times_out_at_8_s` takes it through the poller.
    #[test]
    fn the_reply_polls_deadline_is_8_s() {
        assert_eq!(TIMEOUT, Duration::from_secs(8));
    }

    #[test]
    fn get_within_takes_its_own_deadline() {
        let at = silent();
        let t = Instant::now();
        let r = get_within(&format!("http://{at}/status"), Duration::from_secs(1));
        let took = t.elapsed();
        assert_eq!(r, Err(Fail::Timeout));
        assert!(
            took >= Duration::from_millis(900) && took < Duration::from_secs(4),
            "{took:?}"
        );
    }

    #[test]
    fn tls_against_a_plain_server_fails_as_tls() {
        let at = serve(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let r = fetch(&format!("https://{at}/topic/json"), None, TIMEOUT);
        assert!(matches!(r, Err(Fail::Tls | Fail::Connect)), "{r:?}");
    }

    /// A loopback server that answers every request `status` with `reply`
    /// as its body, after reading the whole request (head and body), and
    /// hands each request's bytes, lowercased in the head, to the channel.
    fn record(status: u16, reply: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let (mut raw, mut b) = (Vec::new(), [0u8; 1]);
                while !raw.ends_with(b"\r\n\r\n") && c.read(&mut b).is_ok_and(|n| n == 1) {
                    raw.push(b[0]);
                }
                let head = String::from_utf8_lossy(&raw).to_lowercase();
                let len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .and_then(|n| n.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                let mut body = vec![0u8; len];
                c.read_exact(&mut body).unwrap();
                let _ = tx.send(format!("{head}{}", String::from_utf8_lossy(&body)));
                let _ = write!(
                    c,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        (at, rx)
    }

    #[test]
    fn send_takes_a_post_a_put_and_a_get_with_their_headers() {
        let (at, rx) = record(200, "{\"success\":true}");
        let url = format!("http://{at}/t");
        let hd = [("Authorization", "Bearer k"), ("X-Title", "Hi")];
        let body = "h\u{e9}llo \u{d55c}".as_bytes();

        let (status, text) = send(
            Method::Post,
            &url,
            &hd,
            Some("application/json; charset=utf-8"),
            body,
            TIMEOUT,
        )
        .unwrap();
        assert_eq!((status, text.as_str()), (200, "{\"success\":true}"));
        let got = rx.recv().unwrap();
        assert!(got.starts_with("post /t http/1.1\r\n"), "{got}");
        assert!(got.contains("\r\nauthorization: bearer k\r\n"), "{got}");
        assert!(got.contains("\r\nx-title: hi\r\n"), "{got}");
        assert!(
            got.contains("\r\ncontent-type: application/json; charset=utf-8\r\n"),
            "{got}"
        );
        assert!(got.contains(&format!("content-length: {}\r\n", body.len())));
        assert!(got.ends_with("\r\n\r\nh\u{e9}llo \u{d55c}"), "{got}");

        send(
            Method::Put,
            &url,
            &hd,
            Some("text/plain"),
            b"sealed",
            TIMEOUT,
        )
        .unwrap();
        let got = rx.recv().unwrap();
        assert!(got.starts_with("put /t http/1.1\r\n"), "{got}");
        assert!(got.contains("\r\ncontent-type: text/plain\r\n"), "{got}");
        assert!(got.contains("\r\nx-title: hi\r\n"), "{got}");
        assert!(got.ends_with("\r\n\r\nsealed"), "{got}");

        send(
            Method::Get,
            &format!("{url}?a=1&b=%20"),
            &hd[1..],
            None,
            b"",
            TIMEOUT,
        )
        .unwrap();
        let got = rx.recv().unwrap();
        assert!(got.starts_with("get /t?a=1&b=%20 http/1.1\r\n"), "{got}");
        assert!(got.contains("\r\nx-title: hi\r\n"), "{got}");
        assert!(!got.contains("authorization"), "{got}");
        assert!(!got.contains("content-type"), "{got}");
    }

    #[test]
    fn send_reports_a_status_outside_2xx_as_a_fixed_text() {
        let (at, rx) = record(500, "secret-topic leaked here");
        let r = send(
            Method::Post,
            &format!("http://{at}/secret-topic"),
            &[],
            None,
            b"{}",
            TIMEOUT,
        );
        assert_eq!(r, Err(Fail::Status(500)));
        assert_eq!(Fail::Status(500).text(), "the server answered 500");
        rx.recv().unwrap();
        // 204 has no body and is a success
        let (at, _rx) = record(204, "");
        let r = send(
            Method::Put,
            &format!("http://{at}/t"),
            &[],
            Some("text/plain"),
            b"x",
            TIMEOUT,
        );
        assert_eq!(r, Ok((204, String::new())));
    }

    #[test]
    fn two_origins_in_a_row_keep_both_proxy_routes() {
        let mut routes = Vec::new();
        let t0 = Instant::now();
        let asked = std::cell::RefCell::new(Vec::new());
        let route = |routes: &mut Vec<Route>, key: &str, at: Instant| {
            route_for(routes, key, at, |k| {
                asked.borrow_mut().push(k.to_string());
                Some(format!("http://proxy-for-{}", url_host(k)))
            })
        };
        let (a, b) = ("https://join.example/", "https://ntfy.example/");
        // join, ntfy, join, ntfy: the second pair is answered from the map
        assert_eq!(
            route(&mut routes, a, t0).as_deref(),
            Some("http://proxy-for-join.example")
        );
        assert_eq!(
            route(&mut routes, b, t0).as_deref(),
            Some("http://proxy-for-ntfy.example")
        );
        assert_eq!(
            route(&mut routes, a, t0).as_deref(),
            Some("http://proxy-for-join.example")
        );
        assert_eq!(
            route(&mut routes, b, t0).as_deref(),
            Some("http://proxy-for-ntfy.example")
        );
        assert_eq!(*asked.borrow(), [a, b]);
        // routes older than 5 minutes are asked for again and the map sheds
        // the ones not asked for
        let later = t0 + PROXY_FOR + Duration::from_secs(1);
        route(&mut routes, a, later);
        assert_eq!(asked.borrow().len(), 3);
        assert_eq!(routes.len(), 1, "the dropped one is not kept");
    }

    #[test]
    fn a_direct_origin_is_remembered_as_direct() {
        let mut routes = Vec::new();
        let mut n = 0;
        for _ in 0..3 {
            let r = route_for(&mut routes, "http://127.0.0.1:1/", Instant::now(), |_| {
                n += 1;
                None
            });
            assert_eq!(r, None);
        }
        assert_eq!(n, 1, "no proxy is an answer too");
    }
}
