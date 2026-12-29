//! The choice among the proxies CFNetwork lists for a URL (mac.rs's
//! `system_proxy`), apart from the calls so Windows can test it.

/// An entry's `kCFProxyTypeKey`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProxyKind {
    Http,
    Https,
    /// a PAC file's URL, or its text
    Script,
    /// none, SOCKS, FTP
    Other,
}

/// What one of CFNetwork's dictionaries says.
pub struct Entry {
    pub kind: ProxyKind,
    pub host: Option<String>,
    pub port: Option<i64>,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Picked {
    Proxy(String),
    /// a PAC script comes first: it would have to be run to know
    Script,
    Direct,
}

/// The first HTTP or HTTPS entry as `http://host:port`, as .NET's `MacProxy`
/// takes it: an HTTPS entry is a proxy to tunnel through, not one spoken to
/// over TLS. The other types are passed over. An IPv6 host is bracketed; a
/// port that is missing or out of range is left out.
pub fn pick(entries: &[Entry]) -> Picked {
    for e in entries {
        match e.kind {
            ProxyKind::Script => return Picked::Script,
            ProxyKind::Other => {}
            ProxyKind::Http | ProxyKind::Https => {
                let Some(host) = e.host.as_deref().filter(|h| !h.is_empty()) else {
                    continue;
                };
                let host = if host.contains(':') && !host.starts_with('[') {
                    format!("[{host}]")
                } else {
                    host.to_string()
                };
                return Picked::Proxy(match e.port {
                    Some(port @ 1..=65535) => format!("http://{host}:{port}"),
                    _ => format!("http://{host}"),
                });
            }
        }
    }
    Picked::Direct
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: ProxyKind, host: &str, port: i64) -> Entry {
        Entry {
            kind,
            host: Some(host.to_string()),
            port: Some(port),
        }
    }

    fn bare(kind: ProxyKind) -> Entry {
        Entry {
            kind,
            host: None,
            port: None,
        }
    }

    fn proxy(p: &str) -> Picked {
        Picked::Proxy(p.to_string())
    }

    #[test]
    fn the_first_web_proxy_of_the_list() {
        let list = [
            bare(ProxyKind::Other),
            at(ProxyKind::Https, "one", 3128),
            at(ProxyKind::Http, "two", 80),
        ];
        assert_eq!(pick(&list), proxy("http://one:3128"));
        assert_eq!(pick(&list[2..]), proxy("http://two:80"));
    }

    #[test]
    fn nothing_or_no_web_proxy_is_direct() {
        assert_eq!(pick(&[]), Picked::Direct);
        // kCFProxyTypeNone, and a SOCKS entry with its host and port
        let list = [bare(ProxyKind::Other), at(ProxyKind::Other, "socks", 1080)];
        assert_eq!(pick(&list), Picked::Direct);
    }

    #[test]
    fn a_script_ahead_of_a_proxy_is_not_passed_over() {
        let list = [bare(ProxyKind::Script), at(ProxyKind::Http, "one", 80)];
        assert_eq!(pick(&list), Picked::Script);
        let list = [at(ProxyKind::Http, "one", 80), bare(ProxyKind::Script)];
        assert_eq!(pick(&list), proxy("http://one:80"));
    }

    #[test]
    fn an_entry_short_of_a_host_or_a_port() {
        let list = [
            bare(ProxyKind::Http),
            at(ProxyKind::Http, "", 80),
            at(ProxyKind::Http, "one", 0),
        ];
        assert_eq!(pick(&list), proxy("http://one"));
        assert_eq!(pick(&list[..2]), Picked::Direct);
        assert_eq!(
            pick(&[at(ProxyKind::Http, "one", 70000)]),
            proxy("http://one")
        );
    }

    #[test]
    fn an_ipv6_host_is_bracketed() {
        assert_eq!(
            pick(&[at(ProxyKind::Http, "fd00::1", 8080)]),
            proxy("http://[fd00::1]:8080")
        );
        assert_eq!(
            pick(&[at(ProxyKind::Http, "[fd00::1]", 8080)]),
            proxy("http://[fd00::1]:8080")
        );
    }
}
