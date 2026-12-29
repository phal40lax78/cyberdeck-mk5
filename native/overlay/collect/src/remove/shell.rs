//! What chatrm, chatarchive and chatclean do to one chat: the panel's checks
//! ([super::go]) for a chat found in the shell, of any AI. The list, the
//! questions and the words are chatq-cli's.

use super::chatact::{Jobs, registry_reads, working_in_background};
use super::store::there;
use super::take::{self, Ai, Chat, Places, Taken};
use super::{
    Cx, Gate, RemoveEnv, RemoveSeams, archive, close_tabs, in_terminal, is_sdk, job_paths,
    print_live, save_archive, works,
};
use crate::types::Entry;
use chatq_core::json::ieq;
use serde_json::Value;

/// What the shell's act on one chat came to.
#[derive(Debug, Default)]
pub struct Done {
    pub taken: Taken,
    /// for the reload request: the windows that have the chat as a tab
    pub tabs: Vec<Value>,
    /// the windows that were asked to close its tab and did not say so
    pub left: Vec<String>,
}

pub(super) fn kept(why: String) -> Done {
    Done {
        taken: Taken {
            why: Some(why),
            ..Taken::default()
        },
        ..Done::default()
    }
}

/// What the registry says of a Claude chat: Err why it is kept, else the
/// live entries. An idle chat open in a window is not kept for that.
fn claude_live(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    chat: &Chat,
    verb: &str,
) -> Result<Vec<Entry>, String> {
    let t = format!("\"{}\"", chat.title);
    let unsure = || format!("cannot tell whether {t} is open - kept.");
    if !registry_reads(env) {
        return Err(unsure());
    }
    let mut cx = Cx {
        env,
        seams,
        procs: None,
    };
    let live = cx.live().map_err(|_| unsure())?;
    let mine: Vec<&Entry> = live
        .iter()
        .filter(|e| ieq(&e.session_id, chat.id))
        .collect();
    if mine.iter().any(|e| is_sdk(e)) {
        return Err(format!(
            "{t} has a queued prompt running in it - {verb} it once that ends."
        ));
    }
    if mine.iter().any(|e| works(e)) || print_live(&mine) {
        return Err(format!("{t} is working - {verb} it once it finishes."));
    }
    if mine.iter().any(|e| in_terminal(e)) {
        return Err(format!("{t} is open in a terminal - end it there first."));
    }
    if working_in_background(&cx, chat.id, chat.path, &live) {
        return Err(format!(
            "{t} still has work running in the background - {verb} it once that ends."
        ));
    }
    Ok(live)
}

/// The Claude home's live sessions, for chatclean's relisting and the wait
/// for quiet. Err where the registry will not read.
pub fn registry(env: &RemoveEnv, seams: &RemoveSeams) -> Result<Vec<Entry>, String> {
    Cx {
        env,
        seams,
        procs: None,
    }
    .live()
}

/// The thread of a Codex chat, whose row may name a later rollout of it.
pub(super) fn thread_of(chat: &Chat) -> Option<String> {
    (chat.ai == Ai::Codex)
        .then(|| take::rollout_name(chat.path))
        .flatten()
        .map(|(thread, _)| thread)
}

/// chatrm's and chatclean's delete of one chat. `ask_windows` is false for a
/// caller that has asked them to close its tab already.
pub fn delete(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    places: &Places,
    chat: &Chat,
    drop_queued: bool,
    ask_windows: bool,
) -> Done {
    let claude = chat.ai == Ai::Claude;
    // nothing is dropped or asked for a chat that stays for another reason
    if claude && let Err(why) = claude_live(env, seams, chat, "delete") {
        return kept(why);
    }
    // under -DropJobs the queued prompts are only set aside until the chat
    // is gone; nothing is dropped for one never taken
    let jobs = job_paths(env).map(|p| {
        Jobs::new(env, seams, p, chat.id, false)
            .of_thread(thread_of(chat))
            .dropping(drop_queued && chat.ai != Ai::CopilotCli)
    });
    let Some(jobs) = jobs else {
        return kept(format!(
            "\"{}\" is kept - the queue cannot be read.",
            chat.title
        ));
    };
    let mut tabs = Vec::new();
    let mut left = Vec::new();
    if claude {
        match close_tabs(env, seams, chat.id, chat.title) {
            Ok(t) => tabs = t,
            Err(_) => {
                return kept(format!(
                    "cannot tell where \"{}\" is open - kept.",
                    chat.title
                ));
            }
        }
    }
    // the windows are asked at the last step, after every refusal
    let gate = Asking {
        jobs,
        env,
        seams,
        chat,
        ask: ask_windows && claude && tabs.is_empty(),
        left: Default::default(),
    };
    let taken = take::delete(env, seams, places, chat, Some(&gate));
    left.append(&mut gate.left.borrow_mut());
    if !taken.gone {
        tabs.clear();
    }
    Done { taken, tabs, left }
}

/// The job holds, and the ask to close the chat's tab once nothing else can
/// keep it.
struct Asking<'a> {
    jobs: Jobs<'a>,
    env: &'a RemoveEnv,
    seams: &'a RemoveSeams,
    chat: &'a Chat<'a>,
    ask: bool,
    left: std::cell::RefCell<Vec<String>>,
}

impl Gate for Asking<'_> {
    fn refuse(&self, file: &std::path::Path, id: &str, t: &str) -> Option<String> {
        self.jobs.refuse(file, id, t)
    }

    fn before(&self, t: &str) -> Option<String> {
        let said = self.jobs.before(t);
        if said.is_none() && self.ask && there(self.chat.path) {
            let got = super::ask_close(self.env, self.seams, self.chat.id, self.chat.title, false);
            *self.left.borrow_mut() = got.unwrap_or_default();
        }
        said
    }

    fn release(&self) {
        self.jobs.release();
    }

    fn commit(&self) {
        self.jobs.commit();
    }
}

/// chatarchive's Claude chat: put away under data/archive
/// ([archive::save]). Never deleted: the history entries stay for a restore.
pub fn archive_claude(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    chat: &Chat,
    drop_queued: bool,
) -> Done {
    let t = format!("\"{}\"", chat.title);
    let live = match claude_live(env, seams, chat, "archive") {
        Ok(l) => l,
        Err(why) => return kept(why),
    };
    let Some(paths) = job_paths(env) else {
        return kept(format!("{t} is kept - the queue cannot be read."));
    };
    if !there(chat.path) {
        return kept(format!("{t} is not on disk any more."));
    }
    if !super::guard::unlinked(chat.path, &[&env.env.claude_home]) {
        return kept(format!(
            "{t} is reached through a link out of its Claude folder - kept."
        ));
    }
    let mut cx = Cx {
        env,
        seams,
        procs: None,
    };
    if !super::bin_takes(&cx, chat.path, true) {
        return kept(super::no_bin(&t).replace("nothing deleted", "nothing archived"));
    }
    let Ok(tabs) = close_tabs(env, seams, chat.id, chat.title) else {
        return kept(format!("cannot tell where {t} is open - kept."));
    };
    let open = live.iter().any(|e| ieq(&e.session_id, chat.id));
    if open && tabs.is_empty() {
        return kept(format!(
            "{t} is open in a VS Code window where its tab cannot be told apart - close it there, then archive it."
        ));
    }
    let jobs = Jobs::new(env, seams, paths, chat.id, true).dropping(drop_queued);
    if let Some(say) = jobs.refuse(chat.path, chat.id, &t) {
        return kept(say);
    }
    let left = if tabs.is_empty() {
        super::ask_close(env, seams, chat.id, chat.title, true).unwrap_or_default()
    } else {
        Vec::new()
    };
    let group = chat
        .path
        .parent()
        .and_then(std::path::Path::file_name)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let why = match save_archive(
        &mut cx,
        chat.path,
        chat.id,
        chat.title,
        &group,
        &live,
        !tabs.is_empty(),
    ) {
        archive::Saved::Yes => None,
        archive::Saved::No => Some(format!(
            "{t} could not be archived - another process holds it, or it is archived already."
        )),
        archive::Saved::NoBin => {
            Some(super::no_bin(&t).replace("nothing deleted", "nothing archived"))
        }
    };
    if let Some(why) = why {
        return kept(why);
    }
    jobs.commit();
    Done {
        taken: Taken {
            gone: true,
            ..Taken::default()
        },
        tabs,
        left,
    }
}
