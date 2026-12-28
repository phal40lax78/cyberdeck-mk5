//! One HTTPS GET, for the usage fetch of Claude's endpoint
//! ([crate::usage_fetch]), or one POST, for the dying pages
//! ([crate::pager]), through Windows' own curl.exe (System32) rather
//! than WinHTTP in this process: a machine whose firewall blocks outbound
//! by default (a GPO's BlockOutbound) lets out only the programs it names,
//! and chatq-overlay.exe is not one of them while curl.exe, like the
//! PowerShell that fetched before, is (WinHTTP from chatq-overlay.exe got
//! 0x80072EFD on such a PC). The request goes to curl on stdin
//! (`-K -`), so the token is never on a command line another process can
//! read; so is a POST's body, which on a full disk has no temp file to wait
//! in. The body and Retry-After are read as they came; what they mean is the
//! caller's.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What one GET came back with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    /// the Retry-After header's text, if the answer had one
    pub retry_after: Option<String>,
    pub body: Vec<u8>,
}

/// A curl config value: quoted, its `\` and `"` escaped, no line breaks.
fn quoted(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c != '\r' && *c != '\n').collect();
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// What curl's `-i` printed, split into the last head (a proxy's CONNECT
/// answer or a 100 come first) and the body.
pub(crate) fn parse(out: &[u8]) -> Result<Reply, String> {
    let mut rest = out;
    let mut head: Option<&[u8]> = None;
    while rest.starts_with(b"HTTP/") {
        let Some(end) = rest.windows(4).position(|w| w == b"\r\n\r\n") else {
            return Err("the answer had no end to its head".into());
        };
        head = Some(&rest[..end]);
        rest = &rest[end + 4..];
    }
    let head = String::from_utf8_lossy(head.ok_or("no answer")?).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or("the answer had no status")?;
    let retry_after = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("retry-after"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty());
    Ok(Reply {
        status,
        retry_after,
        body: rest.to_vec(),
    })
}

/// curl's request config for `url`: its headers, and `body` as a POST's
/// data. The body is quoted like the rest, so a JSON text's own `\n` stays
/// two characters; it must not start with `@`, which curl reads as a file.
pub(crate) fn config_text(url: &str, headers: &[(&str, &str)], body: Option<&str>) -> String {
    let mut cfg = format!("url = {}\n", quoted(url));
    for (k, v) in headers {
        cfg.push_str(&format!("header = {}\n", quoted(&format!("{k}: {v}"))));
    }
    if let Some(b) = body {
        cfg.push_str(&format!("data = {}\n", quoted(b)));
    }
    cfg
}

/// GET `https://<host><path>` with `headers`, the whole call bound by
/// `limit`. Err is the failure in words.
pub fn get(
    host: &str,
    path: &str,
    headers: &[(&str, &str)],
    limit: Duration,
) -> Result<Reply, String> {
    get_url(&format!("https://{host}{path}"), headers, limit)
}

/// GET `url` (the scheme is the caller's), as [get] does.
pub fn get_url(url: &str, headers: &[(&str, &str)], limit: Duration) -> Result<Reply, String> {
    run(&config_text(url, headers, None), limit)
}

/// POST `body` to `url` (the scheme is the caller's) with `headers`, the
/// whole call bound by `limit`. Err is the failure in words.
pub fn post(
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
    limit: Duration,
) -> Result<Reply, String> {
    run(&config_text(url, headers, Some(body)), limit)
}

/// The system's own curl, by its full path, so no other one on PATH is
/// given the headers.
fn curl() -> std::path::PathBuf {
    #[cfg(windows)]
    return std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into())
        .join("System32")
        .join("curl.exe");
    #[cfg(not(windows))]
    return "/usr/bin/curl".into();
}

/// [curl], its request's bound `limit`, its config on stdin. `-q` comes
/// first, the one place curl takes it, so a user's own `.curlrc` is not
/// read: a `verbose` or `trace-ascii` there would put the request's headers,
/// the token with them, into the error's words or a file.
fn command(limit: Duration) -> Command {
    let secs = limit.as_secs().max(1).to_string();
    let mut c = Command::new(curl());
    c.args(["-q", "-s", "-S", "-i", "--max-time", &secs, "-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// [command] over `cfg`.
fn run(cfg: &str, limit: Duration) -> Result<Reply, String> {
    send(command(limit), cfg, limit)
}

fn send(mut c: Command, cfg: &str, limit: Duration) -> Result<Reply, String> {
    let mut child = c.spawn().map_err(|e| format!("curl did not start: {e}"))?;
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(cfg.as_bytes());
    }
    let mut so = child.stdout.take().ok_or("no output")?;
    let mut se = child.stderr.take().ok_or("no output")?;
    let out = std::thread::spawn(move || {
        let mut b = Vec::new();
        let _ = so.read_to_end(&mut b);
        b
    });
    let err = std::thread::spawn(move || {
        let mut b = String::new();
        let _ = se.read_to_string(&mut b);
        b
    });
    // --max-time is curl's own bound; this one is for a curl that hangs
    let deadline = Instant::now() + limit + Duration::from_secs(2);
    let st = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the request timed out".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    if !st.success() {
        let why = err.trim().trim_start_matches("curl: ").to_string();
        return Err(if why.is_empty() {
            format!("curl ended {st}")
        } else {
            why
        });
    }
    parse(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_head_is_the_answer_and_its_retry_after_is_kept() {
        let r = parse(b"HTTP/1.1 200 Connection established\r\n\r\nHTTP/2 429 \r\nretry-after: 30\r\nx: y\r\n\r\n{\"a\":1}").unwrap();
        assert_eq!(
            (r.status, r.retry_after.as_deref(), &r.body[..]),
            (429, Some("30"), &b"{\"a\":1}"[..])
        );
        let r = parse(b"HTTP/2 200\r\n\r\n").unwrap();
        assert_eq!((r.status, r.retry_after, r.body.len()), (200, None, 0));
        assert!(parse(b"").is_err());
    }

    #[test]
    fn a_post_is_the_url_the_headers_and_the_body_in_curls_config() {
        assert_eq!(
            config_text(
                "https://ntfy.sh",
                &[
                    ("Authorization", "Bearer t"),
                    ("Content-Type", "application/json")
                ],
                Some("{\"a\":\"x\\ny\"}")
            ),
            "url = \"https://ntfy.sh\"\n\
             header = \"Authorization: Bearer t\"\n\
             header = \"Content-Type: application/json\"\n\
             data = \"{\\\"a\\\":\\\"x\\\\ny\\\"}\"\n"
        );
        assert_eq!(
            config_text("http://h/p", &[], None),
            "url = \"http://h/p\"\n"
        );
    }

    #[test]
    fn a_users_curlrc_is_not_read() {
        let dir = std::env::current_exe()
            .expect("the test binary")
            .with_file_name(format!("curlrc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let trace = dir.join("trace.txt");
        let rc = format!("trace-ascii = {}\n", quoted(&trace.to_string_lossy()));
        std::fs::write(dir.join(".curlrc"), rc).expect("a curlrc");
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!("http://{}/", server.local_addr().expect("its address"));
        let answer = std::thread::spawn(move || {
            let (mut s, _) = server.accept().expect("curl");
            let mut head = Vec::new();
            let mut b = [0; 512];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut b) {
                    Ok(n) if n > 0 => head.extend_from_slice(&b[..n]),
                    _ => break,
                }
            }
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        });
        let limit = Duration::from_secs(10);
        let mut c = command(limit);
        c.env("CURL_HOME", &dir).env("NO_PROXY", "127.0.0.1");
        let cfg = config_text(&url, &[("Authorization", "Bearer made-up")], None);
        let got = send(c, &cfg, limit);
        answer.join().expect("answered");
        let traced = trace.exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(got.expect("a reply").status, 200);
        assert!(!traced, "curl read the .curlrc");
    }

    #[test]
    fn a_config_value_cannot_break_out_of_its_quotes() {
        assert_eq!(quoted("a\"b\\c\r\nd"), "\"a\\\"b\\\\cd\"");
    }
}
