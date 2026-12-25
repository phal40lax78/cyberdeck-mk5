// The open chip's open, as the WPF overlay's: the hidden Windows PowerShell
// that runs Show-ChatFresh for a row (Start-ChatShowFreshProcess), VS
// Code's processes let bring their window forward at the click
// (Grant-ChatOverlayFront), and once the child ends, the chat's VS Code
// window found and brought to the front (Get-ChatCodeWindowList,
// Get-ChatCodeProfileNames, Invoke-ChatOverlayRaise). The one place the
// panel takes the foreground, and only for the user's own click on open.
// The waits, the log lines and the said marker are app.rs's. Under
// CHATQ_NOFRONT (the tests) nothing here asks for the front: no leave
// given, no raise, the window in front read as none.
// Here is what both systems share; the processes, the windows and the raise
// are `sys`: open/win.rs, or mac/open.rs on a Mac.

use std::path::Path;

#[cfg_attr(windows, path = "open/win.rs")]
#[cfg_attr(not(windows), path = "mac/open.rs")]
mod sys;
pub use sys::*;

/// The variables the child is handed as they are here, set (the WPF
/// overlay's list): which Claude, Codex and code it speaks for.
const PASSED: [&str; 5] = [
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "CHAT_CODE_USER",
    "CHATQ_CLAUDE",
    "CHATQ_CODE",
];

/// CHATQ_NOFRONT set: nothing of ours asks for the front.
pub fn nofront() -> bool {
    std::env::var_os("CHATQ_NOFRONT").is_some_and(|v| !v.is_empty())
}

/// PowerShell's single-quoted string of `s`: each quote doubled, the
/// curly ones too (CodeGeneration.EscapeSingleQuotedStringContent).
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let at = |i: usize| u32::from(c.get(i).copied().unwrap_or(0));
        let n = (at(0) << 16) | (at(1) << 8) | at(2);
        for i in 0..4 {
            out.push(if i <= c.len() {
                A[(n >> (18 - 6 * i)) as usize & 63] as char
            } else {
                '='
            });
        }
    }
    out
}

/// The set ones of PASSED, as they are now.
pub fn env_now() -> Vec<(&'static str, String)> {
    PASSED
        .iter()
        .filter_map(|&n| {
            std::env::var(n)
                .ok()
                .filter(|v| !v.is_empty())
                .map(|v| (n, v))
        })
        .collect()
}

/// The child's script (Start-ChatShowFreshProcess): chatq.ps1 dot-sourced
/// and Show-ChatFresh run for the session, its ExitCode the child's. Every
/// value single-quoted and the title in base64, so nothing a chat is
/// called is ever read as code.
pub fn command(
    script: &str,
    sid: &str,
    cwd: &str,
    title: &str,
    claude_home: &str,
    env: &[(&str, String)],
) -> String {
    let mut pre = String::from("$env:CHATQ_OVERLAY='1'; ");
    for (n, v) in env {
        pre += &format!("$env:{n}={}; ", quote(v));
    }
    format!(
        "{pre}. {}; $r = @(Show-ChatFresh -Via chip -SessionId {} -Cwd {} -TitleB64 {} -ConfigDir {})[-1]; exit [int]$r.ExitCode",
        quote(script),
        quote(sid),
        quote(cwd),
        quote(&base64(title.as_bytes())),
        quote(claude_home)
    )
}

/// PowerShell's -EncodedCommand of `cmd`: base64 of its UTF-16LE.
pub fn encoded(cmd: &str) -> String {
    let bytes: Vec<u8> = cmd.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

/// The profile names in the storage.json of VS Code and Insiders under
/// `base`, the folder the system keeps applications' settings in.
fn profiles_under(base: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for app in ["Code", "Code - Insiders"] {
        let file = base
            .join(app)
            .join("User")
            .join("globalStorage")
            .join("storage.json");
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        for p in v
            .get("userDataProfiles")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
        {
            let n = crate::model::s(p, "name");
            if !n.is_empty() && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

/// How a raise went (Invoke-ChatOverlayRaise): in front at the end,
/// restored from minimized, the window in front's input joined, and why
/// not in front.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Raised {
    pub front: bool,
    pub restored: bool,
    pub joined: bool,
    pub why: Option<&'static str>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quote_doubles_every_single_quote_the_curly_ones_too() {
        assert_eq!(quote(""), "''");
        assert_eq!(quote("plain"), "'plain'");
        assert_eq!(quote("it's"), "'it''s'");
        assert_eq!(
            quote("\u{2018}a\u{2019} \u{201A}b\u{201B}"),
            "'\u{2018}\u{2018}a\u{2019}\u{2019} \u{201A}\u{201A}b\u{201B}\u{201B}'"
        );
        assert_eq!(quote("$(x) \"y\" `z"), "'$(x) \"y\" `z'");
    }

    #[test]
    fn base64_as_convert_writes_it() {
        for (text, want) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(text.as_bytes()), want);
        }
        // UTF-8 for the title, UTF-16LE for -EncodedCommand
        assert_eq!(base64("한".as_bytes()), "7ZWc");
        assert_eq!(encoded("ab"), "YQBiAA==");
    }

    #[test]
    fn the_childs_script_is_the_wpf_overlays_word_for_word() {
        let env = [
            (
                "CLAUDE_CONFIG_DIR",
                "C:\\Users\\me\\.claude-two".to_string(),
            ),
            ("CHATQ_CODE", "C:\\it's\\code.cmd".to_string()),
        ];
        let got = command(
            "C:\\chatq\\chatq.ps1",
            "0123456789abcdef",
            "D:\\work\\it's",
            "fix ‘it’",
            "C:\\Users\\me\\.claude",
            &env,
        );
        assert_eq!(
            got,
            "$env:CHATQ_OVERLAY='1'; $env:CLAUDE_CONFIG_DIR='C:\\Users\\me\\.claude-two'; $env:CHATQ_CODE='C:\\it''s\\code.cmd'; . 'C:\\chatq\\chatq.ps1'; $r = @(Show-ChatFresh -Via chip -SessionId '0123456789abcdef' -Cwd 'D:\\work\\it''s' -TitleB64 'Zml4IOKAmGl04oCZ' -ConfigDir 'C:\\Users\\me\\.claude')[-1]; exit [int]$r.ExitCode"
        );
        let bare = command("s.ps1", "", "", "", "", &[]);
        assert_eq!(
            bare,
            "$env:CHATQ_OVERLAY='1'; . 's.ps1'; $r = @(Show-ChatFresh -Via chip -SessionId '' -Cwd '' -TitleB64 '' -ConfigDir '')[-1]; exit [int]$r.ExitCode"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_raise_refused_calls_nothing() {
        // a handle no window has: any call made would fail, none is made
        let r = sys::raise_if(false, 0x7fff_0000, 0);
        assert_eq!(
            r,
            Raised {
                front: false,
                restored: false,
                joined: false,
                why: Some("refused - CHATQ_NOFRONT is set")
            }
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_child_runs_hidden_and_its_exit_code_comes_back() {
        // its own script stands in for chatq.ps1, which must be there
        let script = std::env::current_exe().unwrap();
        let child = spawn(&script.to_string_lossy(), "exit 7").expect("started");
        assert!(child.pid > 0);
        let start = std::time::Instant::now();
        let code = loop {
            if let Some(code) = child.exited() {
                break code;
            }
            assert!(start.elapsed().as_secs() < 60, "no end in 60 s");
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert_eq!(code, 7);
        assert!(spawn("", "exit 0").is_none());
        assert!(spawn("C:\\no\\such\\chatq.ps1", "exit 0").is_none());
    }
}
