//! chatdigest: what each chat did since a time (the oracle is
//! native/vectors/cli-digest.json).

use super::rows::{self, Ctx};
use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::jobs;
use chatq_core::json::{get, to_ps_string};
use chatq_core::live::index::IndexRow;
use chatq_core::live::registry::{RegistryCache, live_sessions, read_registry};
use chatq_core::live::transcript::slug_in;
use chatq_core::time::{Instant, parse_text};
use chatq_core::title::format_title;
use chatq_core::transcript::cwds;
use chatq_core::when::convert_from_when;
use chatq_overlay_collect::types::Seams;
use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

/// One screen: three lines each.
const MAX: usize = 8;

static CLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,2}:\d{2}$").expect("the clock pattern"));
static LOG_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(\S+)  #(\d+) (queued|running|done|failed|needs-input|skipped)(?: \([^)]*\))?(?: - (.*?))? · (.*)$")
        .expect("the log's line")
});

/// The `since` argument read: 12h, 1d, 90m, or a time of day - today's, or
/// yesterday's while it is still ahead. None for anything else, and for no
/// time at all.
pub fn since(ctx: &Ctx, text: &str) -> Option<Instant> {
    let t = text.trim();
    let now = ctx.zone.wall(ctx.now);
    if CLOCK.is_match(t) {
        let at = convert_from_when(t, "", now).ok()??;
        return Some(ctx.zone.instant_of(&(at - chrono::Duration::days(1))));
    }
    if t.is_empty() {
        return None;
    }
    let span = convert_from_when("", t, now).ok()?? - now;
    (span >= chrono::Duration::seconds(1)).then(|| ctx.now - span)
}

/// What jobs.log says of one job.
struct Moved {
    seq: i64,
    title: String,
    state: String,
    why: String,
    at: Instant,
    sid: String,
}

fn key(seq: &str, title: &str) -> String {
    format!("{seq}|{}", title.to_lowercase())
}

/// The jobs that moved since `from`, by the log's last 256 KB, each with the
/// chat its file names.
fn moved(ctx: &Ctx, from: Instant) -> Vec<Moved> {
    let log = ctx.data.join("logs").join("jobs.log");
    let Some((mut text, whole)) = rows::tail(&log, 262_144, ctx.fl) else {
        return Vec::new();
    };
    if !whole {
        let cut = text.find('\n').map_or(0, |i| i + 1);
        text.drain(..cut);
    }
    let mut open: HashMap<String, usize> = HashMap::new();
    let mut all: Vec<Moved> = Vec::new();
    for line in text.split('\n') {
        let Some(m) = LOG_LINE.captures(line.trim_end_matches('\r')) else {
            continue;
        };
        let (Some(at), Ok(seq)) = (parse_text(&m[1], ctx.fl), m[2].parse::<i64>()) else {
            continue;
        };
        let title = m[5].to_string();
        let k = key(&seq.to_string(), &title);
        let i = match open.get(&k) {
            // a "queued" line with no why is a new job under an old number
            Some(&i) if !(&m[3] == "queued" && m.get(4).is_none()) => i,
            _ => {
                all.push(Moved {
                    seq,
                    title,
                    state: String::new(),
                    why: String::new(),
                    at,
                    sid: String::new(),
                });
                open.insert(k, all.len() - 1);
                all.len() - 1
            }
        };
        all[i].state = m[3].to_string();
        all[i].why = m.get(4).map_or(String::new(), |w| w.as_str().to_string());
        all[i].at = at;
    }
    all.retain(|e| e.at >= from);
    if all.is_empty() {
        return all;
    }
    let mut sids: HashMap<String, String> = HashMap::new();
    for j in jobs::get_jobs(&ctx.data.join("queue"), ctx.fl, ctx.zone) {
        let field = |n: &str| to_ps_string(get(Some(&j), n));
        sids.insert(key(&field("seq"), &field("title")), field("sessionId"));
    }
    for e in &mut all {
        if let Some(s) = sids.get(&key(&e.seq.to_string(), &e.title)) {
            e.sid.clone_from(s);
        }
    }
    all
}

/// The folder name a chat is shown under. A Claude row keeps only the slug, so
/// its transcript's last 64 KB names the folder.
pub fn leaf_of(ctx: &Ctx, row: &IndexRow) -> String {
    let mut cwd = row.cwd.clone().unwrap_or_default();
    if cwd.is_empty()
        && rows::same(&row.provider, "claude")
        && let Some((tail, _)) = rows::tail(Path::new(&row.path), 65_536, ctx.fl)
    {
        let all = cwds(&tail, ctx.fl);
        let pick = all
            .iter()
            .rfind(|c| rows::same(&slug_in(c, ctx.fl), &row.group));
        cwd = pick.or(all.last()).cloned().unwrap_or_default();
    }
    if cwd.is_empty() {
        row.group.clone()
    } else {
        rows::leaf(&cwd)
    }
}

// some of its fields are read by the vector's replay alone
#[cfg_attr(not(test), allow(dead_code))]
pub struct Item {
    pub provider: String,
    pub id: String,
    pub title: String,
    pub leaf: String,
    pub when: Instant,
    /// working, waits on you or idle
    pub state: &'static str,
    pub prompt: String,
    pub queue: Vec<String>,
}

pub struct Digest {
    /// the chats that did anything
    pub total: usize,
    pub items: Vec<Item>,
}

/// The digest's rows: `status` is each live session's status
/// by its id in lower case.
pub fn digest(
    ctx: &Ctx,
    from: Instant,
    rows: Vec<IndexRow>,
    all_projects: bool,
    status: &HashMap<String, String>,
) -> Digest {
    let mut hits: Vec<(Instant, IndexRow)> = rows::select_in_project(ctx, rows, all_projects)
        .into_iter()
        .filter(|r| !r.hidden)
        .filter_map(|r| ctx.when(&r).filter(|w| *w >= from).map(|w| (w, r)))
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.0));
    let jobs = moved(ctx, from);
    let today = ctx.zone.wall(ctx.now).date();
    let total = hits.len();
    let items = hits
        .into_iter()
        .take(MAX)
        .map(|(when, r)| {
            let mut mine: Vec<&Moved> = jobs
                .iter()
                .filter(|e| {
                    if e.sid.is_empty() {
                        rows::same(&e.title, &r.title)
                    } else {
                        rows::same(&e.sid, &r.id)
                    }
                })
                .collect();
            mine.sort_by_key(|e| e.at);
            let queue = mine
                .iter()
                .map(|e| {
                    let day = ctx.zone.wall(e.at).date();
                    let at = ctx.clock(e.at, if day == today { "%H:%M" } else { "%m-%d %H:%M" });
                    let told = ["failed", "needs-input", "skipped"].contains(&e.state.as_str());
                    let why = if told && !e.why.is_empty() {
                        format!(" ({})", format_title(&e.why, 40))
                    } else {
                        String::new()
                    };
                    format!("#{} {} {at}{why}", e.seq, e.state)
                })
                .collect();
            let state = match status.get(&r.id.to_lowercase()).map(|s| s.to_lowercase()) {
                Some(s) if s == "busy" => "working",
                Some(s) if s == "waiting" => "waits on you",
                _ => "idle",
            };
            Item {
                leaf: leaf_of(ctx, &r),
                when,
                state,
                prompt: r.last.last().cloned().unwrap_or_default(),
                queue,
                provider: r.provider,
                id: r.id,
                title: r.title,
            }
        })
        .collect();
    Digest { total, items }
}

/// The live sessions from the registry alone: each one's status by its id
/// in lower case; none where the registry or the process table will not read.
pub fn live_status(ctx: &Ctx) -> HashMap<String, String> {
    let seams = Seams::real();
    let dir = ctx.homes.claude.join("sessions");
    let Ok(registry) = read_registry(&dir, &mut RegistryCache::default(), ctx.fl) else {
        return HashMap::new();
    };
    if registry.is_empty() {
        return HashMap::new();
    }
    let procs = (seams.procs)()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.pid, p))
        .collect();
    live_sessions(registry, &procs, ctx.zone, None, &seams.machine, ctx.fl)
        .into_iter()
        .filter(|e| !e.session_id.is_empty())
        .map(|e| (e.session_id.to_lowercase(), e.status))
        .collect()
}

/// -NoPad's cell: the text as it is where it fits.
pub fn clip(text: &str, width: usize) -> String {
    if width == 0 {
        String::new()
    } else if out::cells(text) <= width {
        text.to_string()
    } else {
        out::cell(text, width).trim_end().to_string()
    }
}

pub fn run(r: &Request) -> i32 {
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let asked = if r.args.contains_key("Since") {
        r.text("Since")
    } else {
        "1d"
    };
    let Some(from) = since(&ctx, asked) else {
        out::say(
            &format!("  -Since '{asked}': use 1d, 12h, 90m or a time like 09:00"),
            Colour::Yellow,
        );
        return 0;
    };
    let rows = rows::sync_said(&ctx, &r.list("Provider"), false).rows;
    let d = digest(&ctx, from, rows, r.flag("AllProjects"), &live_status(&ctx));
    let today = ctx.zone.wall(ctx.now).date();
    let day = ctx.zone.wall(from).date();
    let at = ctx.clock(from, if day == today { "%H:%M" } else { "%m-%d %H:%M" });
    out::line("");
    let s = if d.total == 1 { "" } else { "s" };
    out::say(
        &format!("  since {at}  ·  {} chat{s}", d.total),
        Colour::Cyan,
    );
    let width = out::width();
    let pad = "        ";
    for c in &d.items {
        // 2 + age 4 + 2 + folder 16 + 2 + title + 2 + state 12
        let title = out::cell(&c.title, width.saturating_sub(40));
        out::part(&format!("  {:<4}  ", ctx.age(c.when)), Colour::DarkGray);
        out::part(
            &format!("{}  {title}  ", out::cell(&c.leaf, 16)),
            Colour::Plain,
        );
        let tone = match c.state {
            "working" => Colour::Green,
            "waits on you" => Colour::Yellow,
            _ => Colour::DarkGray,
        };
        out::say(c.state, tone);
        if !c.prompt.is_empty() {
            let text = clip(&c.prompt, width.saturating_sub(pad.len() + 13));
            out::say(&format!("{pad}last prompt: {text}"), Colour::DarkGray);
        }
        if !c.queue.is_empty() {
            let text = clip(&c.queue.join(", "), width.saturating_sub(pad.len() + 7));
            out::say(&format!("{pad}queue: {text}"), Colour::DarkGray);
        }
    }
    if d.total > d.items.len() {
        out::say(
            &format!(
                "  + {} older - a shorter -Since shows fewer",
                d.total - d.items.len()
            ),
            Colour::DarkGray,
        );
    }
    out::line("");
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// native/vectors/cli-digest.json: -Since's times and the digest.
    #[test]
    fn the_digest_is_the_powershells() {
        rows::test::replay("cli-digest", |dir, fl, input, now| {
            let cwd = input["cwd"].as_str().unwrap_or("");
            let ctx = rows::test::ctx(dir, fl, cwd, now);
            let text = |v: &Value| v.as_str().unwrap_or("").to_string();
            if input["kind"] == "since" {
                let at = since(&ctx, &text(&input["text"]));
                return json!(at.map_or(String::new(), |a| ctx.clock(a, "%Y-%m-%d %H:%M:%S")));
            }
            let rows = rows::test::rows(dir, &input["chats"], now);
            let logs = ctx.data.join("logs");
            std::fs::create_dir_all(&logs).unwrap();
            if let Some(log) = input["log"].as_array() {
                let all: String = log.iter().map(|l| text(l) + "\r\n").collect();
                std::fs::write(logs.join("jobs.log"), all).unwrap();
            }
            let queue = ctx.data.join("queue");
            std::fs::create_dir_all(&queue).unwrap();
            for j in input["jobs"].as_array().into_iter().flatten() {
                let file = queue.join(format!("{}.json", text(&j["id"])));
                std::fs::write(file, j.to_string()).unwrap();
            }
            let status = input["status"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| (text(&s[0]).to_lowercase(), text(&s[1])))
                .collect();
            let from = since(&ctx, &text(&input["since"])).unwrap();
            let d = digest(&ctx, from, rows, input["allProjects"] == true, &status);
            let items: Vec<Value> = d
                .items
                .iter()
                .map(|c| {
                    json!([
                        c.provider,
                        c.id,
                        c.title,
                        c.leaf,
                        ctx.clock(c.when, "%Y-%m-%d %H:%M"),
                        c.state,
                        c.prompt,
                        c.queue
                    ])
                })
                .collect();
            json!([d.total, items])
        });
    }

    /// A time of day is today's, or yesterday's while it is still ahead; the
    /// vector cannot hold it (the shell's parser reads the machine's own day).
    #[test]
    fn a_time_of_day_reaches_back_to_its_last_passing() {
        let now = rows::test::instant("2026-11-02T03:00:00Z"); // 12:00 there
        let ctx = rows::test::ctx(Path::new("x"), chatq_core::time::Flavour::Core, "", now);
        let of = |t| since(&ctx, t).map(|a| ctx.clock(a, "%m-%d %H:%M"));
        assert_eq!(of("9:00").as_deref(), Some("11-02 09:00"));
        assert_eq!(of("23:30").as_deref(), Some("11-01 23:30"));
        assert_eq!(of("24:00"), None);
    }
}
