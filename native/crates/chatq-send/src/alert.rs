//! Alert, Outcome, Caller and Sender::send: Send-ChatqAlert (spec 4.1), with
//! the held summary and the usage alerts that send through it. Each step's
//! number below is the spec's. The sender never panics on a bad file or a
//! failed channel: what PowerShell leaves in `$script:` variables is the
//! [Outcome], and what it carries between calls is the [Carry].

use crate::env::Env;
use crate::footer::Footer;
use crate::gate;
use crate::held::{self, Hold};
use crate::join::{JoinPush, send_join};
use crate::look::{self, Look};
use crate::push;
use crate::reply::{self, NewReply};
use crate::transport::Transport;
use crate::usage;
use crate::{alertlog, command, down, ntfy};
use chatq_core::board::Block;
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::gates::{self, BlockedLane};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::log::add_log_line_in;
use chatq_core::paths::Paths;
use chatq_core::pushconf;
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::Permit;
use chatq_core::time::{Flavour, Instant};
use serde_json::Value;
use std::cell::Cell;
use std::path::PathBuf;

/// Send-ChatqAlert's parameters, all of them.
#[derive(Clone, Debug, Default)]
pub struct Alert {
    /// `-Event`
    pub event: String,
    /// `-Text`
    pub text: String,
    /// `-Priority` (0, 1, 2; ntfy clamps)
    pub priority: i32,
    /// `-Job`: the job as read from disk, or None
    pub job: Option<Value>,
    /// `-Loud`
    pub loud: bool,
    /// `-Quick`
    pub quick: bool,
    /// `-NoReply`
    pub no_reply: bool,
    /// `-UsageKind`: "soon" | "reset"
    pub usage_kind: Option<String>,
    /// `-Tag` (Join's notificationId)
    pub tag: Option<String>,
    /// `-ToastText`
    pub toast_text: Option<String>,
    /// `-Card`: the card's plaintext JSON, sealed here
    pub card: Option<String>,
    /// `-Permit`: written to the registry entry
    pub permit: Option<Permit>,
    /// `-SeenAt`
    pub seen_at: Option<Instant>,
    /// `-PairLink`
    pub pair_link: Option<String>,
}

impl Alert {
    /// Every parameter but the three a caller always has at its default.
    pub fn new(event: &str, text: &str, priority: i32) -> Alert {
        Alert {
            event: event.to_string(),
            text: text.to_string(),
            priority,
            ..Alert::default()
        }
    }

    /// An alert chatqd's lane decided on, about `job` (read from disk at the
    /// send, as the `alert` step's `jobId` lookup did).
    pub fn from_lane(a: &chatq_core::lane::Alert, job: Option<Value>) -> Alert {
        Alert {
            job,
            ..Alert::new(a.event, &a.text, a.priority)
        }
    }

    fn job(&self) -> Option<&Value> {
        self.job.as_ref().filter(|j| !j.is_null())
    }
}

/// What Send-ChatqAlert leaves behind: its return value and its four script
/// variables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The return value
    pub sent: bool,
    /// The Web Push channel took it: at least one browser's push service did
    pub pushed: bool,
    /// `$script:ChatqAlertReport`, in order
    pub report: Vec<String>,
    /// `$script:ChatqLastAlertError`. PowerShell does not reset it at the top,
    /// but every return either sets it or passes the reset before the channel
    /// loop, so no return leaves the previous call's value (spec 3.3): each
    /// outcome starts at None and is exact.
    pub last_error: Option<String>,
    /// `$script:ChatqLastAlertAid`
    pub last_aid: Option<String>,
    /// `$script:ChatqLastPairVia`
    pub last_pair_via: Vec<String>,
    /// D10: why there is no link, for the caller's log; PowerShell logs
    /// neither the throw nor the `$null`
    pub reply_skipped: Option<String>,
}

/// Who calls: the watcher, the host (overlay) or the CLI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallerKind {
    Watcher,
    Host,
    Cli,
}

/// Who sends, and with which PowerShell the user's command runs.
#[derive(Clone, Debug)]
pub struct Caller {
    pub kind: CallerKind,
    /// The exe `(Get-Process -Id $PID).Path` names today
    pub ps: PathBuf,
    /// `$script:ChatqAlertJob`, `#<seq>` (CHATQ_JOB)
    pub job_tag: Option<String>,
}

/// The process-wide state Send-ChatqAlert and its neighbours keep in
/// `$script:` variables. A watcher keeps one for its life; the CLI and the
/// host one per process.
#[derive(Clone, Debug, Default)]
pub struct Carry {
    /// `ChatqSummaryTriedAt`
    pub summary_tried_at: Option<Instant>,
    /// `ChatqSoonTriedAt`
    pub soon_tried_at: Option<Instant>,
    /// `ChatqUsageSent`'s keys
    pub usage_sent: Vec<String>,
    /// Write-ChatqDownError's once per 10 minutes
    pub down_error_at: Option<Instant>,
}

/// The world the sender works in.
pub struct Sender<'a> {
    pub paths: &'a Paths,
    pub caller: &'a Caller,
    pub transport: &'a dyn Transport,
    pub env: &'a dyn Env,
    pub fl: Flavour,
    /// HH:mm's separator, ToTitleCase
    pub culture: &'a Culture,
    /// Write-ChatqWatchLog's file: the caller's
    pub log: &'a dyn Fn(&str),
}

/// A link to put in the push, and the alert's id when there is one (the
/// pairing push has a link and none).
struct Linked {
    aid: Option<String>,
    link: String,
}

/// `if ($script:ChatqAlertReport)`: a list is true when it has two items or
/// more, or one that is true itself (so a list of one empty string is not).
fn report_truthy(r: &[String]) -> bool {
    match r {
        [] => false,
        [one] => !one.is_empty(),
        _ => true,
    }
}

/// `$HOME`
fn user_home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).unwrap_or_default()
}

impl Sender<'_> {
    /// Send-ChatqAlert. Never panics on a bad file or a failed channel.
    pub fn send(&self, carry: &mut Carry, a: &Alert) -> Outcome {
        self.send_in(carry, a, &Cell::new(false))
    }

    /// Send-ChatqHeldSummary [-Force]: true when a summary went.
    pub fn held_summary(&self, carry: &mut Carry, force: bool) -> bool {
        self.held_summary_in(carry, force, &Cell::new(false), &mut None)
    }

    /// The summary [Complete-ChatqNotifyExtras](src/phone-extras.ps1) sends
    /// once quiet hours go off: None with nothing held, else Ok where it went
    /// and Err with `$script:ChatqLastAlertError` where it did not.
    pub fn held_summary_said(&self, carry: &mut Carry) -> Option<Result<(), String>> {
        if !self.held_waiting() {
            return None;
        }
        let mut why = None;
        let went = self.held_summary_in(carry, true, &Cell::new(false), &mut why);
        Some(if went {
            Ok(())
        } else {
            Err(why.unwrap_or_default())
        })
    }

    /// Send-ChatqUsageSoon's send half, for one due key from
    /// [gates::usage_soon]: the claim in usage-alerts.json, the text, the
    /// alert. Ok(true) sent, Ok(false) already claimed, Err the claim threw.
    /// `slots` is the N the watcher runs with: the words say how they go.
    pub fn usage_soon(
        &self,
        carry: &mut Carry,
        lane: &BlockedLane,
        queued: &[Value],
        slots: u32,
    ) -> Result<bool, String> {
        let cx = self.usage_ctx();
        let mut sent = std::mem::take(&mut carry.usage_sent);
        let mut tried = carry.soon_tried_at;
        let r = usage::usage_soon(
            &cx,
            lane,
            queued,
            slots,
            &mut sent,
            &mut tried,
            &mut |t, p, k| self.send_usage(carry, t, p, k),
        );
        carry.usage_sent = sent;
        carry.soon_tried_at = tried;
        r
    }

    /// Send-ChatqUsageReset: true when the reset alert went.
    pub fn usage_reset(&self, carry: &mut Carry, job: &Value, was: &Value, jobs: &[Value]) -> bool {
        let cfg = self.config();
        let cx = self.usage_ctx();
        usage::usage_reset(&cx, &cfg, job, was, jobs, &mut |t, p, k| {
            self.send_usage(carry, t, p, k)
        })
    }

    fn usage_ctx(&self) -> usage::Ctx<'_> {
        usage::Ctx {
            paths: self.paths,
            now: self.env.now(),
            fl: self.fl,
            zone: self.env.zone(),
            culture: self.culture,
            log: self.log,
        }
    }

    /// `Send-ChatqAlert 'usage' $text <priority> -UsageKind <kind>`: no job.
    fn send_usage(&self, carry: &mut Carry, text: &str, priority: i32, kind: &str) {
        let a = Alert {
            usage_kind: Some(kind.to_string()),
            ..Alert::new("usage", text, priority)
        };
        self.send(carry, &a);
    }

    fn config(&self) -> Value {
        read_config(&self.paths.config(), self.fl)
    }

    /// Test-ChatqQuietIn: quiet hours on, and now inside them.
    fn quiet_in(&self, cfg: &Value) -> bool {
        gates::quiet_hours(cfg)
            .is_some_and(|q| gates::quiet_now(&q, self.env.quiet_now(), self.env.zone()).inside)
    }

    /// [Send-ChatqHeldSummary](src/phone-extras.ps1) over the held module's
    /// flag, `$script:ChatqSendingSummary`, which the summary's own send
    /// raises so that it does not go looking for a summary.
    fn held_summary_in(
        &self,
        carry: &mut Carry,
        force: bool,
        sending: &Cell<bool>,
        why: &mut Option<String>,
    ) -> bool {
        let cfg = self.config();
        let random = |b: &mut [u8]| self.env.random(b);
        let cx = held::Ctx {
            paths: self.paths,
            now: self.env.now(),
            quiet_now: self.env.quiet_now(),
            fl: self.fl,
            zone: self.env.zone(),
            culture: self.culture,
            random: &random,
        };
        let mut tried = carry.summary_tried_at;
        let went = held::held_summary(&cx, &cfg, force, &mut tried, sending, &mut |text| {
            let o = self.send_in(carry, &Alert::new("summary", text, 1), sending);
            why.clone_from(&o.last_error);
            held::Pushed {
                sent: o.sent,
                last_error: o.last_error,
            }
        });
        carry.summary_tried_at = tried;
        went
    }

    /// Test-ChatqHeldWaiting
    fn held_waiting(&self) -> bool {
        let random = |b: &mut [u8]| self.env.random(b);
        held::waiting(&held::Ctx {
            paths: self.paths,
            now: self.env.now(),
            quiet_now: self.env.quiet_now(),
            fl: self.fl,
            zone: self.env.zone(),
            culture: self.culture,
            random: &random,
        })
    }

    /// [Get-ChatqAlertFooter](src/alerts.ps1): the seam, else the usage and
    /// the chats at work.
    fn footer(&self) -> Option<String> {
        if let Some(f) = self.env.footer() {
            return f;
        }
        self.with_footer(|f| f.text())
    }

    /// [Footer::status_usage] of this machine, as the phone's Status has it.
    pub fn status_usage(&self, blocks: &[(String, Block)]) -> Option<String> {
        self.with_footer(|f| f.status_usage(blocks))
    }

    /// What `read` finds of the world as the footer reads it.
    fn with_footer<T>(&self, read: impl FnOnce(&Footer) -> T) -> T {
        let home = user_home();
        let claude = std::env::var("CLAUDE_CONFIG_DIR").ok();
        let codex = std::env::var("CODEX_HOME").ok();
        read(&Footer {
            paths: self.paths,
            user_home: &home,
            claude_config_dir: claude.as_deref(),
            codex_home: codex.as_deref(),
            now: self.env.now(),
            zone: self.env.zone(),
            fl: self.fl,
            culture: self.culture,
        })
    }

    /// Invoke-ChatqAlertCommand's return: None when no command is set or it
    /// ran cleanly, else `command: <what went wrong>`.
    fn command_err(&self, cfg: &Value, f: &command::Fields) -> Option<String> {
        let plan = command::plan(self.caller, cfg, f)?;
        match self.env.run_command(&plan) {
            Ok(0) => None,
            Ok(n) => Some(format!("command: exit {n}")),
            Err(e) => Some(format!("command: {e}")),
        }
    }

    /// Step 15: the alert's id and link, registered before the push goes so
    /// that a reply that comes back at once finds it, and the whole answer on
    /// the down topic ahead of it. An error makes None, noted in `out`.
    fn register(
        &self,
        carry: &mut Carry,
        a: &Alert,
        rc: &ReplyConfig,
        foot: Option<&str>,
        out: &mut Outcome,
    ) -> Option<Linked> {
        let now = self.env.now();
        let zone = self.env.zone();
        let random = |b: &mut [u8]| self.env.random(b);
        let ctx = reply::Ctx {
            paths: self.paths,
            now,
            fl: self.fl,
            zone,
        };
        let new = NewReply {
            event: &a.event,
            job: a.job(),
            usage_kind: a.usage_kind.as_deref(),
            permit: a.permit.clone(),
            card: a.card.as_deref(),
            seen_at: a.seen_at,
            status: foot,
        };
        let mut reg = match reply::new_alert(&ctx, rc, &new, &random) {
            Ok(Some(r)) => r,
            Ok(None) => return None,
            Err(e) => {
                out.reply_skipped = Some(e);
                return None;
            }
        };
        let ask = |j: &Value| self.env.ask_view(j);
        let dcx = down::Ctx {
            paths: self.paths,
            rc,
            transport: self.transport,
            now,
            fl: self.fl,
            zone,
            culture: self.culture,
            random: &random,
            log: self.log,
            ask: &ask,
        };
        reply::update_full(&dcx, &mut carry.down_error_at, &mut reg, &a.event, a.job());
        Some(Linked {
            aid: Some(reg.aid),
            link: reg.link,
        })
    }

    /// The send, and in the watcher its line onto outbox.log
    /// (Write-ChatqAlertResult): what became of the alert, which nothing
    /// else keeps. None where no phone channel is set.
    fn send_in(&self, carry: &mut Carry, a: &Alert, sending: &Cell<bool>) -> Outcome {
        let (title, out) = self.send_body(carry, a, sending);
        if self.caller.kind == CallerKind::Watcher
            && out.last_error.as_deref() != Some(held::NO_PHONE)
        {
            let mut said = out.report.clone();
            // a hold for quiet hours goes into a report that holds a line
            // already (step 12): with the toast off it said nothing
            if !out.sent
                && let Some(why) = &out.last_error
                && !said.iter().any(|s| s.starts_with("phone: ") || s == why)
            {
                said.push(format!("phone: {why}"));
            }
            let line = format!(
                "{} \"{title}\" {} - {}",
                a.event,
                if out.sent { "sent" } else { "not sent" },
                said.join(", ")
            );
            let one = line.split_whitespace().collect::<Vec<_>>().join(" ");
            let _ = add_log_line_in(
                &self.paths.log_dir(),
                "outbox.log",
                &one,
                self.env.now(),
                self.env.zone(),
            );
        }
        out
    }

    /// The alert's title, and what became of it.
    fn send_body(&self, carry: &mut Carry, a: &Alert, sending: &Cell<bool>) -> (String, Outcome) {
        let job = a.job();
        let event = a.event.as_str();
        // 1
        let text = format!("{}{}", a.text, look::worktree_say(event, job));
        // 2: what quiet hours held goes first, ahead of this one and not
        // ahead of a quick one
        if !a.quick && !sending.get() && self.held_waiting() {
            self.held_summary_in(carry, false, sending, &mut None);
        }
        // 3
        let toast_text = a.toast_text.as_deref().unwrap_or("");
        let lk: Look = look::look(event, &text, job, toast_text);
        // 4
        let mut out = Outcome::default();
        // 5
        alertlog::write(self.paths, event, &text, self.env.now(), self.env.zone());
        // 6
        let cfg = self.config();
        let present = gate::user_present(&cfg, self.env.idle_seconds());
        // 7
        if gate::not_false(get(Some(&cfg), "toast")) {
            let view = self.env.character_view().unwrap_or_else(|| {
                gate::character_view_file(
                    &self.paths.overlay_ui(),
                    self.env.now().timestamp_millis(),
                    self.fl,
                )
            });
            if view {
                out.report.push("toast: character view".into());
            } else {
                let body = if toast_text.is_empty() {
                    &lk.body
                } else {
                    &lk.toast_body
                };
                out.report.push(match self.env.toast(&lk.title, body) {
                    Ok(()) => "toast: shown".to_string(),
                    Err(e) => format!("toast: {e}"),
                });
            }
        }
        // 8: the command runs on every alert, as it always has; one that
        // carries the reply link waits for the link and runs with the phones,
        // or, when the alert stops short of the phone, on the way out, linkless
        let cmd_links = gate::command_links(&cfg);
        let run_cmd = |report: &mut Vec<String>| {
            let f = command::Fields {
                event,
                title: &lk.title,
                text: &lk.body,
                priority: a.priority,
                present,
                link: "",
                quiet: self.quiet_in(&cfg),
                quick: a.quick,
            };
            match self.command_err(&cfg, &f) {
                Some(e) => report.push(e),
                None if command::command_of(&cfg).is_some() => report.push("command: ran".into()),
                None => {}
            }
        };
        if !a.quick && !cmd_links {
            run_cmd(&mut out.report);
        }
        let short = |report: &mut Vec<String>| {
            if cmd_links && !a.quick {
                run_cmd(report);
            }
        };
        // 9
        let mut phones: Vec<&str> = Vec::new();
        if truthy(get(Some(&cfg), "join")) {
            phones.push("join");
        }
        if truthy(get(Some(&cfg), "ntfy")) {
            phones.push("ntfy");
        }
        // never the pairing push: pairing drops the subscriptions
        if pushconf::ready(&cfg) && a.pair_link.as_deref().is_none_or(str::is_empty) {
            phones.push("push");
        }
        if cmd_links {
            phones.push("command");
        }
        if phones.is_empty() {
            out.last_error = Some(held::NO_PHONE.into());
            return (lk.title, out);
        }
        // 10
        if !gate::phone_event(&cfg, event) {
            out.report.push(format!(
                "phone: skipped - {event} is not among the phone's events"
            ));
            out.last_error = Some(format!(
                "the phone gets no '{event}' alerts (chatnotify -Events)"
            ));
            short(&mut out.report);
            return (lk.title, out);
        }
        // 11
        if present && !a.loud {
            out.report.push("phone: skipped - you are at the PC".into());
            out.last_error = Some(held::AT_THE_PC.into());
            short(&mut out.report);
            return (lk.title, out);
        }
        // 12: the report lines only go into a report that holds a line
        let random = |b: &mut [u8]| self.env.random(b);
        let hold = held::hold_alert(
            &held::Ctx {
                paths: self.paths,
                now: self.env.now(),
                quiet_now: self.env.quiet_now(),
                fl: self.fl,
                zone: self.env.zone(),
                culture: self.culture,
                random: &random,
            },
            &cfg,
            event,
            &text,
            a.priority,
            job,
            a.loud,
        );
        if let Some(line) = hold.report()
            && report_truthy(&out.report)
        {
            out.report.push(line);
        }
        if let Some(e) = hold.error() {
            out.last_error = Some(e);
        }
        if matches!(hold, Hold::Held { .. }) {
            short(&mut out.report);
            return (lk.title, out);
        }
        // 13
        let quiet_in = self.quiet_in(&cfg);
        // 14
        let card = a.card.as_deref().filter(|c| !c.is_empty());
        let pair_link = a.pair_link.as_deref().filter(|l| !l.is_empty());
        let foot = if !["reply", "pair", "permission"]
            .iter()
            .any(|e| ieq(event, e))
            && pair_link.is_none()
            && card.is_none()
        {
            self.footer().filter(|f| !f.is_empty())
        } else {
            None
        };
        // 15
        let mut rc: Option<ReplyConfig> = None;
        let mut linked: Option<Linked> = None;
        if let Some(l) = pair_link {
            linked = Some(Linked {
                aid: None,
                link: l.to_string(),
            });
        } else if !a.no_reply {
            let mut c = replyconfig::read_in(&cfg, self.env.now(), self.fl, self.env.zone());
            // a seam's server stands in for the default one only, as
            // $script:ChatqReplyServer does; the down topic is its one reader
            if c.server_default
                && let Some(s) = self.env.reply_server()
            {
                c.server = s;
            }
            if c.links {
                linked = self.register(carry, a, &c, foot.as_deref(), &mut out);
            }
            rc = Some(c);
        }
        // 16
        out.last_aid = linked.as_ref().and_then(|l| l.aid.clone());
        // 17: a permission request is nothing without its entry and its card
        if (a.permit.is_some() || card.is_some()) && out.last_aid.is_none() {
            out.report
                .push("phone: skipped - the permission request could not be registered".into());
            out.last_error = Some("the permission request could not be registered".into());
            short(&mut out.report);
            return (lk.title, out);
        }
        // 18
        out.last_error = None;
        let phone_text = match &foot {
            Some(f) => format!("{}\n{f}", lk.body),
            None => lk.body.clone(),
        };
        let link = linked.as_ref().map_or("", |l| l.link.as_str());
        let sleep = |d| self.env.sleep(d);
        // 19
        let mut sent = false;
        for ch in phones {
            // the pairing push is nothing without its link, which ntfy over
            // plain http leaves out: through there it would count as sent and
            // open nothing on the phone
            if pair_link.is_some() && ch == "ntfy" {
                let server = get(get(Some(&cfg), "ntfy"), "server");
                if truthy(server) && !ntfy::is_https(&to_ps_string(server)) {
                    out.report.push(
                        "ntfy: skipped - not https, so the pairing link cannot go that way".into(),
                    );
                    if !sent && out.last_error.is_none() {
                        out.last_error =
                            Some("ntfy: not https - the pairing link cannot go that way".into());
                    }
                    continue;
                }
            }
            // tried, not only sent: a send that timed out may still have
            // published
            if pair_link.is_some() {
                out.last_pair_via.push(ch.to_string());
            }
            let err = match ch {
                "join" => send_join(
                    &cfg,
                    &JoinPush {
                        title: &lk.title,
                        text: &phone_text,
                        priority: a.priority,
                        link,
                        job,
                        quick: a.quick,
                        event,
                        no_say: quiet_in,
                        tag: a.tag.as_deref().unwrap_or(""),
                    },
                    self.culture,
                    self.fl,
                    self.transport,
                    &sleep,
                ),
                // the toast's words as CHATQ_TEXT, as on every other run of
                // it; a clean exit is the command's word that it sent the
                // alert on
                "command" => self
                    .command_err(
                        &cfg,
                        &command::Fields {
                            event,
                            title: &lk.title,
                            text: &lk.body,
                            priority: a.priority,
                            present,
                            link,
                            quiet: self.quiet_in(&cfg),
                            quick: a.quick,
                        },
                    )
                    .map(|e| e.strip_prefix("command: ").unwrap_or(&e).to_string()),
                "push" => {
                    let tag = push::tag_of(&cfg, a.tag.as_deref(), job, out.last_aid.as_deref());
                    let note = push::Note {
                        title: &lk.title,
                        text: &phone_text,
                        url: link,
                        tag: &tag,
                        event,
                        quiet: quiet_in,
                        loud: a.loud,
                    };
                    self.push_note(&cfg, &note, a.quick)
                }
                _ => {
                    // buttons only open the reply page with an answer marked:
                    // none for the pairing push or a refusal (no aid)
                    let has_aid = linked.as_ref().is_some_and(|l| l.aid.is_some());
                    let buttons = if has_aid && gate::phone_buttons(&cfg) {
                        look::buttons(
                            event,
                            job,
                            a.usage_kind.as_deref().unwrap_or(""),
                            card.is_some(),
                        )
                    } else {
                        Vec::new()
                    };
                    match ntfy::ntfy_push(&cfg, &lk.title, &phone_text, a.priority, link, &buttons)
                    {
                        Err(e) => Some(e),
                        Ok(push) => {
                            if push.buttons_left_out && report_truthy(&out.report) {
                                out.report.push(format!(
                                    "ntfy: buttons left out - the push would pass {} bytes",
                                    ntfy::MAX_BYTES
                                ));
                            }
                            ntfy::post_ntfy(&push, a.quick, self.transport, &sleep)
                        }
                    }
                }
            };
            match err.filter(|e| !e.is_empty()) {
                Some(e) => {
                    out.report.push(format!("{ch}: {e}"));
                    out.last_error = Some(format!("{ch}: {e}"));
                }
                None => {
                    out.report.push(format!("{ch}: sent"));
                    sent = true;
                    out.pushed |= ch == "push";
                }
            }
        }
        // 20: listen for the answer. A watcher that is running does that from
        // its next pass; with none running, one is started just to listen. The
        // window is written before the watcher's lock is looked at, and a
        // watcher on its way out looks at the window after letting go of the
        // lock, so one of the two always sees the other.
        if sent && linked.is_some() {
            let opened = match (&rc, pair_link) {
                (Some(rc), None) => {
                    let ctx = reply::Ctx {
                        paths: self.paths,
                        now: self.env.now(),
                        fl: self.fl,
                        zone: self.env.zone(),
                    };
                    reply::open_window(&ctx, rc).is_ok()
                }
                _ => true,
            };
            if opened && self.caller.kind != CallerKind::Watcher && !self.env.watcher_alive() {
                self.env.start_watcher();
            }
        }
        // 21
        out.sent = sent;
        (lk.title, out)
    }
}

#[cfg(test)]
mod tests;
