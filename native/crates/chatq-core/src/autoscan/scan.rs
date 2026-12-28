//! The auto scan itself: [Invoke-ChatqAutoContinueScan](src/auto-continue.ps1)
//! over the cut-offs it is given (the checks of [super::state::state] for each
//! one and, for each that passes them all, the marker, the job and the log line
//! of [New-ChatqAutoJob](src/auto-continue.ps1)). The overlay
//! collector runs it too (`lookstep::auto_scan`), with
//! [Source] deciding the `source` field and the log words.

use super::conf::{read_auto, update_auto};
use super::cutoff::{CutOff, cut_id, cut_key};
use super::marks;
use super::row::{job_info, row_by_id};
use super::state::{format_time, state};
use super::{AutoEnv, Env, Out, Said, Source};
use crate::fsx::read_json;
use crate::jobstore::{Kind, NewJob, create_job};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::types::{CiMap, Entry};
use crate::prelive::{auto_hold_until, auto_marker_path};
use crate::time::{Flavour, Instant, stamp_utc};
use serde_json::{Map, Value, json};
use std::path::Path;

/// What the scan reads before it writes anything.
pub struct Inputs {
    /// `$now`
    pub now: Instant,
    /// `$Live`: the registry's entries alive, of every kind
    pub alive: Vec<Entry>,
}

/// One cut-off, with its times to the 100 ns the PowerShell dates have (a
/// [CutOff] keeps ms).
pub struct Row {
    pub cut: CutOff,
    pub at: Option<Instant>,
    pub resets: Option<Instant>,
}

/// `$sid.Substring(0, [Math]::Min(8, $sid.Length))`
pub fn sid8(sid: &str) -> String {
    sid.chars().take(8).collect()
}

/// [Format-ChatqAutoTitle](src/auto-continue.ps1) with its default `-Max`
/// of 24: the title, or its first 23 units and an ellipsis.
pub fn auto_title(title: &str) -> String {
    auto_title_max(title, 24)
}

/// [auto_title] with its `-Max`: `max` of 2 or more.
pub fn auto_title_max(title: &str, max: usize) -> String {
    let u: Vec<u16> = title.encode_utf16().collect();
    if u.len() <= max {
        return title.to_string();
    }
    let mut n = max - 1;
    // a surrogate pair is not cut in half
    if (0xD800..0xDC00).contains(&u[n - 1]) {
        n -= 1;
    }
    format!("{}\u{2026}", String::from_utf16_lossy(&u[..n]))
}

/// [Get-ChatqAutoWhen](src/auto-continue.ps1): what a continue removed is
/// not sent for, from its marker in `auto_dir` (data/auto): `for this 529`,
/// else `after this reset`.
pub fn auto_when(auto_dir: &Path, job: &Value, fl: Flavour) -> &'static str {
    let marker = auto_marker_path(auto_dir, job)
        .and_then(|p| read_json(&p, fl))
        .filter(|m| truthy(Some(m)));
    if marker.is_some_and(|m| ieq(&to_ps_string(get(Some(&m), "why")), "overloaded")) {
        "for this 529"
    } else {
        "after this reset"
    }
}

/// [New-ChatqAutoJob](src/auto-continue.ps1): the marker first, then the job
/// `-Continue` makes, in the chat's own mode and model, with the marker saying
/// what became of it. None where there is no key for the cut-off, another
/// scan made the marker first (an ask's answer counts), or the job could not
/// be made - which the marker then says (`error`), and the log, always. Err
/// where the marker cannot be made at all: the scan stops there.
pub fn new_auto_job(
    act: &AutoEnv,
    env: &Env,
    i: &Inputs,
    r: &Row,
    log: &mut Out,
    src: Source,
) -> Result<Option<Value>, String> {
    let c = &r.cut;
    let Some(key) = cut_key(c) else {
        return Ok(None);
    };
    let cut = cut_id(&key).to_string();
    let ov = !ieq(&c.why, "limit");
    let utc = |t: Option<Instant>| t.map_or(Value::Null, |t| stamp_utc(t).into());
    let mut fields = Map::new();
    fields.insert("at".into(), stamp_utc((act.now)()).into());
    fields.insert("answer".into(), "continue".into());
    fields.insert("source".into(), src.word().into());
    fields.insert("seq".into(), json!([]));
    fields.insert("sessionId".into(), c.id.clone().into());
    fields.insert("cutUuid".into(), cut.clone().into());
    fields.insert("cutAt".into(), utc(r.at));
    fields.insert(
        "resetsAt".into(),
        if ov { Value::Null } else { utc(r.resets) },
    );
    fields.insert("jobId".into(), Value::Null);
    fields.insert("why".into(), if ov { "overloaded" } else { "limit" }.into());
    let dir = act.paths.auto_dir();
    (act.racer)(&dir, &key);
    if !marks::new_marker(&dir, &key, &Value::Object(fields.clone()))? {
        return Ok(None);
    }
    let wall = act.zone.wall(i.now);
    let at = |t: Option<Instant>| t.map_or(String::new(), |t| format_time(act.zone.wall(t), wall));
    let made = (|| -> Result<(Value, String), String> {
        let row = row_by_id(&act.paths, env, &c.id, "claude", &c.path, &c.cwd)
            .ok_or("the chat could not be read")?;
        let info = job_info(&row, env)?;
        let mut set = vec![
            ("auto".to_string(), Value::Bool(true)),
            ("cutUuid".to_string(), Value::String(cut.clone())),
        ];
        // a 529's panel hold runs from the cut-off: there is no reset to
        // wait for, and the panel's own retry, if any, goes in those minutes
        let base = if ov { r.at } else { r.resets };
        if let Some(h) = auto_hold_until(&c.id, base.unwrap_or(i.now), &i.alive, i.now) {
            set.push(("deferUntil".to_string(), stamp_utc(h).into()));
            set.push(("deferWhy".to_string(), "vscode".into()));
        }
        let note = if ov {
            format!("auto - 529 {}", at(r.at))
        } else {
            format!("auto - limit {}, resets {}", at(r.at), at(r.resets))
        };
        // `$env:CLAUDE_CONFIG_DIR`: only when the user set one
        let home = act.config_dir.clone().filter(|h| !h.is_empty());
        let made = create_job(
            &act.paths,
            &NewJob {
                row: &row,
                info: &info,
                kind: Kind::Continue,
                prompt: "",
                rule: "auto",
                no_links: false,
                set,
                log_note: Some(&note),
                home: home.as_deref(),
                mode: None,
                model: None,
            },
            act.fl,
            act.zone,
            (act.now)(),
        )?;
        Ok((made.job, row.title))
    })();
    match made {
        Ok((job, title)) => {
            fields.insert("jobId".into(), to_ps_string(get(Some(&job), "id")).into());
            let seq = get(Some(&job), "seq").and_then(Value::as_i64).unwrap_or(0);
            fields.insert("seq".into(), json!([seq]));
            marks::set_marker(&dir, &key, &Value::Object(fields));
            let said = match src {
                Source::Watcher => {
                    format!("auto-continue: queued #{seq} for {} (scan)", sid8(&c.id))
                }
                Source::Overlay => {
                    let after = if ov {
                        "a 529, goes when Claude is back".to_string()
                    } else {
                        format!("resets {}", at(r.resets))
                    };
                    format!(
                        "auto-continue: queued #{seq} for {} ({}), {after}",
                        sid8(&c.id),
                        auto_title(&title)
                    )
                }
            };
            (log.always)(said);
            Ok(Some(job))
        }
        Err(e) => {
            fields.insert("error".into(), e.clone().into());
            marks::set_marker(&dir, &key, &Value::Object(fields));
            (log.always)(format!(
                "auto-continue: {} not queued - error: {e}",
                sid8(&c.id)
            ));
            Ok(None)
        }
    }
}

/// [Invoke-ChatqAutoContinueScan](src/auto-continue.ps1) over `rows`, `every`
/// the jobs there are: the checks for each cut-off ([state]) and, for each
/// that passes them all, the marker, the job and the log line
/// ([new_auto_job]). A scan that finds no `since` writes it, now. The jobs
/// queued, which an Err half way keeps; it is logged, not thrown.
#[allow(clippy::too_many_arguments)]
pub fn auto_scan(
    act: &AutoEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    every: Vec<Value>,
    log: &mut Out,
    said: &Said,
    src: Source,
) -> Vec<Value> {
    let mut queued = Vec::new();
    if let Err(e) = try_auto_scan(act, env, i, rows, every, log, said, src, &mut queued) {
        (log.quiet)(format!("auto-continue: {e}"));
    }
    queued
}

#[allow(clippy::too_many_arguments)]
fn try_auto_scan(
    act: &AutoEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    every: Vec<Value>,
    log: &mut Out,
    said: &Said,
    src: Source,
    queued: &mut Vec<Value>,
) -> Result<(), String> {
    let (cfg_path, state_path) = (act.paths.config(), act.paths.auto_state());
    let mut cfg = read_auto(&cfg_path, &state_path, act.fl, act.zone)?;
    let wall = act.zone.wall(i.now);
    if cfg.since.is_none() {
        update_auto(&act.paths, act.fl, act.zone, |v| {
            if v.since.is_none() {
                v.since = Some(wall);
            }
        })?;
        cfg = read_auto(&cfg_path, &state_path, act.fl, act.zone)?;
    }
    let dir = act.paths.auto_dir();
    marks::prune_markers(&dir, i.now);
    let markers = marks::bodies(&dir, i.now, act.fl);
    let no_eta = CiMap::new();
    let mut all = every;
    for r in rows {
        let c = &r.cut;
        if c.id.is_empty() {
            continue;
        }
        // a job of any kind queued or running for it: that one goes
        let busy = all.iter().any(|j| {
            let state = to_ps_string(get(Some(j), "state"));
            ieq(&to_ps_string(get(Some(j), "sessionId")), &c.id)
                && (ieq(&state, "queued") || ieq(&state, "running"))
        });
        if busy {
            continue;
        }
        let st = state(
            c,
            &all,
            &i.alive,
            &cfg,
            Some(&markers),
            wall,
            &no_eta,
            act.zone,
            act.fl,
        );
        if st.state != "ready" {
            // said once per cut-off in the host's life; the switch off is no
            // news each minute
            let k = format!(
                "{}|{}|{}",
                c.id,
                cut_key(c).as_deref().map_or("", cut_id),
                st.state
            );
            let words = match st.state.as_str() {
                "never" => Some("never auto"),
                "terminal" => Some("in a terminal"),
                "far" | "late" | "stopped" => Some(st.state.as_str()),
                _ => None,
            };
            let first = words.is_some()
                && said
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(k.to_lowercase());
            if let Some(words) = words.filter(|_| first) {
                (log.quiet)(format!(
                    "auto-continue: {} not queued - {words}",
                    sid8(&c.id)
                ));
            }
            continue;
        }
        if let Some(j) = new_auto_job(act, env, i, r, log, src)? {
            all.push(j.clone());
            queued.push(j);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sid_is_cut_to_8_characters() {
        assert_eq!(sid8("01010101-0b0b"), "01010101");
        assert_eq!(sid8("abc"), "abc");
        assert_eq!(sid8(""), "");
    }

    #[test]
    fn a_title_is_cut_to_24_units_with_an_ellipsis() {
        assert_eq!(auto_title("short"), "short");
        let t24 = "a".repeat(24);
        assert_eq!(auto_title(&t24), t24);
        assert_eq!(
            auto_title(&"a".repeat(25)),
            format!("{}\u{2026}", "a".repeat(23))
        );
        // a pair of units is never cut in half
        let t = format!("{}\u{1F600}b", "a".repeat(22));
        assert_eq!(auto_title(&t), format!("{}\u{2026}", "a".repeat(22)));
    }
}
