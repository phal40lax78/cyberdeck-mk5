// The Settings window (docs/settings-window-spec.md 2.1, 2.7), Slint's own
// elements as the console's are: the sidebar at the left, and at the right
// the page's heading, the tabs of its group, its rows in a Flickable and a
// footer with the status line, the page's main button and Close. The rows are
// generic (maint/pages.rs makes them): a line of text, a heading, one that
// folds, a tick, a radio, a field, a button, a dropdown, a slider, a table's
// row. The phone
// pages are the one exception: their body is phone/body.slint's `PhoneBody`,
// shown in the rows' place with its unsaved bar, status, Retry and Save in
// the footer. Every press, tick and edit goes out by id, so Rust owns every
// rule and the window owns none. The widgets and the colours are the kit's (kit/widgets.slint,
// the `Pal` global), painted by [paint] from the kit's two palettes.

use slint::{Model, ModelRc, VecModel};

use crate::maint::pages::{Kind, Row, Tone};

slint::slint! {
    import { DdRow } from "../kit/dropdown.slint";
    import { Pal } from "../kit/pal.slint";
    import { Button, FocusAsk, Icons, Line, LineView, Meter, Note, PageItem, RowAct, Side, Stops, Tabs } from "../kit/widgets.slint";
    import { Tipped } from "../kit/tipped.slint";
    import { PhoneBody, PhoneUi, Dd, Cd, Nt } from "../phone/body.slint";

    // the kit's palette (`paint` sets it) and the structs Rust makes, the
    // box asked for the keys, the icons and a slider's arithmetic
    export { Pal, Line, RowAct, PageItem, FocusAsk, Icons, Stops }

    // a row of a phone list: its words, tooltip and state (the dropdown's row)
    export { DdRow as Tk }

    // the phone body's global, with the structs its properties are made of
    export { PhoneUi, Dd, Cd, Nt }

    export component SettingsWindow inherits Window {
        in property <string> window-title;
        // the tallest the window is made: the work area's height less a margin
        in property <length> cap: 900px;
        in property <[PageItem]> pages;
        // the entry the sidebar keeps in view, an index into `pages`
        in property <int> page-at: -1;
        // the heading: the group's name, or a top-level page's
        in property <string> heading;
        // the group's pages, none for a top-level page
        in property <[PageItem]> tabs;
        in property <[Line]> lines;
        // the page's main buttons, beside Close: the last one is filled
        in property <[Line]> mains;
        in property <string> status;
        // a counted step the status line says: its words, and its percent (-1
        // for none)
        in property <string> progress-words;
        in property <int> progress-at: -1;
        callback page-pick(string);
        // Up, Down, Home and End in the sidebar
        callback step(string);
        // Left, Right, Home and End in the tabs, as "up", "down", "home", "end"
        callback tab-step(string);
        // Esc, Ctrl+S, Ctrl+Tab (next) and Ctrl+Shift+Tab (prev)
        callback key(string);
        callback close-asked();
        callback press(string);
        callback tick(string, bool);
        callback edited(string, string);
        callback accepted(string, string);
        // whether a phone list is open (the dropdowns' own state, for the tests)
        out property <bool> list-open: body.list-open;
        // the phone body's own height (the tallest tab's), read by the tests
        out property <length> phone-body-h: body.body-h;
        // the footer's height, which a long status makes more, read by the tests
        out property <length> foot-h: foot.height;
        // how far down the sidebar is scrolled, read by the tests
        out property <length> side-scrolled: side.scrolled;
        // how much longer the rows are than their place, read by the tests
        out property <length> rows-over: fl.content-height - fl.height;
        // how far down the rows are scrolled, read by the tests
        out property <length> rows-scrolled: -fl.content-y;

        // The row the view is held at, by its id, "" for none. Coming in by
        // the word import lands on the Import part, and the view stays there
        // while the rows above it still arrive, until the user scrolls or
        // Rust lets go (a press, a tick, an edit, another page).
        out property <string> held;
        // one more for each landing, so the row says its place anew
        property <int> holds;
        // the held row's top, -1 until it has said it
        property <length> held-y: -1px;
        // how far down the hold last put the rows: any other place is the
        // user's own
        property <length> held-at;
        function keep-held() {
            if (root.held != "" && root.held-y >= 0px) {
                // the row at the top, never past the page's end
                root.held-at = -max(0px, min(root.held-y, fl.content-height - fl.height));
                fl.content-y = root.held-at;
            }
        }
        public function hold(id: string) {
            root.holds += 1;
            root.held-y = -1px;
            root.held-at = 0px;
            fl.content-y = 0px;
            root.held = id;
        }
        public function let-go() { root.held = ""; }
        public function to-top() {
            root.held = "";
            fl.content-y = 0px;
        }

        // opens a phone list's dropdown by its list name and gives it the
        // keys: what a test does in place of a click
        public function open-drop(list: string) { body.open-drop(list); }

        // what the phone's Effect::Focus asks, by the C-row's id
        public function focus-id(id: string) {
            if (id == "KeyBox" || id == "DevicePanel" || id == "EventsPanel") {
                body.focus-id(id);
            } else {
                root-keys.focus();
                FocusAsk.want = id;
                FocusAsk.n += 1;
            }
        }

        title: root.window-title;
        preferred-width: 760px;
        preferred-height: min(560px, root.cap);
        min-width: 640px;
        min-height: min(420px, root.cap);
        background: Pal.window;

        init => { root-keys.focus(); }

        root-keys := FocusScope {
            width: root.width;
            height: root.height;
            // the chords are the window's before a box can use them (a box
            // takes Ctrl+PageDown for itself): Ctrl+S saves, Ctrl+Tab and
            // Ctrl+PageDown go to the next page, with Shift and Ctrl+PageUp to
            // the one before. The window takes the keys before the page changes:
            // a box on the page left is hidden with it, and Slint drops the keys
            // of an item not on view, which left Esc and the next chord unheard
            capture-key-pressed(e) => {
                if (e.modifiers.control && (e.text == "s" || e.text == "S" || e.text == "\u{13}")) {
                    root.key("ctrl-s");
                    return accept;
                }
                if (e.modifiers.control && (e.text == Key.Tab || e.text == Key.PageDown)) {
                    root-keys.focus();
                    root.key(e.modifiers.shift ? "prev" : "next");
                    return accept;
                }
                if (e.modifiers.control && (e.text == Key.Backtab || e.text == Key.PageUp)) {
                    root-keys.focus();
                    root.key("prev");
                    return accept;
                }
                return reject;
            }
            // Esc is the window's only when nothing under it has used it
            key-pressed(e) => {
                if (e.text == Key.Escape) {
                    root.key("esc");
                    return accept;
                }
                return reject;
            }

            HorizontalLayout {
                side := Side {
                    pages: root.pages;
                    current: root.page-at;
                    pick(id) => { root.page-pick(id); }
                    step(to) => { root.step(to); }
                }
                VerticalLayout {
                    Rectangle {
                        height: head.preferred-height;
                        head := VerticalLayout {
                            padding-top: 14px;
                            padding-left: 18px;
                            padding-right: 18px;
                            padding-bottom: 8px;
                            spacing: 4px;
                            Text {
                                text: root.heading;
                                color: Pal.text;
                                font-size: 17px;
                                font-family: Pal.head-font;
                                font-weight: Pal.head-weight;
                            }
                            if root.tabs.length > 0 : Tabs {
                                tabs: root.tabs;
                                pick(id) => { root.page-pick(id); }
                                step(to) => { root.tab-step(to); }
                            }
                        }
                    }
                    Rectangle {
                        vertical-stretch: 1;
                        fl := Flickable {
                            visible: !PhoneUi.shown;
                            // the wheel scrolls, as in a ScrollView: a mouse
                            // drag is the control's (a slider's), not the page's
                            mouse-drag-pan-enabled: false;
                            // where the rows end, not col.preferred-height: that
                            // counts a wrapped text as one line. The height is
                            // only more than a page's, so that no row is made
                            // shorter
                            content-height: end.y + 13px;
                            changed content-height => { root.keep-held(); }
                            changed height => { root.keep-held(); }
                            changed content-y => {
                                if (root.held != "" && self.content-y != root.held-at) {
                                    root.held = "";
                                }
                            }
                            col := VerticalLayout {
                                width: parent.width;
                                y: 0px;
                                height: 10000px;
                                padding: 18px;
                                padding-top: 6px;
                                spacing: 5px;
                                alignment: start;
                                for r[i] in root.lines : LineView {
                                    r: r;
                                    first: i == 0;
                                    win-h: root.height;
                                    // most rows have no id, which is not the
                                    // "" of nothing held
                                    held: root.held != "" && r.id == root.held ? root.holds : 0;
                                    placed(y) => {
                                        root.held-y = y;
                                        root.keep-held();
                                    }
                                    press(id) => { root.press(id); }
                                    tick(id, on) => { root.tick(id, on); }
                                    edited(id, t) => { root.edited(id, t); }
                                    accepted(id, t) => { root.accepted(id, t); }
                                }
                                end := Rectangle { height: 0px; }
                            }
                        }
                        // the phone pages: the body scrolls itself
                        body := PhoneBody {
                            visible: PhoneUi.shown;
                            width: parent.width;
                            height: parent.height;
                            win-h: root.height;
                        }
                        // where the page is in its length, when it is longer than the window
                        Rectangle {
                            x: parent.width - 6px;
                            width: 4px;
                            border-radius: 2px;
                            background: Pal.faint;
                            visible: !PhoneUi.shown && fl.content-height > fl.height;
                            height: fl.height * (fl.height / max(fl.content-height, fl.height));
                            y: -fl.content-y * (fl.height / max(fl.content-height, fl.height));
                        }
                    }
                    foot := Rectangle {
                        property <bool> bar: PhoneUi.shown && PhoneUi.bar-shown;
                        // under the bar the row stays only for what it has to say
                        property <bool> note-row: !self.bar || PhoneUi.status.text != "" || PhoneUi.retry-on;
                        // a long status (an Export pack's answer) wraps, and
                        // the footer grows to hold it
                        height: self.bar ? (self.note-row ? 90px : 52px) : PhoneUi.shown ? 44px : max(44px, inner.preferred-height);
                        background: Pal.panel;
                        inner := VerticalLayout {
                            padding-left: 18px;
                            padding-right: 14px;
                            // the unsaved bar: it takes the place of Save and
                            // Close while it shows (Ctrl+S and Esc work as ever)
                            if foot.bar : Rectangle {
                                height: foot.note-row ? 46px : 52px;
                                VerticalLayout {
                                    padding-top: 8px;
                                    padding-bottom: foot.note-row ? 2px : 8px;
                                    Rectangle {
                                        border-radius: 4px;
                                        background: Pal.bar;
                                        HorizontalLayout {
                                            padding-left: 10px;
                                            padding-right: 10px;
                                            spacing: 6px;
                                            Text {
                                                horizontal-stretch: 1;
                                                text: "Unsaved changes.";
                                                color: Pal.text;
                                                font-size: 12px;
                                                vertical-alignment: center;
                                                overflow: elide;
                                            }
                                            VerticalLayout {
                                                alignment: center;
                                                Button {
                                                    focus-ask: PhoneUi.bar-focus;
                                                    primary: true;
                                                    label: "Save and close";
                                                    enabled: PhoneUi.job-free;
                                                    clicked => { PhoneUi.press("BarSave"); }
                                                }
                                            }
                                            VerticalLayout {
                                                alignment: center;
                                                Button {
                                                    label: "Discard";
                                                    tip: "Close without saving";
                                                    clicked => { PhoneUi.press("BarDiscard"); }
                                                }
                                            }
                                            VerticalLayout {
                                                alignment: center;
                                                Button {
                                                    label: "Keep editing";
                                                    tip: "Esc";
                                                    clicked => { PhoneUi.press("BarKeep"); }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if foot.note-row : HorizontalLayout {
                                min-height: 44px;
                                max-height: PhoneUi.shown ? 44px : 10000px;
                                spacing: 10px;
                                // a counted step: its words and a bar, the whole
                                // line in the tooltip
                                if !PhoneUi.shown && root.progress-at >= 0 : Rectangle {
                                    horizontal-stretch: 1;
                                    HorizontalLayout {
                                        alignment: start;
                                        spacing: 10px;
                                        Text {
                                            min-width: 0px;
                                            text: root.progress-words;
                                            color: Pal.dim;
                                            font-size: 12px;
                                            vertical-alignment: center;
                                            overflow: elide;
                                        }
                                        VerticalLayout {
                                            alignment: center;
                                            Meter {
                                                width: 140px;
                                                level: root.progress-at;
                                            }
                                        }
                                    }
                                    Tipped { tip: root.status; }
                                }
                                if !PhoneUi.shown && root.progress-at < 0 : Rectangle {
                                    horizontal-stretch: 1;
                                    min-height: said.preferred-height + 12px;
                                    said := Text {
                                        width: parent.width;
                                        height: parent.height;
                                        text: root.status;
                                        color: Pal.dim;
                                        font-size: 12px;
                                        vertical-alignment: center;
                                        wrap: word-wrap;
                                    }
                                }
                                if PhoneUi.shown : VerticalLayout {
                                    horizontal-stretch: 1;
                                    alignment: center;
                                    Note {
                                        keep: true;
                                        text: PhoneUi.status.text;
                                        tone: PhoneUi.status.tone;
                                    }
                                }
                                // a first read that failed: beside its warning
                                if PhoneUi.shown && PhoneUi.retry-on : VerticalLayout {
                                    alignment: center;
                                    Button {
                                        label: "Retry";
                                        tip: "Read the settings again now. It is also tried again by itself, a little later each time.";
                                        enabled: PhoneUi.retry-enabled;
                                        clicked => { PhoneUi.press("Retry"); }
                                    }
                                }
                                if PhoneUi.shown && !PhoneUi.bar-shown : VerticalLayout {
                                    alignment: center;
                                    Button {
                                        primary: true;
                                        label: "Save";
                                        tip: "Ctrl+S";
                                        enabled: PhoneUi.save-on;
                                        clicked => { PhoneUi.press("Save"); }
                                    }
                                }
                                for m[i] in root.mains : VerticalLayout {
                                    alignment: center;
                                    HorizontalLayout {
                                        spacing: 6px;
                                        for a in m.acts : Button {
                                            icon: Icons.named(a.icon);
                                            tip: a.tip;
                                            enabled: a.enabled;
                                            clicked => { root.press(a.id); }
                                        }
                                        Button {
                                            primary: i == root.mains.length - 1;
                                            label: m.text;
                                            tip: m.tip;
                                            enabled: m.enabled;
                                            clicked => { root.press(m.id); }
                                        }
                                    }
                                }
                                if !(PhoneUi.shown && PhoneUi.bar-shown) : VerticalLayout {
                                    alignment: center;
                                    Button {
                                        label: "Close";
                                        tip: PhoneUi.shown ? "Esc. Asks first when something is not saved." : "";
                                        clicked => { root.close-asked(); }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The window drawn in a look: the `Pal` global's colours from the kit's
/// palette of the dark or the light one.
#[cfg(test)]
pub fn paint(ui: &SettingsWindow, dark: bool) {
    paint_with(ui, crate::kit::Palette::of(dark));
}

/// The same from any palette, VS Code's theme among them (vstheme.rs).
pub fn paint_with(ui: &SettingsWindow, palette: &crate::kit::Palette) {
    crate::kit::paint_pal!(ui, palette);
}

/// `s` with places to break a line, when it holds a word too long for one (a
/// path, a SHA-256): a wrapped text breaks between words only, so such a word
/// ran under the row's buttons and out of the page. A path breaks after its
/// separators, any other after 32 characters.
fn breakable(s: &str) -> slint::SharedString {
    if s.split(' ').all(|w| w.chars().count() <= 40) {
        return s.into();
    }
    let mut out = String::new();
    let mut run = 0;
    for c in s.chars() {
        out.push(c);
        run = if c == ' ' { 0 } else { run + 1 };
        if matches!(c, '\\' | '/') || run == 32 {
            out.push('\u{200B}');
            run = 0;
        }
    }
    out.as_str().into()
}

/// A tone by the name `Pal.tone` knows it by.
fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Normal => "text",
        Tone::Dim => "dim",
        Tone::Warn => "warn",
        Tone::Error => "error",
        Tone::Ok => "ok",
        Tone::Faint => "faint",
    }
}

/// A page row as the window holds it.
pub fn line(r: &Row) -> Line {
    let sign = r.sign.as_ref();
    Line {
        kind: match r.kind {
            Kind::Text => "text",
            Kind::Head => "head",
            Kind::Tick => "tick",
            Kind::Radio => "radio",
            Kind::Field => "field",
            Kind::Button => "button",
            Kind::Gap => "gap",
            Kind::Choice => "choice",
            Kind::Slider => "slider",
            Kind::Part => "part",
            Kind::Fold => "fold",
            Kind::Cols => "cols",
            Kind::Cells => "cells",
            Kind::Facts => "facts",
            Kind::Progress => "progress",
            Kind::Steps => "steps",
            Kind::Figures => "figures",
        }
        .into(),
        id: r.id.as_str().into(),
        text: match r.kind {
            Kind::Text | Kind::Tick | Kind::Radio => breakable(&r.text),
            _ => r.text.as_str().into(),
        },
        detail: match r.kind {
            Kind::Text | Kind::Tick | Kind::Radio => breakable(&r.detail),
            _ => r.detail.as_str().into(),
        },
        on: r.on,
        value: match r.kind {
            Kind::Choice => r.shown(),
            _ => &r.value,
        }
        .into(),
        tone: tone_name(r.tone).into(),
        enabled: r.enabled,
        secret: r.secret,
        choices: ModelRc::new(VecModel::from(
            r.choices
                .iter()
                .map(|c| Tk {
                    text: c.text.as_str().into(),
                    tip: c.tip.as_str().into(),
                    on: c.on,
                    enabled: !c.off,
                })
                .collect::<Vec<_>>(),
        )),
        ids: ModelRc::new(VecModel::from(
            r.choices
                .iter()
                .map(|c| c.id.as_str().into())
                .collect::<Vec<slint::SharedString>>(),
        )),
        acts: ModelRc::new(VecModel::from(
            r.acts
                .iter()
                .map(|a| RowAct {
                    id: a.id.as_str().into(),
                    icon: a.icon.into(),
                    tip: a.tip.as_str().into(),
                    enabled: a.enabled,
                })
                .collect::<Vec<_>>(),
        )),
        tip: r.tip.as_str().into(),
        multi: r.multi,
        wide: r.wide,
        at: r.choices.iter().position(|c| c.on).map_or(0, |i| i as i32),
        icon: r.icon.into(),
        level: r.level.map_or(-1, i32::from),
        icon_tip: r.icon_tip.into(),
        sign: sign.map_or("", |s| s.mark).into(),
        sign_tone: sign.map_or("", |s| tone_name(s.tone)).into(),
        sign_tip: sign.map_or("", |s| s.tip.as_str()).into(),
        after: breakable(sign.map_or("", |s| s.after.as_str())),
        column: sign.is_some_and(|s| s.column),
        faced: r.face.is_some(),
        face: match &r.face {
            Some(a) if a.w > 0 => slint::Image::from_rgba8(
                slint::SharedPixelBuffer::clone_from_slice(&a.rgba, a.w as u32, a.h as u32),
            ),
            _ => slint::Image::default(),
        },
    }
}

/// `r` in place of the line at `i`. The models of its choices and icons stay the
/// ones the line had, changed entry by entry: a new model has an open list's
/// rows and the icons made again, the one with the keys among them, and Slint
/// then hears no key.
pub fn set_line(lines: &VecModel<Line>, i: usize, r: &Row) {
    let mut new = line(r);
    if let Some(old) = lines.row_data(i) {
        new.choices = kept(old.choices, new.choices);
        new.ids = kept(old.ids, new.ids);
        new.acts = kept(old.acts, new.acts);
    }
    lines.set_row_data(i, new);
}

/// What a row is known by from one read of the page to the next: its id, or
/// for a row of words the id of its first icon, so a head or a line with icons
/// is not taken for the gap that moved into its place. "" for a row with
/// neither.
fn known_by(r: &Row) -> &str {
    match r.acts.first() {
        Some(a) if r.id.is_empty() => &a.id,
        _ => &r.id,
    }
}

/// The window's lines, which show `shown`, made to show `rows`, one rule for
/// every page. A row that stays is kept and set in place ([set_line]), so an
/// open list, a dragged slider and the keys live through rows that come and go
/// round it. A row known by something is kept by its kind and that, the rows
/// that stood before it going where it is further down. A row known by nothing
/// takes the line at its place when that one is known by nothing too. The rest
/// is put in, and what is left at the end goes.
pub fn set_rows(lines: &VecModel<Line>, shown: &mut Vec<Row>, rows: Vec<Row>) {
    for (i, new) in rows.iter().enumerate() {
        let by = known_by(new);
        let at = if by.is_empty() {
            let here = shown.get(i).is_some_and(|old| known_by(old).is_empty());
            here.then_some(i)
        } else {
            let same = |old: &Row| old.kind == new.kind && known_by(old) == by;
            shown.iter().skip(i).position(same).map(|n| i + n)
        };
        let Some(at) = at else {
            lines.insert(i, line(new));
            shown.insert(i, new.clone());
            continue;
        };
        for _ in i..at {
            lines.remove(i);
            shown.remove(i);
        }
        if shown[i] != *new {
            set_line(lines, i, new);
        }
    }
    while shown.len() > rows.len() {
        lines.remove(rows.len());
        shown.pop();
    }
    *shown = rows;
}

/// `old` with `new`'s entries.
fn kept<T: Clone + PartialEq + 'static>(old: ModelRc<T>, new: ModelRc<T>) -> ModelRc<T> {
    let Some(v) = old.as_any().downcast_ref::<VecModel<T>>() else {
        return new;
    };
    for (i, x) in new.iter().enumerate() {
        if i >= v.row_count() {
            v.push(x);
        } else if v.row_data(i).as_ref() != Some(&x) {
            v.set_row_data(i, x);
        }
    }
    while v.row_count() > new.row_count() {
        v.remove(v.row_count() - 1);
    }
    old
}

/// The sidebar's entries, or a group's tabs, as the window holds them, each at
/// its place in the list: 8 px round them, 2 px between two.
pub fn entries(items: &[super::pages::Item]) -> Vec<PageItem> {
    let mut y = 8;
    items
        .iter()
        .map(|i| {
            let h = 28;
            let p = PageItem {
                id: i.id.as_str().into(),
                label: i.label.as_str().into(),
                tip: i.tip.as_str().into(),
                on: i.on,
                dot: i.dot,
                y,
                h,
            };
            y += h + 2;
            p
        })
        .collect()
}

/// The entry the sidebar keeps in view, the one that is on; -1 where none is.
pub fn current(items: &[super::pages::Item]) -> i32 {
    items.iter().position(|i| i.on).map_or(-1, |i| i as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::pages::{Act, Choice};
    use crate::packcli::Overlay;
    use crate::scene;
    use crate::settings::pages::PageId;
    use crate::settings::prefs::{Prefs, Seen};
    use slint::platform::software_renderer::MinimalSoftwareWindow;
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A choice with its id for its words.
    fn choice(id: &str, on: bool) -> Choice {
        Choice {
            id: id.into(),
            text: id.into(),
            on,
            ..Choice::default()
        }
    }

    fn row(kind: Kind, id: &str, words: &str) -> Row {
        Row {
            id: id.into(),
            ..Row::new(kind, words)
        }
    }

    /// A window with `rows` in it, drawn once and on show: what it says of
    /// presses, ticks and edits, and its picture.
    struct Shown {
        ui: SettingsWindow,
        win: Rc<MinimalSoftwareWindow>,
        lines: Rc<VecModel<Line>>,
        said: Rc<RefCell<Vec<String>>>,
    }

    impl Shown {
        fn new(rows: &[Row]) -> Shown {
            let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
            paint(&ui, true);
            let lines = Rc::new(VecModel::from(rows.iter().map(line).collect::<Vec<_>>()));
            ui.set_lines(ModelRc::from(lines.clone()));
            let said: Rc<RefCell<Vec<String>>> = Rc::default();
            let s = said.clone();
            ui.on_press(move |id| s.borrow_mut().push(format!("press {id}")));
            let s = said.clone();
            ui.on_tick(move |id, on| s.borrow_mut().push(format!("tick {id} {on}")));
            let _ = scene::golden::render(&ui, &win, 760, 560);
            ui.show().unwrap();
            Shown {
                ui,
                win,
                lines,
                said,
            }
        }

        /// What was said since the last look.
        fn said(&self) -> Vec<String> {
            std::mem::take(&mut *self.said.borrow_mut())
        }

        fn key(&self, text: impl Into<slint::SharedString>) {
            let text = text.into();
            let w = self.ui.window();
            w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            w.dispatch_event(WindowEvent::KeyReleased { text });
        }

        fn pointer(&self, x: f32, y: f32, down: Option<bool>) {
            let position = slint::LogicalPosition::new(x, y);
            let button = PointerEventButton::Left;
            self.ui.window().dispatch_event(match down {
                None => WindowEvent::PointerMoved { position },
                Some(true) => WindowEvent::PointerPressed { position, button },
                Some(false) => WindowEvent::PointerReleased { position, button },
            });
        }

        fn click(&self, x: f32, y: f32) {
            self.pointer(x, y, None);
            self.pointer(x, y, Some(true));
            self.pointer(x, y, Some(false));
        }

        /// The boxes of what the rows draw in the accent, one for each run of
        /// lines of pixels that has some: left, right, the middle line.
        fn accents(&self) -> Vec<(f32, f32, f32)> {
            let a = self.ui.global::<Pal>().get_accent();
            let rgb = scene::golden::render(&self.ui, &self.win, 760, 560);
            self.ui.show().unwrap();
            let mut boxes: Vec<(u32, u32, u32, u32)> = Vec::new();
            for y in 0..560u32 {
                for x in 165..740u32 {
                    let i = ((y * 760 + x) * 3) as usize;
                    if rgb[i..i + 3] != [a.red(), a.green(), a.blue()] {
                        continue;
                    }
                    match boxes.last_mut() {
                        Some(b) if y <= b.3 + 1 => {
                            *b = (b.0.min(x), b.1.max(x), b.2, y);
                        }
                        _ => boxes.push((x, x, y, y)),
                    }
                }
            }
            boxes
                .iter()
                .map(|b| (b.0 as f32, b.1 as f32, (b.2 + b.3 + 1) as f32 / 2.0))
                .collect()
        }
    }

    #[test]
    fn every_icon_an_act_names_is_drawn() {
        let (ui, _win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        let icons = ui.global::<Icons>();
        // the refresh turn is what an unknown name draws
        assert_eq!(icons.invoke_named("refresh".into()), icons.get_refresh());
        assert_eq!(icons.invoke_named("no such".into()), icons.get_refresh());
        let mut paths = vec![icons.get_refresh()];
        for name in [
            "bin", "close", "edit", "export", "folder", "get", "info", "open", "pair", "plus",
            "search", "send", "undo", "arrow", "box", "cut", "done", "shield",
        ] {
            let path = icons.invoke_named(name.into());
            assert!(!paths.contains(&path), "{name}");
            paths.push(path);
        }
        assert_eq!(
            icons.invoke_named("failed".into()),
            icons.invoke_named("close".into())
        );
    }

    #[test]
    fn the_stop_under_a_place_on_a_track_is_the_nearest_one() {
        let (ui, _win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        let at = |x: f32, len: f32, stops: i32| ui.global::<Stops>().invoke_at(x, len, stops);
        let of_three: Vec<i32> = [-5.0, 24.0, 26.0, 74.0, 76.0, 500.0]
            .iter()
            .map(|&x| at(x, 100.0, 3))
            .collect();
        assert_eq!(of_three, [0, 0, 1, 1, 2, 2]);
        assert_eq!((at(50.0, 100.0, 1), at(50.0, 0.0, 9)), (0, 0));
    }

    /// A slider says a stop's id only when it is let go on another one, or at
    /// a key; a drag holds through the row's refresh and scrolls nothing.
    #[test]
    fn a_slider_presses_the_stop_it_is_let_go_on_or_keyed_to() {
        let slider = |tip: &str, enabled| Row {
            choices: (1..=30)
                .map(|i| choice(&format!("rows:{i}"), i == 10))
                .collect(),
            tip: tip.into(),
            enabled,
            ..row(Kind::Slider, "rows", "Panel rows")
        };
        let mut rows = vec![slider("", true)];
        // more rows than the window holds, so a drag could scroll them
        rows.extend((0..30).map(|i| Row::text(&format!("row {i}"))));
        let t = Shown::new(&rows);
        // the accent runs from the track's start to the knob's right side
        let (start, knob, y) = t.accents()[0];
        let stop = |i: u8| start + 228.0 * f32::from(i) / 29.0;
        assert!((knob - stop(9) - 6.0).abs() <= 2.0, "{knob} {}", stop(9));

        t.click(stop(20), y);
        assert_eq!(t.said(), ["press rows:21"]);
        t.click(stop(9), y);
        assert_eq!(t.said(), Vec::<String>::new(), "the stop it is at");

        t.pointer(stop(9), y, None);
        t.pointer(stop(9), y, Some(true));
        t.pointer(stop(15), y + 60.0, None);
        set_line(&t.lines, 0, &slider("read again", true));
        slint::platform::update_timers_and_animations();
        t.pointer(stop(25), y + 90.0, None);
        assert_eq!(t.said(), Vec::<String>::new(), "still held");
        t.pointer(stop(25), y + 90.0, Some(false));
        assert_eq!(t.said(), ["press rows:26"]);
        assert_eq!(t.ui.get_rows_scrolled(), 0.0);

        // the click gave it the keys
        for (key, to) in [
            (Key::RightArrow, 11),
            (Key::UpArrow, 11),
            (Key::LeftArrow, 9),
            (Key::DownArrow, 9),
            (Key::Home, 1),
            (Key::End, 30),
            (Key::PageUp, 13),
            (Key::PageDown, 7),
        ] {
            t.key(key);
            assert_eq!(t.said(), [format!("press rows:{to}")]);
        }

        set_line(&t.lines, 0, &slider("", false));
        t.click(stop(20), y);
        t.key(Key::RightArrow);
        assert_eq!(t.said(), Vec::<String>::new(), "disabled is deaf");
    }

    /// A slider's track is one pixel of the screen at 125 %, whichever place
    /// between two pixels its row starts at.
    #[test]
    fn a_track_is_as_thick_in_every_row_at_a_scaled_size() {
        let slider = Row {
            choices: (1..=30)
                .map(|i| choice(&format!("rows:{i}"), i == 1))
                .collect(),
            ..row(Kind::Slider, "rows", "Panel rows")
        };
        let t = Shown::new(&vec![slider; 8]);
        t.ui.window()
            .dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.25 });
        let (w, h) = (950, 700);
        let rgb = scene::golden::render(&t.ui, &t.win, w, h);
        let at = |x: u32, y: u32| {
            let i = ((y * w + x) * 3) as usize;
            [rgb[i], rgb[i + 1], rgb[i + 2]]
        };
        let a = t.ui.global::<Pal>().get_accent();
        let accent = [a.red(), a.green(), a.blue()];
        // a column over the empty part of the tracks, right of the knobs, down
        // to the foot, where the Close button is
        let foot = 600;
        let knob = (206..w)
            .filter(|&x| (0..foot).any(|y| at(x, y) == accent))
            .max()
            .unwrap();
        let x = knob + 40;
        let ground = at(x, 0);
        let mut thick: Vec<u32> = Vec::new();
        for y in 1..foot {
            match (at(x, y - 1) == ground, at(x, y) == ground) {
                (true, false) => thick.push(1),
                (false, false) => *thick.last_mut().unwrap() += 1,
                _ => {}
            }
        }
        assert_eq!(thick, [1; 8]);
    }

    /// The timers and change callbacks given `turns` of a few milliseconds.
    fn settle(turns: u32) {
        (0..turns).for_each(|_| {
            std::thread::sleep(std::time::Duration::from_millis(3));
            slint::platform::update_timers_and_animations();
        });
    }

    /// Coming in by the word `import` the view lands on the Import part's
    /// row and holds it at the top while rows above it still arrive, never
    /// past the page's end; the user's own scroll lets it go.
    #[test]
    fn a_landing_holds_the_import_part_at_the_top_until_the_user_scrolls() {
        let page = |above: usize, below: usize| -> Vec<Row> {
            let text = |i: usize| Row::text(&format!("row {i}"));
            let mut rows: Vec<Row> = (0..above).map(text).collect();
            rows.push(row(Kind::Part, "part-import", "Import"));
            rows.extend((0..below).map(text));
            rows
        };
        let t = Shown::new(&page(20, 40));
        // a frame, which is what builds the rows that are new
        let frame = || {
            let _ = scene::golden::render(&t.ui, &t.win, 760, 560);
            t.ui.show().unwrap();
            settle(8);
        };
        let show = |rows: Vec<Row>| {
            t.lines.set_vec(rows.iter().map(line).collect::<Vec<_>>());
            frame();
        };
        assert_eq!(t.ui.get_rows_scrolled(), 0.0);
        t.ui.invoke_hold("part-import".into());
        settle(8);
        // the Part row's top: the page's top padding, then 20 rows
        let first = t.ui.get_rows_scrolled();
        assert!(first > 100.0 && first < t.ui.get_rows_over(), "{first}");

        // more rows above it: still at the top
        show(page(30, 40));
        let second = t.ui.get_rows_scrolled();
        let want = 6.0 + (first - 6.0) * 1.5;
        assert!((second - want).abs() < 1.0, "{first} {second}");

        // too little under it to reach the top: the page's end, no further
        show(page(40, 2));
        let (at, over) = (t.ui.get_rows_scrolled(), t.ui.get_rows_over());
        assert!(at > 0.0 && (at - over).abs() < 1.0, "{at} {over}");
        assert_eq!(t.ui.get_held(), "part-import");

        // the user scrolls: rows that arrive move nothing any more
        t.ui.window().dispatch_event(WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(400.0, 250.0),
            delta_x: 0.0,
            delta_y: 60.0,
        });
        settle(150);
        assert_eq!(t.ui.get_held(), "");
        let left = t.ui.get_rows_scrolled();
        assert!(left < at, "{left} {at}");
        show(page(45, 40));
        assert_eq!(t.ui.get_rows_scrolled(), left);

        // asked for again it lands again; the top lets go of it
        t.ui.invoke_hold("part-import".into());
        settle(8);
        assert!(t.ui.get_rows_scrolled() > second);
        t.ui.invoke_to_top();
        settle(8);
        assert_eq!(t.ui.get_rows_scrolled(), 0.0);
        assert_eq!(t.ui.get_held(), "");
    }

    /// A checklist ticks the choice's id and stays open through the row's
    /// refresh, with what the refresh changed.
    #[test]
    fn an_open_checklist_stays_open_through_the_rows_refresh() {
        let list = |a: bool, shown: &str| Row {
            multi: true,
            detail: shown.into(),
            choices: vec![choice("priv:a", a), choice("priv:b", false)],
            ..row(Kind::Choice, "priv", "Privacy and updates")
        };
        let t = Shown::new(&[list(true, "1 of 2")]);
        t.ui.invoke_focus_id("".into());
        // Tab to the box, Space opens its list, Space ticks its first row
        let reached = (0..4).any(|_| {
            t.key(Key::Tab);
            t.key(" ");
            t.key(" ");
            !t.said.borrow().is_empty()
        });
        assert!(reached);
        assert_eq!(t.said(), ["tick priv:a false"]);
        set_line(&t.lines, 0, &list(false, "None"));
        slint::platform::update_timers_and_animations();
        t.key(" ");
        assert_eq!(t.said(), ["tick priv:a true"]);
        t.key(Key::DownArrow);
        t.key(" ");
        assert_eq!(t.said(), ["tick priv:b true"]);
    }

    /// Rows that stay are the lines they were, their models with them, whatever
    /// comes and goes round them; a row with icons and no id is known by them,
    /// and one with neither is set in place.
    #[test]
    fn set_rows_keeps_the_lines_of_the_rows_that_stay() {
        let pick = |id: &str, on: bool| Row {
            choices: vec![choice("a", on), choice("b", !on)],
            ..row(Kind::Choice, id, id)
        };
        let head = || Row::head("Section").with_act("again", "refresh", "Read again", true);
        let lines: VecModel<Line> = VecModel::default();
        let mut shown = Vec::new();
        let mut set = |rows: Vec<Row>| {
            set_rows(&lines, &mut shown, rows.clone());
            assert_eq!(shown, rows);
            let have: Vec<_> = lines.iter().map(|l| (l.id, l.text)).collect();
            let want: Vec<_> = rows.iter().map(line).map(|l| (l.id, l.text)).collect();
            assert_eq!(have, want);
            let kept = |id: &str| lines.iter().find(|l| l.id == id).map(|l| l.choices);
            let head = lines.iter().find(|l| l.text == "Section").map(|l| l.acts);
            (kept("one"), kept("two"), head)
        };
        let first = set(vec![
            pick("one", true),
            Row::gap(),
            head(),
            pick("two", true),
        ]);
        // a line arrives between them, one above them all, and a pick is taken
        let next = set(vec![
            Row::text("above"),
            pick("one", false),
            Row::text("said"),
            Row::gap(),
            head(),
            pick("two", true),
        ]);
        assert!(first == next, "the same models");
        // they go again, and rows that are new take no one's place
        let last = set(vec![
            pick("one", false),
            Row::gap(),
            head(),
            pick("new", true),
            pick("two", true),
        ]);
        assert!(first == last);
        let (one, two, head) = set(vec![pick("two", true)]);
        assert!(one.is_none() && head.is_none() && two == first.1);
        set(Vec::new());
    }

    /// A dropdown that is not a checklist takes the row's width too when the
    /// row asks for it.
    #[test]
    fn a_wide_dropdown_stretches_over_the_row() {
        let width = |wide| {
            let t = Shown::new(&[Row {
                wide,
                choices: vec![choice("a", true)],
                ..row(Kind::Choice, "c", "Project")
            }]);
            t.ui.invoke_focus_id("".into());
            // the box with the keys is ringed in the accent
            let reached = (0..4).any(|_| {
                t.key(Key::Tab);
                !t.accents().is_empty()
            });
            assert!(reached);
            let (left, right, _) = t.accents()[0];
            right - left
        };
        let (narrow, wide) = (width(false), width(true));
        assert!(narrow <= 240.0, "{narrow}");
        assert!(wide > narrow + 100.0, "{narrow} {wide}");
    }

    /// A tick and a radio take the keys, and a click on their words is a click
    /// on their box.
    #[test]
    fn a_tick_and_a_radio_take_the_keys_and_a_click_on_their_words() {
        let t = Shown::new(&[
            Row {
                on: true,
                ..row(Kind::Tick, "t", "Include chat history")
            },
            Row {
                on: true,
                ..row(Kind::Radio, "r", "Default")
            },
            Row {
                on: true,
                ..row(Kind::Tick, "f", "A tool")
            },
        ]);
        let boxes = t.accents();
        assert_eq!(boxes.len(), 3, "{boxes:?}");
        for (at, say) in [(0, "tick t false"), (1, "tick r true"), (2, "tick f false")] {
            let (_, right, y) = boxes[at];
            t.click(right + 30.0, y);
            assert_eq!(t.said(), [say]);
        }

        t.ui.invoke_focus_id("".into());
        let reached = (0..4).any(|_| {
            t.key(Key::Tab);
            t.key(" ");
            t.said.borrow().last().is_some_and(|s| s == "tick t false")
        });
        assert!(reached, "{:?}", t.said.borrow());
        t.said();
        // Enter is a radio's, not a tick's
        t.key(Key::Return);
        assert_eq!(t.said(), Vec::<String>::new());
        t.key(Key::Tab);
        t.key(" ");
        t.key(Key::Return);
        assert_eq!(t.said(), ["tick r true", "tick r true"]);
        t.key(Key::Tab);
        t.key(" ");
        assert_eq!(t.said(), ["tick f false"]);
    }

    /// A fold is opened by a click on its words and by Space or Enter; a
    /// table's tick by a click on its box or name and by Space, and one that
    /// is greyed by neither.
    #[test]
    fn a_fold_and_a_tables_tick_take_the_keys_and_a_click() {
        let cells = |id: &str, enabled| Row {
            on: true,
            value: "Enabled = 1".into(),
            detail: "Enabled = 0".into(),
            enabled,
            ..row(Kind::Cells, id, "No advertising ID")
        };
        let t = Shown::new(&[
            Row::fold("fold", "Earlier imports", 3, false),
            cells("chk:a", true),
            cells("chk:b", false),
        ]);
        let reached = (0..4).any(|_| {
            t.key(Key::Tab);
            t.key(" ");
            t.said.borrow().last().is_some_and(|s| s == "press fold")
        });
        assert!(reached, "{:?}", t.said.borrow());
        t.said();
        t.key(Key::Return);
        assert_eq!(t.said(), ["press fold"]);
        t.key(Key::Tab);
        t.key(" ");
        assert_eq!(t.said(), ["tick chk:a false"]);
        // the greyed one is no stop: the next is the footer's
        t.key(Key::Tab);
        t.key("x");
        assert_eq!(t.said(), Vec::<String>::new());

        // the ticks are what is drawn in the accent here
        let y = t.accents()[0].2;
        t.click(230.0, y);
        assert_eq!(t.said(), ["tick chk:a false"]);
        t.click(230.0, y + 28.0);
        assert_eq!(t.said(), Vec::<String>::new());
        // a click on a fold's words, wherever its line is over the table
        let hit = (50..y as u32).any(|y| {
            t.click(230.0, y as f32);
            !t.said().is_empty()
        });
        assert!(hit);
    }

    /// A tip too long for one line wraps, all of it inside the window.
    #[test]
    fn a_long_tip_wraps_inside_the_window() {
        let tip = "Windows Update installs nothing until you choose to. ".repeat(5);
        let t = Shown::new(&[Row {
            on: true,
            ..row(Kind::Tick, "t", "Updates").tip(&tip)
        }]);
        let y = t.accents()[0].2;
        t.pointer(230.0, y, None);
        let draw = || scene::golden::render(&t.ui, &t.win, 760, 560);
        let before = draw();
        let mut said = None;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(30));
            slint::platform::update_timers_and_animations();
            let now = draw();
            if now != before {
                said = Some(now);
                break;
            }
        }
        let said = said.expect("the tip comes");
        let (mut left, mut right, mut top, mut bottom) = (760, 0, 560, 0);
        for (i, (a, b)) in said.chunks(3).zip(before.chunks(3)).enumerate() {
            if a != b {
                let (x, y) = (i % 760, i / 760);
                (left, right) = (left.min(x), right.max(x));
                (top, bottom) = (top.min(y), bottom.max(y));
            }
        }
        assert!(
            right - left > 300 && right - left < 381,
            "{left} to {right}"
        );
        assert!(bottom - top > 50, "{top} to {bottom}");
        assert!(right < 759 && bottom < 559, "{right}, {bottom}");
    }

    /// A click on a tab says its page's id, and Left, Right, Home and End the
    /// words the sidebar's keys say.
    #[test]
    fn a_tab_says_its_id_and_the_arrows_their_words() {
        let t = Shown::new(&[]);
        let st = state_on("tabs-said", PageId::Check);
        navigate(&t.ui, PageId::Check, &st, false);
        let s = t.said.clone();
        t.ui.on_page_pick(move |id| s.borrow_mut().push(format!("pick {id}")));
        let s = t.said.clone();
        t.ui.on_tab_step(move |to| s.borrow_mut().push(format!("step {to}")));
        // the accent under the tab that is on is the page's only one
        let (left, right, y) = t.accents()[0];
        t.click((left + right) / 2.0, y - 14.0);
        assert_eq!(t.said(), ["pick check"]);
        t.click(right + 40.0, y - 14.0);
        assert_eq!(t.said(), ["pick history"]);
        for (key, word) in [
            (Key::LeftArrow, "up"),
            (Key::RightArrow, "down"),
            (Key::Home, "home"),
            (Key::End, "end"),
        ] {
            t.key(key);
            assert_eq!(t.said(), [format!("step {word}")]);
        }
    }

    /// One of each control the pages have, long words and icons beside them.
    fn crowded() -> Vec<Row> {
        let long = "Show lines in Panel view, and in every other view";
        let act = |id: &str| Act {
            id: id.into(),
            icon: "close",
            tip: String::new(),
            enabled: true,
        };
        let acts = |mut r: Row| {
            r.acts = vec![act("a"), act("b")];
            r
        };
        let stops = vec![choice("30%", false), choice("100%", true)];
        vec![
            acts(row(Kind::Part, "", "Export")),
            acts(Row {
                choices: stops.clone(),
                ..row(Kind::Slider, "slider", long)
            }),
            acts(Row {
                multi: true,
                detail: long.repeat(2),
                choices: stops.clone(),
                ..row(Kind::Choice, "multi", long)
            }),
            acts(Row {
                choices: stops,
                ..row(Kind::Choice, "single", long)
            }),
            acts(row(Kind::Part, "", "Import")),
            acts(row(Kind::Tick, "tick", long)),
            acts(row(Kind::Field, "field", "Folder")),
            acts(row(Kind::Button, "button", long)),
            acts(Row::text(&long.repeat(3))),
        ]
    }

    #[test]
    fn a_row_is_the_windows_line_by_kind_and_tone() {
        let r = Row {
            kind: Kind::Tick,
            id: "pick:claude/skills".into(),
            text: "claude/skills".into(),
            on: true,
            tone: Tone::Warn,
            enabled: true,
            ..Row::default()
        };
        let l = line(&r);
        assert_eq!(
            (
                l.kind.as_str(),
                l.id.as_str(),
                l.tone.as_str(),
                l.on,
                l.enabled
            ),
            ("tick", "pick:claude/skills", "warn", true, true)
        );
        for (kind, word) in [
            (Kind::Text, "text"),
            (Kind::Head, "head"),
            (Kind::Radio, "radio"),
            (Kind::Field, "field"),
            (Kind::Button, "button"),
            (Kind::Gap, "gap"),
            (Kind::Choice, "choice"),
            (Kind::Slider, "slider"),
            (Kind::Part, "part"),
            (Kind::Fold, "fold"),
            (Kind::Cols, "cols"),
            (Kind::Cells, "cells"),
            (Kind::Facts, "facts"),
            (Kind::Progress, "progress"),
            (Kind::Steps, "steps"),
            (Kind::Figures, "figures"),
        ] {
            assert_eq!(
                line(&Row {
                    kind,
                    ..Row::default()
                })
                .kind
                .as_str(),
                word
            );
        }
        // the box says the choice that is on, or what the row has to say of
        // several; the knob is at the one that is on
        let mut r = Row {
            choices: vec![choice("a", false), choice("b", true)],
            ..row(Kind::Choice, "c", "C").tip("why")
        };
        let l = line(&r);
        assert_eq!(
            (l.value.as_str(), l.at, l.tip.as_str(), l.multi),
            ("b", 1, "why", false)
        );
        (r.multi, r.detail) = (true, "1 of 2".into());
        assert_eq!((line(&r).value.as_str(), line(&r).multi), ("1 of 2", true));
    }

    #[test]
    fn a_sidebar_entry_is_the_windows_item_with_its_place_and_dot() {
        let entry = |id: &str, label: &str, on| super::super::pages::Item {
            id: id.into(),
            label: label.into(),
            tip: String::new(),
            on,
            dot: on,
        };
        let items = [
            entry("phone", "Phone alerts", false),
            entry("maintenance", "Maintenance", true),
        ];
        let all = entries(&items);
        let p = &all[1];
        assert_eq!(
            (p.id.as_str(), p.label.as_str(), p.on, p.dot),
            ("maintenance", "Maintenance", true, true)
        );
        // one under the other, 2 px apart
        assert_eq!(
            all.iter().map(|p| (p.y, p.h)).collect::<Vec<_>>(),
            [(8, 28), (38, 28)]
        );
        // the one that is on is the one kept in view
        assert_eq!(current(&items), 1);
        assert_eq!(current(&items[..1]), -1);
    }

    /// The keys and the sidebar's clicks reach Rust as the window's own
    /// callbacks: a click on an entry says its id, a key its word.
    #[test]
    fn the_window_says_its_clicks_and_keys_through_its_callbacks() {
        use slint::platform::WindowEvent;
        use std::cell::RefCell;
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        paint(&ui, true);
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let log = |s: &Rc<RefCell<Vec<String>>>, w: String| s.borrow_mut().push(w);
        let s = said.clone();
        ui.on_page_pick(move |id| log(&s, format!("pick {id}")));
        let s = said.clone();
        ui.on_key(move |k| log(&s, format!("key {k}")));
        let s = said.clone();
        ui.on_close_asked(move || log(&s, "close".into()));
        let rows = ["general", "skin", "device"].map(|id| super::super::pages::Item {
            id: id.into(),
            label: id.into(),
            tip: String::new(),
            on: false,
            dot: false,
        });
        ui.set_pages(ModelRc::from(Rc::new(VecModel::from(entries(&rows)))));
        assert_eq!(ui.get_pages().row_count(), 3);
        let _ = scene::golden::render(&ui, &win, 760, 560);
        let w = ui.window();
        // the second entry sits under the first: 8 px padding, 28 + 2 px a row
        let click = |y: f32| {
            let at = slint::LogicalPosition::new(40.0, y);
            w.dispatch_event(WindowEvent::PointerMoved { position: at });
            w.dispatch_event(WindowEvent::PointerPressed {
                position: at,
                button: slint::platform::PointerEventButton::Left,
            });
            w.dispatch_event(WindowEvent::PointerReleased {
                position: at,
                button: slint::platform::PointerEventButton::Left,
            });
        };
        click(8.0 + 30.0 + 14.0);
        assert_eq!(said.borrow().as_slice(), ["pick skin"]);
        // Esc, from the sidebar's own focus, reaches the window's keys
        w.dispatch_event(WindowEvent::KeyPressed {
            text: "\u{1b}".into(),
        });
        w.dispatch_event(WindowEvent::KeyReleased {
            text: "\u{1b}".into(),
        });
        assert_eq!(said.borrow().last().map(String::as_str), Some("key esc"));
    }

    /// A window too short for every entry scrolls its sidebar: the current
    /// entry is brought into view, the wheel reaches the others, and a click
    /// picks what is under it.
    #[test]
    fn a_short_windows_sidebar_scrolls_and_keeps_the_current_entry_on_view() {
        use slint::platform::{PointerEventButton, WindowEvent, update_timers_and_animations};
        use std::cell::RefCell;
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        paint(&ui, true);
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let s = said.clone();
        ui.on_page_pick(move |id| s.borrow_mut().push(id.to_string()));
        // 17 entries of 28 px, 2 px apart, with 8 px above and below: 524 px
        let show = |at: usize| {
            let items: Vec<super::super::pages::Item> = (0..17)
                .map(|i| super::super::pages::Item {
                    id: format!("p{i}"),
                    label: format!("p{i}"),
                    tip: String::new(),
                    on: i == at,
                    dot: false,
                })
                .collect();
            ui.set_pages(ModelRc::from(Rc::new(VecModel::from(entries(&items)))));
            ui.set_page_at(current(&items));
            let _ = scene::golden::render(&ui, &win, 760, 420);
            update_timers_and_animations();
        };
        let w = ui.window();
        // the middle of the entry that is last in view at the foot
        let click_foot = || {
            said.borrow_mut().clear();
            let at = slint::LogicalPosition::new(40.0, 420.0 - 8.0 - 14.0);
            w.dispatch_event(WindowEvent::PointerMoved { position: at });
            w.dispatch_event(WindowEvent::PointerPressed {
                position: at,
                button: PointerEventButton::Left,
            });
            w.dispatch_event(WindowEvent::PointerReleased {
                position: at,
                button: PointerEventButton::Left,
            });
            said.borrow().clone()
        };
        show(0);
        assert_eq!(ui.get_side_scrolled(), 0.0);
        show(16);
        assert_eq!(ui.get_side_scrolled(), 104.0);
        assert_eq!(click_foot(), ["p16"]);
        show(0);
        assert_eq!(ui.get_side_scrolled(), 0.0);
        // the wheel, with the current entry where it is
        w.dispatch_event(WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(40.0, 200.0),
            delta_x: 0.0,
            delta_y: -1000.0,
        });
        update_timers_and_animations();
        assert_eq!(ui.get_side_scrolled(), 104.0);
    }

    /// The sidebar, the heading and the tabs for `page`, as the shell sets
    /// them, with a phone that has nothing unsaved.
    fn navigate(
        ui: &SettingsWindow,
        page: PageId,
        st: &crate::maint::pages::State,
        panel_only: bool,
    ) {
        use super::super::pages::{sidebar, tabs};
        let phone = crate::phone::model::State::new();
        let items = sidebar(page, st, &phone, panel_only);
        ui.set_pages(ModelRc::from(Rc::new(VecModel::from(entries(&items)))));
        ui.set_page_at(current(&items));
        let tabs = entries(&tabs(page, &phone));
        ui.set_tabs(ModelRc::from(Rc::new(VecModel::from(tabs))));
        ui.set_heading(page.heading().into());
    }

    /// `rows` in the page, the main buttons of them in the footer, as the
    /// shell puts them.
    fn put(ui: &SettingsWindow, rows: &[Row]) {
        let of = |main: bool| -> ModelRc<Line> {
            let l: Vec<Line> = rows.iter().filter(|r| r.main == main).map(line).collect();
            ModelRc::from(Rc::new(VecModel::from(l)))
        };
        ui.set_lines(of(false));
        ui.set_mains(of(true));
    }

    /// At the smallest size the window can be dragged to, no row runs into
    /// the page's right margin, the last row can be scrolled to, and Close is
    /// there to press, with the longest status too.
    #[test]
    fn the_smallest_window_clips_no_row_and_no_close() {
        use slint::platform::{PointerEventButton, WindowEvent};
        use std::cell::Cell;
        const W: u32 = 640;
        const H: u32 = 420;
        let prefs = shown_prefs(false);
        let long = "Exported Default as a starter. ".repeat(8);
        // the last: every control a row can have, above General's own
        for (page, status, crowd) in [
            (PageId::General, "Saved.", false),
            (PageId::Skin, long.as_str(), false),
            (PageId::Export, "Saved.", false),
            (PageId::Import, "Saved.", false),
            (PageId::Check, "Saved.", false),
            (PageId::History, "Saved.", false),
            (PageId::Setup, "Saved.", false),
            (PageId::General, "Saved.", true),
        ] {
            let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
            paint(&ui, true);
            let st = state_on("smallest", page);
            navigate(&ui, page, &st, false);
            let mut rows = match page {
                PageId::General | PageId::Skin => prefs.rows(page),
                _ => st.rows(),
            };
            if crowd {
                // and a path and a sum, with no space to wrap at
                let path = format!(r"Folder: C:\{}chats", r"Somewhere\".repeat(20));
                let mut folder = row(Kind::Text, "", &path);
                folder.acts = crowded()[0].acts.clone();
                rows.splice(0..0, crowded());
                rows.insert(0, folder);
                let sum = format!("SHA-256: {}", "ab".repeat(32));
                rows.insert(1, row(Kind::Text, "", &sum));
            }
            put(&ui, &rows);
            ui.set_status(status.into());
            let closes = Rc::new(Cell::new(0));
            let c = closes.clone();
            ui.on_close_asked(move || c.set(c.get() + 1));
            // the first picture lays the page out
            let _ = scene::golden::render(&ui, &win, W, H);
            let rgb = scene::golden::render(&ui, &win, W, H);
            let at = |x: u32, y: u32| {
                let i = ((y * W + x) * 3) as usize;
                &rgb[i..i + 3]
            };
            let foot = ui.get_foot_h();
            // the margin is 18 px, the scroll mark in its last 6
            for y in 0..H - foot.ceil() as u32 {
                for x in W - 17..W - 7 {
                    assert_eq!(at(x, y), at(W - 8, 0), "{page:?}: drawn at {x}, {y}");
                }
            }
            // scrolled to its end, the page shows its last row over the 18 px
            // under it
            let position = slint::LogicalPosition::new(400.0, 200.0);
            ui.window().dispatch_event(WindowEvent::PointerScrolled {
                position,
                delta_x: 0.0,
                delta_y: -5000.0,
            });
            slint::platform::update_timers_and_animations();
            let end = scene::golden::render(&ui, &win, W, H);
            let drawn = |rgb: &[u8], from: u32, to: u32| {
                (from..to).any(|y| {
                    let i = ((y * W + 178) * 3) as usize;
                    let row = &rgb[i..i + (W as usize - 178 - 18) * 3];
                    row.chunks(3).any(|p| p != at(W - 8, 0))
                })
            };
            let floor = H - foot.ceil() as u32;
            assert!(drawn(&rgb, 60, 120), "{page:?}: no rows");
            if ui.get_rows_over() > 0.0 {
                assert!(drawn(&end, floor - 40, floor - 17), "{page:?}: the end");
                assert!(!drawn(&end, floor - 16, floor), "{page:?}: past the end");
            }
            let on = slint::LogicalPosition::new(W as f32 - 14.0 - 12.0, H as f32 - foot / 2.0);
            ui.window()
                .dispatch_event(WindowEvent::PointerMoved { position: on });
            for down in [true, false] {
                let (position, button) = (on, PointerEventButton::Left);
                ui.window().dispatch_event(if down {
                    WindowEvent::PointerPressed { position, button }
                } else {
                    WindowEvent::PointerReleased { position, button }
                });
            }
            assert_eq!(closes.get(), 1, "{page:?}: Close");
        }
    }

    // ---- the goldens: the window at the size it opens at -------------------

    /// The window with `page` and its rows in it, as the shell shows it.
    fn golden_page(
        name: &str,
        dark: bool,
        page: PageId,
        st: &crate::maint::pages::State,
        rows: &[Row],
        status: &str,
        panel_only: bool,
    ) -> SettingsWindow {
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        paint(&ui, dark);
        navigate(&ui, page, st, panel_only);
        put(&ui, rows);
        ui.set_status(status.into());
        let rgb = scene::golden::render(&ui, &win, 760, 560);
        scene::golden::check(name, 760, 560, &rgb);
        ui
    }

    /// A Maintenance page.
    fn golden(name: &str, dark: bool, st: &crate::maint::pages::State) {
        let page = PageId::of(st.page);
        golden_page(name, dark, page, st, &st.rows(), &st.status, false);
    }

    /// General or Skin with the overlay up, an installed pack worn and one
    /// that does not load, in a checkout.
    fn golden_prefs(name: &str, dark: bool, page: PageId, panel_only: bool) {
        let prefs = shown_prefs(panel_only);
        golden_prefs_page(name, dark, page, &prefs, panel_only);
    }

    fn golden_prefs_page(
        name: &str,
        dark: bool,
        page: PageId,
        prefs: &Prefs,
        panel_only: bool,
    ) -> SettingsWindow {
        let st = state_on(name, PageId::Export);
        golden_page(
            name,
            dark,
            page,
            &st,
            &prefs.rows(page),
            &prefs.status,
            panel_only,
        )
    }

    fn shown_prefs(panel_only: bool) -> Prefs {
        let pack = |id: &str, name: &str, version: &str| crate::skin::Pack {
            id: id.into(),
            name: name.into(),
            version: version.into(),
            broken: None,
        };
        let mut bad = pack("half-done", "half-done", "");
        bad.broken = Some(crate::skin::SkinError {
            file: "skin.json".into(),
            rule: "not there".into(),
        });
        let mut prefs = Prefs::new(panel_only);
        let face = crate::trayicon::face(&crate::skin::Skin::default()).unwrap();
        let face = std::sync::Arc::new(face);
        prefs.faces.insert("default".into(), face.clone());
        prefs.faces.insert("fox".into(), face);
        crate::settings::prefs::offer_faces(&mut prefs.faces);
        prefs.take(
            Seen {
                overlay: Overlay::On,
                cfg: serde_json::json!({"theme": "dark", "recent": 5,
                    "autoContinue": "ask", "autoContinueCrash": false,
                    "opacity": 0.9, "maxRows": 8, "animations": "on",
                    "panelLines": "off", "hudSize": 150, "characterSize": 100}),
                skin: "fox".into(),
                packs: vec![
                    pack("default", "Default", ""),
                    pack("fox", "Fox", "1.2.0"),
                    bad,
                ],
                demo: true,
                disguised: false,
                vs_unsent: false,
                live: chatq_core::hooklive::Tool::ALL.to_vec(),
            },
            std::time::Instant::now(),
        );
        prefs
    }

    fn golden_device(name: &str, dark: bool, model: &crate::settings::device::Device) {
        let st = state_on(name, PageId::Export);
        let (rows, status) = (model.rows(), &model.status);
        golden_page(name, dark, PageId::Device, &st, &rows, status, false);
    }

    /// Desk device before a pairing, the form filled: the password is masked.
    #[test]
    fn golden_settings_device_pair_dark() {
        let mut d = crate::settings::device::Device::new(false);
        d.edit("dev-code", "123456");
        d.edit("dev-ssid", "home");
        d.edit("dev-pass", "correct-horse-battery");
        golden_device("golden_settings_device_pair_dark", true, &d);
    }

    /// Desk device paired and connected, a pack on its way.
    #[test]
    fn golden_settings_device_dark() {
        let d = crate::settings::device::tests::paired(0);
        golden_device("golden_settings_device_dark", true, &d);
    }

    #[test]
    fn golden_settings_device_light() {
        let d = crate::settings::device::tests::paired(0);
        golden_device("golden_settings_device_light", false, &d);
    }

    #[test]
    fn golden_settings_general_dark() {
        golden_prefs("golden_settings_general_dark", true, PageId::General, false);
    }

    #[test]
    fn golden_settings_general_light() {
        golden_prefs(
            "golden_settings_general_light",
            false,
            PageId::General,
            false,
        );
    }

    #[test]
    fn golden_settings_general_panel_only() {
        golden_prefs(
            "golden_settings_general_panel_only",
            true,
            PageId::General,
            true,
        );
    }

    #[test]
    fn golden_settings_skin_dark() {
        golden_prefs("golden_settings_skin_dark", true, PageId::Skin, false);
    }

    #[test]
    fn golden_settings_skin_light() {
        golden_prefs("golden_settings_skin_light", false, PageId::Skin, false);
    }

    /// The answer to Export pack on the default is the longest the status
    /// line gets: it wraps, all of it, and the footer grows to hold it.
    #[test]
    fn golden_settings_skin_said_dark() {
        let mut prefs = shown_prefs(false);
        let out = serde_json::json!({"outcome": "exported", "from": "default", "starter": true,
            "id": "my-fox", "name": "My Fox", "zip": "C:\\Users\\me\\Desktop\\My Fox.zip"});
        prefs.answered(
            &crate::packs::Op::Export("default".into()),
            Some(0),
            &out.to_string(),
            std::path::Path::new("C:\\Mk5\\data"),
            std::time::Instant::now(),
        );
        assert!(
            prefs.status.ends_with("data\\skins\\my-fox\\."),
            "{}",
            prefs.status
        );
        let ui = golden_prefs_page(
            "golden_settings_skin_said_dark",
            true,
            PageId::Skin,
            &prefs,
            false,
        );
        // three lines do not fit the row's own 44 px
        assert!(ui.get_foot_h() > 44.0, "{}", ui.get_foot_h());
        ui.set_status("Saved.".into());
        assert_eq!(ui.get_foot_h(), 44.0);
    }

    fn state_on(name: &str, page: PageId) -> crate::maint::pages::State {
        let dir = crate::maint::scratch("settings-view", name);
        crate::maint::pages::State::new(
            &crate::settings::Args {
                page: Some(page),
                ..crate::settings::Args::default()
            },
            &dir.join("setup"),
            "default folder",
            None,
            "2026-12-22",
        )
    }

    #[test]
    fn golden_settings_export_dark() {
        use crate::maint::work::{Event, Tag};
        let mut st = state_on("golden-export", PageId::Export);
        let tool = |id: &str| serde_json::json!({"id": id, "source": "winget"});
        let list = ["Git.Git", "GitHub.cli", "Microsoft.PowerShell"].map(tool);
        let line = serde_json::json!({"outcome": "tools", "list": list});
        st.on_event(&Event {
            tag: Tag::Tools,
            line,
        });
        st.tick("tool:Git.Git", true);
        st.tick("tool:Microsoft.PowerShell", true);
        st.edit("tool-args:Microsoft.PowerShell", r"--location C:\pwsh7");
        golden("golden_settings_export_dark", true, &st);
    }

    #[test]
    fn golden_settings_setup_sections_dark() {
        let mut st = state_on("golden-setup", PageId::Setup);
        st.status = "Reading Claude Code's setup...".into();
        golden("golden_settings_setup_sections_dark", true, &st);
    }

    /// Import with a plan of each kind shown: the folder that is not here, the
    /// ticks, the checklists and the folds, the second open.
    #[test]
    fn golden_settings_import_plan_dark() {
        use crate::maint::work::{Event, Tag};
        use serde_json::json;
        let mut st = state_on("golden-import", PageId::Import);
        let file = |group: &str, target: &str| {
            json!({"group": group, "target": target, "action": "replace", "pick": true,
                   "bytes": 2048,
                   "here": {"bytes": 1024, "modified": "2026-12-01T10:00:00Z"},
                   "zip": {"bytes": 2048, "modified": "2026-12-20T10:00:00Z"}})
        };
        let line = json!({"outcome": "plan", "planId": "p", "sha256": "ab".repeat(32),
            "blockers": [], "missing": [{"path": r"C:\old\proj"}],
            "groups": [{"id": "claude/CLAUDE.md", "pick": true},
                       {"id": "claude/skills", "pick": true}],
            "files": [file("claude/CLAUDE.md", r"C:\Users\me\.claude\CLAUDE.md"),
                      file("claude/skills", r"C:\Users\me\.claude\skills\a\SKILL.md")],
            "installs": [
                {"id": "w:Git.Git", "kind": "winget", "what": "Git.Git",
                 "command": "winget install -e --id Git.Git", "pick": true},
                {"id": "w:GitHub.cli", "kind": "winget", "what": "GitHub.cli",
                 "command": "winget install -e --id GitHub.cli", "pick": false}],
            "privacy": [{"id": "p:location", "text": "Location off", "state": "differs",
                         "pick": true}]});
        let earlier = json!({"outcome": "earlier", "list": [
            {"name": "import-20261211-101500", "made": "2026-12-11T10:15:00Z",
             "source": "Chat-Manager-setup-2026-12-11.zip", "undone": false}]});
        for (tag, line) in [(Tag::ImportPlan, line), (Tag::Earlier, earlier)] {
            st.on_event(&Event { tag, line });
        }
        st.press("fold:earlier");
        let rows = st.rows();
        let from = rows
            .iter()
            .position(|r| r.id == crate::maint::pages::IMPORT_PART)
            .unwrap();
        // the Import part alone, as the word import lands on it
        let rows: Vec<Row> = rows
            .iter()
            .enumerate()
            .filter(|(i, r)| *i >= from || r.main)
            .map(|(_, r)| r.clone())
            .collect();
        golden_page(
            "golden_settings_import_plan_dark",
            true,
            PageId::Import,
            &st,
            &rows,
            "",
            false,
        );
    }

    /// Check as it opens: the table, one row not as chosen, one unticked.
    #[test]
    fn golden_settings_check_dark() {
        use crate::maint::work::{Event, Tag};
        use serde_json::json;
        let mut st = state_on("golden-check-table", PageId::Check);
        let row = |id: &str, state: &str, now: &str, wanted: &str| {
            json!({"id": id, "text": id, "state": state, "now": now, "wanted": wanted,
                   "apply": true})
        };
        for id in ["diagnostic-data", "tailored-experiences", "advertising-id"] {
            st.tick(&format!("chk:{id}"), true);
        }
        let items = json!([
            row(
                "diagnostic-data",
                "as chosen",
                "AllowTelemetry = 0",
                "AllowTelemetry = 0"
            ),
            row(
                "tailored-experiences",
                "as chosen",
                "Enabled = 0",
                "Enabled = 0"
            ),
            row("advertising-id", "differs", "Enabled = 1", "Enabled = 0"),
        ]);
        st.on_event(&Event {
            tag: Tag::CheckRun,
            line: json!({"outcome": "checked", "items": items}),
        });
        golden("golden_settings_check_dark", true, &st);
    }

    /// Check with a row of each state and its plan shown.
    #[test]
    fn golden_settings_check_plan_light() {
        use crate::maint::work::{Event, Tag};
        use serde_json::json;
        let mut st = state_on("golden-check", PageId::Check);
        let row = |id: &str, text: &str, state: &str, now: &str| {
            json!({"id": id, "text": text, "scope": "user", "chosen": true, "state": state,
                   "now": now, "wanted": "Enabled = 0", "apply": state != "as chosen"})
        };
        let items = json!([
            row(
                "advertising-id",
                "No advertising ID",
                "differs",
                "Enabled = 1"
            ),
            row(
                "location",
                "Location off for apps, not synced",
                "as chosen",
                "Enabled = 0"
            ),
            // the two words a mark says under Now
            // (the hook's own row has no Apply)
            json!({"id": "chatq-ask", "text": "The question hook", "state": "absent",
                   "now": "not installed", "wanted": "installed", "apply": false}),
            row("other", "Another tool", "as chosen", "installed"),
        ]);
        let plan = json!([{"id": "advertising-id", "text": "No advertising ID",
            "action": "write", "now": "Enabled = 1", "wanted": "Enabled = 0", "files": []}]);
        for (tag, line) in [
            (Tag::CheckRun, json!({"outcome": "checked", "items": items})),
            (
                Tag::ApplyPlan,
                json!({"outcome": "plan", "planId": "p1", "writes": 1,
                       "asksWindows": false, "rows": plan}),
            ),
        ] {
            st.on_event(&Event { tag, line });
        }
        // the rows ticked and the plan alone: with the whole table over it the
        // plan is under the fold
        for id in ["advertising-id", "location"] {
            st.export.privacy.insert(id.to_string());
        }
        let mut rows = st.rows();
        rows.retain(|r| r.kind != Kind::Cells || r.on);
        let (name, page) = ("golden_settings_check_plan_light", PageId::Check);
        golden_page(name, false, page, &st, &rows, &st.status, false);
    }

    /// The marks of an import's result and an Apply's, the arrows of a plan,
    /// and a counted step's bar in the footer.
    #[test]
    fn golden_settings_results_dark() {
        use crate::maint::work::{Event, Tag};
        use serde_json::json;
        let mut st = state_on("golden-results", PageId::Import);
        let plan = json!({"outcome": "plan", "planId": "p", "blockers": [], "missing": [],
            "groups": [], "files": [], "installs": [], "privacy": [],
            "maps": [{"key": "C--Users-me-proj", "to": r"D:\work\proj", "by": "name"}],
            "chatManager": {"installed": true, "keys": [
                {"key": "theme", "here": "dark", "zip": "light", "pick": false}]}});
        let done = json!({"outcome": "imported", "privacy": [], "failed": [],
            "notes": [], "todo": [],
            "files": {"new": 3, "replace": 1, "merge": 2, "kept": 41}});
        for (tag, line) in [(Tag::ImportPlan, plan), (Tag::ImportRun, done)] {
            st.on_event(&Event { tag, line });
        }
        st.on_event(&Event {
            tag: Tag::ExportPlan,
            line: json!({"kind": "step", "step": "zip", "item": "claude/skills",
                         "done": 5, "of": 8}),
        });
        let mut rows = st.rows();
        let from = rows
            .iter()
            .position(|r| r.text == "What the import would write")
            .unwrap();
        let mut check = state_on("golden-results-check", PageId::Check);
        check.on_event(&Event {
            tag: Tag::ApplyRun,
            line: json!({"outcome": "partly", "items": [
                {"id": "advertising-id", "ok": true},
                {"id": "location", "ok": false, "why": "not applied (UAC declined)"}],
                "failed": [], "backup": r"C:\t\data\backups\apply-1"}),
        });
        let applied = check.rows();
        let at = applied
            .iter()
            .position(|r| r.text == "Applied, partly")
            .unwrap();
        rows = rows.split_off(from);
        rows.extend(applied[at..].iter().cloned());
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        paint(&ui, true);
        navigate(&ui, PageId::Import, &st, false);
        put(&ui, &rows);
        ui.set_status(st.status.as_str().into());
        let step = st.progress().unwrap();
        ui.set_progress_words(step.words.as_str().into());
        ui.set_progress_at(i32::from(step.percent));
        ui.show().unwrap();
        let _ = scene::golden::render(&ui, &win, 760, 560);
        let rgb = scene::golden::render(&ui, &win, 760, 560);
        scene::golden::check("golden_settings_results_dark", 760, 560, &rgb);
    }

    /// A setup section with a row of each state.
    #[test]
    fn golden_settings_setup_states_dark() {
        use crate::maint::work::{Event, Tag};
        use serde_json::json;
        let mut st = state_on("golden-setup-states", PageId::Setup);
        let row = |name: &str, detail: &str, scope: &str, state: &str| {
            json!({"name": name, "detail": detail, "scope": scope, "state": state,
                   "from": "", "note": ""})
        };
        let mut off = row("lint@market", "disabled", "user", "off");
        off["switch"] = json!({"kind": "plugin", "name": "lint@market", "on": false});
        st.on_event(&Event {
            tag: Tag::SetupView,
            line: json!({"outcome": "view", "section": "plugins", "project": null,
            "header": [], "notes": [], "rows": [
                row("chatq-ask@chatq", "enabled; installed 1.2.0", "user", "in effect"),
                off,
                row("a@market", "enabled", "user", "overridden by local"),
                row("PreToolUse", "guard.py", "user", "silenced by policy"),
                row("Bash(rm)", "", "managed", "deny wins"),
            ]}),
        });
        let rows = st.rows();
        let from = rows.iter().position(|r| r.kind == Kind::Head).unwrap();
        golden_page(
            "golden_settings_setup_states_dark",
            true,
            PageId::Setup,
            &st,
            &rows[from..],
            "",
            false,
        );
    }

    #[test]
    fn golden_settings_history_dark() {
        use crate::maint::work::{Event, Tag};
        use serde_json::json;
        let mut st = state_on("golden-history", PageId::History);
        let chat = |id: &str, title: &str, state: &str| {
            json!({"provider": "claude", "id": id, "key": "c---app", "cwd": r"C:\work\app",
                   "title": title, "bytes": 4096, "modified": "2026-12-10T10:00:00Z",
                   "state": state})
        };
        let line = json!({"outcome": "listed", "dir": r"E:\Backups\chats", "daily": true,
            "fileHistory": false, "lastPass": "2026-12-11T11:00:00Z", "kept": [],
            "chats": [chat("a", "Old one", "in Claude"),
                      chat("b", "Lost one", "only in the backup"),
                      chat("c", "Cut one", "shorter in Claude"),
                      chat("d", "Odd one", "not restorable: a bad name in backup.json")],
            "last": {"at": "2026-12-11T11:00:00Z", "dir": r"E:\Backups\chats",
                     "outcome": "backedUp", "copied": 3, "bytes": 2048}});
        st.on_event(&Event {
            tag: Tag::HistoryList,
            line,
        });
        golden("golden_settings_history_dark", true, &st);
    }
}
