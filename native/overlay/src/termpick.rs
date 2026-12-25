// Which terminal holds a chat, as far as it needs no system call: the tab a
// console's title names (terminal.rs), and the terminal app above a process
// on a Mac (mac/terminal.rs).

/// The one tab of `names` that shows the console titled `title`: named
/// exactly so, else with the leading marks of both cut, since Claude Code
/// turns a spinner in front of its title while it works. None where no tab or
/// more than one fits: a wrong tab is worse than none.
#[cfg(any(windows, test))]
pub fn tab_of(names: &[String], title: &str) -> Option<usize> {
    fn bare(s: &str) -> &str {
        s.trim_start_matches(|c: char| !c.is_alphanumeric()).trim()
    }
    let only = |fits: &dyn Fn(&str) -> bool| {
        let mut at = names.iter().enumerate().filter(|(_, n)| fits(n));
        let first = at.next()?.0;
        at.next().is_none().then_some(first)
    };
    if title.trim().is_empty() {
        return None;
    }
    only(&|n| n == title).or_else(|| {
        let want = bare(title);
        (!want.is_empty())
            .then(|| only(&|n| bare(n) == want))
            .flatten()
    })
}

/// A Mac terminal app whose tabs AppleScript can find by their tty.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    Terminal,
    ITerm,
}

/// The terminal app `pid` runs under, up through its shell and `login`.
/// `up` is a process's parent and name. None under any other app, and under
/// tmux, whose server is no child of the terminal that shows it.
#[cfg(any(target_os = "macos", test))]
pub fn app_of(pid: u32, up: impl Fn(u32) -> Option<(u32, String)>) -> Option<App> {
    let mut at = pid;
    // deep enough for shells in shells, and an end to a loop of reused pids
    for _ in 0..16 {
        let (parent, name) = up(at)?;
        if name == "Terminal" {
            return Some(App::Terminal);
        }
        // iTermServer-<version> too, which holds the sessions
        if name.starts_with("iTerm") {
            return Some(App::ITerm);
        }
        at = parent;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_found_by_its_title_and_a_doubtful_one_is_not() {
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let t = names(&[
            "PowerShell",
            "\u{2733} Fix the build",
            "\u{2810} Write docs",
        ]);
        assert_eq!(tab_of(&t, "PowerShell"), Some(0));
        // the spinner has turned since the title was read
        assert_eq!(tab_of(&t, "\u{2802} Fix the build"), Some(1));
        assert_eq!(tab_of(&t, "Write docs"), Some(2));
        assert_eq!(tab_of(&t, "docs"), None);
        assert_eq!(tab_of(&t, " "), None);
        assert_eq!(tab_of(&t, "\u{2733}"), None);
        // two of a name: neither, unless one is the same to the letter
        let two = names(&["\u{2733} Fix", "\u{2810} Fix"]);
        assert_eq!(tab_of(&two, "\u{2802} Fix"), None);
        assert_eq!(tab_of(&two, "\u{2810} Fix"), Some(1));
        assert_eq!(tab_of(&names(&["Fix", "Fix"]), "Fix"), None);
    }

    #[test]
    fn a_terminal_app_is_found_above_the_shell() {
        let table = |rows: &[(u32, u32, &str)], pid: u32| {
            let rows: Vec<(u32, u32, String)> =
                rows.iter().map(|&(p, u, n)| (p, u, n.into())).collect();
            app_of(pid, move |at| {
                rows.iter().find(|r| r.0 == at).map(|r| (r.1, r.2.clone()))
            })
        };
        let t = [
            (1, 0, "launchd"),
            (10, 1, "Terminal"),
            (11, 10, "login"),
            (12, 11, "zsh"),
            (13, 12, "claude"),
            (20, 1, "iTermServer-3.5.1"),
            (21, 20, "claude"),
            (30, 1, "tmux"),
            (31, 30, "claude"),
            (40, 41, "a"),
            (41, 40, "b"),
        ];
        assert_eq!(table(&t, 13), Some(App::Terminal));
        assert_eq!(table(&t, 21), Some(App::ITerm));
        for none in [31, 40, 99] {
            assert_eq!(table(&t, none), None, "{none}");
        }
    }
}
