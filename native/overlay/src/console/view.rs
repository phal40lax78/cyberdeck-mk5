// The console's window (docs/console-slint-spec.md 3.6, 5.2), Slint's own
// elements (D11): the search box, one list - the queue under its
// projects' headings, and under it what the search finds - and the status line.
// The job picked comes up in a box that floats over the list's
// foot: its top line, its text (a waiting job's prompt, or a message to the
// chat), its details. The form
// for a new chat (3.6, K30 to K38: the folder, the prompt, the When, Mode and
// Model dropdowns, the hint, the preview and Send) comes up in the same place
// and is wired by compose.rs; Send's act is send.rs's. While
// the folder dialog is up `modal` is true and the window takes no key or click.
//
// The window has no frame (D19) and no header: it is the panel's column, its
// outer edge resized through sys.rs's hit test, its height the panel's but
// for what a box needs (`need-h`, window.rs). The colours are the kit's `Pal`
// global and the console's own `Status` (the state colours), both set from
// [look::look](native/overlay/src/look.rs) by [paint]. The focus ring, the
// chips, buttons, boxes, dropdowns and icons are the kit's
// (kit/widgets.slint), at the console's metrics.
//
// Every press goes through `press(id)`, which the element's `TouchArea` calls
// and a drive line's `click <id>` calls too, so the test takes the same path
// into the console's code the pointer does.

use slint::Color;

use crate::look::Look;

slint::slint! {
    import { ListView } from "std-widgets.slint";
    import { Tipped } from "../kit/tipped.slint";
    import { DdRow } from "../kit/dropdown.slint";
    import { Pal } from "../kit/pal.slint";
    import { Button, Chip, Field, FocusRing, Icons, Pick } from "../kit/widgets.slint";

    // a row of a dropdown's list (the new chat's form's and the details'): its
    // words, tooltip and state; the globals Rust paints and reads
    export { DdRow, Icons, Pal }

    // the console's own colours beside the kit's `Pal`: the project's and the
    // state colours a tile and its words are drawn in (look.rs names)
    export global Status {
        // rgb() for the cyan: `#5ef6ff` reads to Rust's tokenizer as a number
        // with an exponent, inside the macro
        in property <color> project: rgb(94, 246, 255);
        in property <color> waiting: rgb(240, 181, 55);
        in property <color> busy: rgb(29, 237, 131);
        in property <color> running: rgb(78, 161, 255);
        in property <color> idle: rgb(110, 114, 131);
        in property <color> queued: rgb(180, 140, 255);
        in property <color> cutoff: rgb(247, 80, 73);
        in property <color> recent: rgb(110, 105, 124);
        // a status or a tone by its name, as Get-ChatOverlayBrush takes it;
        // a name it does not know is dim
        public pure function tone(n: string) -> color {
            if (n == "waiting" || n == "needs-input" || n == "warn") { return Status.waiting; }
            if (n == "text") { return Pal.text; }
            if (n == "busy") { return Status.busy; }
            if (n == "running") { return Status.running; }
            if (n == "idle") { return Status.idle; }
            if (n == "queued") { return Status.queued; }
            if (n == "cutoff") { return Status.cutoff; }
            if (n == "recent" || n == "faint") { return Pal.faint; }
            if (n == "error") { return Pal.error; }
            return Pal.dim;
        }
    }

    // the tooltips of the window's own controls (tips.rs sets them, K54); a
    // line's own come in its row
    export global Tips {
        in property <string> search;
        in property <string> prompt;
        in property <string> folder;
        in property <string> send;
        in property <string> plus;
        in property <string> newin;
        in property <string> plane-now;
        in property <string> plane-write;
        in property <string> pencil;
        in property <string> browse;
        in property <string> name;
        in property <string> whenbox;
        in property <string> edit;
        in property <string> edit-write;
        in property <string> queuetask;
        in property <string> notask;
    }

    // one choice of a dropdown as compose.rs and details.rs word it (their `Dd`
    // makes the `DdRow`s): `value` is what a press gives the row's id ("" for
    // the default), `on` the one in force
    export struct Opt {
        label: string,
        value: string,
        tip: string,
        on: bool,
    }

    // a recent folder's chip: the folder's last part, and where it is
    export struct FolderChip {
        label: string,
        path: string,
    }

    // a staged file's chip (stage.rs): `key` is what its x gives the id,
    // `label` the name, size and `copying` or why it failed
    export struct StageChip {
        key: string,
        label: string,
        error: bool,
        tip: string,
    }

    // a rectangle of the window, logical pixels: where a control is, for the
    // drag rule and for a test that points at it
    export struct Zone { x: length, y: length, w: length, h: length }

    // one line of the chat list (chats.rs): `kind` is head, chat, recent or
    // empty; `tone` and `status` are names Status.tone takes
    export struct ChatRow {
        key: string,
        kind: string,
        title: string,
        project: string,
        words: string,
        tone: string,
        // `words` as a mark and a short figure (chats.rs); no mark, the words
        mark: string,
        short: string,
        clock: string,
        status: string,
        unread: bool,
        // the line's buttons by their words, "" for none (chats.rs); a
        // header's Continue all and Leave them
        go-label: string,
        open-label: string,
        head-all: bool,
        head-leave: bool,
        // the buttons' tooltips, "" for none (K54): Continue's or Don't
        // continue's, Open's or Watch's, a header's Continue all
        // and Leave them
        go-tip: string,
        open-tip: string,
        all-tip: string,
        leave-tip: string,
        // the line the keys stand on while the list has them (K55)
        cursor: bool,
    }

    // one line of the queue (queue.rs): a project's heading (`head`, its name
    // the title and `bare` with no row under it), a chat cut off,
    // a VS Code task (its `seq` says "task"), a job, or "nothing queued"
    // (`empty`);
    // `tone` is a name Status.tone takes
    export struct QueueRow {
        id: string,
        seq: string,
        title: string,
        first: string,
        words: string,
        tone: string,
        // `words` as a mark and a figure, and whether the job starts a chat
        mark: string,
        short: string,
        fresh: bool,
        selected: bool,
        empty: bool,
        cursor: bool,
        // the bin's words, "" for a job with none, and its tooltip
        del-label: string,
        del-tip: string,
        head: bool,
        bare: bool,
        // a heading's folder, which its + starts a chat in, and whether a
        // window of VS Code is on it, whose tasks the + can queue
        cwd: string,
        window: bool,
        // a cut-off chat's: Continue or Don't continue, Open or
        // Watch, "" for none, and their tooltips
        cut: bool,
        go-label: string,
        go-tip: string,
        open-label: string,
        open-tip: string,
    }

    // a button of the box: no label, none; `id` is what `act` is
    // given; `off` is drawn dim and takes no click; `tip` is its tooltip, ""
    // for none
    export struct JobBtn {
        label: string,
        id: string,
        off: bool,
        tip: string,
        // the mark drawn for the label (`Icons.named`), "" for the words
        icon: string,
    }

    // the box's top line (details.rs `Head`): the job's number, its title,
    // where it stands and in which tone, and the bin, no label for none
    export struct BoxHead {
        seq: string,
        title: string,
        words: string,
        tone: string,
        mark: string,
        short: string,
        bin: JobBtn,
    }

    // a dropdown of a line: the mark that stands for its label, the label and
    // its box's width; no label, none
    export struct DdAt {
        mark: string,
        label: string,
        width: float,
    }

    // one line of the details (details.rs): text in a tone and size, or,
    // with a b1, a line of up to three buttons, or - `chips` - up to three
    // dropdowns, their lists the window's `run-*` of `slot` (1 to 3) and the
    // slots after it (a model in the row would be a new one on every redraw,
    // which would shut a list that is open). Every line is one height.
    export struct DetailRow {
        text: string,
        tone: string,
        size: float,
        bold: bool,
        whole: bool,
        chips: bool,
        slot: int,
        // before the text a mark or a dot in a tone, at the right end words
        // and their mark, and what the pointer's rest says
        mark: string,
        dot: string,
        right: string,
        right-mark: string,
        tip: string,
        d1: DdAt,
        d2: DdAt,
        d3: DdAt,
        b1: JobBtn,
        b2: JobBtn,
        b3: JobBtn,
    }

    // a list's own marks: one continued, all of them, and left as they are;
    // and the pencil and the paper plane, the ones a card's own message box
    // has (card/compose.rs `PENCIL` and `PLANE`), the pencil in a viewbox 9.2
    // square, the plane in one 21 by 18
    global Marks {
        out property <string> pencil: "M 0 9.2 L 0.8 6 L 6.8 0 L 9.2 2.4 L 3.2 8.4 Z M 5.2 1.6 L 7.6 4";
        out property <string> plane: "M 0 18 L 21 9 L 0 0 L 0 7 L 15 9 L 0 11 Z";
        out property <string> one: "M 2 1.2 L 8.6 5 L 2 8.8 Z";
        out property <string> all: "M 1 1.2 L 7 5 L 1 8.8 Z M 8 1.2 L 14 5 L 8 8.8 Z";
        out property <string> leave: "M 1.5 1.5 L 8.5 8.5 M 8.5 1.5 L 1.5 8.5";
    }

    // The bin of a Delete or a Remove: a bin removes something and asks first,
    // so it is the button's whole face at rest and, once asked (`hot`), a
    // small "sure?" grows beside it inside the button. It grows leftward, away
    // from the right-aligned strip the bin ends, so the bin stays under the
    // pointer for the second click.
    // Deferred: DEFERRED.md "Gestures in place of the bin's ask"
    component BinFace inherits Rectangle {
        in property <bool> hot;
        // the width the button needs: the bin's box, and the word beside it
        out property <length> need: root.hot ? sure-text.preferred-width + 6px + 18px : 18px;
        sure-text := Text {
            visible: root.hot;
            x: 5px;
            height: parent.height;
            text: "sure?";
            color: Pal.error;
            font-size: 10.5px;
            vertical-alignment: center;
        }
        Path {
            x: parent.width - 16px;
            y: (parent.height - 14px) / 2;
            width: 14px;
            height: 14px;
            viewbox-width: 10;
            viewbox-height: 10;
            commands: Icons.bin;
            stroke: root.hot ? Pal.error : Pal.text;
            stroke-width: 1.3px;
            stroke-line-cap: round;
            stroke-line-join: round;
            fill: transparent;
        }
    }

    // a small button on a line of the list: Continue, Open, Delete and, in a
    // header, Continue all and Leave them. `hot` is the Delete that asks
    // "sure?". `bin` draws the Delete as a bin, `icon` the Continues and what
    // takes them away (their words stay what the model and the drive know them
    // by, and the tip says them).
    component RowButton inherits Tipped {
        in property <string> label;
        in property <bool> hot;
        in property <bool> bin;
        // Path commands in a viewbox `icon-w` by 10; a play mark is filled
        in property <string> icon;
        in property <float> icon-w: 10;
        in property <bool> icon-filled;
        callback clicked();
        height: 18px;
        width: root.bin ? bin-face.need : root.icon != "" ? root.icon-w * 1px + 12px : label-text.preferred-width + 12px;
        border-radius: 3px;
        border-width: 1px;
        border-color: root.hot ? Pal.error : Pal.edge;
        background: Pal.panel;
        Rectangle {
            background: area.has-hover ? Pal.hover : transparent;
        }
        label-text := Text {
            visible: !root.bin && root.icon == "";
            text: root.label;
            color: root.hot ? Pal.error : Pal.text;
            font-size: 11px;
            horizontal-alignment: center;
            vertical-alignment: center;
        }
        if root.icon != "" : Path {
            x: 6px;
            y: (parent.height - 10px) / 2;
            width: root.icon-w * 1px;
            height: 10px;
            viewbox-width: root.icon-w;
            viewbox-height: 10;
            commands: root.icon;
            stroke: Pal.text;
            stroke-width: 1.2px;
            stroke-line-cap: round;
            stroke-line-join: round;
            fill: root.icon-filled ? Pal.text : transparent;
        }
        bin-face := BinFace {
            visible: root.bin;
            hot: root.hot;
        }
        area := TouchArea {
            mouse-cursor: pointer;
            clicked => { root.clicked(); }
        }
    }

    // a mark of `Icons` in the 11 px a line's text has
    component Sign inherits Path {
        in property <string> mark;
        width: 11px;
        height: 11px;
        viewbox-width: 10;
        viewbox-height: 10;
        commands: Icons.named(root.mark);
        stroke-width: 1.2px;
        stroke-line-cap: round;
        stroke-line-join: round;
        fill: transparent;
    }

    // Where a row stands, at its right end: the state's mark and a short figure
    // in the state's tone, the whole words its tooltip. A state with no mark
    // says its words.
    component Stands inherits Tipped {
        in property <string> mark;
        in property <string> short;
        in property <string> words;
        in property <color> tone;
        in property <length> font-size: 11px;
        // what it takes of a line with room for all of it
        out property <length> want: label.preferred-width + (root.mark == "" ? 0px : root.short == "" ? 11px : 15px);
        tip: root.words;
        if root.mark != "" : Sign {
            x: 0px;
            y: (parent.height - self.height) / 2;
            mark: root.mark;
            stroke: root.tone;
        }
        label := Text {
            x: root.mark == "" ? 0px : 15px;
            width: max(0px, parent.width - self.x);
            height: parent.height;
            text: root.mark == "" ? root.words : root.short;
            color: root.tone;
            font-size: root.font-size;
            vertical-alignment: center;
            overflow: elide;
        }
    }

    // A line of the list as New-ChatConsoleChatItem draws it: the tile (where
    // the chat runs is not drawn yet - its clock, in its state's colour) or,
    // for a Recent chat, a faint dot; project and title; the unread dot and
    // what the state says at the right. Every line of
    // a kind is one height, which is what lets the list draw only those in
    // view. A chat's buttons come up under the pointer, at the line's right
    // end, its words moving left of them so their tooltip stays in reach: the
    // line has no room for them at rest, and the pick is what a click anywhere
    // else on it does. A header's are always there.
    // `act` carries the button's id, <what>:<line's key> (acts.rs).
    component ChatLine inherits Rectangle {
        in property <ChatRow> r;
        // the list has the keys: the line they stand on is outlined (K55)
        in property <bool> focused;
        callback pick(string);
        callback act(string);
        // a button of the line, by its name (go, open, leave, all),
        // where it is and the tip it holds; and the pointer leaving the
        // line, whose buttons go with it
        callback seen(string, length, length, length, length, string);
        callback gone();
        // the pointer is on the line and it has buttons to show
        property <bool> strip: area.has-hover && (r.go-label != "" || r.open-label != "");
        height: r.kind == "head" ? 26px : r.kind == "empty" ? 28px : 24px;
        border-radius: 4px;
        border-width: (root.focused && r.cursor) ? 1px : 0px;
        border-color: Pal.accent;
        background: (area.has-hover && (r.kind == "chat" || r.kind == "recent")) ? Pal.hover : transparent;
        if r.kind == "head" : HorizontalLayout {
            padding-left: 4px;
            padding-right: 4px;
            spacing: 6px;
            Text {
                text: r.title;
                color: Pal.dim;
                font-size: 11.5px;
                font-weight: 700;
                vertical-alignment: center;
                overflow: elide;
                horizontal-stretch: 1;
            }
            if r.head-leave : VerticalLayout {
                alignment: center;
                RowButton {
                    label: "Leave them";
                    icon: Marks.leave;
                    tip: r.leave-tip;
                    seen(x, y, w, h, t) => { root.seen("leave", x, y, w, h, t); }
                    clicked => { root.act("leave"); }
                }
            }
            if r.head-all : VerticalLayout {
                alignment: center;
                RowButton {
                    label: "Continue all";
                    icon: Marks.all;
                    icon-w: 15;
                    icon-filled: true;
                    tip: r.all-tip;
                    seen(x, y, w, h, t) => { root.seen("all", x, y, w, h, t); }
                    clicked => { root.act("continue-all"); }
                }
            }
        }
        if r.kind == "empty" : Text {
            x: 4px;
            width: parent.width - 8px;
            text: r.title;
            color: Pal.faint;
            font-size: 12px;
            vertical-alignment: center;
        }
        area := TouchArea {
            enabled: r.kind == "chat" || r.kind == "recent";
            mouse-cursor: pointer;
            clicked => { root.pick(r.key); }
            changed has-hover => { if (!self.has-hover) { root.gone(); } }
            if r.kind == "chat" || r.kind == "recent" : Rectangle {
                HorizontalLayout {
                    padding-left: 7px;
                    padding-right: root.strip ? bar.width + 4px : 6px;
                    spacing: 8px;
                    if r.kind == "chat" : VerticalLayout {
                        alignment: center;
                        Rectangle {
                            width: 40px;
                            height: 16px;
                            border-radius: 3px;
                            background: Status.tone(r.status);
                            Text {
                                text: r.clock;
                                color: Pal.on-accent;
                                font-size: 10px;
                                font-weight: 700;
                                horizontal-alignment: center;
                                vertical-alignment: center;
                            }
                        }
                    }
                    if r.kind == "recent" : VerticalLayout {
                        alignment: center;
                        Rectangle {
                            width: 8px;
                            height: 8px;
                            border-radius: 4px;
                            background: Status.tone("recent");
                        }
                    }
                    if r.project != "" : Text {
                        text: r.project;
                        color: Status.project;
                        font-size: 12px;
                        font-weight: 700;
                        vertical-alignment: center;
                        overflow: elide;
                        max-width: 90px;
                    }
                    Text {
                        text: r.title;
                        color: r.kind == "recent" ? Pal.dim : Pal.text;
                        font-size: 12px;
                        vertical-alignment: center;
                        overflow: elide;
                        horizontal-stretch: 1;
                    }
                    if r.unread : VerticalLayout {
                        alignment: center;
                        Rectangle {
                            width: 7px;
                            height: 7px;
                            border-radius: 3.5px;
                            background: Pal.accent;
                        }
                    }
                    if r.words != "" : Stands {
                        mark: r.mark;
                        short: r.short;
                        words: r.words;
                        tone: Status.tone(r.tone);
                        width: min(self.want, 110px, root.width * 0.3);
                    }
                }
            }
            // inside the area, so the pointer over a button is still over the line
            VerticalLayout {
                alignment: center;
                HorizontalLayout {
                    alignment: end;
                    // as wide as the buttons it shows, none without them
                    bar := Rectangle {
                        background: Pal.panel;
                        HorizontalLayout {
                            padding-left: root.strip ? 6px : 0px;
                            padding-right: root.strip ? 4px : 0px;
                            spacing: 3px;
                            if root.strip && r.go-label != "" : RowButton {
                                label: r.go-label;
                                tip: r.go-tip;
                                icon: r.go-label == "Continue" ? Marks.one : Marks.leave;
                                icon-filled: r.go-label == "Continue";
                                seen(x, y, w, h, t) => { root.seen("go", x, y, w, h, t); }
                                clicked => { root.act((r.go-label == "Continue" ? "continue:" : "dont:") + r.key); }
                            }
                            if root.strip && r.open-label != "" : RowButton {
                                label: r.open-label;
                                tip: r.open-tip;
                                seen(x, y, w, h, t) => { root.seen("open", x, y, w, h, t); }
                                clicked => { root.act("open:" + r.key); }
                            }
                        }
                    }
                }
            }
        }
    }

    // a button of the details, as RowButton but for one that is off, and for
    // one that stays in (`on`)
    component JobButton inherits Tipped {
        in property <string> label;
        in property <bool> off;
        in property <bool> on;
        // a mark drawn for the label, "" for the words
        in property <string> icon;
        callback clicked();
        height: 18px;
        width: root.icon != "" ? 24px : label-text.preferred-width + 12px;
        border-radius: 3px;
        border-width: 1px;
        border-color: root.on ? Pal.accent : Pal.edge;
        background: root.on ? Pal.select : Pal.panel;
        opacity: root.off ? 0.45 : 1.0;
        Rectangle {
            background: (area.has-hover && !root.off) ? Pal.hover : transparent;
        }
        label-text := Text {
            visible: root.icon == "";
            text: root.label;
            color: Pal.text;
            font-size: 11px;
            horizontal-alignment: center;
            vertical-alignment: center;
        }
        if root.icon != "" : Sign {
            x: (parent.width - self.width) / 2;
            y: (parent.height - self.height) / 2;
            mark: root.icon;
            stroke: Pal.text;
        }
        area := TouchArea {
            enabled: !root.off;
            mouse-cursor: pointer;
            clicked => { root.clicked(); }
        }
    }

    // The paper plane, filled, or the pencil, a stroke: in the middle of the
    // button it is in.
    component MarkIcon inherits Path {
        in property <string> mark;
        in property <float> mark-w;
        in property <float> mark-h;
        in property <bool> solid;
        width: root.solid ? 14px : 11px;
        height: self.width * root.mark-h / root.mark-w;
        viewbox-width: root.mark-w;
        viewbox-height: root.mark-h;
        commands: root.mark;
        stroke: root.solid ? transparent : Pal.text;
        stroke-width: 1.3px;
        stroke-line-cap: round;
        stroke-line-join: round;
        fill: root.solid ? Pal.on-fill : transparent;
    }

    // a button beside the box's text, a mark alone: the pencil, and the paper
    // plane on the accent's fill
    component MarkButton inherits Tipped {
        in property <string> mark;
        in property <float> mark-w;
        in property <float> mark-h;
        in property <bool> primary;
        callback clicked();
        width: 28px;
        height: 24px;
        border-radius: 4px;
        border-width: 1px;
        border-color: root.primary ? Pal.fill : Pal.edge;
        background: root.primary ? Pal.fill : area.has-hover ? Pal.hover : transparent;
        MarkIcon {
            mark: root.mark;
            mark-w: root.mark-w;
            mark-h: root.mark-h;
            solid: root.primary;
        }
        area := TouchArea {
            mouse-cursor: pointer;
            clicked => { root.clicked(); }
        }
    }

    // The + of a heading, where a panel's divider has its own: bare, and lit
    // under the pointer.
    component HeadPlus inherits Tipped {
        callback clicked();
        width: 18px;
        height: 18px;
        border-radius: 3px;
        background: area.has-hover ? Pal.hover : transparent;
        for v in [true, false] : Rectangle {
            x: (parent.width - self.width) / 2;
            y: (parent.height - self.height) / 2;
            width: v ? 1px : 9px;
            height: v ? 9px : 1px;
            background: area.has-hover ? Pal.text : Pal.faint;
        }
        area := TouchArea {
            mouse-cursor: pointer;
            clicked => { root.clicked(); }
        }
    }

    // A job of the queue as the console's list draws it: "#7", a plus for a new
    // chat, its title, the first line of its prompt, and at the right where it
    // stands, a mark and a figure in that state's colour with the words their
    // tooltip. The picked one is on the selection's wash. A chat cut
    // off is a line of it too, with no number. A project's heading is the
    // panel's divider: the name faint, a hairline to the right end, and a +
    // there, always, which opens the window's `head-menu`.
    // A line's buttons - a job's bin, a chat's Continue, Open and bin - come up
    // under the pointer at the right end, its words moving left of them, and
    // stay while the bin asks "sure?" (the Delete key asks with no pointer
    // there); a click on one picks nothing.
    component QueueLine inherits Rectangle {
        in property <QueueRow> r;
        // the list has the keys: the line they stand on is outlined (K55)
        in property <bool> focused;
        callback pick(string);
        callback act(string);
        // a heading's + clicked: the right end and the foot of it
        callback plus(length, length);
        // a cut-off chat's buttons, as ChatLine says them
        callback seen(string, length, length, length, length, string);
        callback gone();
        property <bool> strip: r.del-label == "sure?" || (area.has-hover && (r.del-label != "" || r.go-label != "" || r.open-label != ""));
        height: 22px;
        border-radius: 4px;
        border-width: (root.focused && r.cursor) ? 1px : 0px;
        border-color: Pal.accent;
        background: r.selected ? Pal.select : (area.has-hover && !r.empty && !r.head) ? Pal.hover : transparent;
        if r.empty || r.head : Rectangle {
            property <bool> plus: r.empty || r.cwd != "";
            name-t := Text {
                x: 6px;
                width: min(self.preferred-width, parent.width - 12px - 24px);
                height: parent.height;
                text: r.title;
                color: Pal.faint;
                font-size: r.empty ? 12px : 11px;
                vertical-alignment: center;
                overflow: elide;
            }
            if r.head : Rectangle {
                x: name-t.x + name-t.width + 6px;
                y: 11px;
                width: max(12px, parent.width - 6px - (plus ? 18px : 0px) - self.x);
                height: 1px;
                background: Pal.edge;
            }
            if plus : HeadPlus {
                x: parent.width - 6px - 16px;
                y: 2px;
                // two folders of one name are told apart by the path
                tip: r.empty ? Tips.newin : Tips.plus + "\n" + r.cwd;
                seen(x, y, w, h, t) => { root.seen("plus", x, y, w, h, t); }
                clicked => { root.plus(self.absolute-position.x + self.width, self.absolute-position.y + self.height); }
            }
        }
        area := TouchArea {
            enabled: !r.empty && !r.head;
            visible: !r.empty && !r.head;
            mouse-cursor: pointer;
            clicked => { root.pick(r.id); }
            changed has-hover => { if (!self.has-hover) { root.gone(); } }
            // placed by hand: the words at the right have what the title does not
            // need, and 40% of the line where both run long; the title what is
            // left, the prompt's first line what the title leaves
            if !r.empty && !r.head : Rectangle {
                seq-t := Text {
                    x: 6px;
                    height: parent.height;
                    text: r.seq;
                    color: Pal.faint;
                    font-size: 12px;
                    vertical-alignment: center;
                }
                if r.fresh : Tipped {
                    x: 50px;
                    width: 11px;
                    tip: "new";
                    Sign {
                        y: (parent.height - self.height) / 2;
                        mark: "plus";
                        stroke: Pal.dim;
                    }
                }
                words-t := Stands {
                    // from the line's end, past the buttons while they are there
                    property <length> end: root.strip ? bar.width + 4px : 6px;
                    width: max(0px, min(self.want, max((parent.width - 12px) * 0.4, parent.width - 14px - title-t.x - title-t.preferred-width), parent.width - 58px - self.end));
                    x: parent.width - self.end - self.width;
                    mark: r.mark;
                    short: r.short;
                    words: r.words;
                    tone: Status.tone(r.tone);
                }
                title-t := Text {
                    x: r.fresh ? 65px : 50px;
                    width: min(self.preferred-width, max(0px, words-t.x - 8px - self.x));
                    height: parent.height;
                    text: r.title;
                    color: Pal.text;
                    font-size: 12px;
                    vertical-alignment: center;
                    overflow: elide;
                }
                first-t := Text {
                    x: title-t.x + title-t.width + 8px;
                    width: max(0px, words-t.x - 8px - self.x);
                    height: parent.height;
                    visible: self.width > 24px;
                    text: r.first;
                    color: Pal.dim;
                    font-size: 11.5px;
                    vertical-alignment: center;
                    overflow: elide;
                }
            }
            // inside the area, so the pointer over a button is still over the line
            VerticalLayout {
                alignment: center;
                HorizontalLayout {
                    alignment: end;
                    // as wide as the buttons it shows, none without them
                    bar := Rectangle {
                        background: Pal.panel;
                        HorizontalLayout {
                            padding-left: root.strip ? 6px : 0px;
                            padding-right: root.strip ? 4px : 0px;
                            spacing: 3px;
                            if root.strip && r.go-label != "" : RowButton {
                                label: r.go-label;
                                tip: r.go-tip;
                                icon: r.go-label == "Continue" ? Marks.one : Marks.leave;
                                icon-filled: r.go-label == "Continue";
                                seen(x, y, w, h, t) => { root.seen("go", x, y, w, h, t); }
                                clicked => { root.act((r.go-label == "Continue" ? "continue:" : "dont:") + r.id); }
                            }
                            if root.strip && r.open-label != "" : RowButton {
                                label: r.open-label;
                                tip: r.open-tip;
                                seen(x, y, w, h, t) => { root.seen("open", x, y, w, h, t); }
                                clicked => { root.act("open:" + r.id); }
                            }
                            if root.strip && r.del-label != "" : RowButton {
                                label: r.del-label;
                                tip: r.del-tip;
                                bin: true;
                                hot: r.del-label == "sure?";
                                seen(x, y, w, h, t) => { root.seen("del", x, y, w, h, t); }
                                clicked => { root.act("remove:" + r.id); }
                            }
                        }
                    }
                }
            }
        }
    }

    // one dropdown of a line: the mark that stands for its label, which the
    // mark's tooltip says, and the box
    component DdBox inherits HorizontalLayout {
        in property <DdAt> at;
        in property <[DdRow]> rows;
        in property <[string]> ids;
        in property <string> summary;
        in property <length> win-h;
        callback act(string);
        // where the box is (`Tipped.seen`)
        callback seen(length, length, length, length, string);
        spacing: 4px;
        Tipped {
            width: 11px;
            tip: root.at.label;
            Sign {
                y: (parent.height - self.height) / 2;
                mark: root.at.mark;
                stroke: Pal.dim;
            }
        }
        VerticalLayout {
            alignment: center;
            // as tall as the details' buttons (18), in the line's 20
            Pick {
                width: root.at.width * 1px;
                box-h: 18px;
                radius: 3px;
                font-size: 11px;
                multi: false;
                rows: root.rows;
                summary: root.summary;
                win-h: root.win-h;
                seen(x, y, w, h, t) => { root.seen(x, y, w, h, t); }
                // a row with no id says what is, and does nothing
                chosen(i, on) => { if (root.ids[i] != "") { root.act(root.ids[i]); } }
            }
        }
    }

    // A line of the details: its text, or its buttons. One height, which
    // is what lets the list draw only the lines in view.
    component DetailLine inherits Rectangle {
        in property <DetailRow> r;
        // the window's three dropdowns (`run-*`): each one's rows, the id each
        // row presses and what its box says
        in property <[DdRow]> rows-1;
        in property <[DdRow]> rows-2;
        in property <[DdRow]> rows-3;
        in property <[string]> ids-1;
        in property <[string]> ids-2;
        in property <[string]> ids-3;
        in property <string> sum-1;
        in property <string> sum-2;
        in property <string> sum-3;
        in property <length> win-h;
        callback act(string);
        // where a slot's box is (`Tipped.seen`)
        callback dd-seen(int, length, length, length, length, string);
        height: 20px;
        // a line's first dropdown is its `slot`'s, the next ones the slots after
        if r.chips : HorizontalLayout {
            spacing: 8px;
            alignment: start;
            DdBox {
                at: r.d1;
                rows: r.slot == 3 ? root.rows-3 : r.slot == 2 ? root.rows-2 : root.rows-1;
                ids: r.slot == 3 ? root.ids-3 : r.slot == 2 ? root.ids-2 : root.ids-1;
                summary: r.slot == 3 ? root.sum-3 : r.slot == 2 ? root.sum-2 : root.sum-1;
                win-h: root.win-h;
                seen(x, y, w, h, t) => { root.dd-seen(r.slot, x, y, w, h, t); }
                act(id) => { root.act(id); }
            }
            if r.d2.label != "" : DdBox {
                at: r.d2;
                rows: r.slot == 2 ? root.rows-3 : root.rows-2;
                ids: r.slot == 2 ? root.ids-3 : root.ids-2;
                summary: r.slot == 2 ? root.sum-3 : root.sum-2;
                win-h: root.win-h;
                seen(x, y, w, h, t) => { root.dd-seen(r.slot + 1, x, y, w, h, t); }
                act(id) => { root.act(id); }
            }
            if r.d3.label != "" : DdBox {
                at: r.d3;
                rows: root.rows-3;
                ids: root.ids-3;
                summary: root.sum-3;
                win-h: root.win-h;
                seen(x, y, w, h, t) => { root.dd-seen(r.slot + 2, x, y, w, h, t); }
                act(id) => { root.act(id); }
            }
        }
        // a call to be allowed: no end of it is left out, so a line with no
        // room is drawn smaller
        if r.whole : Rectangle {
            full := Text {
                visible: false;
                text: r.text;
                font-size: r.size * 1px;
                font-weight: r.bold ? 700 : 400;
            }
            Text {
                x: 2px;
                width: parent.width - 4px;
                height: parent.height;
                text: r.text;
                color: Status.tone(r.tone);
                font-size: r.size * 1px * min(1, self.width / max(1px, full.preferred-width));
                font-weight: r.bold ? 700 : 400;
                vertical-alignment: center;
            }
        }
        if !r.chips && !r.whole && r.b1.label == "" : Tipped {
            tip: r.tip;
            if r.dot != "" : Rectangle {
                x: 5px;
                y: (parent.height - self.height) / 2;
                width: 6px;
                height: 6px;
                border-radius: 3px;
                background: Status.tone(r.dot);
            }
            if r.mark != "" : Sign {
                x: 2px;
                y: (parent.height - self.height) / 2;
                mark: r.mark;
                stroke: Status.tone(r.tone);
            }
            // the words at the line's end, none taking no room
            end := Text {
                width: min(self.preferred-width, parent.width * 0.5);
                x: parent.width - 2px - self.width;
                height: parent.height;
                text: r.right;
                color: Status.tone(r.tone);
                font-size: r.size * 1px;
                vertical-alignment: center;
                overflow: elide;
            }
            if r.right-mark != "" : Sign {
                x: end.x - 15px;
                y: (parent.height - self.height) / 2;
                mark: r.right-mark;
                stroke: Status.tone(r.tone);
            }
            Text {
                x: r.mark != "" || r.dot != "" ? 17px : 2px;
                width: max(0px, end.x - self.x - (r.right == "" ? 0px : r.right-mark == "" ? 8px : 23px));
                height: parent.height;
                text: r.text;
                color: Status.tone(r.tone);
                font-size: r.size * 1px;
                font-weight: r.bold ? 700 : 400;
                vertical-alignment: center;
                overflow: elide;
            }
        }
        if !r.chips && r.b1.label != "" : HorizontalLayout {
            spacing: 4px;
            alignment: start;
            VerticalLayout {
                alignment: center;
                JobButton { label: r.b1.label; icon: r.b1.icon; off: r.b1.off; tip: r.b1.tip; clicked => { root.act(r.b1.id); } }
            }
            if r.b2.label != "" : VerticalLayout {
                alignment: center;
                JobButton { label: r.b2.label; icon: r.b2.icon; off: r.b2.off; tip: r.b2.tip; clicked => { root.act(r.b2.id); } }
            }
            if r.b3.label != "" : VerticalLayout {
                alignment: center;
                JobButton { label: r.b3.label; icon: r.b3.icon; off: r.b3.off; tip: r.b3.tip; clicked => { root.act(r.b3.id); } }
            }
        }
    }

    // a count of the bottom line: its mark and the number
    component Tally inherits HorizontalLayout {
        in property <string> mark;
        in property <int> n;
        spacing: 3px;
        VerticalLayout {
            alignment: center;
            Sign { mark: root.mark; stroke: Pal.dim; }
        }
        Text {
            text: root.n;
            color: Pal.dim;
            font-size: 11.5px;
            vertical-alignment: center;
        }
    }

    // one staged file as Update-ChatConsoleFiles draws it (K35): a bordered
    // chip with the file's words and an x that leaves it out
    component StageLine inherits Rectangle {
        in property <StageChip> chip;
        // room left on the right for the list's scroll bar
        in property <length> gap;
        callback unstage();
        // where the x is and the tip it holds (`Tipped.seen`)
        callback x-seen(length, length, length, length, string);
        height: 22px;
        Rectangle {
            x: 0px;
            y: 0px;
            width: parent.width - root.gap;
            height: 20px;
            border-radius: 4px;
            border-width: 1px;
            border-color: root.chip.error ? Pal.error : Pal.input-edge;
            Text {
                x: 7px;
                y: 0px;
                width: parent.width - 7px - 22px;
                height: parent.height;
                text: root.chip.label;
                color: root.chip.error ? Pal.error : Pal.text;
                font-size: 11.5px;
                vertical-alignment: center;
                overflow: elide;
            }
            Tipped {
                x: parent.width - 20px;
                y: 1px;
                width: 18px;
                height: parent.height - 2px;
                tip: root.chip.tip;
                seen(x, y, w, h, t) => { root.x-seen(x, y, w, h, t); }
                background: x-area.has-hover ? Pal.hover : transparent;
                border-radius: 3px;
                // an x stops something and asks nothing: dim, the text's on hover
                Path {
                    x: (parent.width - 9px) / 2;
                    y: (parent.height - 9px) / 2;
                    width: 9px;
                    height: 9px;
                    viewbox-width: 9;
                    viewbox-height: 9;
                    commands: Icons.close;
                    stroke: x-area.has-hover ? Pal.text : Pal.dim;
                    stroke-width: 1.3px;
                    stroke-line-cap: round;
                    fill: transparent;
                }
                x-area := TouchArea { clicked => { root.unstage(); } }
            }
        }
    }

    // a line of faint words under the drop-downs, indented past their labels; none,
    // no line
    component Hint inherits Rectangle {
        in property <string> text;
        // two lines at most, for a window made narrow
        height: root.text != "" ? max(14px, min(28px, words.preferred-height)) : 0px;
        visible: root.text != "";
        words := Text {
            x: 52px;
            width: parent.width - 52px;
            height: parent.height;
            wrap: word-wrap;
            text: root.text;
            color: Pal.faint;
            font-size: 11px;
            overflow: elide;
            vertical-alignment: center;
        }
    }

    export component ConsoleWindow inherits Window {
        // what the queue holds, at the right of the bottom line
        in property <string> counts-text;
        // the same counts as figures, which the line draws beside their marks
        in property <int> n-queued;
        in property <int> n-running;
        in property <int> n-cut;
        in property <string> status;
        // a palette name: dim, warn or error
        in property <string> status-tone: "dim";
        // the marks that say `status` in its place (brief::foot_mark): the
        // first, the words left beside it, and the files that went
        in property <string> status-mark;
        in property <string> status-words;
        in property <string> status-files;
        in property <string> chats-note;
        // said at the foot while the status line has nothing (list.rs): the
        // watcher that is not running
        in property <string> queue-note;
        // the chats cut off, answered together beside the search box (list.rs
        // `cuts_now`): the tips of
        // Continue all and Leave them, "" where there is no such button
        in property <string> cut-all-tip;
        in property <string> cut-leave-tip;
        // the lines a search finds (chats.rs)
        in property <[ChatRow]> chat-rows;
        // the queue's jobs and the picked one's lines (queue.rs, details.rs)
        in property <[QueueRow]> queue-rows;
        in property <[DetailRow]> detail-rows;
        // another job's details: shown from their top
        in-out property <int> detail-gen;
        // its top line
        in property <BoxHead> box-head;
        // the box's text (K47): the prompt of a waiting job (`edit-saves`),
        // which the pencil saves, the press `editsave`; else a message to the
        // job's chat. The paper plane is the press `boxsend`
        in property <bool> edit-shown;
        in property <bool> edit-saves;
        in-out property <string> edit-text;
        // the new chat's form (compose.rs): whether it is open; the When
        // choice in force and the dropdowns, the hint under them, the sentence
        // that says what Send will do (in the warn tone while it is no
        // promise), and Send's word; the recent folders
        in property <bool> is-new;
        in property <string> when-choice: "next";
        // each of the three is a dropdown: its list's rows, the value a row
        // presses (`when:<v>`, `mode:<v>`, `model:<v>`: "" is the default)
        // and what the closed box says, the choice in force
        in property <[DdRow]> when-rows;
        in property <[string]> when-vals;
        in property <string> when-sum;
        in property <[DdRow]> mode-rows;
        in property <[string]> mode-vals;
        in property <string> mode-sum;
        in property <[DdRow]> model-rows;
        in property <[string]> model-vals;
        in property <string> model-sum;
        // the details' dropdowns, one per line of a waiting job that has
        // them (When, then Mode and Model, or Sandbox): rows, the press id of
        // each and the words of the box
        in property <[DdRow]> run-rows-1;
        in property <[string]> run-ids-1;
        in property <string> run-sum-1;
        in property <[DdRow]> run-rows-2;
        in property <[string]> run-ids-2;
        in property <string> run-sum-2;
        in property <[DdRow]> run-rows-3;
        in property <[string]> run-ids-3;
        in property <string> run-sum-3;
        in property <string> hint;
        in property <string> preview;
        in property <bool> preview-warn;
        in property <string> send-label: "Send";
        in property <[FolderChip]> recent-folders;
        // the files going with the prompt, a chip each, and the warning of too
        // many (stage.rs); Ctrl+V in the prompt asks the shell, which answers
        // whether it took the clipboard (files or a picture) or left it to the box
        in property <[StageChip]> staged;
        in property <string> staged-warn;
        callback paste-key() -> bool;
        // the folder dialog is up: the window takes no input (K52)
        in property <bool> modal;
        // whether the form's prompt has the keys, and whether any of its
        // boxes and buttons has
        out property <bool> prompt-focused: prompt-input.has-focus;
        out property <bool> form-focused: (root.at >= 0 && root.at < 4) || name-stop.has-focus || browse-button.has-focus || mode-dd.has-focus;
        callback search-edited();
        callback prompt-edited();
        callback folder-edited();
        callback name-edited();
        callback edit-edited();
        callback when-edited();
        callback pick-line(string);
        // a line's button, or a header's, by its id: continue:<key>, dont:<key>,
        // open:<key>, continue-all, leave (acts.rs); and the
        // queue's: job:<id>, remove:<id>, dontjob:<id>, jobact:... (queue.rs)
        callback act(string);
        // the search box, kept as typed, and the form's boxes: the
        // prompt, the folder and the name, the In field
        in-out property <string> search;
        in-out property <string> prompt;
        in-out property <string> folder;
        in-out property <string> chat-name;
        in-out property <string> when;
        // the theme in force (dark, light, system: the panel's setting, no
        // choice here)
        in property <string> theme-name: "dark";
        // The box that floats over the list's foot: the new chat's form
        // while it is open, else the job picked; gone with
        // neither. The list ends above it, so no line is under it. A job's
        // takes what its lines need, 65% of the body at most; the form asks
        // for what its rows need, and gives way only to the search box.
        out property <bool> sheet-shown: root.is-new || root.detail-rows.length > 0;
        property <length> body-h: root.height - 30px;
        // the warning over the staged files takes a second line where the column is narrow
        property <length> warn-h: root.staged-warn == "" ? 0px : root.width < 380px ? 30px : 18px;
        property <length> form-h: 300px + min(root.staged.length, 4) * 22px + root.warn-h;
        // what a job's box would take, and the least of it that serves
        property <length> box-want: 44px + root.detail-rows.length * 20px + (root.edit-shown ? 78px : 0px);
        property <length> box-least: min(root.box-want, 300px);
        out property <length> sheet-h: root.is-new
            ? min(root.body-h - 48px, max(root.body-h * 0.55, root.form-h))
            : min(root.box-want, max(root.body-h * 0.65, min(root.box-least, root.body-h - 48px)));
        // The window's height the box up asks for, 0 with none: the panel may
        // be shorter, and the window then grows down while the box is up
        // (window.rs `need_now`). Not read off the window's own height, which
        // it changes.
        out property <length> need-h: !root.sheet-shown ? 0px : (root.is-new ? root.form-h : root.box-least) + 78px;
        callback need-changed();
        changed need-h => { root.need-changed(); }
        // the window's width, which the details' text is wrapped by
        // (details.rs `columns`), and the word that it changed
        out property <length> win-w: root.width;
        callback width-changed();
        changed win-w => { root.width-changed(); }
        // what the lists have, from the search box down
        out property <length> list-h: max(0px, root.body-h - 48px - (root.sheet-shown ? root.sheet-h + 8px : 0px));
        // the queue's part of it: all, or with words searched for what its
        // lines found need, half at most, and the chats found under it
        property <length> queue-part: root.search == "" ? root.list-h : min(root.list-h * 0.5, root.queue-rows.length * 22px);
        property <length> chats-from: root.queue-part + (root.queue-part > 0px ? 6px : 0px);
        // where the controls that have a tip are, in the window's pixels,
        // which a test hovers: the search box, the Folder box, Browse, the
        // Name box, the prompt, the When field, Send, and the box's text,
        // pencil, plane and bin (0 everywhere while they are not shown).
        property <bool> text-up: root.edit-shown && !root.is-new && root.detail-rows.length > 0;
        property <bool> head-up: !root.is-new && root.detail-rows.length > 0;
        // The controls that come in numbers - the When, Mode and Model
        // boxes, the recent folders, a staged file's x, a line's
        // buttons - say where they are and the tip they hold as they come up
        // or move (`Tipped.seen`): the key is <kind>:<n> or <kind>:<line's
        // key>. The shell keeps them next to `zones` (window.rs); a line's
        // buttons go with the pointer, so the line says when it has none.
        callback zone-seen(string, length, length, length, length, string);
        callback zone-gone(string);
        pure function zone-of(x: length, y: length, w: length, h: length) -> Zone {
            { x: x, y: y, w: w, h: h }
        }
        out property <[Zone]> zones: [
            { x: search-box.absolute-position.x, y: search-box.absolute-position.y, w: search-box.width, h: search-box.height },
            { x: folder-stop.absolute-position.x, y: folder-stop.absolute-position.y, w: folder-stop.width, h: folder-stop.height },
            { x: browse-button.absolute-position.x, y: browse-button.absolute-position.y, w: browse-button.width, h: browse-button.height },
            { x: name-stop.absolute-position.x, y: name-stop.absolute-position.y, w: name-stop.width, h: name-stop.height },
            { x: prompt-box.absolute-position.x, y: prompt-box.absolute-position.y, w: prompt-box.width, h: prompt-box.height },
            { x: when-field.absolute-position.x, y: when-field.absolute-position.y, w: when-field.width, h: when-field.height },
            { x: send-stop.absolute-position.x, y: send-stop.absolute-position.y, w: send-stop.width, h: send-stop.height },
            root.text-up ? { x: edit-box.absolute-position.x, y: edit-box.absolute-position.y, w: edit-box.width, h: edit-box.height } : { x: 0px, y: 0px, w: 0px, h: 0px },
            root.text-up && root.edit-saves ? { x: pencil.absolute-position.x, y: pencil.absolute-position.y, w: pencil.width, h: pencil.height } : { x: 0px, y: 0px, w: 0px, h: 0px },
            root.text-up ? { x: plane.absolute-position.x, y: plane.absolute-position.y, w: plane.width, h: plane.height } : { x: 0px, y: 0px, w: 0px, h: 0px },
            root.head-up && root.box-head.bin.label != "" ? { x: bin-button.absolute-position.x, y: bin-button.absolute-position.y, w: bin-button.width, h: bin-button.height } : { x: 0px, y: 0px, w: 0px, h: 0px },
        ];
        // the tip each of `zones` holds, as its element has it
        out property <[string]> zone-tips: [
            search-box.tip,
            folder-stop.tip, browse-button.tip, name-stop.tip, prompt-box.tip,
            when-field.tip, send-stop.tip,
            root.text-up ? edit-box.tip : "",
            root.text-up && root.edit-saves ? pencil.tip : "",
            root.text-up ? plane.tip : "",
            root.head-up ? bin-button.tip : "",
        ];
        // K55: Up and Down in a list move its cursor (-1, +1), Enter and
        // Space pick the line it is on; the lists' scrolls, where the shell
        // reads them from and sets them to (the cursor's line brought in view)
        callback chat-move(int);
        callback chat-enter();
        // Delete in a list: what a click on the bin does (acts.rs, queue.rs);
        // not a key's repeat, which would answer the "sure?" by itself
        callback queue-move(int);
        callback queue-enter();
        callback queue-delete();
        in-out property <length> chats-y <=> chat-list.content-y;
        out property <length> chats-h: chat-list.visible-height;
        in-out property <length> queue-y <=> queue-list.content-y;
        out property <length> queue-h: queue-list.visible-height;
        // the whole of the chat list as Slint sizes it: a ListView takes every
        // line to be the average one tall (a header is 26, a chat 24), so a
        // line's place is its row times that, not the sum of the heights
        out property <length> chats-vh: chat-list.content-height;
        public function reveal-chat(i: int) {
            let h = chat-list.content-height / max(1, root.chat-rows.length);
            let y = h * i;
            if (y < -chat-list.content-y) { chat-list.content-y = -y; }
            else if (y + h > -chat-list.content-y + chat-list.visible-height) {
                chat-list.content-y = -(y + h - chat-list.visible-height);
            }
        }
        public function reveal-queue(y: length, h: length) {
            if (y < -queue-list.content-y) { queue-list.content-y = -y; }
            else if (y + h > -queue-list.content-y + queue-list.visible-height) {
                queue-list.content-y = -(y + h - queue-list.visible-height);
            }
        }
        // The Tab ring (K55), in the order Tab takes: the form's four places
        // while it is open, or the box's text, the search box, the
        // queue, then the chats a search finds, each list
        // while it has a line. `at` is the stop that has the keys, -1 for none;
        // `stop` its name, what a test reads.
        property <[string]> stop-names: ["prompt", "folder", "when", "send", "edit", "search", "queue", "chats"];
        out property <int> at: prompt-input.has-focus ? 0
            : folder-stop.has-focus ? 1
            : (when-stop.has-focus || when-field.has-focus) ? 2
            : send-stop.has-focus ? 3
            : edit-input.has-focus ? 4
            : search-input.has-focus ? 5
            : queue-stop.has-focus ? 6
            : chat-stop.has-focus ? 7
            : -1;
        out property <string> stop: root.at < 0 ? "" : root.stop-names[root.at];
        public function focus-at(i: int) {
            if (i == 0) { prompt-input.focus(); }
            else if (i == 1) { folder-stop.take-keys(); }
            else if (i == 2) {
                // the box, or - where In asks for a time - its field
                if (root.when-choice == "in") { when-field.take-keys(); }
                else { when-stop.take-keys(); }
            }
            else if (i == 3) { send-stop.take-keys(); }
            else if (i == 4) { edit-input.focus(); }
            else if (i == 5) { search-input.focus(); }
            else if (i == 6) { queue-stop.focus(); }
            else if (i == 7) { chat-stop.focus(); }
        }
        // whether stop `i` is there to be stood on now
        pure function stands(i: int) -> bool {
            return i < 4 ? root.is-new
                : i == 4 ? root.text-up
                : i == 6 ? root.queue-rows.length > 0
                : i == 7 ? root.search != "" && root.chat-rows.length > 0
                : true;
        }
        pure function first-stop() -> int {
            return root.is-new ? 0 : root.stands(4) ? 4 : 5;
        }
        pure function last-stop() -> int {
            return root.stands(7) ? 7 : root.stands(6) ? 6 : 5;
        }
        // the stop after `i` and the one before it, of those that are there
        pure function stop-after(i: int) -> int {
            return i == 3 ? 5
                : i == 5 && !root.stands(6) ? (root.stands(7) ? 7 : root.first-stop())
                : (i == 6 && !root.stands(7)) || i == 7 ? root.first-stop()
                : i + 1;
        }
        pure function stop-before(i: int) -> int {
            return i == root.first-stop() ? root.last-stop()
                : i == 5 ? (root.is-new ? 3 : 4)
                : i == 7 && !root.stands(6) ? 5
                : i - 1;
        }
        // Tab (back: false) or Shift+Tab: the next stop round that is there;
        // with none, the prompt or the search box (the last for Shift+Tab)
        public function focus-step(back: bool) {
            if (root.at < 0) { root.focus-at(back ? root.last-stop() : root.is-new ? 0 : 5); }
            else { root.focus-at(back ? root.stop-before(root.at) : root.stop-after(root.at)); }
        }
        public function press(id: string) { root.act(id); }
        // whether a list of the form's is open, and what a test does in place of a
        // click on a box: "when" or "mode"
        out property <bool> list-open: when-stop.is-open || mode-dd.is-open || root.menu-open;
        public function open-drop(which: string) {
            if (which == "when") { when-stop.open(); }
            if (which == "mode") { mode-dd.open(); }
        }
        // the menu of a heading's +: the heading's folder, whether a window
        // of VS Code is on it, and the right end and foot of the +
        property <string> menu-cwd;
        property <bool> menu-window;
        property <length> menu-right;
        property <length> menu-foot;
        // its size, not read off the popup: its place is worked out outside it
        property <length> menu-w: 132px;
        property <length> menu-h: 50px;
        // asked here, not in the menu: Slint gives a popup's own reads no value
        property <bool> menu-open: head-menu.is-open;
        // the row the keys are on, -1 for none
        property <int> menu-at: -1;
        // two spellings of one folder, as the shell's new_chat takes them
        pure callback same-folder(string, string) -> bool;
        same-folder(a, b) => { a == b }
        function plus-click(cwd: string, there: bool, right: length, foot: length) {
            // the form up for this heading: its + shuts it. The + of an empty
            // queue has no folder, so no task to offer: it is the form's alone
            if (cwd == "" || (root.is-new && root.same-folder(cwd, root.folder))) {
                root.press("newin:" + cwd);
                return;
            }
            root.menu-cwd = cwd;
            root.menu-window = there;
            root.menu-right = right;
            root.menu-foot = foot;
            root.menu-at = -1;
            head-menu.show();
        }
        // shut first: closing gives the keys back to what had them, and the
        // form takes them after that
        function menu-pick(i: int) {
            if (i == 0) {
                head-menu.close();
                root.press("newin:" + root.menu-cwd);
            } else if (i == 1 && root.menu-window) {
                head-menu.close();
                root.press("queuein:" + root.menu-cwd);
            }
        }
        public function close-menu() { head-menu.close(); }
        public function focus-keys() { keys.focus(); }
        public function focus-prompt() { prompt-input.focus(); }
        // where the keys go as the window comes up: the prompt of an open
        // form, else the search box
        public function focus-show() {
            if (root.is-new) { prompt-input.focus(); } else { search-input.focus(); }
        }
        // the name box is no stop of the ring; the drive's `focus name`
        public function focus-name() { name-stop.take-keys(); }

        title: "Queue view";
        no-frame: true;
        background: Pal.window;
        // frame.rs `WIDTH`, `HEIGHT` and `WIDTHS`, and the panel's floor; no
        // max width here, which would need a max height with it: sys.rs holds
        // the widest
        preferred-width: 400px;
        preferred-height: 680px;
        min-width: 340px;
        min-height: 160px;
        always-on-top: true;
        default-font-size: 13px;

        keys := FocusScope {
            // Tab goes round the ring above, in its order and not the
            // tree's, before the element that has the keys can use it
            capture-key-pressed(e) => {
                // the folder dialog is up: no key reaches the window (K52)
                if (root.modal) { return accept; }
                if (e.text == Key.Backtab || (e.text == Key.Tab && e.modifiers.shift)) {
                    root.focus-step(true);
                    return accept;
                }
                if (e.text == Key.Tab) {
                    root.focus-step(false);
                    return accept;
                }
                return reject;
            }
            key-pressed(e) => {
                // the box first, then what is searched for; the window stays
                if (e.text == Key.Escape) {
                    if (root.sheet-shown) { root.press("sheetclose"); }
                    else if (root.search != "") { root.search = ""; root.search-edited(); }
                    return accept;
                }
                return reject;
            }

            VerticalLayout {
                // The body is placed by hand, not by a layout: its sizes come
                // from the window's own (sheet-h, list-h), and a layout that
                // reads them would make the window's minimum
                // depend on the window. Padding 10 left, 12 right, 6 above.
                Rectangle {
                    vertical-stretch: 1;
                    // the search box and the buttons beside it, and under them
                    // the queue and the chats a search finds
                    Rectangle {
                        x: 10px;
                        y: 6px;
                        width: parent.width - 22px;
                        height: parent.height - 6px;
                        background: Pal.panel;
                        border-width: 1px;
                        border-color: Pal.edge;
                        border-radius: 4px;
                        Rectangle {
                            x: 8px;
                            y: 8px;
                            width: parent.width - 16px;
                            height: parent.height - 16px;
                            // every word typed, in the title or the project
                            search-box := Tipped {
                                x: 0px;
                                y: 0px;
                                tip: Tips.search;
                                width: parent.width - (tools.width > 0px ? tools.width + 6px : 0px);
                                height: 26px;
                                border-width: search-input.has-focus ? 2px : 1px;
                                border-color: search-input.has-focus ? Pal.accent : Pal.input-edge;
                                border-radius: 4px;
                                HorizontalLayout {
                                    padding-left: 6px;
                                    padding-right: 6px;
                                    search-input := TextInput {
                                        text <=> root.search;
                                        color: Pal.text;
                                        font-size: 12px;
                                        vertical-alignment: center;
                                        single-line: true;
                                        edited => { root.search-edited(); }
                                    }
                                }
                                // the field's tooltip says what it looks in
                                if root.search == "" : Sign {
                                    x: 7px;
                                    y: (parent.height - self.height) / 2;
                                    mark: "search";
                                    stroke: Pal.faint;
                                }
                                Text {
                                    x: 22px;
                                    width: parent.width - 29px;
                                    visible: root.search == "";
                                    text: "search";
                                    color: Pal.faint;
                                    font-size: 12px;
                                    vertical-alignment: center;
                                    overflow: elide;
                                }
                                // a press here is one beside the box
                                if root.sheet-shown : TouchArea {
                                    mouse-cursor: text;
                                    clicked => {
                                        root.press("sheetclose");
                                        search-input.focus();
                                    }
                                }
                            }
                            tools := HorizontalLayout {
                                x: parent.width - self.width;
                                y: 4px;
                                width: self.preferred-width;
                                height: 18px;
                                spacing: 4px;
                                if root.cut-all-tip != "" && root.search == "" : RowButton {
                                    label: "Continue all";
                                    icon: Marks.all;
                                    icon-w: 15;
                                    icon-filled: true;
                                    tip: root.cut-all-tip;
                                    seen(x, y, w, h, t) => { root.zone-seen("row:head:cutoff:all", x, y, w, h, t); }
                                    clicked => { root.press("continue-all"); }
                                }
                                if root.cut-leave-tip != "" && root.search == "" : RowButton {
                                    label: "Leave them";
                                    icon: Marks.leave;
                                    tip: root.cut-leave-tip;
                                    seen(x, y, w, h, t) => { root.zone-seen("row:head:cutoff:leave", x, y, w, h, t); }
                                    clicked => { root.press("leave"); }
                                }
                            }
                            // the list is one stop of the Tab ring: Up and Down
                            // move the cursor, Enter and Space pick its line
                            chat-stop := FocusScope {
                                y: 32px + root.chats-from;
                                width: parent.width;
                                height: max(0px, root.list-h - root.chats-from);
                                visible: root.search != "";
                                key-pressed(e) => {
                                    if (e.text == Key.UpArrow) { root.chat-move(-1); return accept; }
                                    if (e.text == Key.DownArrow) { root.chat-move(1); return accept; }
                                    if (e.text == Key.Return || e.text == " ") { root.chat-enter(); return accept; }
                                    return reject;
                                }
                                chat-list := ListView {
                                    width: parent.width;
                                    height: parent.height;
                                    for r in root.chat-rows : ChatLine {
                                        r: r;
                                        focused: chat-stop.has-focus;
                                        pick(k) => { root.pick-line(k); }
                                        act(id) => { root.press(id); }
                                        seen(b, x, y, w, h, t) => { root.zone-seen("row:" + r.key + ":" + b, x, y, w, h, t); }
                                        gone => { root.zone-gone("row:" + r.key + ":"); }
                                    }
                                }
                                FocusRing { shown: chat-stop.has-focus; ring-width: 2px; }
                            }
                            queue-stop := FocusScope {
                                y: 32px;
                                width: parent.width;
                                height: root.queue-part;
                                visible: root.queue-part > 0px;
                                key-pressed(e) => {
                                    if (e.text == Key.UpArrow) { root.queue-move(-1); return accept; }
                                    if (e.text == Key.DownArrow) { root.queue-move(1); return accept; }
                                    if (e.text == Key.Return || e.text == " ") { root.queue-enter(); return accept; }
                                    if (e.text == Key.Delete) { if (!e.repeat) { root.queue-delete(); } return accept; }
                                    return reject;
                                }
                                queue-list := ListView {
                                    width: parent.width;
                                    height: parent.height;
                                    for r in root.queue-rows : QueueLine {
                                        r: r;
                                        focused: queue-stop.has-focus;
                                        pick(id) => { root.press("job:" + id); }
                                        act(id) => { root.press(id); }
                                        plus(x, y) => { root.plus-click(r.cwd, r.window, x, y); }
                                        seen(b, x, y, w, h, t) => { if (r.cut || r.head) { root.zone-seen("row:" + r.id + ":" + b, x, y, w, h, t); } }
                                        gone => { if (r.cut || r.head) { root.zone-gone("row:" + r.id + ":"); } }
                                    }
                                }
                                FocusRing { shown: queue-stop.has-focus; ring-width: 2px; }
                            }
                            // the ground under the last line: a press there is
                            // one beside the box, and shuts it
                            if root.sheet-shown : TouchArea {
                                property <length> lines: root.search == "" ? root.queue-rows.length * 22px : root.chats-from + root.chats-vh;
                                y: 32px + min(self.lines, root.list-h);
                                width: parent.width;
                                height: max(0px, root.list-h - self.lines);
                                mouse-cursor: MouseCursor.default;
                                clicked => { root.press("sheetclose"); }
                            }
                        }
                    }
                    // the box: the new chat's form while it is open, else
                    // the job picked. Both are there always, as
                    // the Tab ring's stops must exist.
                    Rectangle {
                        visible: root.sheet-shown;
                        x: 18px;
                        y: parent.height - 5px - self.height;
                        width: parent.width - 38px;
                        height: root.sheet-h;
                        background: Pal.window;
                        border-width: 1px;
                        border-color: Pal.accent;
                        border-radius: 6px;
                        // a press on it is not one on what it floats over
                        TouchArea { mouse-cursor: MouseCursor.default; }
                        Text {
                            visible: root.is-new;
                            x: 10px;
                            y: 6px;
                            height: 20px;
                            text: "New chat";
                            color: Pal.dim;
                            font-size: 11.5px;
                            vertical-alignment: center;
                        }
                        // the job's one line: its number and title, where it
                        // stands and the bin
                        HorizontalLayout {
                            visible: !root.is-new;
                            x: 10px;
                            y: 7px;
                            width: parent.width - 18px;
                            height: 18px;
                            HorizontalLayout {
                                horizontal-stretch: 1;
                                spacing: 6px;
                                if root.box-head.seq != "" : Text {
                                    text: root.box-head.seq;
                                    color: Pal.faint;
                                    font-size: 12px;
                                    vertical-alignment: center;
                                }
                                Text {
                                    horizontal-stretch: 1;
                                    min-width: 40px;
                                    text: root.box-head.title;
                                    color: Pal.text;
                                    font-size: 13px;
                                    font-weight: 700;
                                    vertical-alignment: center;
                                    overflow: elide;
                                }
                                if root.box-head.words != "" : Stands {
                                    width: min(self.want, (root.width - 56px) * 0.5);
                                    mark: root.box-head.mark;
                                    short: root.box-head.short;
                                    words: root.box-head.words;
                                    tone: Status.tone(root.box-head.tone);
                                    font-size: 11.5px;
                                }
                            }
                            // the gap before the bin goes with it
                            Rectangle {
                                visible: root.box-head.bin.label != "";
                                width: root.box-head.bin.label != "" ? bin-button.width + 6px : 0px;
                                bin-button := RowButton {
                                    x: 6px;
                                    y: 0px;
                                    label: root.box-head.bin.label;
                                    tip: root.box-head.bin.tip;
                                    bin: true;
                                    hot: root.box-head.bin.label == "sure?";
                                    clicked => { root.press(root.box-head.bin.id); }
                                }
                            }
                        }
                        VerticalLayout {
                            visible: root.is-new;
                            y: 28px;
                            height: parent.height - 28px;
                            padding: 10px;
                            padding-top: 0px;
                            spacing: 4px;
                            // its folder and name (K31)
                            VerticalLayout {
                                // 26 and 26 for its two rows, the recent
                                // folders' 24 if there are any, 3 between
                                height: 58px + (root.recent-folders.length > 0 ? 24px : 0px);
                                spacing: 3px;
                                HorizontalLayout {
                                    spacing: 6px;
                                    Text { text: "Folder"; width: 46px; color: Pal.dim; font-size: 12px; vertical-alignment: center; }
                                    folder-stop := Field {
                                        horizontal-stretch: 1;
                                        focus-width: 2px;
                                        edge: Pal.input-edge;
                                        fill: transparent;
                                        pad: 6px;
                                        tip: Tips.folder;
                                        text <=> root.folder;
                                        edited => { root.folder-edited(); }
                                    }
                                    browse-button := Button {
                                        width: 60px;
                                        height: 24px;
                                        ring-width: 2px;
                                        click-takes-keys: false;
                                        tip: Tips.browse;
                                        label: "Browse";
                                        clicked => { root.press("browse"); }
                                    }
                                }
                                // the folders a new chat started in last
                                Rectangle {
                                    height: root.recent-folders.length > 0 ? 24px : 0px;
                                    clip: true;
                                    HorizontalLayout {
                                        padding-left: 52px;
                                        padding-top: 1px;
                                        padding-bottom: 1px;
                                        spacing: 4px;
                                        alignment: start;
                                        for f[i] in root.recent-folders : Chip {
                                            ring-width: 2px;
                                            label: f.label;
                                            tip: f.path;
                                            seen(x, y, w, h, t) => { root.zone-seen("folder-chip:" + i, x, y, w, h, t); }
                                            clicked => { root.press("folderchip:" + i); }
                                        }
                                    }
                                }
                                HorizontalLayout {
                                    spacing: 6px;
                                    Text { text: "Name"; width: 46px; color: Pal.dim; font-size: 12px; vertical-alignment: center; }
                                    name-stop := Field {
                                        horizontal-stretch: 1;
                                        focus-width: 2px;
                                        edge: Pal.input-edge;
                                        fill: transparent;
                                        pad: 6px;
                                        tip: Tips.name;
                                        text <=> root.chat-name;
                                        edited => { root.name-edited(); }
                                    }
                                }
                            }
                            // the prompt (K32) and the files going with it
                            // (K35), one child of the form: with no file
                            // the form's rows are where they were
                            VerticalLayout {
                            vertical-stretch: 1;
                            spacing: 0px;
                            // the prompt (K32): a box that wraps and scrolls,
                            // Ctrl+Enter sends, the draft is kept a second
                            // after the last change
                            prompt-box := Tipped {
                                tip: Tips.prompt;
                                vertical-stretch: 1;
                                min-height: 44px;
                                border-width: prompt-input.has-focus ? 2px : 1px;
                                border-color: prompt-input.has-focus ? Pal.accent : Pal.input-edge;
                                border-radius: 4px;
                                clip: true;
                                prompt-scope := FocusScope {
                                    capture-key-pressed(e) => {
                                        if (e.text == Key.Return && e.modifiers.control) {
                                            root.press("send");
                                            return accept;
                                        }
                                        // Ctrl+V: files and a picture are the
                                        // console's, text the box's own
                                        if ((e.text == "v" || e.text == "V") && e.modifiers.control && !e.modifiers.shift && root.paste-key()) {
                                            return accept;
                                        }
                                        return reject;
                                    }
                                    prompt-flick := Flickable {
                                        x: 6px;
                                        y: 4px;
                                        width: parent.width - 12px;
                                        height: parent.height - 8px;
                                        content-width: self.width;
                                        content-height: max(self.height, prompt-input.preferred-height);
                                        prompt-input := TextInput {
                                            x: 0px;
                                            y: 0px;
                                            width: prompt-flick.content-width;
                                            height: prompt-flick.content-height;
                                            text <=> root.prompt;
                                            color: Pal.text;
                                            font-size: 12.5px;
                                            wrap: word-wrap;
                                            single-line: false;
                                            edited => { root.prompt-edited(); }
                                            // the line the cursor is on kept in view
                                            cursor-position-changed(p) => {
                                                if (p.y + prompt-flick.content-y < 0px) {
                                                    prompt-flick.content-y = -p.y;
                                                } else if (p.y + 20px + prompt-flick.content-y > prompt-flick.height) {
                                                    prompt-flick.content-y = prompt-flick.height - p.y - 20px;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            // the staged files (K35): a chip a row, four
                            // rows in view and a scroll past them, and the
                            // warning of too many under them
                            Rectangle {
                                height: root.staged.length > 0 ? 3px + min(root.staged.length, 4) * 22px : 0px;
                                clip: true;
                                if root.staged.length > 0 : ListView {
                                    x: 0px;
                                    y: 3px;
                                    width: parent.width;
                                    height: parent.height - 3px;
                                    for c[i] in root.staged : StageLine {
                                        chip: c;
                                        gap: root.staged.length > 4 ? 12px : 0px;
                                        unstage => { root.press("unstage:" + c.key); }
                                        x-seen(x, y, w, h, t) => { root.zone-seen("unstage-x:" + i, x, y, w, h, t); }
                                    }
                                }
                            }
                            Text {
                                visible: root.staged-warn != "";
                                height: root.warn-h;
                                text: root.staged-warn;
                                color: Pal.warn;
                                font-size: 11px;
                                vertical-alignment: center;
                                wrap: word-wrap;
                                overflow: elide;
                            }
                            }
                            // When (K36): Next in line, In turn, After a
                            // delay with its field.
                            // The box is one stop of the Tab ring: Up and
                            // Down (Left and Right) step the choice
                            Rectangle {
                                height: 26px;
                                HorizontalLayout {
                                    spacing: 4px;
                                    padding-top: 1px;
                                    padding-bottom: 1px;
                                    Text { text: "When"; width: 48px; color: Pal.dim; font-size: 12px; vertical-alignment: center; }
                                    when-stop := Pick {
                                        width: 120px;
                                        box-h: 24px;
                                        multi: false;
                                        step-keys: true;
                                        rows: root.when-rows;
                                        summary: root.when-sum;
                                        win-h: root.height;
                                        seen(x, y, w, h, t) => { root.zone-seen("when-box", x, y, w, h, t); }
                                        chosen(i, on) => { root.press("when:" + root.when-vals[i]); }
                                        step(d) => { root.press("when-step:" + d); }
                                    }
                                    when-field := Field {
                                        visible: root.when-choice == "in";
                                        // what the box has beside the label and
                                        // When's box, so a narrow column does
                                        // not cut it
                                        width: root.when-choice == "in" ? max(60px, min(150px, root.width - 234px)) : 0px;
                                        height: 24px;
                                        focus-width: 2px;
                                        edge: Pal.input-edge;
                                        fill: transparent;
                                        pad: 6px;
                                        tip: Tips.whenbox;
                                        text <=> root.when;
                                        edited => { root.when-edited(); }
                                    }
                                    Rectangle { horizontal-stretch: 1; }
                                }
                            }
                            // Mode and Model on one line (K37)
                            HorizontalLayout {
                                height: root.mode-rows.length > 0 ? 26px : 0px;
                                visible: root.mode-rows.length > 0;
                                spacing: 4px;
                                padding-top: 1px;
                                padding-bottom: 1px;
                                Text { text: "Mode"; width: 48px; color: Pal.dim; font-size: 12px; vertical-alignment: center; }
                                mode-dd := Pick {
                                    box-h: 24px;
                                    horizontal-stretch: 3;
                                    min-width: 60px;
                                    max-width: 220px;
                                    multi: false;
                                    rows: root.mode-rows;
                                    summary: root.mode-sum;
                                    win-h: root.height;
                                    seen(x, y, w, h, t) => { root.zone-seen("mode-box", x, y, w, h, t); }
                                    chosen(i, on) => { root.press("mode:" + root.mode-vals[i]); }
                                }
                                if root.model-rows.length > 0 : Text { text: "Model"; width: 40px; color: Pal.dim; font-size: 12px; vertical-alignment: center; horizontal-alignment: right; }
                                if root.model-rows.length > 0 : Pick {
                                    box-h: 24px;
                                    horizontal-stretch: 2;
                                    min-width: 60px;
                                    max-width: 160px;
                                    multi: false;
                                    rows: root.model-rows;
                                    summary: root.model-sum;
                                    win-h: root.height;
                                    seen(x, y, w, h, t) => { root.zone-seen("model-box", x, y, w, h, t); }
                                    chosen(i, on) => { root.press("model:" + root.model-vals[i]); }
                                }
                                Rectangle { horizontal-stretch: 0.01; }
                            }
                            Hint { text: root.hint; }
                            // what Send will do (K38), and Send
                            HorizontalLayout {
                                spacing: 8px;
                                height: 40px;
                                Text {
                                    horizontal-stretch: 1;
                                    text: root.preview;
                                    color: root.preview-warn ? Pal.warn : Pal.dim;
                                    font-size: 11.5px;
                                    wrap: word-wrap;
                                    overflow: elide;
                                    vertical-alignment: center;
                                }
                                VerticalLayout {
                                    alignment: center;
                                    send-stop := Button {
                                        width: 44px;
                                        height: 24px;
                                        // on the accent's own fill the ring is the dark
                                        // face colour, drawn two pixels in: at the edge
                                        // it would only make the button look smaller
                                        primary: true;
                                        ring-width: 2px;
                                        ring-inset: 2px;
                                        click-takes-keys: false;
                                        tip: Tips.send;
                                        clicked => { root.press("send"); }
                                        MarkIcon { mark: Marks.plane; mark-w: 21; mark-h: 18; solid: true; }
                                    }
                                }
                            }
                        }
                        VerticalLayout {
                            visible: !root.is-new;
                            y: root.edit-shown ? 32px : 22px;
                            height: parent.height - self.y;
                            padding: 10px;
                            padding-top: 0px;
                            spacing: 6px;
                            // its text, over the details: a waiting job's
                            // prompt, edited in place and saved with its head
                            // kept, or what to write to its chat. There
                            // always, as the Tab ring's stop must exist
                            HorizontalLayout {
                                visible: root.edit-shown;
                                height: root.edit-shown ? 72px : 0px;
                                spacing: 6px;
                                edit-box := Tipped {
                                    tip: root.edit-saves ? Tips.edit : Tips.edit-write;
                                    horizontal-stretch: 1;
                                    border-width: edit-input.has-focus ? 2px : 1px;
                                    border-color: edit-input.has-focus ? Pal.accent : Pal.input-edge;
                                    border-radius: 4px;
                                    clip: true;
                                    Text {
                                        x: 6px;
                                        y: 4px;
                                        visible: root.edit-text == "" && !root.edit-saves;
                                        text: "write to this chat";
                                        color: Pal.faint;
                                        font-size: 12px;
                                    }
                                    FocusScope {
                                        capture-key-pressed(e) => {
                                            if (e.text == Key.Return && e.modifiers.control) {
                                                root.press("boxsend");
                                                return accept;
                                            }
                                            return reject;
                                        }
                                        edit-flick := Flickable {
                                            x: 6px;
                                            y: 4px;
                                            width: parent.width - 12px;
                                            height: parent.height - 8px;
                                            content-width: self.width;
                                            content-height: max(self.height, edit-input.preferred-height);
                                            edit-input := TextInput {
                                                x: 0px;
                                                y: 0px;
                                                width: edit-flick.content-width;
                                                height: edit-flick.content-height;
                                                text <=> root.edit-text;
                                                edited => { root.edit-edited(); }
                                                color: Pal.text;
                                                font-size: 12px;
                                                wrap: word-wrap;
                                                single-line: false;
                                                cursor-position-changed(p) => {
                                                    if (p.y + edit-flick.content-y < 0px) {
                                                        edit-flick.content-y = -p.y;
                                                    } else if (p.y + 20px + edit-flick.content-y > edit-flick.height) {
                                                        edit-flick.content-y = edit-flick.height - p.y - 20px;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                Rectangle {
                                    width: root.edit-saves ? 60px : 28px;
                                    pencil := MarkButton {
                                        visible: root.edit-saves;
                                        x: 0px;
                                        y: parent.height - 24px;
                                        mark: Marks.pencil;
                                        mark-w: 9.2;
                                        mark-h: 9.2;
                                        tip: Tips.pencil;
                                        clicked => { root.press("editsave"); }
                                    }
                                    plane := MarkButton {
                                        x: parent.width - 28px;
                                        y: parent.height - 24px;
                                        mark: Marks.plane;
                                        mark-w: 21;
                                        mark-h: 18;
                                        primary: true;
                                        tip: root.edit-saves ? Tips.plane-now : Tips.plane-write;
                                        clicked => { root.press("boxsend"); }
                                    }
                                }
                            }
                            if root.detail-rows.length > 0 : ListView {
                                vertical-stretch: 1;
                                property <int> gen: root.detail-gen;
                                changed gen => { self.content-y = 0px; }
                                for r in root.detail-rows : DetailLine {
                                    r: r;
                                    rows-1: root.run-rows-1;
                                    rows-2: root.run-rows-2;
                                    rows-3: root.run-rows-3;
                                    ids-1: root.run-ids-1;
                                    ids-2: root.run-ids-2;
                                    ids-3: root.run-ids-3;
                                    sum-1: root.run-sum-1;
                                    sum-2: root.run-sum-2;
                                    sum-3: root.run-sum-3;
                                    win-h: root.height;
                                    dd-seen(slot, x, y, w, h, t) => { root.zone-seen("run-box:" + slot, x, y, w, h, t); }
                                    act(id) => { root.press(id); }
                                }
                            }
                        }
                    }
                }
                Rectangle {
                    height: 24px;
                    // the queue's counts, a mark each, the words their tooltip
                    counts-line := Tipped {
                        width: tallies.preferred-width;
                        x: parent.width - 20px - self.width;
                        tip: root.counts-text;
                        tallies := HorizontalLayout {
                            spacing: 8px;
                            if root.n-queued > 0 : Tally { mark: "queued"; n: root.n-queued; }
                            if root.n-running > 0 : Tally { mark: "run"; n: root.n-running; }
                            if root.n-cut > 0 : Tally { mark: "cut"; n: root.n-cut; }
                        }
                    }
                    // the watcher: a dot, green while it runs, which the dot's
                    // tooltip says; any other word of it stands beside the dot
                    if root.status == "" && root.queue-note != "" : Tipped {
                        x: 12px;
                        width: 8px;
                        height: parent.height;
                        tip: root.queue-note;
                        Rectangle {
                            y: (parent.height - self.height) / 2;
                            width: 8px;
                            height: 8px;
                            border-radius: 4px;
                            background: root.queue-note == "watcher running" ? Status.busy : root.queue-note == "watcher idle" ? Pal.faint : Status.waiting;
                        }
                    }
                    if root.status != "" && root.status-mark != "" : Tipped {
                        x: 12px;
                        width: min(said.preferred-width, parent.width - 32px - (root.counts-text != "" ? counts-line.width + 12px : 0px));
                        height: parent.height;
                        tip: root.status;
                        accessible-role: text;
                        accessible-label: root.status;
                        said := HorizontalLayout {
                            alignment: start;
                            spacing: 4px;
                            VerticalLayout {
                                alignment: center;
                                Sign { mark: root.status-mark; stroke: Pal.dim; }
                            }
                            if root.status-words != "" : Text {
                                text: root.status-words;
                                color: Pal.dim;
                                font-size: 11.5px;
                                vertical-alignment: center;
                                overflow: elide;
                            }
                            if root.status-files != "" : HorizontalLayout {
                                padding-left: 8px;
                                spacing: 3px;
                                VerticalLayout {
                                    alignment: center;
                                    Sign { mark: "page"; stroke: Pal.dim; }
                                }
                                Text {
                                    text: root.status-files;
                                    color: Pal.dim;
                                    font-size: 11.5px;
                                    vertical-alignment: center;
                                }
                            }
                        }
                    }
                    if root.status == "" || root.status-mark == "" : Text {
                        x: root.status != "" || root.queue-note == "" ? 12px : 26px;
                        width: parent.width - self.x - 20px - (root.counts-text != "" ? counts-line.width + 12px : 0px);
                        text: root.status != "" ? root.status : root.queue-note == "watcher running" ? "" : root.queue-note;
                        color: root.status == "" ? Pal.faint : root.status-tone == "error" ? Pal.error : root.status-tone == "warn" ? Pal.warn : Pal.dim;
                        font-size: 11.5px;
                        vertical-alignment: center;
                        overflow: elide;
                    }
                }
            }
            // the folder dialog is up (K52): no press reaches what is under it
            if root.modal : TouchArea { mouse-cursor: MouseCursor.default; }
        }

        // What a heading's + can start, under it or, with no room there, over
        // it. The window's own and not the line's: the lines are made afresh
        // as the queue is read, which would shut it. Not a Dropdown: that is
        // a box with a choice in force.
        head-menu := PopupWindow {
            x: max(4px, root.menu-right - root.menu-w);
            y: root.menu-foot + 2px + root.menu-h > root.height ? root.menu-foot - 20px - root.menu-h : root.menu-foot + 2px;
            width: root.menu-w;
            height: root.menu-h;
            close-policy: close-on-click-outside;
            Rectangle {
                background: Pal.panel;
                border-width: 1px;
                border-color: Pal.edge;
                border-radius: 4px;
                // as Dropdown's: made as the menu opens, and then has the keys
                if root.menu-open : FocusScope {
                    init => { self.focus(); }
                    key-pressed(e) => {
                        if (e.text == Key.Escape || e.text == Key.Tab) { head-menu.close(); return accept; }
                        if (e.text == Key.DownArrow) { root.menu-at = min(1, root.menu-at + 1); return accept; }
                        if (e.text == Key.UpArrow) { root.menu-at = max(0, root.menu-at - 1); return accept; }
                        if (e.text == Key.Return || e.text == " ") { root.menu-pick(root.menu-at); return accept; }
                        return reject;
                    }
                }
                for label[i] in ["New chat", "Queue a task..."] : Tipped {
                    property <bool> off: i == 1 && !root.menu-window;
                    x: 1px;
                    y: 1px + i * 24px;
                    width: parent.width - 2px;
                    height: 24px;
                    tip: i == 0 ? Tips.newin : root.menu-window ? Tips.queuetask : Tips.notask;
                    opacity: self.off ? 0.5 : 1.0;
                    Rectangle {
                        x: 2px;
                        y: 2px;
                        width: parent.width - 4px;
                        height: parent.height - 4px;
                        border-radius: 3px;
                        background: ((item-area.has-hover && !off) || i == root.menu-at) ? Pal.hover : transparent;
                    }
                    Text {
                        x: 10px;
                        height: parent.height;
                        text: label;
                        color: Pal.text;
                        font-size: 12px;
                        vertical-alignment: center;
                    }
                    item-area := TouchArea {
                        enabled: !off;
                        mouse-cursor: pointer;
                        clicked => { root.menu-pick(i); }
                    }
                }
            }
        }
    }
}

/// The colour of a look's name, as Slint holds it: 0xAARRGGBB.
fn color(look: &Look, name: &str) -> Color {
    let v = look.argb(name);
    Color::from_argb_u8((v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// The window drawn in `look`: the colours of the kit's `Pal` slots the
/// console reads and of its `Status`, from the look's palette
/// ([look::Look::argb]), as the panel's own scenes take theirs.
// Deferred: DEFERRED.md "The console's inner line and flourish"
pub fn paint(ui: &ConsoleWindow, look: &Look) {
    use slint::ComponentHandle;
    let p = ui.global::<Pal>();
    p.set_window(color(look, "window"));
    p.set_panel(color(look, "panel"));
    p.set_text(color(look, "text"));
    p.set_dim(color(look, "dim"));
    p.set_faint(color(look, "faint"));
    p.set_accent(color(look, "accent"));
    p.set_on_accent(color(look, "onAccent"));
    // the filled button (Send) is the accent's
    p.set_fill(color(look, "accent"));
    p.set_on_fill(color(look, "onAccent"));
    p.set_edge(color(look, "edge"));
    p.set_input_edge(color(look, "inputEdge"));
    p.set_hover(color(look, "hover"));
    p.set_warn(color(look, "warn"));
    p.set_error(color(look, "error"));
    p.set_select(color(look, "select"));
    let s = ui.global::<Status>();
    s.set_project(color(look, "project"));
    s.set_waiting(color(look, "waiting"));
    s.set_busy(color(look, "busy"));
    s.set_running(color(look, "running"));
    s.set_idle(color(look, "idle"));
    s.set_queued(color(look, "queued"));
    s.set_cutoff(color(look, "cutoff"));
    s.set_recent(color(look, "recent"));
}

/// The window drawn off-screen against goldens (TESTING.md says when to
/// rewrite them): the default layout in both looks, and its parts.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::model::header_text::{header_text, queue_counts};
    use crate::{look, scene};
    use serde_json::json;

    /// The column at its usual width (frame.rs `WIDTH`), as tall as a panel.
    const W: u32 = 400;
    const H: u32 = 520;
    /// The narrowest a resize gives it, and the shortest a panel makes it.
    const NARROW: u32 = 340;
    const SHORT: u32 = 160;

    /// The window as it opens: the counts line from the model's own port,
    /// `theme` chosen, painted in its look.
    /// The bottom line's counts, as a snapshot sets them.
    fn count_up(ui: &ConsoleWindow, counts: &serde_json::Value) {
        ui.set_counts_text(header_text(&json!(null), counts).into());
        let [queued, running, cut] = queue_counts(counts);
        ui.set_n_queued(queued);
        ui.set_n_running(running);
        ui.set_n_cut(cut);
    }

    fn opened(
        theme: &str,
    ) -> (
        ConsoleWindow,
        std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    ) {
        let (ui, win) = scene::golden::component(|| ConsoleWindow::new().unwrap());
        let counts = json!({"queued": 1, "running": 2, "cutOff": 3});
        count_up(&ui, &counts);
        ui.set_theme_name(theme.into());
        paint(&ui, look::look(theme));
        (ui, win)
    }

    /// The window as a fresh install opens it: the search box over an
    /// empty queue, no box up.
    #[test]
    fn golden_console_layout_dark() {
        let (ui, win) = opened("dark");
        ui.set_status("waiting for the overlay's first pass".into());
        ui.set_status_tone("dim".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_layout_dark", W, H, &rgb);
    }

    // ---- the chat list (K18, K23, K24, K27, K28) -------------------------

    use crate::console::chats::{self, Ctx};
    use crate::console::model::chat_list::PoolChat;
    use slint::{ModelRc, VecModel};

    /// The clock the lists below are drawn at, epoch ms.
    const NOW: i64 = 1_800_000_000_000;

    fn utc(ms: i64) -> chrono::NaiveDateTime {
        chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    /// A snapshot row as the host writes it, for the list.
    fn snap(
        kind: &str,
        id: &str,
        status: &str,
        title: &str,
        project: &str,
        said: &str,
    ) -> serde_json::Value {
        json!({ "key": format!("s:{id}"), "kind": kind, "sessionId": id, "status": status,
            "title": title, "project": project, "stateText": said, "stateWords": said,
            "since": NOW - 754_000, "cwd": "C:\\work\\Mk5", "chat": "vscode", "where": "vscode",
            "unread": id == "u", "resetsAt": NOW + 5_400_000 })
    }

    fn recents() -> Vec<PoolChat> {
        [
            ("r1", "claude", "write the release notes", 2 * 3_600_000),
            ("r2", "codex", "port the index reader", 26 * 3_600_000),
            ("r3", "claude", "what did the watcher log", 9 * 86_400_000),
        ]
        .iter()
        .map(|(id, p, t, ago)| PoolChat {
            id: (*id).into(),
            provider: (*p).into(),
            title: (*t).into(),
            path: String::new(),
            when_ms: Some(NOW - ago),
        })
        .collect()
    }

    fn sessions() -> Vec<serde_json::Value> {
        vec![
            snap(
                "cutoff",
                "c1",
                "cutoff",
                "finish the queue pane",
                "Mk5",
                "cut off - resets 14:30",
            ),
            snap(
                "session",
                "o1",
                "busy",
                "add the search box",
                "Mk5",
                "busy 3m",
            ),
            snap(
                "session",
                "u",
                "needs-input",
                "which folder first",
                "notes",
                "needs you - 3 files",
            ),
            snap("session", "o3", "idle", "an old idle chat", "", ""),
        ]
    }

    /// The window with chats in it: `rows`, the pool, the search typed (with
    /// none, the chats cut off are rows of the queue, as list.rs puts them;
    /// `e` is in every title here) and whether the index is still being read.
    fn listed(
        theme: &str,
        rows: &[serde_json::Value],
        pool: &[PoolChat],
        search: &str,
        loading: bool,
    ) -> (
        ConsoleWindow,
        std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    ) {
        let (ui, win) = opened(theme);
        let ask = json!({ "count": 1, "resetsAt": NOW + 5_400_000, "restart": 0, "keys": ["c1"] });
        let b = chats::build(
            &Ctx {
                rows,
                ask: rows.iter().any(|r| r["status"] == "cutoff").then_some(&ask),
                rows_off: false,
                pool,
                search,
                now_ms: NOW,
                loading,
                cut_only: search.is_empty(),
                slots: 1,
            },
            &utc,
        );
        if search.is_empty() {
            cuts(&ui, &b, Vec::new());
        } else {
            let model = std::rc::Rc::new(VecModel::from(
                b.entries.iter().map(ChatRow::from).collect::<Vec<_>>(),
            ));
            ui.set_chat_rows(ModelRc::from(model));
        }
        ui.set_search(search.into());
        ui.set_status("".into());
        (ui, win)
    }

    /// The chats cut off of `b` as the shell hands them to the queue, before
    /// `jobs`, all under their projects, and the buttons for all of them.
    fn cuts(ui: &ConsoleWindow, b: &chats::Built, jobs: Vec<queue::Row>) {
        let rows = b
            .entries
            .iter()
            .filter(|e| e.kind == chats::Kind::Chat)
            .map(|e| {
                let cwd = e.item.and_then(|i| b.items[i].cwd.as_deref());
                queue::cut_row(e, cwd.unwrap_or_default())
            })
            .chain(jobs)
            .collect();
        put_rows(ui, rows, "");
        if let Some(h) = b.entries.iter().find(|e| e.kind == chats::Kind::Head) {
            ui.set_cut_all_tip(h.tip.as_str().into());
            ui.set_cut_leave_tip(h.leave.as_str().into());
        }
    }

    /// The queue's rows under their projects, as [Shell::queue_now] puts them,
    /// with a window of VS Code open on Mk5 and one on notes.
    ///
    /// [Shell::queue_now]: crate::console::Shell::queue_now
    fn put_rows(ui: &ConsoleWindow, rows: Vec<queue::Row>, search: &str) {
        let open = ["Mk5", "notes"].map(|n| (n.to_string(), format!("C:\\work\\{n}")));
        let rows: Vec<QueueRow> = queue::grouped(rows, Some(&open), &[], search)
            .iter()
            .map(QueueRow::from)
            .collect();
        ui.set_queue_rows(ModelRc::from(std::rc::Rc::new(VecModel::from(rows))));
    }

    /// K18, a search with no chat found: still reading them, and none.
    #[test]
    fn golden_console_chats_loading_dark() {
        let (ui, win) = listed("dark", &[], &[], "e", true);
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_chats_loading_dark", W, H, &rgb);
    }

    #[test]
    fn golden_console_chats_nomatch_dark() {
        let (ui, win) = listed("dark", &sessions(), &recents(), "zzzz", false);
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_chats_nomatch_dark", W, H, &rgb);
    }

    /// K23, and K19's header: the cut-off and the open chats - the tile with
    /// its clock in the state's colour, project, title, the unread dot and
    /// the state's words; the ask said after the Cut off count.
    #[test]
    fn golden_console_chats_sessions_dark() {
        let (ui, win) = listed("dark", &sessions(), &[], "e", false);
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_chats_sessions_dark", W, H, &rgb);
    }

    /// K24: Recent lines - a faint dot, the title, how long ago at the right,
    /// no tile.
    #[test]
    fn golden_console_chats_recent_dark() {
        let (ui, win) = listed("dark", &[], &recents(), "e", false);
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_chats_recent_dark", W, H, &rgb);
    }

    /// [scene::golden::render] with the pointer over the window's point
    /// (`x`, `y`), logical pixels: the line there shows its buttons.
    fn render_over(
        ui: &ConsoleWindow,
        win: &slint::platform::software_renderer::MinimalSoftwareWindow,
        x: f32,
        y: f32,
    ) -> Vec<u8> {
        use slint::platform::WindowEvent;
        win.set_size(slint::PhysicalSize::new(W, H));
        ui.show().unwrap();
        // laid out once before the pointer has a line to be over
        win.draw_if_needed(|_| {});
        win.dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
        let mut px = vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; (W * H) as usize];
        win.request_redraw();
        win.draw_if_needed(|r| {
            r.render(&mut px, W as usize);
        });
        ui.hide().unwrap();
        px.iter().flat_map(|p| [p.r, p.g, p.b]).collect()
    }

    const GUID: &str = "11111111-2222-3333-4444-555555555555";

    /// K20, K22, K25: the pointer over a chat shows its buttons at the right
    /// of the line - Continue and Open on a cut-off chat with a folder.
    #[test]
    fn golden_console_chats_buttons_dark() {
        let mut rows = sessions();
        rows[0]["sessionId"] = json!(GUID);
        rows[0]["provider"] = json!("claude");
        let (ui, win) = listed("dark", &rows, &[], "e", false);
        let rgb = render_over(&ui, &win, 158.0, 84.0);
        scene::golden::check("console_chats_buttons_dark", W, H, &rgb);
    }

    // ---- the queue and the details (K40, K41, K49, K50) -------------------

    use crate::console::details::{self, Facts};
    use crate::console::model::job_status::{job_short, job_status};
    use crate::console::queue;

    fn kst() -> chrono::FixedOffset {
        chrono::FixedOffset::east_opt(9 * 3600).unwrap()
    }

    /// 2026-11-30 10:00 in Seoul, the clock the queue below is drawn at.
    fn queue_now() -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str("2026-11-30T10:00:00", "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    fn job(
        id: &str,
        seq: u32,
        state: &str,
        title: &str,
        more: serde_json::Value,
    ) -> serde_json::Value {
        let mut j = json!({ "id": id, "seq": seq, "state": state, "title": title,
            "provider": "claude", "kind": "followup", "mode": "acceptEdits",
            "cwd": "C:\\work\\Mk5", "sessionId": "s-1" });
        for (k, v) in more.as_object().unwrap() {
            j[k] = v.clone();
        }
        j
    }

    /// The queue as the console reads it, in the queue's own order.
    fn queue_jobs() -> Vec<serde_json::Value> {
        vec![
            job(
                "j-run",
                14,
                "running",
                "port the queue pane",
                json!({
                "startedAt": "2026-11-30T00:41:00Z", "effort": "high" }),
            ),
            job(
                "j-q",
                15,
                "queued",
                "write the release notes",
                json!({
                "deferUntil": "2026-11-30T03:00:00Z", "deferWhy": "background",
                "deferSince": "2026-11-30T00:50:00Z", "deferNote": "npm run build" }),
            ),
            job(
                "j-auto",
                16,
                "queued",
                "finish the queue pane",
                json!({
                "kind": "continue", "auto": { "why": "limit" }, "cutUuid": "u2" }),
            ),
            job(
                "j-ask",
                13,
                "needs-input",
                "which folder first",
                json!({
                "result": { "reason": "it asks which folder" } }),
            ),
            job(
                "j-done",
                12,
                "done",
                "add the search box",
                json!({
                "kind": "new", "endedAt": "2026-11-30T00:10:00Z" }),
            ),
            job(
                "j-fail",
                11,
                "failed",
                "port the index reader",
                json!({
                "endedAt": "2026-11-29T20:00:00Z", "result": { "reason": "the chat is gone" } }),
            ),
            job(
                "j-skip",
                10,
                "skipped",
                "an old idea",
                json!({
                "endedAt": "2026-11-29T05:00:00Z", "result": { "reason": "a newer job did it" } }),
            ),
            job(
                "j-old",
                9,
                "done",
                "too old to list",
                json!({
                "endedAt": "2026-11-27T05:00:00Z" }),
            ),
        ]
    }

    fn etas() -> std::collections::HashMap<String, String> {
        [("j-auto", "13:05")]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn firsts() -> std::collections::HashMap<String, String> {
        [
            ("j-run", "port the queue pane"),
            ("j-q", "Summarise v1.3.11 for the changelog"),
            ("j-auto", "continue"),
            ("j-ask", "which folder first?"),
            ("j-done", "add a search box above the list"),
            ("j-fail", "read the index and list it"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }

    /// The rows of [queue_jobs].
    fn job_rows(sel: &str, asking: &str) -> Vec<queue::Row> {
        let jobs = queue_jobs();
        queue::rows(&jobs, &etas(), &firsts(), queue_now(), &kst(), sel, asking)
    }

    /// The window with the queue's list and the box of `shown` (None for
    /// none picked), its text the job's first line where it has one to edit.
    fn queued(
        theme: &str,
        sel: &str,
        shown: Option<(&serde_json::Value, &Facts)>,
    ) -> (ConsoleWindow, Win) {
        queued_at(W, theme, sel, shown)
    }

    /// `queued` for a window `width` wide: the box's lines wrap to it, and
    /// its dropdowns share what rows they fit.
    fn queued_at(
        width: u32,
        theme: &str,
        sel: &str,
        shown: Option<(&serde_json::Value, &Facts)>,
    ) -> (ConsoleWindow, Win) {
        let (ui, win) = opened(theme);
        ui.set_status("".into());
        ui.set_queue_note("watcher running".into());
        put_rows(&ui, job_rows(sel, ""), "");
        let lines = shown
            .map(|(j, f)| {
                let st = job_status(j, "", queue_now(), &kst());
                let words = details::words(j);
                let short = job_short(j, "", queue_now(), &kst());
                ui.set_box_head(BoxHead::of(&details::head(j, &st, short, f, false)));
                ui.set_edit_shown(words.is_some());
                if words == Some(details::Words::Prompt) {
                    ui.set_edit_saves(true);
                    ui.set_edit_text(firsts()[j["id"].as_str().unwrap()].as_str().into());
                }
                let cols = details::columns(width as f32);
                details::build(j, f, cols, queue_now(), &kst())
            })
            .unwrap_or_default();
        // the dropdowns are the window's models (queue.rs `Runs`)
        let runs = queue::Runs::new();
        runs.wire(&ui);
        let model = std::rc::Rc::new(VecModel::default());
        runs.show(&ui, &model, &lines, width as f32);
        ui.set_detail_rows(ModelRc::from(model));
        (ui, win)
    }

    fn pick(id: &str) -> serde_json::Value {
        queue_jobs().into_iter().find(|j| j["id"] == id).unwrap()
    }

    fn golden_queue(name: &str, theme: &str, sel: &str, f: &Facts) {
        let j = pick(sel);
        let (ui, win) = queued(theme, sel, Some((&j, f)));
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check(name, W, H, &rgb);
    }

    /// K40: the open jobs first, then the last day's, newest first; each
    /// with its number, title, prompt and where it stands in that state's
    /// colour, under its project, and a project with nothing queued; the
    /// watcher's word at the foot; one picked.
    #[test]
    fn golden_console_queue_list_dark() {
        let (ui, win) = queued("dark", "j-q", None);
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_queue_list_dark", W, H, &rgb);
    }

    /// The foot line after a Send or a Remove: marks for the words, which
    /// stay the line's tooltip.
    #[test]
    fn golden_console_queue_foot() {
        for (name, theme, text) in [
            ("queuing_dark", "dark", "queuing - a moment"),
            (
                "queued_dark",
                "dark",
                "queued #1 for 'Fix the build' with 1 file (1 KB): shot.png",
            ),
            (
                "removed_dark",
                "dark",
                "removed #12 - the queued prompt; the chat itself stays",
            ),
            (
                "queued_light",
                "light",
                "queued #1 for 'Fix the build' with 1 file (1 KB): shot.png",
            ),
        ] {
            let (ui, win) = queued(theme, "j-q", None);
            super::super::put_status(&ui, text, "dim");
            assert_eq!(ui.get_status(), text);
            let rgb = scene::golden::render(&ui, &win, W, H);
            scene::golden::check(&format!("console_queue_foot_{name}"), W, H, &rgb);
        }
    }

    /// VS Code's tasks above the jobs, one picked: the whole window, its
    /// details and buttons in the sheet under them.
    #[test]
    fn golden_console_queue_tasks_dark() {
        use crate::console::tasks;
        let (ui, win) = queued("dark", "", None);
        let task = |id: u32, title: &str, status: &str, detail: &str| {
            json!({ "key": format!("t:7:{id}"), "kind": "task", "title": title,
                "status": status, "detail": detail, "stateWords": status, "project": "web",
                "window": "web", "cwd": r"C:\w\web", "since": null })
        };
        let raw = json!({ "rows": [
            task(1, "Package", "running", "then Install"),
            task(2, "Install", "queued", "after Package"),
        ] });
        let rows = tasks::rows(&raw, queue_now(), &kst(), "t:7:1")
            .into_iter()
            .chain(job_rows("", ""))
            .collect();
        put_rows(&ui, rows, "");
        let (head, lines) =
            tasks::details(tasks::find(&raw, "t:7:1").unwrap(), queue_now(), &kst());
        ui.set_box_head(BoxHead::of(&head));
        let model = std::rc::Rc::new(VecModel::default());
        queue::Runs::new().show(&ui, &model, &lines, W as f32);
        ui.set_detail_rows(ModelRc::from(model));
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_queue_tasks_dark", W, H, &rgb);
    }

    /// The pointer on a project's heading, which looks the same without it: its
    /// + is always there.
    #[test]
    fn golden_console_queue_list_light() {
        let (ui, win) = queued("light", "j-run", None);
        let rgb = render_over(&ui, &win, 300.0, ROW_Y - 44.0);
        scene::golden::check("console_queue_list_light", W, H, &rgb);
    }

    /// K41, K49: a waiting job - its one line with the bin, its prompt with
    /// the pencil and the paper plane, the provider line, the command it
    /// waits for, the When, Mode and Model dropdowns, the
    /// attachments, its history.
    #[test]
    fn golden_console_details_queued_dark() {
        let mut j = pick("j-q");
        j["history"] = json!([
            { "at": "2026-11-30T00:40:00Z", "state": "queued", "why": "queued from the console" },
            { "at": "2026-11-30T00:50:00Z", "state": "queued", "why": "held for a background command" }]);
        let (ui, win) = queued(
            "dark",
            "j-q",
            Some((
                &j,
                &Facts {
                    files: "2 files (1.5 MB): shot.png, spec.pdf".into(),
                    file_names: "shot.png, spec.pdf".into(),
                    file_size: "1.5 MB".into(),
                    ..Facts::default()
                },
            )),
        );
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_details_queued_dark", W, H, &rgb);
    }

    /// K47: the same job with a longer prompt.
    #[test]
    fn golden_console_details_edit_dark() {
        let j = pick("j-q");
        let (ui, win) = queued("dark", "j-q", Some((&j, &Facts::default())));
        ui.set_edit_text("Summarise v1.3.11 for the changelog\nand keep it short".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_details_edit_dark", W, H, &rgb);
    }

    #[test]
    fn golden_console_details_running_dark() {
        golden_queue(
            "console_details_running_dark",
            "dark",
            "j-run",
            &Facts::default(),
        );
    }

    /// A run that waits on a permission: until when, Allow once and Deny, and
    /// the whole call under them. No end of a line of capitals is lost.
    #[test]
    fn golden_console_details_permit_dark() {
        let until = queue_now() + chrono::Duration::minutes(27);
        let until = until.and_local_timezone(kst()).unwrap();
        let ask = crate::permit::drawn(
            "j-run",
            "r1",
            &[
                "command: git push origin main && npm run release -- --tag next",
                "if x:",
                "    rm \"my  old\"",
                &format!("{}{}", "WM".repeat(20), "0✅".repeat(20)),
            ],
            until.timestamp_millis(),
        );
        golden_queue(
            "console_details_permit_dark",
            "dark",
            "j-run",
            &Facts {
                asks: vec![ask],
                ..Facts::default()
            },
        );
    }

    /// K41: the continue auto-continue queued says when the limit cut the
    /// chat off, and its bin is Don't continue.
    #[test]
    fn golden_console_details_auto_dark() {
        golden_queue(
            "console_details_auto_dark",
            "dark",
            "j-auto",
            &Facts {
                auto_note: "queued by auto-continue: the limit cut this chat off at 09:12, and it resets at 13:00".into(),
                dont_tip: "Not after this reset".into(),
                ..Facts::default()
            },
        );
    }

    /// K50: a job that is done shows its reply - the words it kept.
    #[test]
    fn golden_console_details_reply_dark() {
        let mut j = pick("j-done");
        j["result"] = json!({ "excerpt": "I added the search box above the list. Every word typed must be in the title or the project, and the list keeps its place while you type." });
        let (ui, win) = queued("dark", "j-done", Some((&j, &Facts::default())));
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_details_reply_dark", W, H, &rgb);
    }

    /// A waiting job with a long title and the longest of its words, as the
    /// panel's Don't continue beside them.
    fn long_job() -> serde_json::Value {
        let mut j = pick("j-q");
        j["title"] = json!("write the release notes for the side panel, and the guide");
        j["auto"] = json!({ "why": "limit" });
        j
    }

    /// The narrowest column: the box's title gives way, and the pencil, the
    /// paper plane, the bin and the dropdowns are all whole.
    #[test]
    fn golden_console_narrow_dark() {
        let j = long_job();
        let f = Facts {
            auto_note: "queued by auto-continue: the limit cut this chat off at 09:12, and it resets at 13:00".into(),
            dont_tip: "Not after this reset".into(),
            ..Facts::default()
        };
        let (ui, win) = queued_at(NARROW, "dark", "j-q", Some((&j, &f)));
        let rgb = scene::golden::render(&ui, &win, NARROW, H);
        scene::golden::check("console_narrow_dark", NARROW, H, &rgb);
    }

    /// The shortest column, no box up: the search box, a few lines of the
    /// queue and the counts.
    #[test]
    fn golden_console_short_dark() {
        let (ui, win) = cut_queue();
        ui.set_status("".into());
        let rgb = scene::golden::render(&ui, &win, W, SHORT);
        scene::golden::check("console_short_dark", W, SHORT, &rgb);
    }

    /// At its narrowest, with the form's In chosen and a job's box up, what
    /// is pressed stays inside the window.
    #[test]
    fn the_narrowest_column_cuts_none_of_the_boxes_controls() {
        use slint::Model;
        let inside = |x: f32, w: f32| x >= 0.0 && w > 4.0 && x + w <= NARROW as f32 - 20.0;
        let j = long_job();
        let (ui, win) = queued_at(NARROW, "dark", "j-q", Some((&j, &Facts::default())));
        let said = listen(&ui);
        scene::golden::render(&ui, &win, NARROW, H);
        // the pencil, the plane, the bin
        for i in 8..11 {
            let z = ui.get_zones().row_data(i).unwrap();
            assert!(inside(z.x, z.w), "zone {i}: {} + {}", z.x, z.w);
        }
        // the dropdowns: When and Mode share a line, Model takes the next
        win.set_size(slint::PhysicalSize::new(NARROW, H));
        ui.show().unwrap();
        settle_at(&win, NARROW);
        let run = |i: i32| said.borrow()[&format!("run-box:{i}")].0;
        for i in 1..4 {
            let [x, _, w, _] = run(i);
            assert!(inside(x, w), "run-box:{i}: {x} + {w}");
        }
        assert_eq!(run(2)[1], run(1)[1], "two on a line");
        assert!(run(3)[1] > run(1)[1], "the third under them");
        ui.hide().unwrap();
        let (ui, win) = compose_scene("dark");
        ui.set_when_choice("in".into());
        let said = listen(&ui);
        win.set_size(slint::PhysicalSize::new(NARROW, H));
        ui.show().unwrap();
        settle_at(&win, NARROW);
        for k in ["when-box", "mode-box", "model-box"] {
            let [x, _, w, _] = said.borrow()[k].0;
            assert!(inside(x, w), "{k}: {x} + {w}");
        }
        // the In field and Send
        for i in [5, 6] {
            let z = ui.get_zones().row_data(i).unwrap();
            assert!(inside(z.x, z.w), "zone {i}: {} + {}", z.x, z.w);
        }
        ui.hide().unwrap();
    }

    /// The window of [queued] with no job picked and `asking`'s bin asking.
    fn asked(
        theme: &str,
        asking: &str,
    ) -> (
        ConsoleWindow,
        std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    ) {
        let (ui, win) = queued(theme, "", None);
        put_rows(&ui, job_rows("", asking), "");
        (ui, win)
    }

    /// Where the second job of the queue list (j-q's) is in the window, and
    /// its bin: the project's heading and j-run are over it, a row is 22 high,
    /// and the bin is at the list's right end.
    const ROW_Y: f32 = 104.0;
    const BIN_X: f32 = W as f32 - 33.0;

    /// The queue row with the pointer on it: the bin at the right, over its
    /// words.
    #[test]
    fn golden_console_queue_bin_dark() {
        let (ui, win) = queued("dark", "", None);
        let rgb = render_over(&ui, &win, 300.0, ROW_Y);
        scene::golden::check("console_queue_bin_dark", W, H, &rgb);
    }

    /// K43: a bin that was clicked - "sure?" beside it in the error's colour,
    /// there with no pointer on the row, as the Delete key leaves it.
    #[test]
    fn golden_console_queue_sure_dark() {
        let (ui, win) = asked("dark", "j-fail");
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_queue_sure_dark", W, H, &rgb);
    }

    #[test]
    fn golden_console_queue_sure_light() {
        let (ui, win) = asked("light", "j-q");
        let rgb = render_over(&ui, &win, 300.0, ROW_Y);
        scene::golden::check("console_queue_sure_light", W, H, &rgb);
    }

    /// The bin that asks is drawn with no pointer on its row: the row differs
    /// from the same one not asking, which has no bin at rest.
    #[test]
    fn a_bin_that_asks_shows_without_the_pointer() {
        let row = |asking: &str| {
            let (ui, win) = asked("dark", asking);
            let rgb = scene::golden::render(&ui, &win, W, H);
            // the right of the row: 20 lines of it
            let from = ((ROW_Y as u32 - 10) * W * 3) as usize;
            let line = (W * 3) as usize;
            rgb[from..from + 20 * line]
                .chunks(line)
                .flat_map(|l| l[line / 4..line - 36].to_vec())
                .collect::<Vec<u8>>()
        };
        assert_ne!(row("j-q"), row(""));
        // another row's ask leaves this one as it was
        assert_eq!(row("j-ask"), row(""));
    }

    /// A click on a row's bin is the bin's act and no pick; a click anywhere
    /// else on the row picks the job.
    #[test]
    fn a_click_on_the_bin_does_not_pick_the_row() {
        let (ui, win) = queued("dark", "", None);
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        click(&win, BIN_X, ROW_Y);
        assert_eq!(*acted.borrow(), ["remove:j-q"]);
        click(&win, BIN_X - 60.0, ROW_Y);
        assert_eq!(*acted.borrow(), ["remove:j-q", "job:j-q"]);
        ui.hide().unwrap();
    }

    /// Nothing in the queue.
    #[test]
    fn golden_console_queue_empty_dark() {
        let (ui, win) = empty_queue();
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_queue_empty_dark", W, H, &rgb);
    }

    fn empty_queue() -> (ConsoleWindow, Win) {
        let (ui, win) = opened("dark");
        let one = QueueRow {
            title: "nothing queued".into(),
            empty: true,
            ..QueueRow::default()
        };
        ui.set_queue_rows(ModelRc::from(std::rc::Rc::new(VecModel::from(vec![one]))));
        (ui, win)
    }

    /// The + of an empty queue has no folder whose tasks it could ask for:
    /// it opens the form at once, with no menu.
    #[test]
    fn an_empty_queues_plus_opens_the_form_at_once() {
        let (ui, win) = empty_queue();
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        // the first line's right end, as in console_queue_empty_dark
        click(&win, W as f32 - 33.0, 57.0);
        assert_eq!(*acted.borrow(), ["newin:"]);
        assert!(!ui.get_list_open());
        ui.hide().unwrap();
    }

    /// A chat cut off is a row of its project, above the jobs:
    /// what its state says and, under the pointer, Continue, Open and the bin;
    /// Continue all and Leave them are beside the search box.
    #[test]
    fn golden_console_queue_cut_dark() {
        let (ui, win) = cut_queue();
        let rgb = render_over(&ui, &win, 300.0, ROW_Y - 22.0);
        scene::golden::check("console_queue_cut_dark", W, H, &rgb);
    }

    /// The queue of [queued] with one chat cut off over it.
    fn cut_queue() -> (
        ConsoleWindow,
        std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    ) {
        let mut rows = sessions();
        rows[0]["sessionId"] = json!(GUID);
        rows[0]["provider"] = json!("claude");
        let (ui, win) = queued("dark", "", None);
        let ask = json!({ "count": 1, "resetsAt": NOW + 5_400_000, "restart": 0, "keys": ["c1"] });
        let b = chats::build(
            &Ctx {
                rows: &rows,
                ask: Some(&ask),
                rows_off: false,
                pool: &[],
                search: "",
                now_ms: NOW,
                loading: false,
                cut_only: true,
                slots: 1,
            },
            &utc,
        );
        cuts(&ui, &b, job_rows("", ""));
        (ui, win)
    }

    /// Continue all and Leave them stand by the search box; a click on the
    /// cut-off row picks its chat by the list's key, it has no bin, and a
    /// click where a job's bin stands presses nothing that is the chat's to
    /// lose; a job's under it is still the job's.
    #[test]
    fn a_cut_off_row_and_the_buttons_for_all_press_the_chats_own_acts() {
        let (ui, win) = cut_queue();
        let said = listen(&ui);
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        let mid = |k: &str| {
            let ([x, y, w, h], _) = said.borrow()[k].clone();
            (x + w / 2.0, y + h / 2.0)
        };
        for k in ["row:head:cutoff:all", "row:head:cutoff:leave"] {
            let (x, y) = mid(k);
            click(&win, x, y);
        }
        let row = ROW_Y - 22.0;
        click(&win, 150.0, row);
        settle(&win);
        let bin = format!("row:cutoff:{GUID}:del");
        assert!(
            !said.borrow().contains_key(&bin),
            "a cut-off chat has no bin"
        );
        for b in ["go", "open"] {
            let (x, y) = mid(&format!("row:cutoff:{GUID}:{b}"));
            assert!((y - row).abs() < 8.0, "{b} is on the row");
            click(&win, x, y);
        }
        // the first job, a row down, is running: it has no bin
        click(&win, BIN_X, row + 44.0);
        assert_eq!(
            *acted.borrow(),
            [
                "continue-all".to_string(),
                "leave".into(),
                format!("job:cutoff:{GUID}"),
                format!("continue:cutoff:{GUID}"),
                format!("open:cutoff:{GUID}"),
                "remove:j-q".into(),
            ]
        );
        ui.hide().unwrap();
    }

    /// No sheet with nothing picked and the form shut: the list has the room
    /// to the window's foot. With one up the list ends over it, and a press on
    /// the sheet reaches no row. Esc shuts the sheet first, then clears the
    /// search, then does nothing.
    #[test]
    fn the_sheet_floats_over_the_lists_foot_and_esc_shuts_it_first() {
        use slint::platform::Key;
        let j = pick("j-run");
        let (none, win) = queued("dark", "", None);
        scene::golden::render(&none, &win, W, H);
        assert!(!none.get_sheet_shown());
        let whole = none.get_list_h();
        assert_eq!(whole, f32::from(H as u16) - 30.0 - 48.0);
        let (ui, win) = queued("dark", "j-run", Some((&j, &Facts::default())));
        scene::golden::render(&ui, &win, W, H);
        assert!(ui.get_sheet_shown());
        assert_eq!(ui.get_list_h(), whole - ui.get_sheet_h() - 8.0);
        let acted = acts(&ui);
        let searched = std::rc::Rc::new(std::cell::Cell::new(0));
        let n = searched.clone();
        ui.on_search_edited(move || n.set(n.get() + 1));
        live(&ui, &win);
        settle(&win);
        ui.invoke_focus_keys();
        // on the box, which is at the foot
        click(&win, 300.0, H as f32 - 50.0);
        ui.set_search("word".into());
        tap(&win, Key::Escape);
        assert_eq!(*acted.borrow(), ["sheetclose"]);
        assert_eq!((ui.get_search().as_str(), searched.get()), ("word", 0));
        ui.set_detail_rows(ModelRc::default());
        tap(&win, Key::Escape);
        assert_eq!((ui.get_search().as_str(), searched.get()), ("", 1));
        tap(&win, Key::Escape);
        assert_eq!((acted.borrow().len(), searched.get()), (1, 1));
        ui.hide().unwrap();
    }

    /// A press beside the box shuts it: on the ground under the last line, and
    /// in the search box, which has the keys then. The heading itself is no
    /// row.
    #[test]
    fn a_press_beside_the_box_shuts_it_and_a_heading_is_no_row() {
        let j = pick("j-run");
        let (ui, win) = queued("dark", "j-run", Some((&j, &Facts::default())));
        put_rows(&ui, job_rows("", "")[..1].to_vec(), "");
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        // the heading, the job, the heading of notes; then the ground
        click(&win, 300.0, ROW_Y + 44.0);
        assert_eq!(*acted.borrow(), ["sheetclose"]);
        click(&win, 100.0, 30.0);
        assert_eq!(*acted.borrow(), ["sheetclose", "sheetclose"]);
        assert_eq!(ui.get_stop(), "search");
        acted.borrow_mut().clear();
        click(&win, 300.0, ROW_Y - 44.0);
        assert!(acted.borrow().is_empty());
        ui.hide().unwrap();
    }

    /// The queue with one job in Mk5, nothing in notes, which has no window
    /// of VS Code here, and the middle of each heading's +.
    fn plus_scene() -> (ConsoleWindow, Win, [(f32, f32); 2]) {
        let (ui, win) = queued("dark", "", None);
        crate::console::tips::apply(&ui);
        let open = [("Mk5".to_string(), "C:\\work\\Mk5".to_string())];
        let known = ["C:\\work\\notes".to_string()];
        let rows: Vec<QueueRow> =
            queue::grouped(job_rows("", "")[..1].to_vec(), Some(&open), &known, "")
                .iter()
                .map(QueueRow::from)
                .collect();
        ui.set_queue_rows(ModelRc::from(std::rc::Rc::new(VecModel::from(rows))));
        let said = listen(&ui);
        live(&ui, &win);
        settle(&win);
        // both are there with the pointer on neither
        let at = ["Mk5", "notes"].map(|n| {
            let ([x, y, w, h], tip) = said.borrow()[&format!("row:in:C:\\work\\{n}:plus")].clone();
            assert!(tip.ends_with(&format!("\nC:\\work\\{n}")), "{tip}");
            (x + w / 2.0, y + h / 2.0)
        });
        (ui, win, at)
    }

    /// The middle of row `k` of the menu under the + at `at`.
    fn menu_row(at: (f32, f32), k: usize) -> (f32, f32) {
        (at.0 - 40.0, at.1 + 9.0 + 2.0 + 1.0 + 24.0 * k as f32 + 12.0)
    }

    /// A heading's + asks which: a new chat in its folder, or a task of its
    /// window of VS Code, which a folder with no window does not take. With
    /// the form up for the folder the + shuts it, and asks nothing.
    #[test]
    fn a_headings_plus_asks_new_chat_or_task_for_its_folder() {
        let (ui, win, [mk5, notes]) = plus_scene();
        let acted = acts(&ui);
        for (at, k, want) in [
            (mk5, 0, Some("newin:C:\\work\\Mk5")),
            (mk5, 1, Some("queuein:C:\\work\\Mk5")),
            (notes, 0, Some("newin:C:\\work\\notes")),
            (notes, 1, None),
        ] {
            acted.borrow_mut().clear();
            click(&win, at.0, at.1);
            assert!(ui.get_list_open() && acted.borrow().is_empty());
            settle(&win);
            let (x, y) = menu_row(at, k);
            click(&win, x, y);
            assert_eq!(acted.borrow().first().map(String::as_str), want);
            assert_eq!(ui.get_list_open(), want.is_none(), "{k}");
        }
        // a click beside it shuts it and does nothing else
        click(&win, 100.0, 300.0);
        assert!(!ui.get_list_open() && acted.borrow().is_empty());
        ui.set_is_new(true);
        ui.set_folder("C:\\work\\Mk5".into());
        settle(&win);
        click(&win, mk5.0, mk5.1);
        assert_eq!(*acted.borrow(), ["newin:C:\\work\\Mk5"]);
        assert!(!ui.get_list_open());
        // the folder box spelled its own way is the same folder
        ui.on_same_folder(|a, b| {
            crate::hud::folder_key(a.as_str()) == crate::hud::folder_key(b.as_str())
        });
        ui.set_folder("c:/work/mk5/".into());
        settle(&win);
        click(&win, mk5.0, mk5.1);
        assert_eq!(acted.borrow().len(), 2);
        assert!(!ui.get_list_open());
        ui.hide().unwrap();
    }

    /// The keys in the +'s menu: Down and Up, Enter picks, a row that is off
    /// stays, and Esc shuts the menu alone.
    #[test]
    fn the_keys_in_a_headings_menu() {
        use slint::platform::Key;
        let (ui, win, [mk5, notes]) = plus_scene();
        let acted = acts(&ui);
        click(&win, notes.0, notes.1);
        settle(&win);
        tap(&win, Key::Return);
        tap(&win, Key::DownArrow);
        tap(&win, Key::DownArrow);
        tap(&win, Key::Return);
        assert!(ui.get_list_open() && acted.borrow().is_empty());
        tap(&win, Key::UpArrow);
        tap(&win, Key::Return);
        assert_eq!(*acted.borrow(), ["newin:C:\\work\\notes"]);
        click(&win, mk5.0, mk5.1);
        settle(&win);
        tap(&win, Key::Escape);
        assert!(!ui.get_list_open());
        assert_eq!(acted.borrow().len(), 1);
        ui.hide().unwrap();
    }

    /// The menu of a + whose folder has no window of VS Code: its task is
    /// dim.
    #[test]
    fn golden_console_plus_menu_dark() {
        let (ui, win, [_, notes]) = plus_scene();
        click(&win, notes.0, notes.1);
        settle(&win);
        let (x, y) = menu_row(notes, 0);
        win.dispatch_event(slint::platform::WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(x, y),
        });
        let rgb = draw(&win);
        scene::golden::check("console_plus_menu_dark", W, H, &rgb);
        ui.hide().unwrap();
    }

    /// The box's own buttons press their ids, and Ctrl+Enter in its text is
    /// the paper plane.
    #[test]
    fn the_boxes_buttons_and_ctrl_enter_press_their_ids() {
        use slint::Model;
        use slint::platform::{Key, WindowEvent};
        let j = pick("j-q");
        let (ui, win) = queued("dark", "j-q", Some((&j, &Facts::default())));
        crate::console::tips::apply(&ui);
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        // zones 8 to 10: the pencil, the plane, the bin
        for i in 8..11 {
            let z = ui.get_zones().row_data(i).unwrap();
            assert!(!ui.get_zone_tips().row_data(i).unwrap().is_empty());
            click(&win, z.x + z.w / 2.0, z.y + z.h / 2.0);
        }
        assert_eq!(*acted.borrow(), ["editsave", "boxsend", "remove:j-q"]);
        ui.invoke_focus_at(4);
        assert_eq!(ui.get_stop(), "edit");
        win.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        tap(&win, Key::Return);
        win.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        assert_eq!(acted.borrow().last().unwrap(), "boxsend");
        ui.hide().unwrap();
    }

    /// Words searched for: the queue's own rows that have them over the
    /// chats found.
    #[test]
    fn golden_console_search_dark() {
        let (ui, win) = listed("dark", &sessions(), &recents(), "the", false);
        put_rows(&ui, job_rows("", ""), "the");
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_search_dark", W, H, &rgb);
    }

    /// The form has the room its rows need in a window made as small as it
    /// goes, and staged files make it taller, never over the search box.
    #[test]
    fn the_sheet_grows_with_the_staged_files_and_leaves_the_search_box() {
        let (ui, win) = opened("dark");
        ui.set_is_new(true);
        scene::golden::render(&ui, &win, W, H);
        let one = ui.get_sheet_h();
        ui.set_staged(stage_chips(&[
            ("a", "a", false),
            ("b", "b", false),
            ("c", "c", false),
            ("d", "d", false),
        ]));
        assert!(ui.get_sheet_h() > one);
        assert!(ui.get_list_h() >= 0.0);
        assert!(ui.get_sheet_h() <= f32::from(H as u16) - 30.0 - 48.0);
    }

    /// With a box up the window says the height it needs, whatever height it
    /// has now: the form's rows, or a job's box of 300 at most; with none up
    /// it needs none, and a window 160 tall keeps the search box and a list.
    #[test]
    fn the_window_asks_for_the_height_its_box_needs() {
        let (ui, win) = opened("dark");
        scene::golden::render(&ui, &win, W, 160);
        assert_eq!(ui.get_need_h(), 0.0);
        assert!(ui.get_list_h() > 60.0);
        ui.set_is_new(true);
        assert_eq!(ui.get_need_h(), 300.0 + 78.0);
        scene::golden::render(&ui, &win, W, 378);
        assert_eq!(ui.get_sheet_h(), 300.0, "the form has its rows there");
        let j = pick("j-q");
        let (job, win) = queued("dark", "j-q", Some((&j, &Facts::default())));
        scene::golden::render(&job, &win, W, H);
        let need = job.get_need_h();
        assert!(need > 160.0 && need <= 378.0, "{need}");
        scene::golden::render(&job, &win, W, need as u32);
        assert_eq!(job.get_need_h(), need, "not read off the window's height");
        assert_eq!(job.get_sheet_h(), need - 78.0);
        assert!(job.get_list_h() >= 0.0);
    }

    // ---- the keyboard (K55) ----------------------------------------------

    type Win = std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>;

    /// The window shown and active, laid out, left up so keys can be sent.
    fn live(ui: &ConsoleWindow, win: &Win) {
        use slint::platform::WindowEvent;
        win.set_size(slint::PhysicalSize::new(W, H));
        ui.show().unwrap();
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        win.draw_if_needed(|_| {});
    }

    /// What the live window shows now.
    fn draw(win: &Win) -> Vec<u8> {
        let mut px = vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; (W * H) as usize];
        win.request_redraw();
        win.draw_if_needed(|r| {
            r.render(&mut px, W as usize);
        });
        px.iter().flat_map(|p| [p.r, p.g, p.b]).collect()
    }

    /// One key down and up, as `drive::Press` sends it.
    fn tap(win: &Win, key: slint::platform::Key) {
        use slint::platform::WindowEvent;
        win.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
        win.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
    }

    /// The ring's stops in the order the spec gives: the form's four, the
    /// text of the box of a job, the search box, the lists.
    const RING: [&str; 8] = [
        "prompt", "folder", "when", "send", "edit", "search", "queue", "chats",
    ];

    /// K55: Tab goes stop to stop in the spec's order and round to the first;
    /// Shift+Tab the other way round.
    #[test]
    fn tab_walks_the_ring_in_the_spec_order_and_round() {
        use slint::platform::Key;
        let (ui, win) = listed("dark", &sessions(), &[], "", false);
        ui.set_is_new(true);
        live(&ui, &win);
        ui.invoke_focus_prompt();
        assert_eq!(ui.get_stop(), "prompt");
        // no search, so nothing found, and the form is up in place of a job
        let ring: Vec<&str> = RING
            .iter()
            .copied()
            .filter(|s| !["chats", "edit"].contains(s))
            .collect();
        for want in ring.iter().skip(1).chain(ring.iter().take(1)) {
            tap(&win, Key::Tab);
            assert_eq!(ui.get_stop(), *want, "Tab");
        }
        // back over the same ring, the other way
        for want in ring.iter().rev() {
            win.dispatch_event(slint::platform::WindowEvent::KeyPressed {
                text: Key::Shift.into(),
            });
            tap(&win, Key::Backtab);
            win.dispatch_event(slint::platform::WindowEvent::KeyReleased {
                text: Key::Shift.into(),
            });
            assert_eq!(ui.get_stop(), *want, "Shift+Tab");
        }
        ui.hide().unwrap();
    }

    /// A stop that is not there is passed over, both ways round: the form's
    /// while it is shut, the chats' with no search, the queue's under one that
    /// finds nothing in it, the box's text with no job picked.
    #[test]
    fn tab_passes_over_the_stops_that_are_not_there() {
        use slint::platform::Key;
        let walk = |rows: &[serde_json::Value], search: &str, form: bool, ring: &[&str]| {
            let (ui, win) = listed("dark", rows, &[], search, false);
            ui.set_is_new(form);
            live(&ui, &win);
            ui.invoke_focus_show();
            let at = ring.iter().position(|s| ui.get_stop() == *s).unwrap();
            for i in 1..=ring.len() {
                tap(&win, Key::Tab);
                assert_eq!(ui.get_stop(), ring[(at + i) % ring.len()], "Tab");
            }
            for i in 1..=ring.len() {
                tap(&win, Key::Backtab);
                let want = ring[(at + ring.len() - i) % ring.len()];
                assert_eq!(ui.get_stop(), want, "Shift+Tab");
            }
            ui.hide().unwrap();
        };
        let open = [snap("session", "o3", "idle", "an old idle chat", "", "")];
        walk(&sessions(), "", false, &["search", "queue"]);
        walk(&open, "", false, &["search", "queue"]);
        walk(&sessions(), "e", false, &["search", "chats"]);
        let form = ["prompt", "folder", "when", "send"];
        walk(&open, "", true, &[&form[..], &["search", "queue"]].concat());
        walk(
            &open,
            "e",
            true,
            &[&form[..], &["search", "chats"]].concat(),
        );
        // a job picked, and words that the queue and the chats both have
        let j = pick("j-q");
        let (ui, win) = queued("dark", "j-q", Some((&j, &Facts::default())));
        let (found, _) = listed("dark", &sessions(), &[], "e", false);
        ui.set_chat_rows(found.get_chat_rows());
        ui.set_search("e".into());
        live(&ui, &win);
        let ring = ["edit", "search", "queue", "chats"];
        ui.invoke_focus_at(4);
        for i in 1..=ring.len() {
            tap(&win, Key::Tab);
            assert_eq!(ui.get_stop(), ring[i % ring.len()], "Tab");
        }
        for i in 1..=ring.len() {
            tap(&win, Key::Backtab);
            assert_eq!(ui.get_stop(), ring[ring.len() - i], "Shift+Tab");
        }
        ui.hide().unwrap();
    }

    /// The bin the Delete and Remove buttons draw is the bin the HUD draws,
    /// the x of a staged file is the bar's close and the kit's gear is the
    /// bar's: the literals in `Icons` are copied from art.rs, and this is what
    /// stops them drifting.
    #[test]
    fn the_icons_are_the_arts() {
        use slint::ComponentHandle;
        let (ui, _win) = opened("dark");
        let icons = ui.global::<Icons>();
        // the marks: each by its name, the property and `named` the one string
        for name in crate::art::MARKS {
            assert_eq!(
                icons.invoke_named(name.into()).as_str(),
                crate::art::mark(name).svg(),
                "{name}"
            );
        }
        assert_eq!(
            icons.get_bin().as_str(),
            crate::art::bin_glyph().svg(),
            "the bin"
        );
        assert_eq!(
            crate::art::Shape::parse(icons.get_close().as_str()).svg(),
            crate::art::button_raw_svg("close", false),
            "the close x"
        );
        assert_eq!(
            icons.get_gear().as_str(),
            crate::art::button_raw_svg("gear", false),
            "the gear"
        );
    }

    /// Delete in the queue is a click on a row's bin: with the queue holding
    /// the keys it is its callback (once, not by a held key's repeat); with the
    /// chats a search found holding them it is nothing, and with a text box it
    /// edits the text.
    #[test]
    fn delete_goes_to_the_queue_and_not_to_the_chats_or_a_text_box() {
        use slint::platform::{Key, WindowEvent};
        use std::cell::Cell;
        use std::rc::Rc;
        let (ui, win) = listed("dark", &sessions(), &[], "e", false);
        ui.set_is_new(true);
        let queue = Rc::new(Cell::new(0));
        let q = queue.clone();
        ui.on_queue_delete(move || q.set(q.get() + 1));
        live(&ui, &win);
        ui.invoke_focus_at(7);
        assert_eq!(ui.get_stop(), "chats");
        tap(&win, Key::Delete);
        assert_eq!(queue.get(), 0);
        ui.set_search("".into());
        put_rows(&ui, job_rows("", ""), "");
        ui.invoke_focus_at(6);
        assert_eq!(ui.get_stop(), "queue");
        tap(&win, Key::Delete);
        assert_eq!(queue.get(), 1);
        // a key held down repeats: that is no second answer
        win.dispatch_event(WindowEvent::KeyPressRepeated {
            text: Key::Delete.into(),
        });
        assert_eq!(queue.get(), 1);
        // in the prompt it is the text's: the lists hear nothing
        ui.set_prompt("abc".into());
        ui.invoke_focus_prompt();
        assert_eq!(ui.get_stop(), "prompt");
        tap(&win, Key::Home);
        tap(&win, Key::Delete);
        assert_eq!(queue.get(), 1);
        assert_eq!(ui.get_prompt(), "bc");
        ui.hide().unwrap();
    }

    /// What the controls that come in numbers have said about themselves
    /// (`zone-seen`), as the shell keeps it: key to (x, y, w, h, tip).
    type Said =
        std::rc::Rc<std::cell::RefCell<std::collections::BTreeMap<String, ([f32; 4], String)>>>;

    fn listen(ui: &ConsoleWindow) -> Said {
        let said = Said::default();
        let got = said.clone();
        ui.on_zone_seen(move |k, x, y, w, h, t| {
            got.borrow_mut()
                .insert(k.to_string(), ([x, y, w, h], t.to_string()));
        });
        let got = said.clone();
        ui.on_zone_gone(move |p| got.borrow_mut().retain(|k, _| !k.starts_with(p.as_str())));
        said
    }

    /// A tick of the window: the timers, the `changed` handlers, a frame.
    fn settle(win: &Win) {
        slint::platform::update_timers_and_animations();
        draw(win);
    }

    /// [settle] for a window `w` wide.
    fn settle_at(win: &Win, w: u32) {
        slint::platform::update_timers_and_animations();
        let mut px = vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; (w * H) as usize];
        win.request_redraw();
        win.draw_if_needed(|r| {
            r.render(&mut px, w as usize);
        });
    }

    /// The three compose dropdowns, as compose.rs fills them: (label,
    /// value, tip) rows, the value in force `on`.
    fn dropdown(
        rows: &[(&str, &str, &str)],
        on: &str,
    ) -> (
        ModelRc<DdRow>,
        ModelRc<slint::SharedString>,
        slint::SharedString,
    ) {
        let dd = crate::console::compose::Dd::new();
        let said = dd.set(
            rows.iter()
                .map(|(label, value, tip)| Opt {
                    label: (*label).into(),
                    value: (*value).into(),
                    tip: (*tip).into(),
                    on: *value == on,
                })
                .collect(),
        );
        (
            ModelRc::from(dd.rows.clone()),
            ModelRc::from(dd.vals.clone()),
            said,
        )
    }

    fn set_when(ui: &ConsoleWindow, rows: &[(&str, &str)], on: &str) {
        let rows: Vec<_> = rows.iter().map(|(l, v)| (*l, *v, "")).collect();
        let (r, v, s) = dropdown(&rows, on);
        ui.set_when_rows(r);
        ui.set_when_vals(v);
        ui.set_when_sum(s);
    }

    /// The When row as compose.rs words it: (label, value).
    fn when_rows() -> Vec<(&'static str, &'static str)> {
        crate::console::compose::WHEN
            .iter()
            .map(|(v, l)| (*l, *v))
            .collect()
    }

    fn set_mode(ui: &ConsoleWindow, rows: &[(&str, &str)], on: &str) {
        let rows: Vec<_> = rows.iter().map(|(l, v)| (*l, *v, "")).collect();
        let (r, v, s) = dropdown(&rows, on);
        ui.set_mode_rows(r);
        ui.set_mode_vals(v);
        ui.set_mode_sum(s);
    }

    fn set_model(ui: &ConsoleWindow, rows: &[(&str, &str)], on: &str) {
        let rows: Vec<_> = rows.iter().map(|(l, v)| (*l, *v, "")).collect();
        let (r, v, s) = dropdown(&rows, on);
        ui.set_model_rows(r);
        ui.set_model_vals(v);
        ui.set_model_sum(s);
    }

    /// The When, Mode, Model and Sandbox boxes, the recent folders and a
    /// staged file's x each say where they are and the tip their element
    /// holds, so a drive can rest the pointer on one and a test can read
    /// what it draws.
    #[test]
    fn the_boxes_and_the_staged_x_say_where_they_are_and_the_tip_they_hold() {
        let (ui, win) = opened("dark");
        let said = listen(&ui);
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_recent_folders(ModelRc::from(std::rc::Rc::new(VecModel::from(vec![
            FolderChip {
                label: "Mk5".into(),
                path: "C:\\work\\Mk5".into(),
            },
            FolderChip {
                label: "notes".into(),
                path: "C:\\work\\notes".into(),
            },
        ]))));
        set_when(&ui, &[("Next", "next"), ("In", "in")], "next");
        set_mode(&ui, &[("default", ""), ("plan", "plan")], "");
        set_model(&ui, &[("default", ""), ("opus", "opus")], "");
        ui.set_staged(stage_chips(&[
            ("a1", "clip.png", false),
            ("b2", "x.pdf", false),
        ]));
        live(&ui, &win);
        settle(&win);
        let said = said.borrow();
        let tip = |k: &str| said.get(k).map(|(_, t)| t.as_str());
        let place = |k: &str| {
            said.get(k)
                .map(|(p, _)| *p)
                .unwrap_or_else(|| panic!("{k} said nothing"))
        };
        for (k, want) in [
            ("when-box", ""),
            ("mode-box", ""),
            ("model-box", ""),
            ("folder-chip:0", "C:\\work\\Mk5"),
            ("folder-chip:1", "C:\\work\\notes"),
            ("unstage-x:0", crate::console::tips::UNSTAGE),
            ("unstage-x:1", crate::console::tips::UNSTAGE),
        ] {
            assert_eq!(tip(k), Some(want), "the tip of {k}");
            let [x, y, w, h] = place(k);
            assert!(w > 4.0 && h > 4.0, "{k} has a size: {w} x {h}");
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= W as f32 && y + h <= H as f32,
                "{k} is in the window"
            );
        }
        // each folder is right of the one before, and the second staged x is a
        // line under the first
        assert!(place("folder-chip:1")[0] >= place("folder-chip:0")[0] + place("folder-chip:0")[2]);
        assert!(place("unstage-x:1")[1] > place("unstage-x:0")[1]);
        // Mode and Model share a line, Model's right of Mode's, both under When
        assert_eq!(place("model-box")[1], place("mode-box")[1]);
        assert!(place("model-box")[0] >= place("mode-box")[0] + place("mode-box")[2]);
        assert!(place("mode-box")[1] > place("when-box")[1]);
        drop(said);
        ui.hide().unwrap();
    }

    /// A chat line's Continue, Open and Delete are there when the pointer is
    /// on the line, say the tips the line holds, and go with the pointer; a
    /// header's Continue all and Leave them are there at rest.
    #[test]
    fn a_lines_buttons_say_where_they_are_and_the_tip_they_hold() {
        use slint::Model;
        use slint::platform::WindowEvent;
        let mut rows = sessions();
        rows[0]["sessionId"] = json!(GUID);
        rows[0]["provider"] = json!("claude");
        let (ui, win) = listed("dark", &rows, &recents(), "e", false);
        let said = listen(&ui);
        live(&ui, &win);
        settle(&win);
        let rows: Vec<ChatRow> = ui.get_chat_rows().iter().collect();
        let head = rows
            .iter()
            .find(|r| r.key.as_str() == "head:cutoff")
            .unwrap();
        let all = said
            .borrow()
            .get("row:head:cutoff:all")
            .map(|(_, t)| t.clone());
        assert_eq!(all.as_deref(), Some(head.all_tip.as_str()));
        assert!(!head.all_tip.is_empty() && !head.leave_tip.is_empty());
        assert_eq!(
            said.borrow()
                .get("row:head:cutoff:leave")
                .map(|(_, t)| t.clone())
                .as_deref(),
            Some(head.leave_tip.as_str())
        );
        assert!(
            !said.borrow().keys().any(|k| k.ends_with(":open")),
            "no buttons at rest"
        );
        // the pointer down the list until a chat line shows its buttons
        let mut on = None;
        for y in (40..400).step_by(4) {
            win.dispatch_event(WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(120.0, y as f32),
            });
            settle(&win);
            on = said.borrow().keys().find(|k| k.ends_with(":open")).cloned();
            if on.is_some() {
                break;
            }
        }
        let open = on.expect("a chat line showed its buttons");
        let line = open
            .strip_prefix("row:")
            .unwrap()
            .strip_suffix(":open")
            .unwrap()
            .to_string();
        let row = rows.iter().find(|r| r.key.as_str() == line).unwrap();
        let said_now = said.borrow();
        let tip = |b: &str| {
            said_now
                .get(&format!("row:{line}:{b}"))
                .map(|(_, t)| t.clone())
        };
        assert_eq!(tip("open").as_deref(), Some(row.open_tip.as_str()));
        assert_eq!(tip("del"), None, "no chat has a bin here");
        assert!(row.open_tip.starts_with("Open this chat") || row.open_tip.starts_with("A queued"));
        drop(said_now);
        // the pointer leaves the list: its buttons are let go, the header's stay
        win.dispatch_event(WindowEvent::PointerMoved {
            position: slint::LogicalPosition::new(W as f32 - 4.0, 400.0),
        });
        settle(&win);
        assert!(
            !said.borrow().keys().any(|k| k.ends_with(":open")),
            "the line's buttons went"
        );
        assert!(said.borrow().contains_key("row:head:cutoff:all"));
        ui.hide().unwrap();
    }

    /// K55: the chat list with the keys: its frame, and the line the cursor
    /// is on with its own border.
    #[test]
    fn golden_console_focus_chats_dark() {
        use slint::Model;
        let (ui, win) = listed("dark", &sessions(), &recents(), "e", false);
        let rows = ui.get_chat_rows();
        let at = (0..rows.row_count())
            .find(|i| rows.row_data(*i).unwrap().kind.as_str() == "chat")
            .unwrap();
        let mut r = rows.row_data(at).unwrap();
        r.cursor = true;
        rows.set_row_data(at, r);
        live(&ui, &win);
        ui.invoke_focus_at(7);
        let rgb = draw(&win);
        ui.hide().unwrap();
        scene::golden::check("console_focus_chats_dark", W, H, &rgb);
    }

    /// K14: the whole window in the light look.
    #[test]
    fn golden_console_layout_light() {
        let (ui, win) = opened("light");
        ui.set_status("waiting for the overlay's first pass".into());
        ui.set_status_tone("dim".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_layout_light", W, H, &rgb);
    }

    /// K55: every stop of the ring shows that it has the keys - the picture
    /// with the keys there differs from the one with them nowhere, and from
    /// the one with them on any other stop.
    #[test]
    fn every_stop_of_the_ring_shows_a_focus_mark() {
        let (ui, win) = listed("dark", &sessions(), &[], "", false);
        ui.set_is_new(true);
        live(&ui, &win);
        ui.invoke_focus_keys();
        assert_eq!(ui.get_stop(), "");
        let none = draw(&win);
        let mut seen: Vec<(usize, Vec<u8>)> = Vec::new();
        for (i, name) in RING.iter().enumerate() {
            // the finds, with nothing searched for, and a job's text
            if ["chats", "edit"].contains(name) {
                continue;
            }
            ui.invoke_focus_at(i as i32);
            assert_eq!(ui.get_stop(), *name);
            let shot = draw(&win);
            assert_ne!(shot, none, "{name} shows no focus mark");
            for (j, other) in &seen {
                assert_ne!(&shot, other, "{name} looks as {} does", RING[*j]);
            }
            seen.push((i, shot));
        }
        ui.hide().unwrap();
    }

    // ---- the new chat's form (K30 - K38) ------------------------------------

    use crate::console::compose;

    /// K30, K31, K36, K37, K38: a new chat as the first press of a
    /// project's + leaves it - the folder with a recent one beside it, Claude's
    /// Mode and Model rows, the hint under the mode, and the preview.
    #[test]
    fn golden_console_compose_new_claude_dark() {
        let (ui, win) = opened("dark");
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_folder("C:\\work\\Mk5".into());
        ui.set_chat_name("the release notes".into());
        ui.set_recent_folders(ModelRc::from(std::rc::Rc::new(VecModel::from(vec![
            FolderChip {
                label: "Mk5".into(),
                path: "C:\\work\\Mk5".into(),
            },
            FolderChip {
                label: "notes".into(),
                path: "C:\\work\\notes".into(),
            },
        ]))));
        ui.set_prompt("write the release notes for 1.3.12\nand keep them short".into());
        ui.set_when_choice("next".into());
        set_when(&ui, &when_rows(), "next");
        set_mode(
            &ui,
            &[
                ("default", ""),
                ("acceptEdits", "acceptEdits"),
                ("auto", "auto"),
                ("plan", "plan"),
                ("bypassPermissions", "bypassPermissions"),
            ],
            "",
        );
        set_model(
            &ui,
            &[
                ("default", ""),
                ("opus", "opus"),
                ("sonnet", "sonnet"),
                ("haiku", "haiku"),
            ],
            "sonnet",
        );
        ui.set_hint(compose::mode_hint("default").unwrap().into());
        ui.set_preview("Sent next, as a new Claude chat in C:\\work\\Mk5".into());
        ui.set_send_label("Send".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_compose_new_claude_dark", W, H, &rgb);
    }

    /// K36: In with its field, in the light look.
    #[test]
    fn golden_console_compose_in_light() {
        let (ui, win) = opened("light");
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_prompt("continue with the tests".into());
        ui.set_when_choice("in".into());
        ui.set_when("90m".into());
        set_when(&ui, &when_rows(), "in");
        set_mode(&ui, &[("default", ""), ("plan", "plan")], "plan");
        set_model(
            &ui,
            &[("default", ""), ("opus", "opus"), ("sonnet", "sonnet")],
            "opus",
        );
        ui.set_hint(compose::mode_hint("plan").unwrap().into());
        ui.set_preview("Sent in 90m, as a new Claude chat in C:\\work\\Mk5".into());
        ui.set_send_label("Queue".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_compose_in_light", W, H, &rgb);
    }

    /// docs/demo-console.png (readme_frames.rs): the whole window at work, a
    /// chat cut off, the queue and a job's details.
    #[test]
    #[ignore = "writes docs/demo-console.png"]
    fn frame_console() {
        let j = pick("j-run");
        let (ui, win) = queued("dark", "j-run", Some((&j, &Facts::default())));
        // each row's clock and words tell the same time
        let row = |kind: &str,
                   id: &str,
                   status: &str,
                   title: &str,
                   project: &str,
                   said: &str,
                   min: i64| {
            let mut r = snap(kind, id, status, title, project, said);
            r["since"] = json!(NOW - min * 60_000);
            r
        };
        let mut rows = vec![
            row(
                "cutoff",
                "c1",
                "cutoff",
                "sort the crash reports",
                "Mk5",
                "cut off - resets 13:00",
                40,
            ),
            row(
                "session",
                "o1",
                "busy",
                "add the search box",
                "Mk5",
                "busy 12m",
                12,
            ),
            row(
                "session",
                "u",
                "needs-input",
                "which folder first",
                "notes",
                "needs you",
                3,
            ),
            row(
                "session",
                "o3",
                "idle",
                "read the crash report",
                "relay",
                "",
                95,
            ),
        ];
        rows[0]["resetsAt"] = json!(NOW + 3 * 3_600_000);
        let counts = json!({"queued": 2, "running": 1, "cutOff": 1});
        count_up(&ui, &counts);
        let pool = recents();
        let b = chats::build(
            &Ctx {
                rows: &rows,
                ask: None,
                rows_off: false,
                pool: &pool,
                search: "",
                now_ms: NOW,
                loading: false,
                cut_only: true,
                slots: 1,
            },
            &utc,
        );
        cuts(&ui, &b, job_rows("j-run", ""));
        scene::golden::frame("demo-console", &ui, &win, W, H);
    }

    /// The chips a pane shows for staged files, one of each state.
    fn stage_chips(rows: &[(&str, &str, bool)]) -> ModelRc<StageChip> {
        ModelRc::from(std::rc::Rc::new(VecModel::from(
            rows.iter()
                .map(|(key, label, error)| StageChip {
                    key: (*key).into(),
                    label: (*label).into(),
                    error: *error,
                    tip: crate::console::tips::UNSTAGE.into(),
                })
                .collect::<Vec<_>>(),
        )))
    }

    /// K35: a prompt and three staged files - one copied, one
    /// still copying, one that failed - and the x on each.
    #[test]
    fn golden_console_compose_staged_dark() {
        let (ui, win) = opened("dark");
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_prompt("what is wrong with these".into());
        set_when(&ui, &when_rows(), "next");
        ui.set_staged(stage_chips(&[
            ("a1", "clip.png (212 KB)", false),
            ("b2", "report.pdf (1.4 MB) - copying", false),
            ("c3", "gone.txt (1 KB) - Access is denied.", true),
        ]));
        ui.set_preview("Sent next, as a new Claude chat in C:\\work\\Mk5".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_compose_staged_dark", W, H, &rgb);
    }

    /// K35: past four chips the list scrolls, and "that is a lot" is said
    /// under it, in the light look.
    #[test]
    fn golden_console_compose_staged_lot_light() {
        let (ui, win) = opened("light");
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_prompt("look at all of these".into());
        set_when(&ui, &when_rows(), "next");
        let rows: Vec<(String, String, bool)> = (1..=11)
            .map(|i| (format!("k{i}"), format!("shot-{i}.png (3 KB)"), false))
            .collect();
        let rows: Vec<(&str, &str, bool)> = rows
            .iter()
            .map(|(k, l, e)| (k.as_str(), l.as_str(), *e))
            .collect();
        ui.set_staged(stage_chips(&rows));
        ui.set_staged_warn(
            "that is a lot for one run - every file costs context, and usage".into(),
        );
        ui.set_preview("Sent next, as a new Claude chat in C:\\work\\Mk5".into());
        let rgb = scene::golden::render(&ui, &win, W, H);
        scene::golden::check("console_compose_staged_lot_light", W, H, &rgb);
    }

    /// A new chat's pane with the keys on the ring's stop `at`, drawn as the
    /// live window draws it (the stop's mark, which the static render has
    /// not).
    fn compose_focused(at: i32) -> Vec<u8> {
        let (ui, win) = opened("dark");
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_folder("C:\\work\\Mk5".into());
        ui.set_prompt("write the release notes".into());
        ui.set_when_choice("next".into());
        set_when(&ui, &when_rows(), "next");
        set_mode(&ui, &[("default", ""), ("plan", "plan")], "");
        set_model(&ui, &[("default", ""), ("opus", "opus")], "");
        ui.set_preview("Sent next, as a new Claude chat in C:\\work\\Mk5".into());
        ui.set_send_label("Send".into());
        live(&ui, &win);
        ui.invoke_focus_at(at);
        let rgb = draw(&win);
        ui.hide().unwrap();
        rgb
    }

    /// K55: the folder box with the keys has its ring.
    #[test]
    fn golden_console_focus_folder_dark() {
        scene::golden::check("console_focus_folder_dark", W, H, &compose_focused(1));
    }

    /// K55: the When chips with the keys have theirs round the chosen chip.
    #[test]
    fn golden_console_focus_when_dark() {
        scene::golden::check("console_focus_when_dark", W, H, &compose_focused(2));
    }

    /// K55: Send with the keys has its ring.
    #[test]
    fn golden_console_focus_send_dark() {
        scene::golden::check("console_focus_send_dark", W, H, &compose_focused(3));
    }

    /// K33: Ctrl+V in the prompt asks the shell first; a paste it took (files,
    /// a picture) is not the box's, any other key is typed.
    #[test]
    fn ctrl_v_in_the_prompt_asks_the_shell_and_a_taken_paste_is_swallowed() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = opened("dark");
        ui.set_is_new(true);
        let asked = std::rc::Rc::new(std::cell::Cell::new(0));
        let a = asked.clone();
        ui.on_paste_key(move || {
            a.set(a.get() + 1);
            true
        });
        live(&ui, &win);
        ui.invoke_focus_prompt();
        win.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        win.dispatch_event(WindowEvent::KeyPressed { text: "v".into() });
        win.dispatch_event(WindowEvent::KeyReleased { text: "v".into() });
        win.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        assert_eq!(asked.get(), 1);
        assert_eq!(ui.get_prompt().as_str(), "", "a taken paste is not typed");
        // a v with no Control is a letter
        win.dispatch_event(WindowEvent::KeyPressed { text: "v".into() });
        win.dispatch_event(WindowEvent::KeyReleased { text: "v".into() });
        assert_eq!(asked.get(), 1);
        assert_eq!(ui.get_prompt().as_str(), "v");
        ui.hide().unwrap();
    }

    /// The drive's `type` and edit keys (drive.rs): characters typed one by
    /// one, a Hangul syllable whole, Backspace, and Ctrl+A / Ctrl+Z / Ctrl+Y,
    /// each as the box's own handler takes them, `prompt-edited` called.
    #[test]
    fn typed_characters_backspace_and_the_edit_chords_reach_the_prompt() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = opened("dark");
        ui.set_is_new(true);
        let edits = std::rc::Rc::new(std::cell::Cell::new(0));
        let e = edits.clone();
        ui.on_prompt_edited(move || e.set(e.get() + 1));
        live(&ui, &win);
        ui.invoke_focus_prompt();
        let typed = |s: &str| {
            for c in s.chars() {
                win.dispatch_event(WindowEvent::KeyPressed { text: c.into() });
                win.dispatch_event(WindowEvent::KeyReleased { text: c.into() });
            }
        };
        let chord = |c: &str| {
            win.dispatch_event(WindowEvent::KeyPressed {
                text: Key::Control.into(),
            });
            win.dispatch_event(WindowEvent::KeyPressed { text: c.into() });
            win.dispatch_event(WindowEvent::KeyReleased { text: c.into() });
            win.dispatch_event(WindowEvent::KeyReleased {
                text: Key::Control.into(),
            });
        };
        typed("ab한글");
        assert_eq!(ui.get_prompt().as_str(), "ab한글");
        assert_eq!(edits.get(), 4, "edited once per character");
        tap(&win, Key::Backspace);
        assert_eq!(ui.get_prompt().as_str(), "ab한");
        // Ctrl+A selects all: the next character replaces it
        chord("a");
        typed("x");
        assert_eq!(ui.get_prompt().as_str(), "x");
        chord("z");
        let undone = ui.get_prompt().to_string();
        assert_ne!(undone, "x", "undo took the replacement back: {undone:?}");
        // redo is Ctrl+Y on Windows alone, Ctrl+Shift+Z (Command on a Mac)
        // elsewhere
        if cfg!(windows) {
            chord("y");
        } else {
            let shift = |down: bool| {
                let text = Key::Shift.into();
                win.dispatch_event(if down {
                    WindowEvent::KeyPressed { text }
                } else {
                    WindowEvent::KeyReleased { text }
                });
            };
            shift(true);
            chord("z");
            shift(false);
        }
        assert_eq!(ui.get_prompt().as_str(), "x", "redo");
        ui.hide().unwrap();
    }

    /// K52: while the folder dialog is up, nothing of the window takes a
    /// key; the modal property is what the keys scope and its overlay read.
    #[test]
    fn a_modal_window_gives_the_prompt_no_key() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = opened("dark");
        ui.set_is_new(true);
        live(&ui, &win);
        ui.invoke_focus_prompt();
        ui.set_modal(true);
        tap(&win, Key::Tab);
        assert_eq!(ui.get_stop(), "prompt", "Tab goes nowhere under the dialog");
        win.dispatch_event(WindowEvent::KeyPressed { text: "x".into() });
        win.dispatch_event(WindowEvent::KeyReleased { text: "x".into() });
        assert_eq!(ui.get_prompt().as_str(), "", "no text under the dialog");
        ui.set_modal(false);
        ui.hide().unwrap();
    }

    // ---- the dropdowns (the shared kit/dropdown.slint, in this window) --------

    /// A pointer click, as the window's own events: no real pointer.
    fn click(win: &Win, x: f32, y: f32) {
        use slint::platform::{PointerEventButton, WindowEvent};
        let position = slint::LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        win.dispatch_event(WindowEvent::PointerMoved { position });
        win.dispatch_event(WindowEvent::PointerPressed { position, button });
        win.dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    /// The form with its three boxes at rest: Mode's list is the default and
    /// the five words, Model's four.
    fn compose_scene(theme: &str) -> (ConsoleWindow, Win) {
        let (ui, win) = opened(theme);
        ui.set_status("".into());
        ui.set_is_new(true);
        ui.set_prompt("continue with the tests".into());
        set_when(&ui, &when_rows(), "next");
        set_mode(
            &ui,
            &[
                ("default", ""),
                ("acceptEdits", "acceptEdits"),
                ("auto", "auto"),
                ("plan", "plan"),
                ("bypassPermissions", "bypassPermissions"),
            ],
            "plan",
        );
        set_model(
            &ui,
            &[
                ("default", ""),
                ("opus", "opus"),
                ("sonnet", "sonnet"),
                ("haiku", "haiku"),
            ],
            "",
        );
        ui.set_hint(compose::mode_hint("plan").unwrap().into());
        ui.set_preview("Sent next, as a new Claude chat in C:\\work\\Mk5".into());
        (ui, win)
    }

    /// The press ids the window sends, in order.
    fn acts(ui: &ConsoleWindow) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
        let acted = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        let got = acted.clone();
        ui.on_act(move |id| got.borrow_mut().push(id.to_string()));
        acted
    }

    /// The list of `n` rows of a box that is `[x, y, w, h]`: its row `k` is
    /// 22 high and its edge 1 in, the list 2 under the box - or 2 over it,
    /// where the window has no room under it.
    fn list_row(b: [f32; 4], n: usize, k: usize) -> (f32, f32) {
        let h = 22.0 * n as f32 + 2.0;
        let under = b[1] + b[3] + 2.0;
        let top = if under + h > H as f32 {
            b[1] - 2.0 - h
        } else {
            under
        };
        (b[0] + 30.0, top + 1.0 + 22.0 * k as f32 + 11.0)
    }

    /// A click on a box opens its list; a click on a row presses the id the
    /// chip had and the list closes (a single pick).
    #[test]
    fn a_click_on_a_box_opens_its_list_and_a_row_presses_the_id_a_chip_had() {
        let (ui, win) = compose_scene("dark");
        let said = listen(&ui);
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        let at = |k: &str| said.borrow().get(k).unwrap_or_else(|| panic!("{k}")).0;
        let b = at("mode-box");
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        assert!(ui.get_list_open(), "a click opens the list");
        let (x, y) = list_row(b, 5, 2);
        click(&win, x, y);
        assert_eq!(*acted.borrow(), ["mode:auto"]);
        assert!(!ui.get_list_open(), "a pick closes it");
        // Model's, the box next to Mode's
        let b = at("model-box");
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        let (x, y) = list_row(b, 4, 1);
        click(&win, x, y);
        // When's, and the chat's own: an empty value
        let b = at("when-box");
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        let (x, y) = list_row(b, when_rows().len(), 2);
        click(&win, x, y);
        let b = at("mode-box");
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        let (x, y) = list_row(b, 5, 0);
        click(&win, x, y);
        assert_eq!(
            *acted.borrow(),
            ["mode:auto", "model:opus", "when:in", "mode:"]
        );
        // a click outside shuts a list and does nothing else
        let b = at("mode-box");
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        assert!(ui.get_list_open());
        click(&win, 100.0, 20.0);
        assert!(!ui.get_list_open());
        assert_eq!(acted.borrow().len(), 4);
        ui.hide().unwrap();
    }

    /// In the open list: Up and Down move the cursor, Enter and Space pick
    /// and close, and Esc closes the list and nothing else; with the list
    /// shut, Esc is the form's x.
    #[test]
    fn the_keys_in_an_open_list_and_esc_that_closes_only_the_list() {
        use slint::platform::Key;
        let (ui, win) = compose_scene("dark");
        let acted = acts(&ui);
        live(&ui, &win);
        ui.invoke_open_drop("mode".into());
        assert!(ui.get_list_open());
        tap(&win, Key::Escape);
        assert!(!ui.get_list_open());
        assert!(acted.borrow().is_empty(), "Esc shut the list, not the form");
        tap(&win, Key::Escape);
        assert_eq!(*acted.borrow(), ["sheetclose"], "then Esc shuts the form");
        acted.borrow_mut().clear();
        ui.invoke_open_drop("mode".into());
        tap(&win, Key::DownArrow);
        tap(&win, Key::Return);
        assert_eq!(*acted.borrow(), ["mode:acceptEdits"]);
        assert!(!ui.get_list_open());
        ui.invoke_open_drop("mode".into());
        tap(&win, Key::DownArrow);
        tap(&win, Key::UpArrow);
        tap(&win, Key::UpArrow);
        win.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: " ".into() });
        win.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: " ".into() });
        assert_eq!(acted.borrow().last().map(String::as_str), Some("mode:"));
        assert!(!ui.get_list_open());
        ui.hide().unwrap();
    }

    /// Tab with a list open shuts it, the keys back on its box; the next Tab
    /// goes on round the ring.
    #[test]
    fn tab_with_a_list_open_shuts_it_and_the_next_goes_on() {
        use slint::platform::Key;
        let (ui, win) = compose_scene("dark");
        live(&ui, &win);
        ui.invoke_focus_at(2);
        ui.invoke_open_drop("when".into());
        tap(&win, Key::Tab);
        assert!(!ui.get_list_open());
        assert_eq!(ui.get_stop(), "when");
        tap(&win, Key::Tab);
        assert_eq!(ui.get_stop(), "send");
        ui.hide().unwrap();
    }

    /// K55: the When box is the ring's stop. The arrows step its choice (the
    /// press the chips' arrows sent) with the list shut, Enter and Space open
    /// the list, and the keys are back on the box when it closes.
    #[test]
    fn the_when_box_steps_with_the_arrows_and_opens_with_enter() {
        use slint::platform::Key;
        let (ui, win) = compose_scene("dark");
        let acted = acts(&ui);
        live(&ui, &win);
        ui.invoke_focus_at(2);
        assert_eq!(ui.get_stop(), "when");
        for k in [
            Key::DownArrow,
            Key::UpArrow,
            Key::RightArrow,
            Key::LeftArrow,
        ] {
            tap(&win, k);
        }
        assert_eq!(
            *acted.borrow(),
            ["when-step:1", "when-step:-1", "when-step:1", "when-step:-1"]
        );
        assert!(!ui.get_list_open());
        tap(&win, Key::Return);
        assert!(ui.get_list_open());
        assert_eq!(ui.get_stop(), "when", "an open list is the stop's");
        tap(&win, Key::Escape);
        assert!(!ui.get_list_open());
        assert_eq!(ui.get_stop(), "when", "the keys are back on the box");
        win.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: " ".into() });
        win.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: " ".into() });
        assert!(ui.get_list_open(), "Space opens it too");
        ui.hide().unwrap();
    }

    /// Picking In in the list gives the keys to its field, as the chip did
    /// (compose.rs `when_pick` asks for the stop once the choice is in): the
    /// list shuts first, so the box does not take them back.
    #[test]
    fn a_pick_of_in_leaves_the_keys_on_its_field() {
        use slint::platform::Key;
        let (ui, win) = compose_scene("dark");
        let weak = ui.as_weak();
        ui.on_act(move |id| {
            if id == "when:in" {
                let ui = weak.unwrap();
                ui.set_when_choice("in".into());
                ui.invoke_focus_at(2);
            }
        });
        live(&ui, &win);
        ui.invoke_open_drop("when".into());
        tap(&win, Key::DownArrow);
        tap(&win, Key::DownArrow);
        tap(&win, Key::Return);
        assert_eq!(ui.get_stop(), "when");
        win.dispatch_event(slint::platform::WindowEvent::KeyPressed { text: "9".into() });
        win.dispatch_event(slint::platform::WindowEvent::KeyReleased { text: "9".into() });
        assert_eq!(ui.get_when(), "9", "the field took the typing");
        ui.hide().unwrap();
    }

    /// The details' dropdowns: a click on a box opens its list and a row
    /// presses the chip's own id (`jobact:turn:<job>`,
    /// `jobact:mode=<v>:<job>`).
    #[test]
    fn the_details_run_as_box_presses_the_ids_its_chips_had() {
        let mut j = pick("j-q");
        j["mode"] = json!("plan");
        let (ui, win) = queued("dark", "j-q", Some((&j, &Facts::default())));
        let said = listen(&ui);
        let acted = acts(&ui);
        live(&ui, &win);
        settle(&win);
        let at = |n: &str| said.borrow().get(n).expect("a box").0;
        let (w, b, m) = (at("run-box:1"), at("run-box:2"), at("run-box:3"));
        assert_eq!((b[1], m[1]), (w[1], w[1]), "the three on one line");
        assert!(b[0] > w[0] + w[2] && m[0] > b[0] + b[2], "in their order");
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        let (x, y) = list_row(b, 6, 3);
        click(&win, x, y);
        assert_eq!(*acted.borrow(), ["jobact:mode=auto:j-q"]);
        // When's second row: Next in line
        settle(&win);
        click(&win, w[0] + w[2] / 2.0, w[1] + w[3] / 2.0);
        let (x, y) = list_row(w, 3, 1);
        click(&win, x, y);
        assert_eq!(
            *acted.borrow(),
            ["jobact:mode=auto:j-q", "jobact:first:j-q"]
        );
        ui.hide().unwrap();
    }

    /// A picture with `which` of the compose boxes open.
    fn compose_open(theme: &str, which: &str) -> Vec<u8> {
        let (ui, win) = compose_scene(theme);
        live(&ui, &win);
        ui.invoke_open_drop(which.into());
        assert!(ui.get_list_open());
        let rgb = draw(&win);
        ui.hide().unwrap();
        rgb
    }

    /// The Mode list open over the form: the chosen row has its
    /// check, the cursor row its wash, the list is in the window's colour.
    #[test]
    fn golden_console_compose_mode_open_dark() {
        scene::golden::check(
            "console_compose_mode_open_dark",
            W,
            H,
            &compose_open("dark", "mode"),
        );
    }

    #[test]
    fn golden_console_compose_mode_open_light() {
        scene::golden::check(
            "console_compose_mode_open_light",
            W,
            H,
            &compose_open("light", "mode"),
        );
    }

    #[test]
    fn golden_console_compose_when_open_dark() {
        scene::golden::check(
            "console_compose_when_open_dark",
            W,
            H,
            &compose_open("dark", "when"),
        );
    }

    /// A picture of the details of the waiting job with its Mode list open.
    fn details_open(theme: &str) -> Vec<u8> {
        let mut j = pick("j-q");
        j["mode"] = json!("plan");
        let (ui, win) = queued(theme, "j-q", Some((&j, &Facts::default())));
        let said = listen(&ui);
        live(&ui, &win);
        settle(&win);
        let b = said.borrow().get("run-box:2").expect("Mode's box").0;
        click(&win, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        let rgb = draw(&win);
        ui.hide().unwrap();
        rgb
    }

    #[test]
    fn golden_console_details_mode_open_dark() {
        scene::golden::check(
            "console_details_mode_open_dark",
            W,
            H,
            &details_open("dark"),
        );
    }

    #[test]
    fn golden_console_details_mode_open_light() {
        scene::golden::check(
            "console_details_mode_open_light",
            W,
            H,
            &details_open("light"),
        );
    }
}
