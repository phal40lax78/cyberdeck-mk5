//! Unread chats: the dots, a chat's process chain and whether it is in front
//! (the front pid through `Seams::foreground`, [crate::sys::front] for
//! real). Vector: native/vectors/overlay-unread.json (kind `unread`).
//!
//! The panel's verbs that clear or set a dot (`opened`, `delete`, `archive`,
//! `read`, `unread`) are the host's ([crate::host]), not this pass's.

use crate::types::{CiMap, CiSet, Entry, OpenTab, Proc, Seams, fold};
use chatq_core::json::ieq;
use std::collections::HashMap;

/// `$Ctx.LastStatus`, `$Ctx.Unread`, `$Ctx.Chains`, `$Ctx.TabFront`.
#[derive(Clone, Debug, Default)]
pub struct UnreadState {
    /// sid to its status this pass (`waiting`, `busy` or `idle`, the
    /// first entry's case kept)
    pub last_status: CiMap<String>,
    pub unread: CiSet,
    /// the chats whose VS Code tab was in front at the pass before
    pub tab_front: CiSet,
    /// by [Entry::pid_key], folded as `@{}` compares it: the pid and its
    /// ancestors
    pub chains: HashMap<String, Vec<i32>>,
}

/// The pass's `$table = @{ Taken; Table }`: the process table, taken at
/// most once a pass, and only when a chain is wanted.
#[derive(Clone, Debug, Default)]
pub struct PassProcs {
    pub taken: bool,
    /// by pid; None where the listing failed (`$null`)
    pub table: Option<HashMap<u32, Proc>>,
    /// how long the listing took
    pub took_ms: i64,
}

/// `$par.Name -match '^Code( - Insiders)?$'`: case-blind, and .NET's `$`
/// lets a final `\n` past.
pub(crate) fn is_code(name: &str) -> bool {
    let n = name.strip_suffix('\n').unwrap_or(name);
    n.eq_ignore_ascii_case("code") || n.eq_ignore_ascii_case("code - insiders")
}

/// The entry's pid, then up to five parents.
/// Kept in `chains` by the entry's pid key, except where the pid is 0 or
/// less, the listing failed or the pid is not in it.
pub fn process_chain(
    chains: &mut HashMap<String, Vec<i32>>,
    e: &Entry,
    procs: &mut PassProcs,
    seams: &Seams,
) -> Vec<i32> {
    let id = e.pid;
    if id <= 0 {
        return Vec::new();
    }
    let key = fold(&e.pid_key());
    if let Some(c) = chains.get(&key) {
        return c.clone();
    }
    if !procs.taken {
        procs.taken = true;
        let t0 = std::time::Instant::now();
        // `$t[[int]$p.ProcessId] = ...`: a pid listed twice keeps the last
        procs.table = (seams.procs)().map(|l| l.into_iter().map(|p| (p.pid, p)).collect());
        procs.took_ms = t0.elapsed().as_millis() as i64;
    }
    let mut chain = vec![id];
    let Some(t) = procs.table.as_ref() else {
        return chain;
    };
    let Some(mut at) = t.get(&(id as u32)) else {
        return chain;
    };
    let mut in_code = false;
    for _ in 0..5 {
        let pp = at.parent as i32;
        if pp <= 0 || chain.contains(&pp) {
            break;
        }
        let Some(par) = t.get(&(pp as u32)) else {
            break;
        };
        let code = is_code(&par.name);
        if ieq(&par.name, "explorer") || (in_code && !code) {
            break;
        }
        // a parent younger than its child: its pid used again
        if let (Some(ps), Some(cs)) = (par.created, at.created)
            && ps > cs
        {
            break;
        }
        chain.push(pp);
        in_code = code;
        at = par;
    }
    chains.insert(key, chain.clone());
    chain
}

/// Whether `front` (0 for none known) is in the
/// chain of any of a chat's entries, walked in their order.
pub fn in_front(
    chains: &mut HashMap<String, Vec<i32>>,
    entries: &[&Entry],
    front: i32,
    procs: &mut PassProcs,
    seams: &Seams,
) -> bool {
    if front <= 0 {
        return false;
    }
    entries
        .iter()
        .any(|e| process_chain(chains, e, procs, seams).contains(&front))
}

/// The unread dots over the pass's `$live` (alive entries with a
/// session id, interactive or of no kind) and `tabs`, the VS Code tabs
/// [crate::tabs::read_open_tabs] lists. A chat with a listed tab is judged by that tab
/// alone - but by its program where the tab is shared, which is never known
/// to be in front: it finished unseen unless its tab was in front, and its tab
/// coming to the front clears its dot - a coming, not a staying, so a Mark
/// unread on the tab in front holds. Some(line) where the process listing
/// took over 250 ms: the line for overlay.log.
pub fn update_unread(
    st: &mut UnreadState,
    live: &[Entry],
    tabs: &[OpenTab],
    seams: &Seams,
) -> Option<String> {
    fn rank(s: &str) -> i32 {
        if ieq(s, "waiting") {
            0
        } else if ieq(s, "busy") {
            1
        } else {
            2
        }
    }
    let mut now: CiMap<String> = CiMap::new();
    let mut mine: CiMap<Vec<&Entry>> = CiMap::new();
    let mut alive = CiSet::new();
    for e in live {
        if e.session_id.is_empty() {
            continue;
        }
        let sid = e.session_id.as_str();
        let s = if ieq(&e.status, "waiting") || ieq(&e.status, "busy") {
            e.status.clone()
        } else {
            "idle".to_string()
        };
        // strictly more urgent: the first one wins a tie
        let take = now.get(sid).is_none_or(|was| rank(&s) < rank(was));
        if take {
            now.insert(sid, s);
        }
        match mine.get_mut(sid) {
            Some(v) => v.push(e),
            None => {
                mine.insert(sid, vec![e]);
            }
        }
        alive.insert(e.pid_key(), ());
    }
    // sid to whether any of its tabs is in front; held: every chat with a tab
    let mut tabbed: CiMap<bool> = CiMap::new();
    let mut held = CiSet::new();
    for t in tabs {
        held.insert(t.session_id.as_str(), ());
        if t.shared {
            continue;
        }
        let was = tabbed.get(&t.session_id).copied().unwrap_or(false);
        tabbed.insert(t.session_id.as_str(), was || t.front);
    }
    let mut front: Option<i32> = None;
    let mut procs = PassProcs::default();
    for (sid, s) in now.iter() {
        if ieq(s, "busy") {
            st.unread.remove(sid);
        } else if ieq(s, "idle")
            && st
                .last_status
                .get(sid)
                .is_some_and(|w| ieq(w, "busy") || ieq(w, "waiting"))
        {
            if let Some(&tf) = tabbed.get(sid) {
                if !tf {
                    st.unread.insert(sid, ());
                }
                continue;
            }
            // read once a pass, and only when some chat just finished
            let f = *front.get_or_insert_with(|| (seams.foreground)());
            let es = mine.get(sid).map(Vec::as_slice).unwrap_or(&[]);
            if !in_front(&mut st.chains, es, f, &mut procs, seams) {
                st.unread.insert(sid, ());
            }
        }
    }
    let mut came = CiSet::new();
    for (sid, &tf) in tabbed.iter() {
        if tf {
            if !st.tab_front.contains_key(sid) {
                st.unread.remove(sid);
            }
            came.insert(sid, ());
        }
    }
    st.tab_front = came;
    // a dot set by hand on a chat open in a tab, no process holding it,
    // stays while the tab does
    st.unread
        .retain(|k, _| now.contains_key(k) || held.contains_key(k));
    st.chains.retain(|k, _| alive.contains_key(k));
    st.last_status = now;
    (procs.taken && procs.took_ms > 250).then(|| {
        format!(
            "the unread check: listing the processes took over {} ms",
            procs.took_ms / 250 * 250
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_names_as_the_regex_reads_them() {
        assert!(is_code("Code"));
        assert!(is_code("code - insiders"));
        assert!(is_code("Code\n"));
        assert!(!is_code("Code.exe"));
        assert!(!is_code("Codex"));
    }
}

#[cfg(test)]
mod hook_and_slow_tests {
    use super::*;
    use chatq_core::live::registry::is_claude_process;

    fn p(pid: u32, parent: u32, name: &str) -> Proc {
        Proc {
            pid,
            parent,
            name: name.into(),
            ..Proc::default()
        }
    }

    fn entry(pid: i32) -> Entry {
        Entry {
            session_id: "s".into(),
            pid,
            status: "busy".into(),
            ..Entry::default()
        }
    }

    /// The question and permission hooks run as children of a claude: bash,
    /// then chatqd. They change no chat's chain and are no claude.
    #[test]
    fn hook_children_leave_the_claudes_chain_and_are_no_claude() {
        let base = vec![p(1, 0, "Code"), p(2, 1, "Code"), p(2001, 2, "claude")];
        let kids = [
            p(950, 2001, "bash"),
            p(951, 950, "chatqd"),
            p(952, 2001, "chatqd"),
        ];
        let chain = |table: Vec<Proc>| {
            let seams = Seams {
                procs: Box::new(move || Some(table.clone())),
                ..Seams::real()
            };
            process_chain(
                &mut HashMap::new(),
                &entry(2001),
                &mut PassProcs::default(),
                &seams,
            )
        };
        let without = chain(base.clone());
        assert_eq!(without, [2001, 2, 1]);
        assert_eq!(chain([base.clone(), kids.to_vec()].concat()), without);
        assert!(is_claude_process(Some(&base[2]), None));
        for k in &kids {
            assert!(!is_claude_process(Some(k), None), "{}", k.name);
        }
    }

    #[test]
    fn a_slow_process_listing_is_said_in_quarter_seconds() {
        let seams = Seams {
            procs: Box::new(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                Some(vec![p(71, 0, "claude")])
            }),
            foreground: Box::new(|| 71),
            ..Seams::real()
        };
        let mut st = UnreadState::default();
        let mut e = entry(71);
        assert_eq!(update_unread(&mut st, &[e.clone()], &[], &seams), None);
        e.status = "idle".into();
        let line = update_unread(&mut st, &[e], &[], &seams).expect("a line");
        let ms: i64 = line
            .split_once("took over ")
            .and_then(|(_, r)| r.split_once(" ms"))
            .and_then(|(n, _)| n.parse().ok())
            .unwrap_or_else(|| panic!("{line}"));
        assert!(
            line.starts_with("the unread check: listing the processes"),
            "{line}"
        );
        assert!(ms >= 250 && ms % 250 == 0, "{line}");
    }
}
