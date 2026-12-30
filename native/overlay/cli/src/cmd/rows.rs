//! What the commands that read the chats share: where the chats are, the
//! index synced for the providers asked, "this project" (the in-project rule)
//! and how a chat's time, size and prompts are written.

use crate::out::{self, Colour};
use crate::req::{self, Request};
use chatq_core::live::index::IndexRow;
use chatq_core::live::transcript::slug_in;
use chatq_core::paths::folder_key;
use chatq_core::time::{Flavour, Instant, Zone, parse_text};
use chatq_overlay_collect::index::{self, Ask, Homes, Provider};
use chatq_overlay_collect::{paths, words};
use std::path::{Path, PathBuf};

/// `$script:ChatProviders`' keys, in its order.
pub const PROVIDERS: [&str; 6] = [
    "claude",
    "copilot",
    "codex",
    "gemini",
    "antigravity",
    "copilotcli",
];

fn provider(name: &str) -> Option<Provider> {
    match name {
        "copilot" => Some(Provider::Copilot),
        other => Provider::parse(other),
    }
}

/// What a command reads the world by; the vectors give their own.
pub struct Ctx {
    pub data: PathBuf,
    pub homes: Homes,
    pub fl: Flavour,
    /// the shell's folder
    pub cwd: String,
    pub now: Instant,
    pub zone: Zone,
}

impl Ctx {
    /// The request's own, or None, said, where a home lies outside the test
    /// root.
    pub fn of(r: &Request) -> Option<Ctx> {
        if r.claude.is_empty() {
            out::error("  the request names no Claude folder");
            return None;
        }
        let homes = Homes {
            claude: PathBuf::from(&r.claude),
            codex: paths::codex_home(),
            gemini: paths::gemini_home(),
            copilot: paths::copilot_home(),
            code_user: paths::code_user(),
        };
        let theirs = [
            &homes.codex,
            &homes.gemini,
            &homes.copilot,
            &homes.code_user,
        ]
        .map(|p| p.to_string_lossy().into_owned());
        if let Some(why) = req::outside(&theirs.each_ref().map(String::as_str)) {
            out::error(&format!("chatq-cli test guard: {why}"));
            return None;
        }
        Some(Ctx {
            data: PathBuf::from(&r.paths().data),
            homes,
            fl: r.flavour(),
            cwd: r.cwd.clone(),
            now: chrono::Utc::now(),
            zone: Zone::Local,
        })
    }

    /// `When` of a row as an instant.
    pub fn when(&self, row: &IndexRow) -> Option<Instant> {
        parse_text(&row.when, self.fl)
    }

    /// The age in words of an instant.
    pub fn age(&self, at: Instant) -> String {
        words::chat_age((self.now - at).num_milliseconds())
    }

    /// `ToString($format)` of an instant on this zone's clock.
    pub fn clock(&self, at: Instant, format: &str) -> String {
        self.zone.wall(at).format(format).to_string()
    }
}

/// What [sync] found.
pub struct Synced {
    pub rows: Vec<IndexRow>,
    /// chats a window had written back that were deleted again
    pub took: usize,
    /// names asked that are no provider
    pub unknown: Vec<String>,
    /// why the index was not written; None too with no chat to write
    pub save_error: Option<String>,
}

/// The index synced: the rows of the providers asked (all for
/// none), in the order asked, each name once in any case.
pub fn sync(ctx: &Ctx, asked: &[&str], force: bool) -> Synced {
    let asked: &[&str] = if asked.is_empty() { &PROVIDERS } else { asked };
    let mut names = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    for name in asked {
        match provider(&name.to_ascii_lowercase()) {
            Some(p) if !names.contains(&p) => names.push(p),
            Some(_) => {}
            None => unknown.push((*name).to_string()),
        }
    }
    let ask = Ask { names, force };
    let (done, rows) = index::sync_rows(&ctx.data, &ctx.homes, ctx.fl, &ask);
    Synced {
        rows,
        took: done.took,
        unknown,
        save_error: done.save_error,
    }
}

/// [sync], with what it has to say said on stderr, never among the results.
pub fn sync_said(ctx: &Ctx, asked: &[&str], force: bool) -> Synced {
    let done = sync(ctx, asked, force);
    for name in &done.unknown {
        out::error(&format!("WARNING: unknown provider '{name}'"));
    }
    if done.took > 0 {
        let s = if done.took == 1 { "" } else { "s" };
        out::note(
            &format!("  took back {} chat{s} the window had rewritten", done.took),
            Colour::DarkGray,
        );
    }
    done
}

/// This folder's project, as the rows are matched against it.
pub struct Scope {
    pub slug: String,
    pub leaf: String,
    pub folder: String,
}

pub fn scope(cwd: &str, fl: Flavour) -> Scope {
    let full = cwd.trim_end_matches(['\\', '/']);
    Scope {
        slug: slug_in(full, fl),
        leaf: leaf(full),
        folder: folder_key(cwd),
    }
}

/// `Split-Path -Leaf` of a path with no separator at its end.
pub fn leaf(path: &str) -> String {
    let t = path.trim_end_matches(['\\', '/']);
    t.rsplit(['\\', '/']).next().unwrap_or(t).to_string()
}

/// `-eq` on two strings.
pub fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn in_project(row: &IndexRow, s: &Scope) -> bool {
    if row.group.is_empty() {
        return false;
    }
    if same(&row.provider, "claude") {
        return same(&row.group, &s.slug);
    }
    let by_folder = ["codex", "gemini", "antigravity", "copilotcli"]
        .iter()
        .any(|p| same(&row.provider, p));
    match row.cwd.as_deref() {
        Some(cwd) if by_folder && !cwd.is_empty() => folder_key(cwd) == s.folder,
        _ => same(&row.group, &s.leaf),
    }
}

/// The rows of this folder's project; all of them where none is, or with
/// `all`.
pub fn select_in_project(ctx: &Ctx, rows: Vec<IndexRow>, all: bool) -> Vec<IndexRow> {
    if all {
        return rows;
    }
    let s = scope(&ctx.cwd, ctx.fl);
    let mine: Vec<IndexRow> = rows.iter().filter(|r| in_project(r, &s)).cloned().collect();
    if mine.is_empty() { rows } else { mine }
}

/// Each prompt at 100 UTF-16 units, one under the other.
pub fn messages(all: &[String]) -> String {
    all.iter()
        .map(|m| {
            let units: Vec<u16> = m.encode_utf16().collect();
            if units.len() > 100 {
                format!("{}...", String::from_utf16_lossy(&units[..100]))
            } else {
                m.clone()
            }
        })
        .collect::<Vec<_>>()
        .join("\n          ")
}

/// The file's size and write time, where it is there.
pub fn stat(path: &str) -> Option<(u64, Instant)> {
    let md = std::fs::metadata(Path::new(path)).ok()?;
    Some((md.len(), Instant::from(md.modified().ok()?)))
}

/// The last `max` bytes of a file as text, and whether that was all of it.
pub fn tail(path: &Path, max: u64, fl: Flavour) -> Option<(String, bool)> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut f = chatq_core::live::tail::open_read(path).ok()?;
    let len = f.metadata().ok()?.len();
    let n = len.min(max);
    f.seek(SeekFrom::Start(len - n)).ok()?;
    let mut bytes = Vec::new();
    f.take(n).read_to_end(&mut bytes).ok()?;
    Some((chatq_core::live::tail::get_string(&bytes, fl), n >= len))
}

/// The chats a vector's case describes.
#[cfg(test)]
pub mod test {
    use super::*;
    use serde_json::Value;

    /// Every case of native/vectors/`name`.json under both PowerShells:
    /// `answer` gets a folder of the case's own, its input and the made-up
    /// now (the vector's clock).
    pub fn replay(name: &str, answer: impl Fn(&Path, Flavour, &Value, Instant) -> Value) {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../vectors/{name}.json"));
        let file: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let now = instant("2026-11-02T03:00:00Z");
        let base = std::env::temp_dir().join(format!("chatq-{name}-{}", std::process::id()));
        let cases = file["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for (n, case) in cases.iter().enumerate() {
            for (fl, edition) in [(Flavour::Desktop, "Desktop"), (Flavour::Core, "Core")] {
                let dir = base.join(format!("{n}-{edition}"));
                std::fs::create_dir_all(&dir).unwrap();
                let got = answer(&dir, fl, &case["input"], now);
                let want = case
                    .get("expect")
                    .unwrap_or(&case["expectByEdition"][edition]);
                assert_eq!(&got, want, "{} ({edition})", case["name"]);
            }
        }
        let _ = std::fs::remove_dir_all(base);
    }

    pub fn instant(s: &str) -> Instant {
        parse_text(s, Flavour::Core).unwrap()
    }

    /// The zone the vectors are made in; the homes are under `dir`.
    pub fn ctx(dir: &Path, fl: Flavour, cwd: &str, now: Instant) -> Ctx {
        Ctx {
            data: dir.join("data"),
            homes: Homes {
                claude: dir.join(".claude"),
                codex: dir.join(".codex"),
                gemini: dir.join(".gemini"),
                copilot: dir.join(".copilot"),
                code_user: dir.join("code-user"),
            },
            fl,
            cwd: cwd.to_string(),
            now,
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap()),
        }
    }

    /// Each chat's file written under `dir`, and its index row.
    pub fn rows(dir: &Path, chats: &Value, now: Instant) -> Vec<IndexRow> {
        let text = |c: &Value, k: &str, or: &str| c[k].as_str().unwrap_or(or).to_string();
        let many = |c: &Value, k: &str| -> Vec<String> {
            let a = c[k].as_array().into_iter().flatten();
            a.filter_map(Value::as_str).map(str::to_string).collect()
        };
        let before = |c: &Value, k: &str| now - chrono::Duration::seconds(c[k].as_i64().unwrap());
        chats
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let path = dir.join(c["at"].as_str().unwrap());
                if c["gone"] != true {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    let mut body = String::new();
                    if c["lines"].is_array() {
                        body = many(c, "lines").join("\n") + "\n";
                    }
                    body += &"x".repeat(c["pad"].as_u64().unwrap_or(0) as usize);
                    std::fs::write(&path, body).unwrap();
                    std::fs::File::options()
                        .write(true)
                        .open(&path)
                        .unwrap()
                        .set_modified(before(c, "mtimeAgo").into())
                        .unwrap();
                }
                IndexRow {
                    provider: text(c, "provider", ""),
                    path: path.to_string_lossy().into_owned(),
                    id: text(c, "id", ""),
                    title: text(c, "title", ""),
                    titled: text(c, "titled", "first prompt"),
                    group: text(c, "group", ""),
                    cwd: Some(text(c, "cwd", "")),
                    hidden: c["hidden"] == true,
                    when: before(c, "ago").to_rfc3339(),
                    first: many(c, "first"),
                    last: many(c, "last"),
                    ..IndexRow::default()
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(provider: &str, id: &str, group: &str, cwd: Option<&str>) -> IndexRow {
        IndexRow {
            provider: provider.into(),
            id: id.into(),
            group: group.into(),
            cwd: cwd.map(str::to_string),
            ..IndexRow::default()
        }
    }

    #[test]
    fn a_folders_chats_are_its_own_not_a_siblings() {
        let fl = Flavour::Core;
        let s = scope("/work/proja", fl);
        assert!(in_project(&row("claude", "", &s.slug, None), &s));
        let mobile = scope("/work/proja-mobile", fl).slug;
        assert!(!in_project(&row("claude", "", &mobile, None), &s));
        let nested = scope("/work/proja/Mobile", fl).slug;
        assert!(!in_project(&row("claude", "", &nested, None), &s));
        for p in ["gemini", "antigravity"] {
            let own = row(p, "", "proja", Some("/work/proja"));
            assert!(in_project(&own, &s), "{p}");
            let sibling = row(p, "", "proja-mobile", Some("/work/proja-mobile"));
            assert!(!in_project(&sibling, &s), "{p}");
            // no folder known: the group is the provider's name
            assert!(!in_project(&row(p, "", p, None), &s), "{p}");
        }
    }

    #[test]
    fn a_codex_chat_is_scoped_by_its_whole_folder() {
        let s = scope("/work/sibA/app", Flavour::Core);
        let at = |cwd| row("codex", "", "app", cwd);
        assert!(in_project(&at(Some("/work/sibA/app")), &s));
        assert!(!in_project(&at(Some("/work/sibB/app")), &s));
        assert!(in_project(&at(Some("/WORK/SIBA/APP/")), &s));
        if cfg!(windows) {
            assert!(in_project(&at(Some("\\work\\sibA\\app\\")), &s));
        }
        // an old row with no folder goes by the leaf
        assert!(in_project(&at(None), &s));
        assert!(in_project(&at(Some("")), &s));
        assert!(!in_project(&row("codex", "", "other", None), &s));

        let share = scope(r"\\host\share\app", Flavour::Core);
        assert!(in_project(&at(Some(r"\\host\share\app")), &share));
        assert!(!in_project(&at(Some("/work/sibA/app")), &share));
    }

    #[test]
    fn selecting_keeps_only_the_sibling_stood_in() {
        let now = test::instant("2026-11-02T03:00:00Z");
        let ctx = test::ctx(Path::new("unread"), Flavour::Core, "/work/sibA/app", now);
        let chats = vec![
            row("codex", "a", "app", Some("/work/sibA/app")),
            row("codex", "b", "app", Some("/work/sibB/app")),
        ];
        let got = select_in_project(&ctx, chats, false);
        assert_eq!(got.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["a"]);
    }
}
