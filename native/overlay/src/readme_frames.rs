// The README's and the Marketplace page's frames of the overlay, drawn off
// screen from made-up chats by the code that draws the real one:
//
//   docs/demo-overlay.png     Panel view, a chat's card beside it
//   docs/demo-character.png   Character view, in the pack CHATQ_FRAME_SKIN
//                             names, else the built-in character
//   docs/demo-console.png     the console (console/view.rs `frame_console`)
//
// Ignored tests, as they write into docs/ and check nothing (TESTING.md
// "The demo frames"):
//
//   cargo test --manifest-path native/overlay/Cargo.toml frame_ -- --ignored

use serde_json::{Value, json};

use crate::hud::{self, Colours};
use crate::look::look;
use crate::scene::{self, Prim};
use crate::{card, fade, panel};

const NOW: i64 = 1_760_000_000_000;
const MIN: i64 = 60_000;
/// The ground a frame stands on, a dark wallpaper's.
const GROUND: u32 = 0xFF1B_2029;

fn utc(ms: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .unwrap()
        .naive_utc()
}

fn chat(key: &str, provider: &str, status: &str, project: &str, title: &str, ago: i64) -> Value {
    json!({ "key": key, "kind": "session", "provider": provider, "status": status,
        "where": "vscode", "project": project, "cwd": format!("C:/w/{project}"),
        "title": title, "since": NOW - ago })
}

/// The chats of all the frames: two agents, one of each state.
fn snap() -> Value {
    let mut cut = chat(
        "d",
        "claude",
        "cutoff",
        "Website",
        "Move the docs to the new theme",
        0,
    );
    cut["kind"] = json!("cutoff");
    cut["resetsAt"] = json!(NOW + 48 * MIN);
    let mut waits = chat(
        "a",
        "claude",
        "waiting",
        "Webshop",
        "Fix the checkout rounding bug",
        3 * MIN,
    );
    waits["unread"] = json!(true);
    json!({
        "schema": 1, "at": NOW,
        "header": { "usage": [
            { "provider": "claude", "status": "1m ago", "windows": [
                { "label": "5h", "percent": 62, "severity": "normal", "resetsAt": NOW + 108 * MIN },
                { "label": "week", "percent": 38, "severity": "normal", "resetsAt": NOW + 4300 * MIN }] },
            { "provider": "codex", "status": "1m ago", "windows": [
                { "label": "5h", "percent": 24, "severity": "normal", "resetsAt": NOW + 190 * MIN },
                { "label": "week", "percent": 51, "severity": "normal", "resetsAt": NOW + 5200 * MIN }] }
        ] },
        "rows": [
            waits,
            chat("b", "claude", "busy", "Webshop", "Add retry to the billing API", 12 * MIN),
            chat("c", "codex", "busy", "Parser", "Port the tokenizer to Rust", 41 * MIN),
            cut,
            chat("e", "claude", "idle", "Parser", "Write the release notes", 95 * MIN),
        ]
    })
}

/// `layers` over the ground, each at its corner, as docs/<name>.png.
fn draw(
    name: &str,
    sc: &scene::Scene,
    win: &slint::platform::software_renderer::MinimalSoftwareWindow,
    (w, h): (f64, f64),
    layers: &[(&[Prim], f64, f64)],
) {
    let mut prims = vec![scene::rect(0.0, 0.0, w, h, 0.0, GROUND, 0, 0.0)];
    for (p, x, y) in layers {
        prims.extend(fade::layer(p, 1.0, (*x, *y)));
    }
    scene::show(sc, prims);
    scene::golden::frame(name, sc, win, w as u32, h as u32);
}

#[test]
#[ignore = "writes docs/demo-overlay.png"]
fn frame_panel() {
    let (sc, win) = scene::golden::scene();
    let m = scene::Measurer::new(&sc);
    let s = snap();
    let b = panel::build(
        &panel::Input {
            snap: &s,
            look: look("dark"),
            collapsed: false,
            max_rows: 8,
            recent: 0,
            cap: None,
            now_ms: NOW,
            opacity: 1.0,
            pulse: 1.0,
            still: true,
            swipe: None,
            opening: None,
            pull: None,
            over: None,
        },
        &m,
    );
    let row = &s["rows"][0];
    let model = json!({ "Project": "Webshop", "Title": "Fix the checkout rounding bug",
        "Label": "WAITING", "Tone": "waiting", "Tool": "", "What": "asks which rounding to keep",
        "From": null, "At": "", "Steps": [], "Tasks": "3 of 4 \u{00B7} Update the tests",
        "Turns": [
            { "Who": "YOU", "At": "14:02", "Text": "The total is a cent off on some orders. Find out why and fix it." },
            { "Who": "CLAUDE", "At": "14:03", "Text": "I can reproduce it: three lines at 0.335 add up to 1.02, not 1.01. Looking at the order total now." },
            { "Who": "CALL", "At": "14:05", "Tool": "Read", "What": "src/cart/total.ts" },
            { "Who": "YOU", "At": "14:06", "Text": "Add a test for it too." },
            { "Who": "CLAUDE", "At": "14:09", "Text": "Each line is rounded before the sum. Shall I round once, at the total, or keep the invoice's line rounding?" }] });
    let wall = |ms| utc(ms);
    let c = card::build(
        &card::In {
            row,
            model: Some(&model),
            open: true,
            said: None,
            look: look("dark"),
            opacity: 1.0,
            now_ms: NOW,
            wall: &wall,
            head: None,
            motion: None,
            scale: 1.0,
            fx: None,
            gauge: card::Gauge::CARD,
            bare: false,
            scroll: 0.0,
            open_runs: &[],
            replies: &[],
            reply_lit: None,
            reply_sent: None,
            older: card::Older::More,
            compose: None,
            ask: None,
            answered: None,
        },
        &m,
    )
    .unwrap();
    // the card left of the panel, its tail at the first tile's middle
    let at = b.items.iter().find(|i| i.key == "a").unwrap().rect;
    let mid = at[1] + at[3] / 2.0;
    let pad = 28.0;
    let card_y = pad + (mid - 60.0).max(0.0);
    let (face, _) = card::face(&c, look("dark"), 1.0, true, pad + mid - card_y);
    let px = pad + card::WIDTH + 6.0;
    let w = px + b.width + pad;
    let h = (pad + b.height).max(card_y + c.height) + pad;
    draw(
        "demo-overlay",
        &sc,
        &win,
        (w.ceil(), h.ceil()),
        &[(&face, pad, card_y), (&b.prims, px, pad)],
    );
}

#[test]
#[ignore = "writes docs/demo-character.png"]
fn frame_character() {
    let (sc, win) = scene::golden::scene();
    let m = scene::Measurer::new(&sc);
    // CHATQ_FRAME_SKIN: the id of a pack in the repo's data/skins to wear
    let sk = match std::env::var("CHATQ_FRAME_SKIN") {
        Ok(id) => {
            let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
            crate::skin::load(&data, &id).expect("the pack CHATQ_FRAME_SKIN names")
        }
        Err(_) => crate::skin::Skin::default(),
    };
    let c = Colours::of(look("dark"), &sk.manifest.colours);
    let s = snap();
    let wall = |ms| utc(ms);
    let g = hud::gauges(
        &hud::GaugesIn {
            snap: &s,
            c: &c,
            now_ms: NOW,
            wall: &wall,
            opacity: 1.0,
            fx: &crate::bars::Fx::default(),
            scale: 1.0,
            open: false,
        },
        &m,
    );
    let q = card::quest_list(
        &card::QuestsIn {
            snap: &s,
            now_ms: NOW,
            opacity: 1.0,
            scale: 1.0,
            cap_h: 10_000.0,
            signs: &Default::default(),
            still: true,
            new_at: None,
            opening: None,
        },
        &m,
    );
    let mut anim = crate::anim::Anim::new(sk.clone(), crate::skin::Mood::Idle);
    for _ in 0..7 {
        anim.advance();
    }
    let mascot = anim.mascot();
    let mk = &sk.manifest.mascot;
    let st = hud::stage(
        &hud::StageIn {
            c: &c,
            now_ms: NOW,
            mascot: Some(&mascot),
            mouth: (
                mk.anchor[0] as f64 / f64::from(mk.w),
                mk.anchor[1] as f64 / f64::from(mk.h),
            ),
            moving: false,
            still: true,
            boot: None,
            loading: None,
            glitch: None,
            swap: None,
            swap_atlas: None,
            opacity: 1.0,
        },
        &m,
    );
    let reply = |id: &str, label: &str, primary| hud::Reply {
        id: id.into(),
        label: label.into(),
        primary,
    };
    let picker = hud::Picker {
        rows: vec![
            reply("total", "Round once, at the total", true),
            reply("line", "Keep the line rounding", false),
        ],
        ..Default::default()
    };
    let say_in = hud::SayIn {
        c: &c,
        face: hud::face(&m),
        label: String::new(),
        status: false,
        text: "Round once at the total, or keep the line rounding?".into(),
        mark: None,
        warn: false,
        picker: Some(&picker),
        timer: None,
        motion: hud::Motion::STILL,
        scale: 1.0,
    };
    let laid = hud::say_laid(&say_in, &m);
    let say = hud::say(&say_in, &laid, &m);
    // the gauges top left and the quests right, as on a screen; the
    // character between them, its box under it
    let (w, h) = (1280.0, 640.0);
    let sx = (w - st.w) / 2.0 - 60.0;
    let sy = 10.0;
    let bx = (w - laid.box_w) / 2.0 - 60.0 - say.box_at.0;
    let by = sy + st.h + 4.0 - say.box_at.1;
    draw(
        "demo-character",
        &sc,
        &win,
        (w, h),
        &[
            (&g.prims, 27.0, 31.0),
            (&q.prims, w - q.w - 24.0, 60.0),
            (&st.prims, sx, sy),
            (&say.prims, bx, by),
        ],
    );
}
