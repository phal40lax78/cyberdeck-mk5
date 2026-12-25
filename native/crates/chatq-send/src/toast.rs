//! Show-ChatqToast: the cut, the XML, the worker and the fallback (spec 3.6).
//!
//! The pure part: the text the toast shows, its XML and the script pwsh 7 runs
//! in powershell.exe, which is also the in-process toast's fallback. Then the
//! part that shows it: toast/win.rs's WinRT worker and spawn, toast/mac.rs's
//! osascript, and [show], which picks the platform's.

use chatq_core::launch::encode_command;
#[cfg(any(windows, test))]
use std::sync::mpsc;
#[cfg(any(windows, test))]
use std::time::Duration;

#[cfg(any(target_os = "macos", test))]
mod mac;
#[cfg(windows)]
mod win;

/// `$script:ChatqEllipsis`.
const ELLIPSIS: char = '\u{2026}';

/// Windows PowerShell's registered app id: a toast from an unregistered id is
/// silently dropped, so the toast shows under this one, as the PowerShell
/// paths do.
pub const APP_ID: &str =
    r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";

/// The six lines of Show-ChatqToast's `$code` here-string; `$xml` is set
/// before them. Exactly as the function has them.
const CODE: &str = "\
[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
$d = New-Object Windows.Data.Xml.Dom.XmlDocument
$d.LoadXml($xml)
$n = New-Object Windows.UI.Notifications.ToastNotification $d
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($n)";

/// What Show-ChatqToast does to the text: over 300 UTF-16 units it becomes
/// the first 299 and `…`, with no surrogate guard and no trim, so not
/// `checkpoint::limit_text`. A cut through an emoji leaves half of it, which
/// a Rust string cannot hold: it reads as U+FFFD, as the XML parser reads a
/// lone half. The title is never cut.
pub fn cut(text: &str) -> String {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() <= 300 {
        return text.to_string();
    }
    let mut t = String::from_utf16_lossy(&u[..299]);
    t.push(ELLIPSIS);
    t
}

/// `[System.Security.SecurityElement]::Escape`.
pub fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The toast's XML for a title and a text, the text cut first.
pub fn xml(title: &str, text: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape_xml(title),
        escape_xml(&cut(text))
    )
}

/// `CodeGeneration.EscapeSingleQuotedStringContent`: PowerShell ends a
/// `'...'` string on any of the four curly quotes as well as on `'`, so each
/// is doubled, and a reply's excerpt is full of them.
pub fn escape_single_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(c);
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
    }
    out
}

/// The script pwsh 7 runs in powershell.exe: `$xml = '<escaped xml>'`, a
/// line feed, then the six lines.
pub fn fallback_script(xml: &str) -> String {
    format!("$xml = '{}'\n{CODE}", escape_single_quoted(xml))
}

/// The arguments after powershell.exe for [fallback_script], the script
/// `-EncodedCommand`.
pub fn fallback_args(xml: &str) -> Vec<String> {
    vec![
        "-NoProfile".into(),
        "-NonInteractive".into(),
        "-EncodedCommand".into(),
        encode_command(&fallback_script(xml)),
    ]
}

/// Windows PowerShell's exe by its full path, `<SystemRoot>\System32\
/// WindowsPowerShell\v1.0\powershell.exe` (`C:\Windows` when `%SystemRoot%`
/// is unset), not the bare name Show-ChatqToast starts: a bare name lets
/// CreateProcess find a `powershell.exe` beside chatqd first (spec 3.6.1,
/// Q9).
// Deferred: DEFERRED.md "The Windows PowerShell path built in eight places"
pub fn powershell_exe(system_root: Option<&str>) -> String {
    let root = system_root
        .filter(|r| !r.is_empty())
        .unwrap_or(r"C:\Windows")
        .trim_end_matches(['\\', '/']);
    format!(r"{root}\System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// How long [show] waits for the WinRT worker (D2).
#[cfg(windows)]
const WAIT: Duration = Duration::from_secs(5);

/// The in-process toast and its fallback (spec 3.6, 3.6.1): `worker` makes
/// the toast on a thread of its own, which `show_with` waits for at most
/// `wait`. An Err from the worker, which is any WinRT call failing, runs
/// `fallback`, the script pwsh 7 runs, and that is the answer. No answer in
/// time is `no answer in 5 s` and no fallback, since the worker may still
/// show the toast: the thread is left to finish.
#[cfg(any(windows, test))]
fn show_with(
    xml: &str,
    worker: impl FnOnce(String) -> Result<(), String> + Send + 'static,
    wait: Duration,
    fallback: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let owned = xml.to_string();
    let spawned = std::thread::Builder::new()
        .name("chatq-toast".into())
        .spawn(move || {
            let _ = tx.send(worker(owned));
        });
    if spawned.is_err() {
        return fallback(xml);
    }
    match rx.recv_timeout(wait) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => fallback(xml),
        Err(mpsc::RecvTimeoutError::Timeout) => Err("no answer in 5 s".to_string()),
    }
}

/// [Show-ChatqToast](src/alerts.ps1) after its seam: the in-process WinRT
/// toast, falling back to the script.
#[cfg(windows)]
pub fn show(title: &str, text: &str) -> Result<(), String> {
    show_with(&xml(title, text), win::worker, WAIT, win::fallback)
}

/// [Show-ChatqToast](src/alerts.ps1) after its seam: `osascript`.
#[cfg(target_os = "macos")]
pub fn show(title: &str, text: &str) -> Result<(), String> {
    mac::show(title, text)
}

/// Any other system shows no popup (notify-send is dropped, D3).
#[cfg(not(any(windows, target_os = "macos")))]
pub fn show(_title: &str, _text: &str) -> Result<(), String> {
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    #[test]
    fn a_text_over_300_units_is_299_and_an_ellipsis() {
        let t = "a".repeat(300);
        assert_eq!(cut(&t), t);
        let t = "a".repeat(301);
        let c = cut(&t);
        assert_eq!(c.encode_utf16().count(), 300);
        assert_eq!(c, format!("{}\u{2026}", "a".repeat(299)));
    }

    #[test]
    fn the_cut_has_no_guard_and_no_trim() {
        // a space at the cut stays
        let t = format!("{} {}", "a".repeat(298), "b".repeat(10));
        assert_eq!(cut(&t), format!("{} \u{2026}", "a".repeat(298)));
        // an emoji whose first half is unit 299 is cut in two
        let t = format!("{}\u{1F600}{}", "a".repeat(298), "b".repeat(10));
        assert_eq!(cut(&t), format!("{}\u{FFFD}\u{2026}", "a".repeat(298)));
    }

    #[test]
    fn five_characters_are_escaped_as_securityelement_does() {
        assert_eq!(
            escape_xml(r#"a & b < c > d " e ' f"#),
            "a &amp; b &lt; c &gt; d &quot; e &apos; f"
        );
        assert_eq!(escape_xml("\u{d55c}\u{1F600}"), "\u{d55c}\u{1F600}");
    }

    #[test]
    fn the_xml_has_the_title_then_the_cut_text() {
        let x = xml("T <1>", &"z".repeat(305));
        assert_eq!(
            x,
            format!(
                "<toast><visual><binding template=\"ToastGeneric\"><text>T &lt;1&gt;</text><text>{}\u{2026}</text></binding></visual></toast>",
                "z".repeat(299)
            )
        );
        // the title is not cut
        assert!(xml(&"t".repeat(400), "x").contains(&"t".repeat(400)));
    }

    #[test]
    fn the_single_quote_escape_doubles_the_four_curly_ones_too() {
        assert_eq!(
            escape_single_quoted("it's \u{2018}a\u{2019} \u{201A}b\u{201B} \"c\""),
            "it''s \u{2018}\u{2018}a\u{2019}\u{2019} \u{201A}\u{201A}b\u{201B}\u{201B} \"c\""
        );
        assert_eq!(escape_single_quoted("plain"), "plain");
    }

    #[test]
    fn the_fallback_script_is_xml_then_the_six_lines() {
        let s = fallback_script("<a b='c'/>");
        let (head, code) = s.split_once('\n').unwrap();
        assert_eq!(head, "$xml = '<a b=''c''/>'");
        assert_eq!(code.lines().count(), 6);
        assert!(code.starts_with("[void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]\n"));
        assert!(code.contains("\n$d.LoadXml($xml)\n"));
        assert!(code.ends_with(
            r"CreateToastNotifier('{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe').Show($n)"
        ));
        assert!(!code.ends_with('\n'));
        // the app id the CreateToastNotifier line names is the constant
        assert!(code.contains(APP_ID));
    }

    #[test]
    fn the_fallback_args_carry_the_script_utf16_in_base64() {
        let xml = "<toast>\u{d55c}</toast>";
        let args = fallback_args(xml);
        assert_eq!(
            args[..3],
            ["-NoProfile", "-NonInteractive", "-EncodedCommand"]
        );
        assert_eq!(args.len(), 4);
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&args[3])
            .unwrap();
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        assert_eq!(String::from_utf16(&units).unwrap(), fallback_script(xml));
    }

    #[test]
    fn windows_powershell_is_named_by_its_full_path() {
        let tail = r"\System32\WindowsPowerShell\v1.0\powershell.exe";
        assert_eq!(powershell_exe(Some(r"D:\Win")), format!(r"D:\Win{tail}"));
        assert_eq!(powershell_exe(Some(r"D:\Win\")), format!(r"D:\Win{tail}"));
        assert_eq!(powershell_exe(None), format!(r"C:\Windows{tail}"));
        assert_eq!(powershell_exe(Some("")), format!(r"C:\Windows{tail}"));
    }

    #[test]
    fn a_toast_the_worker_shows_is_shown_and_the_fallback_stays_unused() {
        let r = show_with(
            "<x/>",
            |xml| {
                assert_eq!(xml, "<x/>");
                Ok(())
            },
            Duration::from_secs(5),
            |_| panic!("no fallback"),
        );
        assert_eq!(r, Ok(()));
    }

    #[test]
    fn a_worker_error_runs_the_fallback_whose_answer_is_the_answer() {
        let r = show_with(
            "<x/>",
            |_| Err("RoInitialize failed".into()),
            Duration::from_secs(5),
            |xml| {
                assert_eq!(xml, "<x/>");
                Ok(())
            },
        );
        assert_eq!(r, Ok(()));
        let r = show_with(
            "<x/>",
            |_| Err("x".into()),
            Duration::from_secs(5),
            |_| Err("the system cannot find the file".into()),
        );
        assert_eq!(r, Err("the system cannot find the file".into()));
    }

    #[test]
    fn a_worker_that_does_not_answer_in_time_reports_it_and_has_no_fallback() {
        let r = show_with(
            "<x/>",
            |_| {
                std::thread::sleep(Duration::from_millis(400));
                Ok(())
            },
            Duration::from_millis(30),
            |_| panic!("no fallback"),
        );
        assert_eq!(r, Err("no answer in 5 s".into()));
    }

    #[test]
    fn a_worker_that_dies_runs_the_fallback() {
        let r = show_with(
            "<x/>",
            |_| panic!("the thread dies"),
            Duration::from_secs(5),
            |_| Ok(()),
        );
        assert_eq!(r, Ok(()));
    }
}
