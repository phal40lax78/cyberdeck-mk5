//! Pairing a phone, each flow of the PC's side from start to end, step for
//! step as src/phone.ps1 goes: [start] (Start-ChatqReplyPairing), [confirm]
//! (Confirm-ChatqPairCandidate), [confirm_trusted]
//! (Confirm-ChatqTrustedPairing), [cancel] (Stop-ChatqReplyPairing) and
//! [forget] (Remove-ChatqReplyPhone). What they change in the two files is
//! [chatq_core::pairing]'s and [ReplyState]'s.
//!
//! Lock order, as there: config.json's lock is taken and released before
//! replies.json's is; nothing sends, resets or waits inside it.
//!
//! The link, the topic and the keys are secrets: in no log line, no error and
//! nothing a flow answers with. The link goes out in the pairing push alone,
//! or as the modules of a QR code.

use crate::{Alert, Carry, Sender};
use chatq_core::config::read_config;
use chatq_core::log::write_reply_log;
use chatq_core::pairing::{self, Begin, Link};
use chatq_core::permit::Where;
use chatq_core::random::random_name;
use chatq_core::replystate::{self, Error as StateError, ReplyState};
use chatq_core::time::{Instant, Zone, stamp_utc};
use chatq_core::{configfile, qr, replyconfig, rsa};
use chrono::TimeDelta;
use serde_json::{Map, Value};
use std::fs;

/// What a flow did. No Debug: a QR code holds the pairing link.
#[derive(Default)]
pub struct Done {
    /// the push went: the pairing alert, or the one that says paired
    pub sent: bool,
    /// the link was made into a QR code instead
    pub shown: bool,
    /// when the pairing started runs out
    pub until: Option<Instant>,
    /// the pairing alert went through Join alone: its first answer pairs
    pub trusted: bool,
    /// the phone paired
    pub label: Option<String>,
    /// cancel: a pairing was waiting; forget: a phone was paired
    pub was: bool,
    pub qr: Option<qr::Code>,
    /// the pairing push's report, one line a channel
    pub lines: Vec<String>,
}

/// Why a flow is refused or failed: PowerShell's code and words.
#[derive(Debug)]
pub struct Refused {
    pub code: &'static str,
    pub error: String,
    /// cancel and forget: what was found before the failure
    pub was: bool,
    /// the pairing push's report
    pub lines: Vec<String>,
}

fn refused(code: &'static str, error: impl Into<String>) -> Refused {
    Refused {
        code,
        error: error.into(),
        was: false,
        lines: Vec::new(),
    }
}

impl From<pairing::Refused> for Refused {
    fn from(r: pairing::Refused) -> Refused {
        refused(r.code, r.error)
    }
}

/// Which waiting answer [confirm] takes.
#[derive(Clone, Copy, Debug)]
pub enum By<'a> {
    /// the six digits the phone shows
    Code(&'a str),
    /// a candidate's id
    Id(&'a str),
}

impl Sender<'_> {
    fn reply_log(&self, line: &str) {
        let logs = self.paths.log_dir();
        write_reply_log(&logs, line, self.env.now(), self.env.zone());
    }

    fn pair_config(&self) -> Value {
        read_config(&self.paths.config(), self.fl)
    }

    fn change_config(
        &self,
        change: impl FnOnce(&mut Map<String, Value>) -> Result<bool, String>,
    ) -> Result<(), String> {
        configfile::change(self.paths, self.fl, change).map_err(String::from)
    }

    fn change_state(&self, change: impl FnOnce(&mut ReplyState)) -> Result<(), StateError> {
        let (now, zone) = (self.env.now(), self.env.zone());
        replystate::use_state(self.paths, 0.0, now, self.fl, zone, change)
    }

    fn name(&self, len: usize) -> String {
        let mut bytes = vec![0u8; len];
        self.env.random(&mut bytes);
        random_name(&bytes)
    }
}

/// [Start-ChatqReplyPairing](src/phone.ps1) `-Qr:qr -Quick:quick`: a new key
/// pair and reply topic, the old phone cut off, and the link sent in the
/// pairing push or made a QR code.
pub fn start(s: &Sender, carry: &mut Carry, qr: bool, quick: bool) -> Result<Done, Refused> {
    let cfg = s.pair_config();
    // refused before anything changes
    if !pairing::link_channel(&cfg) {
        return Err(refused(
            "no-link-channel",
            "no phone channel can carry the pairing link - set up Join, ntfy on an https server, \
             or a command given the link (chatnotify -CommandLinks on)",
        ));
    }
    let join_plan = !qr && pairing::trust_join(&cfg) && pairing::pair_channels(&cfg) == ["join"];
    let key = rsa::generate()
        .map_err(|e| refused("keypair", format!("could not make a key pair: {e}")))?;
    let pair_id = s.name(10);
    let now = s.env.now();
    let until = now + TimeDelta::minutes(15);

    // replies.json first: a pairing nobody would listen for is worse than none
    let reset = |st: &mut ReplyState| st.reset_for_pairing(until, now);
    if let Err(e) = s.change_state(reset) {
        let mut why = e.to_string();
        let path = s.paths.replies();
        let mut moved = false;
        // a file there that cannot be read would wedge replies for good
        if matches!(e, StateError::Unreadable(_)) && path.exists() {
            match fs::rename(&path, path.with_file_name("replies.json.bad")) {
                Ok(()) => moved = true,
                Err(e) => why = e.to_string(),
            }
        }
        if !moved {
            return Err(refused(
                "replies-reset",
                format!("data/replies.json could not be reset - {why}"),
            ));
        }
        s.reply_log("pairing: data/replies.json could not be read - put aside as replies.json.bad");
        s.change_state(reset).map_err(|e| {
            refused(
                "replies-write",
                format!("data/replies.json could not be written - {e}"),
            )
        })?;
    }

    let topic = zeroize::Zeroizing::new(format!("chatq-{}", s.name(24)));
    s.change_config(|c| {
        let begin = Begin {
            pair_id: &pair_id,
            topic: &topic,
            key_json: &key.json,
            until: &stamp_utc(until),
            qr,
        };
        pairing::start_edit(c, &begin, s.fl)?;
        Ok(true)
    })
    .map_err(|e| refused("config-save", format!("could not save config.json: {e}")))?;

    let cfg = s.pair_config();
    let mut rc = replyconfig::read_in(&cfg, s.env.now(), s.fl, s.env.zone());
    // a seam's server stands in for the default one, as in the alerts' links
    if rc.server_default
        && let Some(server) = s.env.reply_server()
    {
        rc.server = server;
    }
    let link = pairing::link(
        &Link {
            server: &rc.server,
            relay: rc.relay.as_deref(),
            topic: rc.topic.as_ref().map_or("", |t| t.as_str()),
            page: &rc.page,
            pair_id: &pair_id,
            modulus: &key.modulus,
            exponent: &key.exponent,
            host: &Where::from_os().machine,
            join_only: join_plan,
        },
        s.fl,
    );
    let at = s.env.zone().wall(until);
    s.reply_log(&format!("pairing started (until {})", s.culture.hh_mm(&at)));

    let mut done = Done {
        until: Some(until),
        ..Done::default()
    };
    let mut qr_error = None;
    let mut last_error = None;
    let mut via = Vec::new();
    if qr {
        match qr::encode(&link, None) {
            Ok(code) => {
                s.reply_log(&format!(
                    "pairing link shown as a QR code (version {})",
                    code.version
                ));
                // no alert is sent, so nothing else starts the watcher that
                // reads the answer
                if std::env::var("CHATQ_WATCHER").as_deref() != Ok("1") && !s.env.watcher_alive() {
                    s.env.start_watcher();
                }
                done.shown = true;
                done.qr = Some(code);
                return Ok(done);
            }
            Err(e) => qr_error = Some(format!("could not make the QR code: {e}")),
        }
    } else {
        let alert = Alert {
            loud: true,
            quick,
            pair_link: Some(link.to_string()),
            ..Alert::new(
                "pair",
                "tap to let this phone answer chatq alerts - within 15 min",
                2,
            )
        };
        let out = s.send(carry, &alert);
        done.sent = out.sent;
        done.lines = out.report;
        last_error = out.last_error.filter(|e| !e.is_empty());
        via = out.last_pair_via;
    }

    if done.sent {
        // what pairs at once is what the push was tried on, not the guess
        // behind j=1
        if join_plan && via == ["join"] {
            let mut marked = false;
            let saved = s.change_config(|c| {
                marked = pairing::mark_join_only(c, &pair_id);
                Ok(marked)
            });
            if let Err(e) = saved {
                s.reply_log(&format!("pairing: could not mark it Join-only - {e}"));
                marked = false;
            }
            done.trusted = marked;
            if marked {
                s.reply_log(
                    "pairing alert went through Join alone - the first answer pairs \
                     (reply.trustJoin)",
                );
                // an answer that came while Join was still retrying
                let _ = confirm_trusted(s, carry, false);
            } else {
                s.reply_log("pairing: not marked Join-only - the code flow stays");
            }
        }
        return Ok(done);
    }

    let code = if qr_error.is_some() { "qr" } else { "not-sent" };
    let error = qr_error
        .or(last_error)
        .unwrap_or_else(|| "the pairing alert was not sent".to_string());
    // no push, no pairing; the old key stays gone
    let _ = s.change_config(|c| Ok(pairing::remove_pairing(c, &pair_id)));
    s.reply_log(&if qr {
        format!("pairing QR code not made - {error}")
    } else {
        format!("pairing alert not sent - {error}")
    });
    Err(Refused {
        lines: done.lines,
        ..refused(code, error)
    })
}

/// [Confirm-ChatqPairCandidate](src/phone.ps1): the one waiting answer `by`
/// names is paired, its key into config.json first.
pub fn confirm(s: &Sender, carry: &mut Carry, by: By, quick: bool) -> Result<Done, Refused> {
    let (code, id) = match by {
        By::Code(c) => (c, None),
        By::Id(i) => ("", Some(i)),
    };
    let cfg = s.pair_config();
    let pair_id = pairing::confirmable(&cfg, code, id, s.env.now(), s.fl)?;
    let st = replystate::read(&s.paths.replies(), s.fl, s.env.zone()).map_err(|e| {
        refused(
            "replies-read",
            format!("data/replies.json could not be read - {e}"),
        )
    })?;
    let mine = st.candidates_of(&pair_id);
    let (c, d) = pairing::select(&mine, code, id)?;
    let mut done = false;
    s.change_config(|m| {
        let at = stamp_utc(s.env.now());
        done = pairing::confirm_edit(m, &pair_id, &d, &c.label, &at)?;
        Ok(done)
    })
    .map_err(|e| {
        refused(
            "config-save",
            format!("config.json could not be saved - {e}"),
        )
    })?;
    if !done {
        return Err(refused(
            "replaced",
            "that pairing was replaced meanwhile - confirm the code the new one shows",
        ));
    }
    let now = s.env.now();
    if let Err(e) = s.change_state(|st| st.reset_after_pairing(now)) {
        s.reply_log(&format!("paired, but data/replies.json was not reset: {e}"));
    }
    start_standing(s);
    s.reply_log(&format!("paired with {}, code {}", c.label, c.code));
    let alert = Alert {
        loud: true,
        quick,
        ..Alert::new(
            "reply",
            &format!("paired - {}. Tap an alert to answer it.", c.label),
            1,
        )
    };
    let out = s.send(carry, &alert);
    Ok(Done {
        sent: out.sent,
        label: Some(c.label.clone()),
        ..Done::default()
    })
}

/// [Start-ChatqReplyStanding](src/phone-down.ps1): with reply.listen always,
/// the phone's board is listened for from now. True where it is standing;
/// false where that is not wanted, and on a failure, which is let go.
pub fn start_standing(s: &Sender) -> bool {
    if !pairing::standing_wanted(&s.pair_config()) {
        return false;
    }
    let read = replystate::read(&s.paths.replies(), s.fl, Zone::Local);
    if read.is_ok_and(|st| st.standing) {
        return true;
    }
    let now = s.env.now();
    s.change_state(|st| st.start_standing(now)).is_ok()
}

/// [Confirm-ChatqTrustedPairing](src/phone.ps1): where the pairing alert
/// went through Join alone, its oldest answer is paired with no code; a
/// failure puts the pairing back to the code. None where nothing is trusted
/// or nothing waits.
pub fn confirm_trusted(
    s: &Sender,
    carry: &mut Carry,
    quick: bool,
) -> Option<Result<Done, Refused>> {
    let cfg = s.pair_config();
    let now = s.env.now();
    if !pairing::trusted(&cfg, now, s.fl) {
        return None;
    }
    let pair_id = replyconfig::read(&cfg, now, s.fl).pair_id?;
    let st = replystate::read(&s.paths.replies(), s.fl, s.env.zone()).ok()?;
    let first = *st.candidates_of(&pair_id).first()?;
    s.reply_log(&format!(
        "pairing answer from {} taken at once - the pairing alert went through Join alone",
        first.label
    ));
    let got = confirm(s, carry, By::Id(&first.id), quick);
    if let Err(r) = &got {
        s.reply_log(&format!(
            "pairing answer from {} not taken at once - {}; confirm its code instead \
             (chatnotify -Confirm {})",
            first.label,
            r.error,
            pairing::code_digits(&first.code)
        ));
        let _ = s.change_config(|c| Ok(pairing::unmark_join_only(c, &pair_id)));
    }
    Some(got)
}

/// [Stop-ChatqReplyPairing](src/phone.ps1): the waiting pairing goes; a
/// paired phone stays. The replies.json half is done even with nothing in
/// config.json to take, so a run cut off between the two is finished.
pub fn cancel(s: &Sender) -> Result<Done, Refused> {
    let mut found = None;
    let now = s.env.now();
    s.change_config(|c| {
        let x = pairing::cancel_edit(c, now, s.fl);
        found = Some(x);
        Ok(x.changed)
    })
    .map_err(|e| refused("config-save", format!("could not save config.json: {e}")))?;
    let was = found.is_some_and(|f| f.was);
    let paired = found.is_some_and(|f| f.paired);
    s.change_state(|st| {
        st.clear_candidates();
        if !paired {
            st.open_until = None;
        }
    })
    .map_err(|e| Refused {
        was,
        ..refused(
            "replies-write",
            format!("data/replies.json could not be written - {e}"),
        )
    })?;
    if was {
        s.reply_log("pairing cancelled");
    }
    Ok(Done {
        was,
        ..Done::default()
    })
}

/// [Remove-ChatqReplyPhone](src/phone.ps1): the paired phone and any waiting
/// pairing forgotten, the window shut. The replies.json half is done even
/// with nothing in config.json to take.
pub fn forget(s: &Sender) -> Result<Done, Refused> {
    let mut was = false;
    s.change_config(|c| {
        let x = pairing::forget_edit(c);
        was = x.was;
        Ok(x.changed)
    })
    .map_err(|e| refused("config-save", format!("could not save config.json: {e}")))?;
    let now = s.env.now();
    s.change_state(|st| {
        st.clear_candidates();
        st.close_cursor(now);
    })
    .map_err(|e| Refused {
        was,
        ..refused(
            "replies-write",
            format!("data/replies.json could not be written - {e}"),
        )
    })?;
    if was {
        s.reply_log("phone forgotten");
    }
    Ok(Done {
        was,
        ..Done::default()
    })
}

#[cfg(all(test, windows))]
mod tests;
