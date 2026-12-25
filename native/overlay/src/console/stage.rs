// Files that go with a prompt (K33 to K35): pasted, dropped, staged, shown as
// chips and taken in with the Send. The WPF console's `Get-ChatConsoleClipboard`
// is what a paste reads (clip.rs, sys.rs), `Add-ChatConsoleDrop`
// what a drop and a paste of files do, `Add-ChatConsoleFiles`
// and `Add-ChatConsoleImage` what stages them,
// `Update-ChatConsoleStaging` and
// `Remove-ChatConsoleFile` what keeps the staging and takes
// a file out of it, `Update-ChatConsoleFiles` the chips, and
// `Restore-ChatConsoleDraft` the staged files a draft names
// and the sweep of the ones it does not.
//
// A file is copied into `data/console/draft/<12 hex>/<its name>` - the
// original may move or change before the job sends - each in a folder of its
// own so it keeps its name. These are the WPF console's folders, and the draft
// names them as it does (`files`: Name, Path, Dir, Size), so a draft crosses
// from one console to the other with its files. The copy runs on a thread of
// its own and the chip says `copying` until it ends; Send waits for every one.
// A pasted bitmap is encoded to a .png on a thread as well; a pasted PNG, as
// the Snipping Tool writes it, is written at once, as WPF does.
//
// Tests: `clip <file>` makes a paste read the seam file instead of the real
// clipboard (clip.rs) - and a seam's text is not pasted into the box, which
// would take the real clipboard's - and CHATQ_CONSOLE_COPY_SLOW=<ms> holds
// each copy back, so the `copying` chip and an x pressed on it can be seen.

use std::collections::HashSet;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use slint::{ModelRc, VecModel};

use super::clip::{self, Clip};
use super::compose::fill;
use super::tips;
use super::view::StageChip;
use super::{Answered, worker};
use super::{Shell, sys, with_shell};
use crate::model::{n, s};
use crate::selflog;

/// `$script:ChatqAttachWarnCount` and `$script:ChatqAttachWarnBytes`
/// ([queue.ps1](src/queue.ps1)): past either, the chips say it is a lot.
const WARN_COUNT: usize = 10;
const WARN_BYTES: i64 = 20 * 1024 * 1024;
const LOT: &str = "that is a lot for one run - every file costs context, and usage";

/// Whether the files staged are a lot for one run: more than ten, or more than
/// 20 MB together (`Update-ChatConsoleFiles`'s `-gt`).
fn a_lot(count: usize, bytes: i64) -> bool {
    count > WARN_COUNT || bytes > WARN_BYTES
}

/// What a copy comes to: Ok with the size the file ended as where it was not
/// known when it was started (an encoded bitmap), or why it failed.
type Done = Result<Option<i64>, String>;
/// A copy's own place for its answer, none until it has ended.
type Task = Arc<Mutex<Option<Done>>>;

/// One staged file (`Add-ChatConsoleFiles`'s `Staged` entry).
pub(super) struct Staged {
    /// the staging folder's name, what the chip's x gives
    pub key: String,
    pub name: String,
    pub path: PathBuf,
    pub dir: PathBuf,
    pub size: i64,
    /// the copy not yet seen to have ended
    task: Option<Task>,
    pub error: Option<String>,
}

/// What a pasted picture is as the clipboard gave it.
pub(super) enum Image {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

/// What the staging keeps between clicks.
pub(super) struct StageState {
    pub staged: Vec<Staged>,
    /// files taken out while their copy still ran: the folder goes when it ends
    trash: Vec<(PathBuf, Task)>,
    chips: Rc<VecModel<StageChip>>,
    /// the clipboard seam's file (`clip <file>`), none for the real one
    pub seam: Option<PathBuf>,
    /// what the last paste found, for `text paste`
    pasted: String,
    /// the keys of the staged files that went with a Send under way
    /// ([stage_for_send]): a step takes a while, and what is dropped or pasted
    /// meanwhile is not in that Send, so it stays and its chip stays
    sending: Vec<String>,
    /// CHATQ_CONSOLE_COPY_SLOW: each copy waits so long first
    slow: Duration,
}

impl StageState {
    pub fn new() -> StageState {
        let ms = std::env::var("CHATQ_CONSOLE_COPY_SLOW")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        StageState {
            staged: Vec::new(),
            trash: Vec::new(),
            chips: Rc::new(VecModel::default()),
            seam: None,
            pasted: String::new(),
            sending: Vec::new(),
            slow: Duration::from_millis(ms),
        }
    }
}

/// A number as .NET's `N` format writes it: grouped by thousands, `decimals`
/// places, a tie rounded away from zero.
fn grouped(v: f64, decimals: usize) -> String {
    let scale = 10f64.powi(decimals as i32);
    let text = format!("{:.*}", decimals, (v * scale).round() / scale);
    let (int, frac) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if !frac.is_empty() {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// A file's size as its chip says it (`Update-ChatConsoleFiles`):
/// megabytes with a decimal from 1 MB, else kilobytes, a file never less than 1 KB.
pub fn size_label(size: i64) -> String {
    const MB: i64 = 1024 * 1024;
    if size >= MB {
        format!("{} MB", grouped(size as f64 / MB as f64, 1))
    } else {
        format!("{} KB", grouped((size as f64 / 1024.0).max(1.0), 0))
    }
}

/// What a chip says (`Update-ChatConsoleFiles`): the name, the
/// size, and `copying` or why the copy failed.
fn chip_text(s: &Staged) -> String {
    let what = match (&s.error, &s.task) {
        (Some(e), _) => format!(" - {e}"),
        (None, Some(_)) => " - copying".to_string(),
        _ => String::new(),
    };
    format!("{} ({}){what}", s.name, size_label(s.size))
}

/// A pasted picture's name (`Add-ChatConsoleImage`): `clip.png`,
/// then `clip-2.png` for a second, by how many `clip*.png` are staged now.
pub fn clip_name<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let n = names
        .filter(|n| {
            let l = n.to_lowercase();
            l.starts_with("clip") && l.ends_with(".png")
        })
        .count();
    if n > 0 {
        format!("clip-{}.png", n + 1)
    } else {
        "clip.png".to_string()
    }
}

/// An OS error as PowerShell's message has it, without Rust's own tail.
fn why(e: &std::io::Error) -> String {
    let t = e.to_string();
    match t.rfind(" (os error ") {
        Some(i) => t[..i].to_string(),
        None => t,
    }
}

/// A folder path as a key to compare paths by: case and slash apart.
fn norm(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// A staging folder's name: 12 hex, unused. `[guid]::NewGuid().ToString('N')`
/// cut to 12 in WPF; here the process's own random hash of the time and a
/// count, which is as unlike another as a guid's piece is.
fn new_dir(root: &Path) -> Result<(String, PathBuf), String> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..16 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let h = std::collections::hash_map::RandomState::new()
            .hash_one((nanos, COUNT.fetch_add(1, Ordering::SeqCst)));
        let key = format!("{h:016x}")[..12].to_string();
        let dir = root.join(&key);
        if !dir.exists() {
            return std::fs::create_dir_all(&dir)
                .map(|()| (key, dir.clone()))
                .map_err(|e| why(&e));
        }
    }
    Err("no folder for it".into())
}

/// `work` run on a thread of its own, its answer put where the staging looks
/// for it, and the shell told to look.
fn off_thread(slow: Duration, work: impl FnOnce() -> Done + Send + 'static) -> Task {
    let task: Task = Arc::new(Mutex::new(None));
    let put = task.clone();
    let tell = worker::poster();
    worker::run(
        "console-stage",
        move || {
            if !slow.is_zero() {
                std::thread::sleep(slow);
            }
            work()
        },
        move |r| {
            if let Ok(mut g) = put.lock() {
                *g = Some(r.unwrap_or_else(|f| Err(f.why().into())));
            }
            tell(Box::new(|s| s.stage_poll()));
        },
    );
    task
}

/// Whether the copy has ended, answer or not.
fn ended(t: &Task) -> bool {
    t.lock().map_or(true, |g| g.is_some())
}

/// The staged files a draft's `files` names that are still there
/// (`Restore-ChatConsoleDraft`), and the folders they keep.
fn restored(files: &Value) -> (Vec<Staged>, HashSet<String>) {
    let list: Vec<&Value> = match files {
        Value::Array(a) => a.iter().collect(),
        Value::Null => Vec::new(),
        one => vec![one],
    };
    let mut out = Vec::new();
    let mut keep = HashSet::new();
    for f in list {
        let path = s(f, "Path");
        if !f.is_object() || path.is_empty() || !Path::new(&path).exists() {
            continue;
        }
        let dir = s(f, "Dir");
        keep.insert(norm(&dir));
        out.push(Staged {
            key: Path::new(&dir).file_name().map_or_else(
                || format!("kept{}", out.len()),
                |n| n.to_string_lossy().into(),
            ),
            name: s(f, "Name"),
            path: PathBuf::from(path),
            dir: PathBuf::from(dir),
            size: n(f, "Size"),
            task: None,
            error: None,
        });
    }
    (out, keep)
}

/// The folders of the draft folder no draft names - left by a crash, or sent -
/// removed. A file that is not a folder is left.
fn sweep(root: &Path, keep: &HashSet<String>) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut gone = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && !keep.contains(&norm(&p.to_string_lossy())) {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best effort: the next start's sweep takes what stays"
            )]
            let _ = std::fs::remove_dir_all(&p);
            gone.push(p);
        }
    }
    gone
}

impl Shell {
    /// `data/console/draft`, where the WPF console stages too.
    fn stage_root(&self) -> PathBuf {
        self.data.join("console").join("draft")
    }

    /// Wired once, with the rest.
    pub(super) fn wire_stage(&self) {
        self.ui
            .set_staged(ModelRc::from(self.stage.borrow().chips.clone()));
        // Ctrl+V in the prompt: files and a picture are taken, and the key is
        // done with; text is left to the box's own paste
        self.ui.on_paste_key(|| {
            let mut took = false;
            with_shell(|s| took = s.paste_key());
            took
        });
    }

    /// The draft's staged files back (`Restore-ChatConsoleDraft`),
    /// and the folders no draft names swept, with a draft or without one.
    pub(super) fn stage_restore(&self, files: &Value) {
        let (list, keep) = restored(files);
        for gone in sweep(&self.stage_root(), &keep) {
            selflog::line(&format!(
                "console: swept the stray draft {}",
                gone.display()
            ));
        }
        self.stage.borrow_mut().staged = list;
        self.stage_now();
    }

    /// The draft's `files`, as `Save-ChatConsoleDraft` writes
    /// them: the ones copied whole, not those still copying or failed.
    pub(super) fn draft_files(&self) -> Value {
        Value::Array(
            self.stage
                .borrow()
                .staged
                .iter()
                .filter(|s| s.error.is_none() && s.task.is_none())
                .map(|s| {
                    json!({
                        "Name": s.name, "Path": s.path.to_string_lossy(),
                        "Dir": s.dir.to_string_lossy(), "Size": s.size,
                    })
                })
                .collect(),
        )
    }

    /// What was dropped or pasted (`Add-ChatConsoleDrop`):
    /// files go with the new chat's prompt, or are turned away where no form
    /// is open; a folder is the new chat's, its form opened where it is not.
    pub(super) fn drop_paths(&self, paths: &[PathBuf]) {
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                self.ui.set_folder(p.to_string_lossy().as_ref().into());
                self.form_open();
            } else if p.is_file() {
                files.push(p.clone());
            }
        }
        if files.is_empty() {
            return;
        }
        if self.ui.get_is_new() {
            self.stage_files(&files);
        } else {
            self.say(
                "press a project's + first: a file goes with a new chat's prompt",
                "warn",
            );
        }
    }

    /// A file dropped on the window (winit's `DroppedFile`, one a file).
    pub(super) fn dropped(&self, p: PathBuf) {
        if self.dialog_up() {
            selflog::line("console: a drop while the folder dialog is up is ignored");
            return;
        }
        selflog::line(&format!("console: dropped {}", p.display()));
        self.drop_paths(&[p]);
    }

    /// `Add-ChatConsoleFiles`: each file copied into a folder
    /// of its own, off this thread.
    fn stage_files(&self, paths: &[PathBuf]) {
        let root = self.stage_root();
        let slow = self.stage.borrow().slow;
        for p in paths {
            let Ok(meta) = std::fs::metadata(p) else {
                continue;
            };
            let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let staged = match new_dir(&root) {
                Ok((key, dir)) => {
                    let dest = dir.join(&name);
                    let (from, to) = (p.clone(), dest.clone());
                    let task = off_thread(slow, move || {
                        std::fs::copy(&from, &to).map(|_| None).map_err(|e| why(&e))
                    });
                    Staged {
                        key,
                        name,
                        path: dest,
                        dir,
                        size: meta.len() as i64,
                        task: Some(task),
                        error: None,
                    }
                }
                // no folder to copy into: the chip says why, as a failed copy's does
                Err(e) => Staged {
                    key: format!("none{}", self.stage.borrow().staged.len()),
                    name,
                    path: PathBuf::new(),
                    dir: PathBuf::new(),
                    size: meta.len() as i64,
                    task: None,
                    error: Some(e),
                },
            };
            self.stage.borrow_mut().staged.push(staged);
        }
        self.draft_changed();
        self.stage_now();
    }

    /// `Add-ChatConsoleImage`: a pasted screenshot, kept as
    /// `clip.png` - `clip-2.png` for a second.
    fn stage_image(&self, img: Image) {
        let name = clip_name(self.stage.borrow().staged.iter().map(|s| s.name.as_str()));
        let slow = self.stage.borrow().slow;
        let staged = match new_dir(&self.stage_root()) {
            Ok((key, dir)) => {
                let dest = dir.join(&name);
                let (task, size, error) = match img {
                    Image::Png(bytes) => match std::fs::write(&dest, &bytes) {
                        Ok(()) => (None, bytes.len() as i64, None),
                        Err(e) => (None, bytes.len() as i64, Some(why(&e))),
                    },
                    // encoded on a thread: a screenshot's pixels take a while
                    Image::Dib(dib) => {
                        let to = dest.clone();
                        let task = off_thread(slow, move || {
                            let png = clip::dib_to_png(&dib)?;
                            std::fs::write(&to, &png).map_err(|e| why(&e))?;
                            Ok(Some(png.len() as i64))
                        });
                        (Some(task), 0, None)
                    }
                };
                Staged {
                    key,
                    name,
                    path: dest,
                    dir,
                    size,
                    task,
                    error,
                }
            }
            Err(e) => Staged {
                key: format!("none{}", self.stage.borrow().staged.len()),
                name,
                path: PathBuf::new(),
                dir: PathBuf::new(),
                size: 0,
                task: None,
                error: Some(e),
            },
        };
        self.stage.borrow_mut().staged.push(staged);
        self.draft_changed();
        self.stage_now();
    }

    /// `Update-ChatConsoleStaging`: the copies that have
    /// ended, or failed, since the last look - the draft is saved again with
    /// them, or a crash now would sweep them away; a file x'd out while it was
    /// still copying is deleted once the copy lets go.
    pub(super) fn stage_poll(&self) {
        let mut moved = false;
        {
            let mut st = self.stage.borrow_mut();
            for f in st.staged.iter_mut() {
                let Some(done) = f
                    .task
                    .as_ref()
                    .and_then(|t| t.lock().ok().and_then(|g| g.clone()))
                else {
                    continue;
                };
                match done {
                    Ok(size) => f.size = size.unwrap_or(f.size),
                    Err(e) => f.error = Some(e),
                }
                f.task = None;
                moved = true;
            }
            st.trash.retain(|(dir, t)| {
                if !ended(t) {
                    return true;
                }
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best effort: the next start's sweep takes what stays"
                )]
                let _ = std::fs::remove_dir_all(dir);
                false
            });
        }
        if moved {
            self.draft_changed();
            self.stage_now();
        }
    }

    /// The chip's x (`Remove-ChatConsoleFile`).
    fn unstage(&self, key: &str) -> Answered {
        let gone = {
            let mut st = self.stage.borrow_mut();
            let Some(i) = st.staged.iter().position(|s| s.key == key) else {
                drop(st);
                return self.answer(&format!("no staged file {key}"), "warn");
            };
            // the step is moving this file out of its folder
            if st.sending.iter().any(|k| k == key) {
                drop(st);
                return self.answer("a moment - that file is going with the prompt", "dim");
            }
            let f = st.staged.remove(i);
            // still being copied: the copy holds the file open, so it goes when done
            match f.task.filter(|t| !ended(t)) {
                Some(t) => {
                    st.trash.push((f.dir, t));
                    None
                }
                None => Some(f.dir),
            }
        };
        if let Some(dir) = gone.filter(|d| d.exists()) {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best effort: the next start's sweep takes what stays"
            )]
            let _ = std::fs::remove_dir_all(dir);
        }
        self.draft_changed();
        self.stage_now();
        Answered::Shown
    }

    /// The chips and the warning drawn from what is staged
    /// (`Update-ChatConsoleFiles`).
    pub(super) fn stage_now(&self) {
        let st = self.stage.borrow();
        let chips: Vec<StageChip> = st
            .staged
            .iter()
            .map(|f| StageChip {
                key: f.key.as_str().into(),
                label: chip_text(f).into(),
                error: f.error.is_some(),
                tip: tips::UNSTAGE.into(),
            })
            .collect();
        let bytes: i64 = st.staged.iter().map(|f| f.size).sum();
        fill(&st.chips, chips);
        self.ui.set_staged_warn(
            if a_lot(st.staged.len(), bytes) {
                LOT
            } else {
                ""
            }
            .into(),
        );
    }

    /// The pane's file buttons by the id `press` gave: None for one that is not its.
    pub(super) fn stage_act(&self, what: &str, key: &str) -> Option<Answered> {
        (what == "unstage").then(|| self.unstage(key))
    }

    /// Ctrl+V in the prompt (`Invoke-ChatConsolePaste`): true
    /// when the paste was files or a picture, which the box would take
    /// neither of; false for text, which it pastes itself.
    pub(super) fn paste_key(&self) -> bool {
        let seam = self.stage.borrow().seam.clone();
        let got = match &seam {
            Some(file) => std::fs::read_to_string(file)
                .map_err(|e| format!("the clipboard seam {} is not read: {e}", file.display()))
                .and_then(|t| clip::from_seam(&t)),
            None => sys::read_clipboard(self.hwnd.get().unwrap_or_default()),
        };
        let seamed = seam.is_some();
        let got = match got {
            Ok(c) => c,
            Err(e) => {
                // Get-ChatConsoleClipboard logs and returns nothing: the box pastes
                selflog::line(&format!("console: clipboard: {e}"));
                self.stage.borrow_mut().pasted = "error".into();
                return seamed;
            }
        };
        selflog::line(&format!("console: paste: {}", got.word()));
        self.stage.borrow_mut().pasted = got.word();
        match got {
            Clip::Files(f) => {
                self.drop_paths(&f);
                true
            }
            Clip::Png(b) => {
                self.stage_image(Image::Png(b));
                true
            }
            Clip::Dib(b) => {
                self.stage_image(Image::Dib(b));
                true
            }
            // a seam has no text of its own to give the box: none is pasted
            Clip::Text | Clip::Nothing => seamed,
        }
    }

    /// `clip <file>|real` (drive.rs): the clipboard a paste reads.
    pub(super) fn clip_drive(&self, word: &str) {
        self.stage.borrow_mut().seam = (word != "real").then(|| PathBuf::from(word));
    }

    /// What Send takes of the staged files (`Invoke-ChatConsoleSend`'s
    /// first two checks): their paths in order, or the words of the refusal.
    /// An Ok marks them as going with the Send: [stage_sent] is told how it ended.
    pub(super) fn stage_for_send(&self) -> Result<Vec<String>, &'static str> {
        self.stage_poll();
        let mut st = self.stage.borrow_mut();
        if st.staged.iter().any(|f| f.task.is_some()) {
            return Err("a file is still being copied - a moment");
        }
        if st.staged.iter().any(|f| f.error.is_some()) {
            return Err("a file could not be copied - x it out, or drop it again");
        }
        st.sending = st.staged.iter().map(|f| f.key.clone()).collect();
        Ok(st
            .staged
            .iter()
            .map(|f| f.path.to_string_lossy().into_owned())
            .collect())
    }

    /// A Send that took the staged files has ended: "what was staged went in
    /// with it" - the folders of the files it took removed (the step moved
    /// them out) and their chips gone, if it was queued; kept as they were if
    /// not. A file staged after the click is not one of them.
    pub(super) fn stage_sent(&self, queued: bool) {
        let drained: Vec<Staged> = {
            let mut st = self.stage.borrow_mut();
            let sent = std::mem::take(&mut st.sending);
            if sent.is_empty() || !queued {
                return;
            }
            let (gone, kept): (Vec<Staged>, Vec<Staged>) = std::mem::take(&mut st.staged)
                .into_iter()
                .partition(|f| sent.contains(&f.key));
            st.staged = kept;
            gone
        };
        for f in drained {
            if f.dir.exists() {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "best effort: the next start's sweep takes what stays"
                )]
                let _ = std::fs::remove_dir_all(&f.dir);
            }
        }
        self.draft_changed();
        self.stage_now();
    }

    /// What `text <id>` says of the staging: `staged` (a line a chip: its
    /// words, `text` or `error`, and where its copy is, tab-separated),
    /// `staged-warn` and `paste` (what the last paste found: `files 2`, `png`,
    /// `bitmap`, `text`, `nothing` or `error`; empty before one).
    pub(super) fn stage_text(&self, id: &str) -> Option<String> {
        let st = self.stage.borrow();
        Some(match id {
            "staged" => st
                .staged
                .iter()
                .map(|f| {
                    format!(
                        "{}\t{}\t{}",
                        chip_text(f),
                        if f.error.is_some() { "error" } else { "text" },
                        f.path.display()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            "staged-warn" => self.ui.get_staged_warn().to_string(),
            "paste" => st.pasted.clone(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for one test, beside the test exe, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("stage-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_chip_says_a_files_size_as_the_wpf_console_does() {
        // under a megabyte: kilobytes, never less than one
        assert_eq!(size_label(0), "1 KB");
        assert_eq!(size_label(1), "1 KB");
        assert_eq!(size_label(1536), "2 KB");
        assert_eq!(size_label(10 * 1024), "10 KB");
        assert_eq!(size_label(1_048_575), "1,024 KB");
        // from a megabyte: one decimal, the thousands grouped
        assert_eq!(size_label(1_048_576), "1.0 MB");
        assert_eq!(size_label(1_572_864), "1.5 MB");
        assert_eq!(size_label(1_310_720), "1.3 MB");
        assert_eq!(size_label(2_000 * 1_048_576), "2,000.0 MB");
    }

    #[test]
    fn more_than_ten_files_or_twenty_megabytes_is_a_lot() {
        assert!(!a_lot(0, 0));
        assert!(!a_lot(10, 20 * 1024 * 1024));
        assert!(a_lot(11, 0));
        assert!(a_lot(1, 20 * 1024 * 1024 + 1));
    }

    #[test]
    fn a_pasted_picture_is_clip_png_and_then_clip_2_png() {
        assert_eq!(clip_name([].into_iter()), "clip.png");
        assert_eq!(clip_name(["a.txt", "Clip.PNG"].into_iter()), "clip-2.png");
        assert_eq!(
            clip_name(["clip.png", "clip-2.png"].into_iter()),
            "clip-3.png"
        );
        // only a .png named clip*: a pasted file of that name counts too
        assert_eq!(
            clip_name(["clipboard.txt", "my clip.png"].into_iter()),
            "clip.png"
        );
        assert_eq!(clip_name(["clipping.png"].into_iter()), "clip-2.png");
    }

    #[test]
    fn an_os_error_loses_rusts_tail() {
        let e = std::io::Error::from_raw_os_error(2);
        assert!(!why(&e).contains("os error"), "{}", why(&e));
        assert!(!why(&e).is_empty());
        assert_eq!(
            why(&std::io::Error::other("it broke")),
            "it broke".to_string()
        );
    }

    #[test]
    fn a_draft_brings_back_the_files_that_are_still_there_and_keeps_their_folders() {
        let root = scratch("restore");
        let kept = root.join("aaaaaaaaaaaa");
        std::fs::create_dir_all(&kept).unwrap();
        let file = kept.join("shot.png");
        std::fs::write(&file, b"x").unwrap();
        let files = json!([
            {"Name": "shot.png", "Path": file.to_string_lossy(), "Dir": kept.to_string_lossy(), "Size": 12345},
            {"Name": "gone.txt", "Path": root.join("bbbbbbbbbbbb").join("gone.txt").to_string_lossy(),
             "Dir": root.join("bbbbbbbbbbbb").to_string_lossy(), "Size": 1},
            null
        ]);
        let (list, keep) = restored(&files);
        assert_eq!(list.len(), 1);
        assert_eq!(
            (list[0].name.as_str(), list[0].size, list[0].key.as_str()),
            ("shot.png", 12345, "aaaaaaaaaaaa")
        );
        assert!(list[0].task.is_none() && list[0].error.is_none());
        assert_eq!(keep.len(), 1);
        // a one-element list a PowerShell writer left as the object itself
        assert_eq!(restored(&files[0]).0.len(), 1);
        assert!(restored(&Value::Null).0.is_empty());
    }

    #[test]
    fn a_stray_draft_folder_is_swept_and_a_named_one_is_not() {
        let root = scratch("sweep");
        for d in ["aaaaaaaaaaaa", "bbbbbbbbbbbb", "cccccccccccc"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
            std::fs::write(root.join(d).join("f.txt"), b"x").unwrap();
        }
        std::fs::write(root.join("note.txt"), b"not a folder").unwrap();
        // the draft names one, in the other case and with the other slash
        let keep: HashSet<String> = [norm(
            &root
                .join("BBBBBBBBBBBB")
                .to_string_lossy()
                .replace('\\', "/"),
        )]
        .into_iter()
        .collect();
        let gone = sweep(&root, &keep);
        assert_eq!(gone.len(), 2);
        assert!(root.join("bbbbbbbbbbbb").exists());
        assert!(!root.join("aaaaaaaaaaaa").exists() && !root.join("cccccccccccc").exists());
        assert!(root.join("note.txt").exists());
        // none to keep: all go; no folder at all is nothing to do
        assert_eq!(sweep(&root, &HashSet::new()).len(), 1);
        assert!(sweep(&root.join("nowhere"), &HashSet::new()).is_empty());
    }

    #[test]
    fn each_staging_folder_is_new_and_twelve_hex() {
        let root = scratch("dirs");
        let mut seen = HashSet::new();
        for _ in 0..40 {
            let (key, dir) = new_dir(&root).unwrap();
            assert_eq!(key.len(), 12);
            assert!(key.chars().all(|c| c.is_ascii_hexdigit()), "{key}");
            assert!(dir.is_dir());
            assert!(seen.insert(key));
        }
    }

    #[test]
    fn a_copy_that_ends_is_seen_to_have_ended() {
        let t = off_thread(Duration::ZERO, || Ok(Some(7)));
        for _ in 0..100 {
            if ended(&t) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(ended(&t));
        assert_eq!(t.lock().unwrap().clone(), Some(Ok(Some(7))));
        let slow = off_thread(Duration::from_millis(300), || Err("no".into()));
        assert!(!ended(&slow));
    }

    #[test]
    fn a_copy_that_fails_gives_the_files_why() {
        let dir = scratch("copy");
        let to = dir.join("out.txt");
        let from = dir.join("not-there.txt");
        let r = std::fs::copy(&from, &to)
            .map(|_| None::<i64>)
            .map_err(|e| why(&e));
        assert!(r.is_err() && !r.unwrap_err().contains("os error"));
    }
}
