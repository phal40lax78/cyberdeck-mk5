// The console's window as the panel's column (docs/console-slint-spec.md 3.6,
// K7 to K14): where it stands, its width, the height a box asks for, the
// opacity and theme it follows from the panel, and what the state saves of all
// of it. The rules are frame.rs's; this file is the shell's hands: it reads
// the panel's `queueAt` and the snapshot's config, and does what they say.

use std::path::Path;

use crate::win32::{HWND, RECT};
use serde_json::Value;
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, PhysicalPosition};

use super::drive::Ptr;
use super::frame::{self, Zone};
use super::model::header_text::{header_text, queue_counts};
use super::state::{self, Window};
use super::{Shell, sys};
use crate::model::{self as nv, get};
use crate::{look, selflog, vstheme, win32};

static NULL: Value = Value::Null;

/// The names of the window's `zones`, in its order (view.rs): the controls
/// that have a tip, named by their id in [super::tips::TABLE] so a test hovers
/// one and reads what it should say; the last four are the box's, whose tips
/// go by the job picked.
const ZONE_NAMES: [&str; 11] = [
    "search", "folder", "browse", "name", "prompt", "whenbox", "send", "edit", "pencil", "plane",
    "bin",
];

/// What the controls that come in numbers said (view.rs `zone-seen`): by key,
/// where it is and the tip its element holds. The keys are `when-box`,
/// `mode-box`, `model-box` (the closed
/// dropdowns: their rows are drawn only while a list is open),
/// `run-box:<1|2|3>` (the details' dropdowns), `folder-chip:<n>`,
/// `unstage-x:<n>` and `row:<line's key>:<go, open, del, leave, all or plus>`. An element that goes says nothing, so a key whose control
/// is no longer there is let go when read ([seen_is_live]).
pub(super) type Seen = std::collections::BTreeMap<String, (Zone, String)>;

/// Whether the control a `Seen` key names is in the window now: its place in
/// its row is inside the row, and a chat line's is a line of the list.
fn seen_is_live(ui: &super::view::ConsoleWindow, key: &str) -> bool {
    use slint::Model;
    let (kind, rest) = key.split_once(':').unwrap_or((key, ""));
    let inside = |rows: usize| rest.parse::<usize>().is_ok_and(|n| n < rows);
    match kind {
        "when-box" => ui.get_is_new() && ui.get_when_rows().row_count() > 0,
        "mode-box" => ui.get_is_new() && ui.get_mode_rows().row_count() > 0,
        "model-box" => ui.get_is_new() && ui.get_model_rows().row_count() > 0,
        "run-box" => match rest {
            "1" => ui.get_run_rows_1().row_count() > 0,
            "2" => ui.get_run_rows_2().row_count() > 0,
            "3" => ui.get_run_rows_3().row_count() > 0,
            _ => false,
        },
        "folder-chip" => ui.get_is_new() && inside(ui.get_recent_folders().row_count()),
        "unstage-x" => inside(ui.get_staged().row_count()),
        "row" => rest.rsplit_once(':').is_some_and(|(line, _)| {
            // the queue's: a chat cut off, a project's heading, and, with
            // nothing searched for, the buttons of the chats cut off together
            let queued = |r: &super::view::QueueRow| (r.cut || r.head) && r.id == line;
            if ui.get_search().is_empty() {
                (line == "head:cutoff" && !ui.get_cut_all_tip().is_empty())
                    || ui.get_queue_rows().iter().any(|r| queued(&r))
            } else {
                ui.get_chat_rows().iter().any(|r| r.key == line)
                    || ui.get_queue_rows().iter().any(|r| queued(&r))
            }
        }),
        _ => false,
    }
}

/// The file as JSON, a byte order mark let go; None for one missing or not JSON.
fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// The console-state.json key the column's width is kept in, logical pixels.
const DOCK_W: &str = "dockW";

/// overlay-ui.json's `queueAt`, where the panel wants the column: [the x of
/// the edge it touches, its top, its height, 1 for left of that edge], screen
/// pixels ([dock](native/overlay/src/app/dock.rs)). None for a panel that
/// wants none, or says nothing whole.
fn queue_at(ui: &Value) -> Option<[i32; 4]> {
    let at = get(ui, "queueAt")?.as_array()?;
    let n: Vec<i32> = at
        .iter()
        .filter_map(|v| v.as_i64().and_then(|n| i32::try_from(n).ok()))
        .collect();
    <[i32; 4]>::try_from(n).ok().filter(|a| a[2] > 0)
}

/// The column's window for `at`, `width` screen pixels wide, in the work area
/// of that edge's screen.
fn column_rect(at: [i32; 4], width: i32, work: RECT) -> RECT {
    let [edge, y, h, left] = at;
    let x = frame::column_x(edge, width, left != 0, work.left, work.right);
    RECT {
        left: x,
        top: y,
        right: x + width,
        bottom: y + h,
    }
}

/// The theme a snapshot's `config` names - the panel's own setting - vscode
/// where it names none, as the host reads config.json.
fn theme_of(config: &Value) -> String {
    let t = nv::s(config, "theme");
    if t.is_empty() { "vscode".into() } else { t }
}

impl Shell {
    /// Wired once: what the window's own elements report goes to the rules.
    pub(super) fn wire_window(&self) {
        let ui = &self.ui;
        ui.on_need_changed(|| with_shell(|s| s.need_now()));
        // the details are wrapped to the width (queue.rs)
        ui.on_width_changed(|| with_shell(|s| s.queue_snapshot()));
        ui.on_zone_seen(|key, x, y, w, h, tip| {
            let (key, tip) = (key.to_string(), tip.to_string());
            let z = Zone {
                x: f64::from(x),
                y: f64::from(y),
                w: f64::from(w),
                h: f64::from(h),
            };
            with_shell(move |s| {
                s.seen.borrow_mut().insert(key, (z, tip));
            });
        });
        ui.on_zone_gone(|prefix| {
            let prefix = prefix.to_string();
            with_shell(move |s| s.seen.borrow_mut().retain(|k, _| !k.starts_with(&prefix)));
        });
    }

    // ---- K7: placement ----------------------------------------------------

    /// overlay-ui.json's `queueAt` now.
    fn queue_at_now(&self) -> Option<[i32; 4]> {
        read_json(&self.paths.ui()).as_ref().and_then(queue_at)
    }

    /// The window put where it opens, hidden: beside the panel as its
    /// `queueAt` says, with none at the top right of the main screen; the
    /// width the state keeps ([DOCK_W]). Moved first and sized second: the
    /// move to a screen of another scale makes Windows send WM_DPICHANGED
    /// inside it, and winit's answer keeps the logical size, so a size set in
    /// the same call would be made over.
    pub(super) fn place(&self, hwnd: HWND) {
        let at = self.queue_at_now().unwrap_or_else(|| {
            let w = win32::work_area();
            let (_, dpi) = win32::monitor_at(w.right - 1, w.top);
            let h = (frame::HEIGHT * f64::from(dpi) / 96.0).round() as i32;
            [w.right, w.top, h.min(w.bottom - w.top), 1]
        });
        self.asked.set(Some(at));
        // the edge itself is the next screen's first pixel where the column
        // is left of it
        let (work, dpi) = win32::monitor_at(at[0] - i32::from(at[3] != 0), at[1]);
        let kept = nv::f(&self.state.borrow(), DOCK_W);
        let width = (frame::width_of(kept) * f64::from(dpi) / 96.0).round() as i32;
        let r = column_rect(at, width, work);
        self.ui
            .window()
            .set_position(PhysicalPosition::new(r.left, r.top));
        win32::set_rect(hwnd, r);
        self.edges();
        selflog::line(&format!(
            "console: placed {}x{} at {},{} for {at:?}, {dpi} dpi",
            r.right - r.left,
            r.bottom - r.top,
            r.left,
            r.top
        ));
    }

    /// The resize strip and the widths' limits as the window now is: in its
    /// screen's pixels, the strip on the side away from the panel.
    fn edges(&self) {
        let Some(hwnd) = self.hwnd.get() else { return };
        let scale = f64::from(win32::dpi(hwnd)) / 96.0;
        let px = |v: f64| (v * scale).round() as i32;
        let left = self.asked.get().is_none_or(|a| a[3] != 0);
        sys::set_edge(left, px(frame::EDGE));
        sys::set_widths(px(frame::WIDTHS.0), px(frame::WIDTHS.1));
    }

    /// The height the box or form that is up needs (view.rs `need-h`), and the
    /// window given the height the panel asked for again: the hook raises it
    /// to the need while there is one (sys.rs), so this is how it grows and
    /// how it goes back.
    pub(super) fn need_now(&self) {
        let Some(hwnd) = self.hwnd.get() else { return };
        let scale = f64::from(win32::dpi(hwnd)) / 96.0;
        sys::set_need((f64::from(self.ui.get_need_h()) * scale).ceil() as i32);
        let Some([_, y, h, _]) = self.asked.get() else {
            return;
        };
        let r = win32::window_rect(hwnd);
        win32::set_rect(
            hwnd,
            RECT {
                top: y,
                bottom: y + h,
                ..r
            },
        );
    }

    /// Every 250 ms: `queueAt` read again when its file has changed, for the
    /// side the panel is on and the height it asks - the panel moves the window
    /// itself - and a resize that has ended saved.
    pub(super) fn dock_tick(&self) {
        let file = self.paths.ui();
        let stamp = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        if stamp != self.asked_stamp.replace(stamp)
            && let Some(at) = self.queue_at_now()
            && self.asked.replace(Some(at)) != Some(at)
        {
            self.edges();
        }
        if sys::take_resized() {
            self.save_state();
        }
    }

    /// The strip and the need fitted to the DPI: a screen change that
    /// WM_DPICHANGED, the monitors or the taskbar made
    /// ([win32::on_screen_change]'s part for this window).
    fn screen(&self) {
        let Some(hwnd) = self.hwnd.get() else { return };
        selflog::line(&format!(
            "console: the screens changed, {} dpi",
            win32::dpi(hwnd)
        ));
        self.edges();
        self.need_now();
    }

    // ---- K8: the state ----------------------------------------------------

    /// console-state.json written as `Save-ChatConsoleDraft`
    /// writes its part (state::kept): max, always false; the column's width
    /// ([DOCK_W]) while the window is normal; the
    /// new chat's draft (compose.rs); and what a job's box holds unsent
    /// (queue.rs).
    /// The folders, the WPF console's size and panes and any other key stay as
    /// they were read.
    pub(super) fn save_state(&self) {
        let mut width = None;
        if let Some(hwnd) = self.hwnd.get() {
            let px = f64::from(win32::dpi(hwnd)) / 96.0;
            let r = win32::window_rect(hwnd);
            if sys::normal(hwnd) && r.right > r.left {
                width = Some(frame::width_of(f64::from(r.right - r.left) / px).round());
            }
        }
        let mut s = self.state.borrow_mut();
        let (size, left, queue) = (None, 0.0, 0.0);
        state::kept(&mut s, &Window { size, left, queue });
        if let Some(width) = width {
            state::put(&mut s, DOCK_W, Value::from(width as i64));
        }
        // and the draft, as Save-ChatConsoleDraft writes it in the same pass
        self.put_draft(&mut s);
        state::put(&mut s, "typed", state::typed_value(&self.typed_now()));
        let path = self.data.join("console-state.json");
        if let Err(e) = state::write_state(&path, &s) {
            selflog::line(&format!("console state: {e}"));
        }
    }

    // ---- K12, K13, K14: what the snapshot says of the look ----------------

    /// The snapshot's config, as the host wrote it.
    fn config<R>(&self, f: impl FnOnce(&Value) -> R) -> R {
        let feed = self.feed.borrow();
        f(feed.raw().and_then(|v| get(v, "config")).unwrap_or(&NULL))
    }

    /// A new snapshot: the counts, and the opacity and the theme as they now
    /// stand.
    pub(super) fn snapshot_taken(&self) {
        let (counts, [queued, running, cut]) = {
            let feed = self.feed.borrow();
            let raw = feed.raw().unwrap_or(&NULL);
            let counts = get(raw, "counts").unwrap_or(&NULL);
            (header_text(&NULL, counts), queue_counts(counts))
        };
        self.ui.set_n_queued(queued);
        self.ui.set_n_running(running);
        self.ui.set_n_cut(cut);
        if self.ui.get_counts_text() != counts.as_str() {
            self.ui.set_counts_text(counts.into());
        }
        self.look_now();
        // the chats and the watcher's word are the snapshot's too (list.rs)
        self.chats_now();
        self.watch_now();
        // and VS Code's tasks (tasks.rs)
        self.queue_snapshot();
    }

    /// The opacity and the theme the config has - both the panel's settings -
    /// given to the window.
    pub(super) fn look_now(&self) {
        let v = self.config(|c| frame::opacity_of(nv::f(c, "opacity")));
        self.live.set(v);
        if let Some(hwnd) = self.hwnd.get() {
            sys::set_alpha(hwnd, frame::alpha_of(v));
        }
        self.apply_theme();
    }

    /// The theme as set: the panel's, which the snapshot's config carries
    /// (`config theme`, chosen in the panel's menu). The console has no
    /// choice of its own.
    fn theme_name(&self) -> String {
        self.config(theme_of)
    }

    /// Whether Windows is dark, as `system` follows it: the seam's word in a
    /// test.
    pub(super) fn dark_now(&self) -> bool {
        self.dark_seam.get().unwrap_or_else(win32::system_dark)
    }

    /// The window painted in the look the theme names - `system` as Windows
    /// has it now - and the chips told which is on.
    pub(super) fn apply_theme(&self) {
        let theme = self.theme_name();
        if self.ui.get_theme_name() != theme.as_str() {
            // the panel's setting changed: Windows' own answer is read at
            // once, not at the next fifth tick, for `system`
            self.sys_dark.set(self.dark_now());
            self.vs.set(vstheme::read(&self.data));
        }
        let l = if theme.eq_ignore_ascii_case("system") {
            look::look(if self.sys_dark.get() { "dark" } else { "light" })
        } else if theme.eq_ignore_ascii_case("vscode") {
            self.vs.get().look
        } else {
            look::look(&theme)
        };
        if !self.painted.get().is_some_and(|p| std::ptr::eq(p, l)) {
            self.painted.set(Some(l));
            super::view::paint(&self.ui, l);
        }
        if self.ui.get_theme_name() != theme.as_str() {
            self.ui.set_theme_name(theme.into());
        }
    }

    /// Once a second: a screen change noted by the window's hook, the work
    /// area looked at, VS Code's theme read again, and every fifth time
    /// Windows' own for `system` ([App::fifth](native/overlay/src/app.rs)).
    pub(super) fn tick(&self) {
        let t = self.ticks.get() + 1;
        self.ticks.set(t);
        let mut changed = sys::screen_changed();
        if let Some(hwnd) = self.hwnd.get() {
            let seen = win32::monitor_of(hwnd);
            if self.screens.get() != Some(seen) {
                changed |= self.screens.replace(Some(seen)).is_some();
            }
        }
        if changed {
            self.screen();
        }
        let vs = vstheme::read(&self.data);
        if !std::ptr::eq(vs, self.vs.replace(vs)) {
            self.apply_theme();
        }
        if t.is_multiple_of(5) {
            let dark = self.dark_now();
            if dark != self.sys_dark.get() {
                self.sys_dark.set(dark);
                self.apply_theme();
            }
        }
    }

    /// Where the tipped controls are, as Slint has them laid out
    /// (`ZONE_NAMES`).
    fn zones(&self) -> Vec<Zone> {
        self.ui
            .get_zones()
            .iter()
            .map(|z| Zone {
                x: f64::from(z.x),
                y: f64::from(z.y),
                w: f64::from(z.w),
                h: f64::from(z.h),
            })
            .collect()
    }

    /// The controls that come in numbers, as far as they said where they are
    /// and are still there: key, place, tip.
    fn seen_now(&self) -> Vec<(String, Zone, String)> {
        self.seen
            .borrow()
            .iter()
            .filter(|(k, _)| seen_is_live(&self.ui, k))
            .map(|(k, (z, t))| (k.clone(), *z, t.clone()))
            .collect()
    }

    // ---- the drive's pointer, through Slint's own path --------------------

    /// The left button down, moved or up at a point of the window (logical
    /// pixels), dispatched as winit's would be.
    pub(super) fn pointer(&self, kind: Ptr, x: i32, y: i32) {
        let position = LogicalPosition::new(x as f32, y as f32);
        let w = self.ui.window();
        let button = PointerEventButton::Left;
        match kind {
            Ptr::Move => w.dispatch_event(WindowEvent::PointerMoved { position }),
            Ptr::Down => {
                w.dispatch_event(WindowEvent::PointerMoved { position });
                w.dispatch_event(WindowEvent::PointerPressed { position, button });
            }
            Ptr::Up => w.dispatch_event(WindowEvent::PointerReleased { position, button }),
        }
    }

    /// Down, up, down, up at one point: Slint's double-click.
    pub(super) fn double_click(&self, x: i32, y: i32) {
        for _ in 0..2 {
            self.pointer(Ptr::Down, x, y);
            self.pointer(Ptr::Up, x, y);
        }
    }

    /// What `WM_NCHITTEST` answers at (x, y) in the window's pixels, asked of
    /// the real window procedure; kept for `text hit`.
    pub(super) fn hit(&self, x: i32, y: i32) {
        if let Some(h) = self.hwnd.get() {
            self.hit.set(sys::hit_test(h, x, y));
        }
    }

    /// The window's own text ids (`text <id>`, mod.rs): where it is, the look
    /// and its controls.
    pub(super) fn window_text(&self, id: &str) -> Option<String> {
        let hwnd = self.hwnd.get();
        let rect = |r: RECT| format!("{} {} {} {}", r.left, r.top, r.right, r.bottom);
        Some(match id {
            "rect" => rect(win32::window_rect(hwnd?)),
            "work" => rect(win32::monitor_of(hwnd?).0),
            "scale" => format!("{:.2}", f64::from(win32::dpi(hwnd?)) / 96.0),
            "opacity" => format!("{:.2}", self.live.get()),
            "alpha" => sys::alpha_of(hwnd?).to_string(),
            "theme" => self.ui.get_theme_name().into(),
            "palette" => self.painted.get().map_or("", |l| l.name).into(),
            "hit" => self.hit.get().to_string(),
            // the controls' rects, logical pixels: name x y w h; then those
            // that come in numbers (`Seen`), as far as they are up
            "zones" => ZONE_NAMES
                .iter()
                .map(|n| n.to_string())
                .zip(self.zones())
                .chain(self.seen_now().into_iter().map(|(k, z, _)| (k, z)))
                .map(|(n, z)| format!("{n} {:.1} {:.1} {:.1} {:.1}", z.x, z.y, z.w, z.h))
                .collect::<Vec<_>>()
                .join("\n"),
            // the tip each of those holds, as its element has it - what a
            // rest of the pointer on it draws: name, tab, tip
            "zone-tips" => {
                use slint::Model;
                ZONE_NAMES
                    .iter()
                    .map(|n| n.to_string())
                    .zip(self.ui.get_zone_tips().iter().map(|t| t.to_string()))
                    .chain(self.seen_now().into_iter().map(|(k, _, t)| (k, t)))
                    .map(|(n, t)| format!("{n}\t{t}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            _ => return None,
        })
    }
}

use super::with_shell;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn area(l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT {
            left: l,
            top: t,
            right: r,
            bottom: b,
        }
    }

    #[test]
    fn the_panels_place_for_the_column_is_read_whole_or_not_at_all() {
        let ui = json!({"rect": [1540, 20, 360, 600], "queueAt": [1540, 20, 600, 1]});
        assert_eq!(queue_at(&ui), Some([1540, 20, 600, 1]));
        assert_eq!(
            queue_at(&json!({"queueAt": [-380, 0, 160, 0]})),
            Some([-380, 0, 160, 0])
        );
        for bad in [
            json!({}),
            json!({"queueAt": null}),
            json!({"queueAt": [1, 2, 3]}),
            json!({"queueAt": [1, 2, 0, 1]}),
            json!({"queueAt": [1, 2, "3", 1]}),
        ] {
            assert_eq!(queue_at(&bad), None, "{bad}");
        }
    }

    /// As tall and as high as the panel says, on its side of the edge.
    #[test]
    fn the_column_is_placed_beside_the_edge_the_panel_names() {
        let work = area(0, 0, 1920, 1040);
        assert_eq!(
            column_rect([1540, 20, 600, 1], 400, work),
            area(1140, 20, 1540, 620)
        );
        assert_eq!(
            column_rect([380, 880, 160, 0], 340, work),
            area(380, 880, 720, 1040)
        );
    }

    /// The console is painted in the theme the panel's config holds
    /// (dark, light, system or vscode), vscode where the config has none.
    #[test]
    fn the_console_takes_the_theme_the_panel_keeps() {
        for t in ["dark", "light", "system", "vscode"] {
            assert_eq!(theme_of(&json!({"theme": t, "opacity": 0.8})), t);
        }
        assert_eq!(theme_of(&json!({"opacity": 0.8})), "vscode");
        assert_eq!(theme_of(&json!({"theme": null})), "vscode");
        assert_eq!(theme_of(&NULL), "vscode");
    }

    /// A column with no window yet keeps the width the file has; the WPF
    /// console's size stays as it was read.
    #[test]
    fn a_save_with_no_window_leaves_the_width_and_the_old_size() {
        let dir = crate::scratch::scratch("console", "save-width");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            data.join("console-state.json"),
            r#"{"w": 900, "h": 700, "units": true, "dockW": 512}"#,
        )
        .unwrap();
        let args = super::super::Args {
            data: data.clone(),
            host_pid: 0,
            open: super::super::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| super::super::view::ConsoleWindow::new().unwrap());
        Shell::new(ui, &args).save_state();
        let s = read_json(&data.join("console-state.json")).unwrap();
        assert_eq!(
            (&s[DOCK_W], &s["w"], &s["h"]),
            (&json!(512), &json!(900), &json!(700))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every zone the window lists has its name, and the tipped ones are named
    /// by a tip id of the table: what a live test hovers and reads.
    #[test]
    fn each_zone_of_the_window_has_a_name_and_the_tipped_ones_a_tip() {
        let ui =
            crate::scene::golden::component(|| super::super::view::ConsoleWindow::new().unwrap()).0;
        assert_eq!(ui.get_zones().iter().count(), ZONE_NAMES.len());
        // but the box's own, whose tips go by the job
        for n in &ZONE_NAMES[..8] {
            assert!(
                super::super::tips::TABLE.iter().any(|(id, _)| id == n),
                "zone {n} has no tip"
            );
        }
    }

    /// The tip each fixed zone's element holds is the one its name says, read
    /// from the element (`zone-tips`): a control wired to another's tip, or to
    /// none, is told apart. The box's controls show only with a job
    /// picked, so they hold none here.
    #[test]
    fn each_fixed_zone_holds_the_tip_its_name_says() {
        use slint::Model;
        let ui =
            crate::scene::golden::component(|| super::super::view::ConsoleWindow::new().unwrap()).0;
        super::super::tips::apply(&ui);
        let held: Vec<String> = ui.get_zone_tips().iter().map(|t| t.to_string()).collect();
        assert_eq!(held.len(), ZONE_NAMES.len());
        for (n, got) in ZONE_NAMES.iter().zip(&held) {
            let want = super::super::tips::held(&ui, n).unwrap_or_default();
            let boxed = ["edit", "pencil", "plane", "bin"].contains(n);
            let want = if boxed { String::new() } else { want };
            assert_eq!(got, &want, "the tip of zone {n}");
        }
    }

    /// A key of `Seen` is a control only while it is there: a box with no
    /// rows, one of a form that is closed, a chip past the row's end and a line
    /// that is no longer listed are let go.
    #[test]
    fn a_said_place_counts_only_while_its_control_is_there() {
        use slint::{ModelRc, VecModel};
        let ui =
            crate::scene::golden::component(|| super::super::view::ConsoleWindow::new().unwrap()).0;
        let rows = |n: usize| {
            ModelRc::from(std::rc::Rc::new(VecModel::from(
                (0..n)
                    .map(|_| super::super::view::DdRow::default())
                    .collect::<Vec<_>>(),
            )))
        };
        assert!(!seen_is_live(&ui, "when-box"), "an empty box");
        ui.set_when_rows(rows(3));
        assert!(!seen_is_live(&ui, "when-box"), "the form is not open");
        ui.set_is_new(true);
        assert!(seen_is_live(&ui, "when-box"));
        ui.set_mode_rows(rows(2));
        assert!(seen_is_live(&ui, "mode-box"));
        assert!(!seen_is_live(&ui, "model-box"), "no Model row");
        assert!(!seen_is_live(&ui, "when-chip:0"), "a chip no more");
        assert!(!seen_is_live(&ui, "row:s:gone:open"), "a line not listed");
        assert!(!seen_is_live(&ui, "folder-chip:0"), "not a new chat");
    }
}
