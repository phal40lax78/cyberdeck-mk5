// Where the link dials, and how fast (docs/desk-device-spec.md 6.1): the
// address rule, the user's other address, the test address, the `.local` name
// and the lookups, what a failed dial means, and the pace of the rounds.
//
// The link never opens an mDNS socket of its own (binding UDP 5353 would raise
// the firewall prompt the design avoids): the name goes to Windows' own
// resolver, on a thread, since std's lookup has no timeout.

use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// The device's TCP port.
pub const PORT: u16 = 47216;

/// IPv4 and only the private ranges a home or office network hands out:
/// 10/8, 172.16/12, 192.168/16 and link-local 169.254/16. It holds for an
/// answer to the name, for the `ip` a device reports in `stat` before it is
/// kept, and for the address read back from device.json at the start: a name
/// answered by a host out on the internet, or a `stat` that names one, must
/// never make the link dial it.
pub fn private_v4(ip: &IpAddr) -> bool {
    let IpAddr::V4(v4) = ip else {
        return false;
    };
    let o = v4.octets();
    o[0] == 10
        || (o[0] == 172 && (16..=31).contains(&o[1]))
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 169 && o[1] == 254)
}

/// An address in text, kept only if it passes [private_v4]. None otherwise
/// (the caller logs what it dropped).
pub fn kept_ip(text: &str) -> Option<Ipv4Addr> {
    match text.trim().parse::<IpAddr>() {
        Ok(ip @ IpAddr::V4(v4)) if private_v4(&ip) => Some(v4),
        _ => None,
    }
}

/// IPv4 in 100.64.0.0/10, the range Tailscale gives its computers. It is taken
/// for the user's [OtherAddr] alone, never from the device or the `.local`
/// name.
pub fn tailnet_v4(ip: &IpAddr) -> bool {
    let IpAddr::V4(v4) = ip else {
        return false;
    };
    let o = v4.octets();
    o[0] == 100 && (64..=127).contains(&o[1])
}

/// The user's other address for the device (config.json's `addr`): an address
/// the PC can reach it at, or the name of a computer that forwards to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OtherAddr {
    /// passes [private_v4] or [tailnet_v4]
    Ip(Ipv4Addr),
    /// a host name in lower case, never a `.local` one
    Name(String),
}

impl OtherAddr {
    /// The text trimmed, as one of the two; None for anything else. A last
    /// label of digits only is refused, so a mistyped address is not taken for
    /// a name.
    pub fn parse(text: &str) -> Option<OtherAddr> {
        let text = text.trim();
        if let Ok(v4) = text.parse::<Ipv4Addr>() {
            let ip = IpAddr::V4(v4);
            return (private_v4(&ip) || tailnet_v4(&ip)).then_some(OtherAddr::Ip(v4));
        }
        let name = text.strip_suffix('.').unwrap_or(text).to_ascii_lowercase();
        let label = |l: &str| {
            (1..=63).contains(&l.len())
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        let last = name.rsplit('.').next()?;
        let ok = name.len() <= 253
            && name.split('.').all(label)
            && !last.bytes().all(|b| b.is_ascii_digit())
            && !name.ends_with(".local");
        ok.then_some(OtherAddr::Name(name))
    }

    /// Up to [MOST] of them with commas between, each kept once; None when one
    /// is not taken. Empty text is none of them.
    pub fn list(text: &str) -> Option<Vec<OtherAddr>> {
        let mut out = Vec::new();
        if text.trim().is_empty() {
            return Some(out);
        }
        for one in text.split(',') {
            let one = OtherAddr::parse(one)?;
            if !out.contains(&one) {
                out.push(one);
            }
        }
        (out.len() <= MOST).then_some(out)
    }

    /// A list as it is saved.
    pub fn text(list: &[OtherAddr]) -> String {
        let all: Vec<String> = list.iter().map(OtherAddr::to_string).collect();
        all.join(", ")
    }
}

/// How many other addresses are kept: each one that does not answer makes a
/// round longer.
const MOST: usize = 4;

/// As it is saved.
impl fmt::Display for OtherAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OtherAddr::Ip(ip) => ip.fmt(f),
            OtherAddr::Name(name) => f.write_str(name),
        }
    }
}

/// `CHATQ_DEVICE_ADDR`, the test address (as `CHATQ_ENGINE_HOOKS` is for the
/// hooks): the link then dials that one address and nothing else, and the
/// address rule and the name are bypassed. Only a loopback IPv4 address is
/// taken, so a stray variable can never send the link to a LAN host or an
/// outside one. `Ok(None)` when it is not set.
pub fn test_addr(v: Option<String>) -> Result<Option<SocketAddr>, String> {
    let Some(text) = v.filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    match text.parse::<SocketAddr>() {
        Ok(a @ SocketAddr::V4(v4)) if v4.ip().is_loopback() => Ok(Some(a)),
        _ => Err(format!(
            "CHATQ_DEVICE_ADDR is {text:?}: only a loopback IPv4 address and port (127.0.0.1:PORT) is taken"
        )),
    }
}

/// The device's name, which Bluetooth has as it is: `chatq-` and the first 5
/// characters of its id.
pub fn short(id: &str) -> String {
    format!("chatq-{}", id.chars().take(5).collect::<String>())
}

/// Its mDNS host.
pub fn name(id: &str) -> String {
    short(id) + ".local"
}

/// A name's lookups. Windows' resolver has no timeout of its own and std's
/// `to_socket_addrs` none either, so a lookup runs on a thread the link waits
/// for at most `limit`; a lookup that hangs is left to finish by itself, and
/// is not stacked: while one is alive, the next round asks nothing and goes
/// on with what else it has. The `.local` name and the other address's name
/// each have their own, so a hung one does not starve the other.
#[derive(Clone, Default)]
pub struct Resolver {
    busy: Arc<AtomicBool>,
}

impl Resolver {
    /// Asks for the `.local` name: [Lookup::answers] has the private IPv4
    /// addresses it gave within `limit` (anything else is dropped).
    pub fn start(&self, name: &str, limit: Duration) -> Lookup {
        self.ask(name, limit, private_v4)
    }

    /// Asks for the other address's name, of whose answers only Tailscale's
    /// are kept: a computer of the same name on this PC's own network must not
    /// be dialled.
    pub fn start_tailnet(&self, name: &str, limit: Duration) -> Lookup {
        self.ask(name, limit, tailnet_v4)
    }

    fn ask(&self, name: &str, limit: Duration, keep: fn(&IpAddr) -> bool) -> Lookup {
        let mut lookup = Lookup {
            rx: None,
            until: Instant::now() + limit,
            keep,
        };
        if self.busy.swap(true, Ordering::SeqCst) {
            return lookup;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let busy = self.busy.clone();
        let host = name.to_string();
        let spawned = std::thread::Builder::new()
            .name("device-resolve".into())
            .spawn(move || {
                let found = (host.as_str(), PORT)
                    .to_socket_addrs()
                    .map(|a| a.collect::<Vec<_>>())
                    .unwrap_or_default();
                busy.store(false, Ordering::SeqCst);
                let _ = tx.send(found);
            });
        if spawned.is_err() {
            self.busy.store(false, Ordering::SeqCst);
            return lookup;
        }
        lookup.rx = Some(rx);
        lookup
    }
}

/// A lookup under way. Its limit runs from when it was asked, so two asked
/// together are waited for only once.
pub struct Lookup {
    rx: Option<Receiver<Vec<SocketAddr>>>,
    until: Instant,
    keep: fn(&IpAddr) -> bool,
}

impl Lookup {
    pub fn answers(self) -> Vec<Ipv4Addr> {
        let Some(rx) = self.rx else {
            return Vec::new();
        };
        let left = self.until.saturating_duration_since(Instant::now());
        let mut out: Vec<Ipv4Addr> = Vec::new();
        for a in rx.recv_timeout(left).unwrap_or_default() {
            if let IpAddr::V4(ip) = a.ip()
                && (self.keep)(&a.ip())
                && !out.contains(&ip)
            {
                out.push(ip);
            }
        }
        out
    }
}

/// What a failed dial says of the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialFail {
    /// Windows refused the connection before it left: a firewall that denies
    /// outbound by default for this program (WSAEACCES, 10013).
    ///
    /// Backend change 3 of the spec (section 11): the overlay fetches usage
    /// through `curl.exe` on purpose, because where a firewall lets only listed
    /// programs out, `curl.exe` is listed and chatq-overlay.exe is not. This
    /// link's socket is the exe's own. Under Windows' default policy nothing
    /// is asked and nothing is blocked; under a deny-by-default policy the
    /// user has to allow `chatq-overlay.exe` once per version (the version is
    /// in its path), and until then every dial fails at once with this, and
    /// device.json says `why:"blocked"`. M7's window words it for a person.
    /// A firewall that drops the packets silently reads as `Timeout`, a
    /// device that is away: accepted, and said here so it is not a surprise.
    Blocked,
    /// the host answered and nothing listens: a device away from the network
    /// or off, as far as the link can tell
    Refused,
    Timeout,
    Other,
}

pub fn classify(e: &io::Error) -> DialFail {
    if e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(10013) {
        return DialFail::Blocked;
    }
    match e.kind() {
        io::ErrorKind::ConnectionRefused => DialFail::Refused,
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => DialFail::Timeout,
        _ => DialFail::Other,
    }
}

/// The gap between rounds of dials while searching: `first` for the first
/// `first_for`, `later` after.
#[derive(Clone)]
pub struct Pace {
    pub first: Duration,
    pub later: Duration,
    pub first_for: Duration,
}

impl Pace {
    /// Spec 6.1: every 5 s for the first minute, then every 15 s.
    pub const REAL: Pace = Pace {
        first: Duration::from_secs(5),
        later: Duration::from_secs(15),
        first_for: Duration::from_secs(60),
    };

    /// The gap now, `searching_for` into a search.
    pub fn gap(&self, searching_for: Duration) -> Duration {
        if searching_for < self.first_for {
            self.first
        } else {
            self.later
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v4(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn the_address_rule_holds_at_each_boundary() {
        for (ip, yes) in [
            ("10.0.0.0", true),
            ("10.255.255.255", true),
            ("11.0.0.1", false),
            ("9.255.255.255", false),
            ("172.15.255.255", false),
            ("172.16.0.0", true),
            ("172.31.255.255", true),
            ("172.32.0.0", false),
            ("192.168.0.1", true),
            ("192.168.255.255", true),
            ("192.169.0.1", false),
            ("192.167.255.255", false),
            ("169.254.0.1", true),
            ("169.254.255.255", true),
            ("169.253.0.1", false),
            ("169.255.0.1", false),
            ("127.0.0.1", false),
            ("0.0.0.0", false),
            ("255.255.255.255", false),
            ("8.8.8.8", false),
        ] {
            assert_eq!(private_v4(&v4(ip)), yes, "{ip}");
        }
        // IPv6 is never taken, whatever it looks like
        for ip in [
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:192.168.0.1",
            "2001:db8::1",
        ] {
            assert!(!private_v4(&v4(ip)), "{ip}");
        }
    }

    #[test]
    fn a_reported_ip_is_kept_only_if_it_passes_the_rule() {
        assert_eq!(
            kept_ip("192.168.0.31"),
            Some(Ipv4Addr::new(192, 168, 0, 31))
        );
        assert_eq!(kept_ip(" 10.1.2.3 "), Some(Ipv4Addr::new(10, 1, 2, 3)));
        for bad in [
            "8.8.8.8",
            "127.0.0.1",
            "",
            "chatq.local",
            "192.168.0",
            "::1",
            "192.168.0.1:80",
        ] {
            assert_eq!(kept_ip(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn tailscales_range_holds_at_each_boundary() {
        for (ip, yes) in [
            ("100.63.255.255", false),
            ("100.64.0.0", true),
            ("100.127.255.255", true),
            ("100.128.0.0", false),
            ("101.64.0.1", false),
            ("192.168.0.31", false),
            ("::ffff:100.64.0.7", false),
        ] {
            assert_eq!(tailnet_v4(&v4(ip)), yes, "{ip}");
        }
        // and it is no part of the rule for the device and the .local name
        assert!(!private_v4(&v4("100.64.0.7")));
        assert_eq!(kept_ip("100.64.0.7"), None);
    }

    #[test]
    fn the_other_address_is_an_address_of_ours_or_a_name() {
        let ip = |s: &str| Some(OtherAddr::Ip(s.parse().unwrap()));
        let name = |s: &str| Some(OtherAddr::Name(s.into()));
        assert_eq!(OtherAddr::parse(" 192.168.0.31 "), ip("192.168.0.31"));
        assert_eq!(OtherAddr::parse("100.64.0.7"), ip("100.64.0.7"));
        assert_eq!(OtherAddr::parse("100.127.255.255"), ip("100.127.255.255"));
        assert_eq!(OtherAddr::parse(" Other-PC "), name("other-pc"));
        assert_eq!(
            OtherAddr::parse("other-pc.example.ts.net."),
            name("other-pc.example.ts.net")
        );
        let label = "a".repeat(63);
        assert_eq!(OtherAddr::parse(&label), name(&label));
        let longest = format!("{label}.{label}.{label}.{}", "a".repeat(61));
        assert_eq!(longest.len(), 253);
        assert_eq!(OtherAddr::parse(&longest), name(&longest));
        for bad in [
            "8.8.8.8",
            "100.63.255.255",
            "100.128.0.0",
            "127.0.0.1",
            "192.168.0",
            "192.168.0.31:47216",
            "192.168.0.31.",
            "::1",
            "",
            " ",
            ".",
            "other pc",
            "other_pc",
            "-other",
            "other-",
            "other..pc",
            "chatq-abcde.local",
            "Other-PC.LOCAL.",
            &"a".repeat(64),
            &format!("{longest}a"),
        ] {
            assert_eq!(OtherAddr::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn several_other_addresses_have_commas_between() {
        let list = |t: &str| OtherAddr::list(t).map(|l| OtherAddr::text(&l));
        assert_eq!(list(" "), Some(String::new()));
        assert_eq!(list("other-pc").as_deref(), Some("other-pc"));
        assert_eq!(
            list("Other-PC,third-pc , 192.168.0.31,other-pc").as_deref(),
            Some("other-pc, third-pc, 192.168.0.31")
        );
        assert!(list("a, b, c, d").is_some());
        for bad in [
            "a, b, c, d, e",
            "other-pc,",
            "other-pc, 8.8.8.8",
            "a b",
            ",",
        ] {
            assert_eq!(list(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_lookup_keeps_only_its_own_range() {
        let answers = |keep: fn(&IpAddr) -> bool| {
            let (tx, rx) = std::sync::mpsc::channel();
            let found = ["192.168.0.31:47216", "100.64.0.7:47216", "[::1]:47216"];
            tx.send(found.map(|a| a.parse::<SocketAddr>().unwrap()).to_vec())
                .unwrap();
            let until = Instant::now();
            let rx = Some(rx);
            Lookup { rx, until, keep }.answers()
        };
        assert_eq!(answers(private_v4), [Ipv4Addr::new(192, 168, 0, 31)]);
        assert_eq!(answers(tailnet_v4), [Ipv4Addr::new(100, 64, 0, 7)]);
    }

    #[test]
    fn the_test_address_is_loopback_or_nothing() {
        assert_eq!(test_addr(None), Ok(None));
        assert_eq!(test_addr(Some(String::new())), Ok(None));
        assert_eq!(
            test_addr(Some("127.0.0.1:9".into())),
            Ok(Some("127.0.0.1:9".parse().unwrap()))
        );
        assert!(test_addr(Some("127.8.8.8:9".into())).is_ok());
        for bad in [
            "192.168.0.2:9",
            "[::1]:9",
            "garbage",
            "127.0.0.1",
            "10.0.0.1:47216",
            "0.0.0.0:9",
        ] {
            assert!(test_addr(Some(bad.into())).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_name_is_the_first_five_of_the_id() {
        assert_eq!(name("abcdefghij"), "chatq-abcde.local");
    }

    #[test]
    fn a_failed_dial_is_told_by_its_error() {
        let e = |k: io::ErrorKind| io::Error::from(k);
        assert_eq!(
            classify(&io::Error::from_raw_os_error(10013)),
            DialFail::Blocked
        );
        assert_eq!(
            classify(&e(io::ErrorKind::PermissionDenied)),
            DialFail::Blocked
        );
        assert_eq!(
            classify(&e(io::ErrorKind::ConnectionRefused)),
            DialFail::Refused
        );
        assert_eq!(classify(&e(io::ErrorKind::TimedOut)), DialFail::Timeout);
        assert_eq!(classify(&e(io::ErrorKind::NotFound)), DialFail::Other);
        // the system's own numbers for the same two
        #[cfg(windows)]
        let (refused, timed_out) = (10061, 10060);
        #[cfg(not(windows))]
        let (refused, timed_out) = (libc::ECONNREFUSED, libc::ETIMEDOUT);
        let raw = |n| classify(&io::Error::from_raw_os_error(n));
        assert_eq!(raw(refused), DialFail::Refused);
        assert_eq!(raw(timed_out), DialFail::Timeout);
    }

    #[test]
    fn the_pace_is_5_s_for_a_minute_then_15() {
        let p = &Pace::REAL;
        assert_eq!(p.gap(Duration::ZERO), Duration::from_secs(5));
        assert_eq!(p.gap(Duration::from_secs(59)), Duration::from_secs(5));
        assert_eq!(p.gap(Duration::from_secs(60)), Duration::from_secs(15));
        assert_eq!(p.gap(Duration::from_secs(3600)), Duration::from_secs(15));
    }

    #[test]
    fn a_lookup_still_running_is_not_stacked() {
        let r = Resolver::default();
        r.busy.store(true, Ordering::SeqCst);
        // answers nothing at once, asks nothing
        let t = std::time::Instant::now();
        let asked = r.start("chatq-abcde.local", Duration::from_secs(2));
        assert!(asked.answers().is_empty());
        assert!(t.elapsed() < Duration::from_millis(500));
        assert!(r.busy.load(Ordering::SeqCst));
    }
}
