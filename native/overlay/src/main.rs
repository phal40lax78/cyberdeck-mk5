// The overlay's UI in Slint (M9), on Slint's software renderer on winit +
// softbuffer. Its own run is the panel the headless host starts
// (app.rs); the M9 spike's modes, carried over from native/spikes/overlay,
// stay beside it until the panel has what they proved.
//
//   <data folder>      the panel: draws <data folder>/overlay.json, answers
//                      in overlay-ui.json, ends when stdin closes (app.rs)
//   --since MS         (panel) the host's commands from before MS, the
//                      Unix ms it started its first panel at, are not its own
//   --version          prints `chatq-overlay <version>` and ends
//   setup ... | backup ... | hook ...
//                      Maintenance's verbs for programs (VS Code's palette,
//                      Claude Code's hook, the host's daily pass, the UAC
//                      child): JSON lines on piped stdio and an exit code,
//                      no window, never for a person at a terminal
//                      (maint/cli.rs, docs/maintenance-spec.md 4.4)
//   --settings [PAGE] [ZIP|FOLDER] [--map OLD=NEW]... [--root R]
//                      the Settings window, one at a time (a second leaves
//                      its ask for the first); its pages are General, Skin,
//                      the phone's (Connections, Replies, Alerts) and
//                      Maintenance's (Export, Import, Check, Chat history,
//                      Setup view); `--phone` and `--maintenance` are gone
//                      (settings/mod.rs, docs/settings-window-spec.md 3,
//                      docs/maintenance-spec.md 3.4,
//                      docs/phone-setup-slint-spec.md)
//   --host DATA        the collector as the overlay's host, no window: the
//                      lock, a pass every 2 s saved to DATA/overlay.json,
//                      this exe as its panel (collect/src/host/, SPEC 3.10);
//                      started only by --start, --launch and --relaunch
//   --launch DATA [--open console]
//                      the overlay's launcher at a start, no window: starts
//                      this exe as --host and watches it until it holds the
//                      lock or ends (launchcli.rs, collect/src/host/launch.rs)
//   --relaunch DATA --pid PID [--open console]
//                      the overlay's launcher after a restart, no window:
//                      waits for the host PID to end, starts the loader's
//                      version's exe as --host and watches it until it holds
//                      the lock; 0 a good start, 4 it did not
//                      start (overlay.log says why), 5 the watch failed after
//                      the start, 64 usage; started only by the ending host
//                      (launchcli.rs, collect/src/host/launch.rs)
//   --start DATA       the overlay shown, or started as `cyberdeck` starts it:
//                      the Start menu's shortcut (launchcli.rs, startmenu.rs)
//   --device DATA      the desk device's link, no window: one sealed session
//                      with the device over TCP, reading DATA/overlay.json,
//                      appending to DATA/overlay-cmd, state in DATA/device.json,
//                      log DATA/logs/device.log; ends when stdin closes (the
//                      host holds the pipe), 1 if another holds its lock, 64
//                      for a bad argv; started only by the host
//                      (device/mod.rs, docs/desk-device-spec.md 5.1)
//   --device-op DATA   one op on the desk device, no window: one JSON object on
//                      stdin, one JSON line on stdout; 0 done, 1 refused, 4
//                      cancelled at the device, 64 usage (device/ops.rs, spec
//                      5.4)
//   --sums             each process's pid, name and private bytes, a JSON
//                      line each, from the collector's walk, and ends
//   --skin-import DATA ZIP [--replace] | --pick
//                      a skin pack's .zip taken into DATA/skins/, one JSON
//                      line and an exit code, no window but --pick's
//                      pickers (packcli.rs, packzip.rs, picker.rs)
//   --skin-export DATA ID ZIP | --pick
//                      the pack ID saved as a .zip; Default as a new pack
//   --skin-get DATA ID the offered pack ID downloaded and taken in, one JSON
//                      line (packget.rs)
//   --skin-remove DATA ID --pick
//                      the pack ID moved to DATA/skins/.replaced/ once a box
//                      has asked, one JSON line
//   --skin-list DATA   the packs in DATA/skins/ and the file name each is
//                      saved under, one JSON line
//   --skin-device DATA ID OUT.CQS
//                      the pack ID as the desk device's, one JSON line; 0
//                      done, 1 refused, 2 usage (device/pack.rs)
//   --show-it --root DIR --sid SID [--cwd DIR] [--home DIR] [--judge-only]
//             [--grace N] [--host-pid N] [--started-before TEXT]
//                      the extension's Show it, no window: one JSON verdict
//                      line and an exit code (0 answered; 2 nothing ended,
//                      no verdict; 3 a process was ended first)
//                      (showcli.rs)
//   --open-chat --root R --sid S --cwd C --home H --transcript T [--title X]
//                      the phone's open of a chat, no window and no output:
//                      the exit code is the open's (2
//                      nothing written; 1 failed after the write; 64 usage)
//                      (openchatcli.rs)
//   --index-sync --format N --data DIR --claude-home DIR --codex-home DIR
//             --gemini-home DIR --copilot-home DIR [--force] --provider NAMES
//                      the chat index sync, for chatqd, no window: one JSON line
//                      and an exit code (0 done; 1 not saved; 3 refused,
//                      nothing written; 64 usage) (indexcli.rs)
//   --board-scan --format 1 --data DIR --claude-home DIR --codex-home DIR
//             --gemini-home DIR --copilot-home DIR --out FILE
//                      the phone's board with the overlay closed, for
//                      chatqd: one pass, no panel and no lock, written to
//                      FILE (0 done; 1 not written; 3 another format; 64
//                      usage) (boardscancli.rs)
//   --chat-act --format 1 --act delete|archive --data DIR --sid S --cwd C
//             --title T --home H --transcript P [--at MS] [--len N] --out FILE
//                      the phone board's archive or delete of one chat, for
//                      chatqd, no window (0 gone; 1 kept; 3 another format;
//                      64 usage) (chatactcli.rs)
//   --recycle PATH...  files and folders into the Recycle Bin,
//                      no window: an exit code (0 gone; 1
//                      one is still there; 64 usage) (recyclecli.rs)
//   --console-of PID   (Windows) the window and the title of PID's console,
//                      for a click on a terminal's chat (terminal.rs)
//   --floor           one empty, fully transparent window: the memory floor
//   --probe            a speech bubble with Hangul, Chinese, Georgia, symbols
//                      and a clock, plus an automatic per-pixel alpha check
//   --cycles N         (probe) hide and re-show N times, once a second
//   --mouse            step 2, the mouse model: a panel with strips that
//                      take clicks while it is locked (mouse.rs)
//   --glued            step 3, the overlay's five windows glued to the
//                      panel: placing, z-order, flash, height (glue.rs)
//   --scale            the five glued windows waiting for the user to
//                      change Windows' display scale; each change is
//                      followed by a re-place and the checks (glue.rs)
//   --poke             (scale) after the self-test, send the spike's own
//                      windows WM_DPICHANGED to another DPI and back, late
//                      and in a check round, with nothing really changed
//   --pretend          (scale) after the self-test, pretend Windows' scale
//                      went to 150% (100% if it is at 150%), and after the
//                      next round back; each window is sent WM_DPICHANGED
//                      as the real change reached them (win32::pretend_dpi)
//   --tray             step 4: tray icon, tooltip, menu, balloons and the
//                      spike's own hotkey, ending in a close balloon and a
//                      4 s delayed exit (tray.rs)
//   --second           (tray) a second instance: only the same hotkey,
//                      which must come back taken
//   --standin          (tray) the hand checks stood in for by messages
//                      posted to the spike's own windows (tray/standin.rs)
//   --gate             step 5, the gate hour: steps 1-4 at once in one
//                      process, drawn from the live data/overlay.json (read
//                      only), the collector's reads stood in for on a worker
//                      thread, a sample a minute and a summary at exit
//                      (gate.rs); implies --exercise
//   --ui-only          (gate) the same without the read-load stand-in and
//                      with overlay.json read once: the 10-minute side run
//   --exercise         (gate) a timer drives chip, card, settings slider,
//                      opacity and click-through; always on with --gate
//   --seconds N        exit by itself after N seconds (default 60); --tray
//                      and --gate then close, 4 s more
//   --console DATA --host-pid PID --open show|quiet
//                      the console, its own process and window: stdin
//                      lines from the host, console-ui.json back, reads
//                      DATA/overlay.json; started by the host, and by the
//                      loopback test (console/mod.rs)
//   --console-spike    (built with the console-spike feature only) the
//                      console's spike, docs/console-slint-spec.md 6: an
//                      activatable, taskbar, drop-target window with the
//                      console's hard parts (console_spike.rs)
//   --auto             (console-spike) shown unactivated and topmost, its
//                      checks run by themselves, then it ends
//
// The spike's modes log to <exe dir>/data/spike.log, the panel to <data
// folder>/logs/overlay-panel.log (selflog.rs). Windows only.

// No console window on start, from the host or a click: a panic
// still reaches the log (selflog::start's hook). Not the test exe: with no
// console of its own, each `cmd` a test starts got a new one, and Windows
// handed every one of them to Windows Terminal as a tab.
#![cfg_attr(not(test), windows_subsystem = "windows")]
// The Settings window is Windows' alone, and with it much of what only it
// calls (phone, packs, prefs). Windows' own clippy finds what is dead there.
// Deferred: DEFERRED.md "The Slint overlay on a Mac"
#![cfg_attr(not(windows), allow(dead_code))]

mod anim;
mod app;
mod art;
mod aside;
mod ask;
mod banner;
mod bars;
mod boardscancli;
mod brief;
// on Windows for its tests alone
#[cfg(any(test, not(windows)))]
#[path = "mac/calc.rs"]
mod calc;
mod card;
mod chatactcli;
mod chip;
mod clock;
mod cmdline;
#[cfg(all(windows, feature = "console-spike"))]
mod console_spike;
// The Slint console (docs/console-slint-spec.md): `--console`'s own run. C1's
// pure parts (model, state) are in it, and C2's skeleton calls some of them;
// the rest are called by the waves that follow.
#[allow(dead_code)]
mod console;
mod controls;
// The desk device's link (docs/desk-device-spec.md): `--device`'s own run.
mod device;
mod events;
mod fade;
mod flatlined;
#[cfg(windows)]
mod gate;
#[cfg(windows)]
mod glue;
mod glyphs;
mod hud;
mod indexcli;
mod kit;
mod launchcli;
mod look;
#[cfg(windows)]
mod maint;
mod menu;
mod model;
mod mood;
#[cfg(windows)]
mod mouse;
mod notes;
mod open;
mod open_native;
mod openchatcli;
#[cfg(not(windows))]
#[path = "mac/osa.rs"]
mod osa;
mod packcli;
mod packget;
mod packs;
mod packzip;
mod panel;
mod permit;
mod phone;
mod pick;
#[cfg_attr(not(windows), path = "mac/picker.rs")]
mod picker;
mod picklog;
mod prefs;
#[cfg(test)]
mod readme_frames;
mod recyclecli;
mod scene;
#[cfg(test)]
mod scratch;
mod selflog;
#[cfg(windows)]
mod settings;
mod showcli;
mod skin;
mod snapshot;
mod speech;
#[cfg(windows)]
mod startmenu;
mod talk;
#[cfg_attr(not(windows), path = "mac/terminal.rs")]
mod terminal;
mod termpick;
mod tipplace;
#[cfg_attr(not(windows), path = "mac/tooltip.rs")]
mod tooltip;
#[cfg(windows)]
mod tray;
mod trayicon;
mod ui;
mod uitime;
mod visor;
mod vstheme;
#[cfg_attr(not(windows), path = "mac/win32.rs")]
mod win32;

use std::path::PathBuf;
use std::time::Duration;

#[cfg(windows)]
use slint::ComponentHandle;
#[cfg(windows)]
use slint::winit_030::WinitWindowAccessor;
#[cfg(windows)]
use win32::HWND;

#[cfg(windows)]
slint::slint! {
    export component Floor inherits Window {
        no-frame: true;
        always-on-top: true;
        background: transparent;
        width: 360px;
        height: 220px;
    }

    export component Probe inherits Window {
        in property <string> clock;
        no-frame: true;
        always-on-top: true;
        background: transparent;
        width: 360px;
        height: 220px;

        // The body is inset 4px so the window's own edge pixels must be
        // see-through too; win32::sample_alpha reads them.
        Rectangle {
            x: 4px;
            y: 4px;
            width: parent.width - 8px;
            height: 180px;
            border-radius: 14px;
            background: #1e1f24;
        }
        // The tail, under the body's left part.
        Path {
            x: 40px;
            y: 183px;
            width: 28px;
            height: 33px;
            fill: #1e1f24;
            commands: "M 0 0 L 28 0 L 2 33 Z";
        }
        VerticalLayout {
            x: 18px;
            y: 12px;
            width: parent.width - 36px;
            height: 166px;
            spacing: 4px;
            Text { text: "한글 채팅 대기열"; font-size: 18px; color: #f0f0f0; }
            Text { text: "聊天队列"; font-size: 18px; color: #f0f0f0; }
            Text { text: "Mk.5"; font-family: "Georgia"; font-size: 20px; color: #f0e0c0; }
            Text { text: "● ◐ ▶ ✓ ⚠ ⏱"; font-size: 18px; color: #9fd0ff; }
            Text { text: root.clock; font-size: 16px; color: #c0c0c0; }
        }
    }
}

#[cfg(windows)]
const WIDTH: i32 = 360;
#[cfg(windows)]
const HEIGHT: i32 = 220;
#[cfg(windows)]
const MARGIN: i32 = 24;

struct Args {
    probe: bool,
    mouse: bool,
    glued: bool,
    scale: bool,
    poke: bool,
    pretend: bool,
    tray: bool,
    second: bool,
    standin: bool,
    gate: bool,
    ui_only: bool,
    console_spike: bool,
    auto: bool,
    seconds: u64,
    cycles: u32,
    /// the panel's run: the host's data folder
    data: Option<PathBuf>,
    /// the panel's run: when the host started it, Unix ms
    since: Option<i64>,
}

fn parse_args() -> Args {
    let mut args = Args {
        probe: false,
        mouse: false,
        glued: false,
        scale: false,
        poke: false,
        pretend: false,
        tray: false,
        second: false,
        standin: false,
        gate: false,
        ui_only: false,
        console_spike: false,
        auto: false,
        seconds: 60,
        cycles: 0,
        data: None,
        since: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut number = || it.next().and_then(|v| v.parse::<u64>().ok());
        match arg.as_str() {
            "--floor" => args.probe = false,
            "--probe" => args.probe = true,
            "--mouse" => args.mouse = true,
            "--glued" => args.glued = true,
            "--scale" => args.scale = true,
            "--poke" => args.poke = true,
            "--pretend" => args.pretend = true,
            "--tray" => args.tray = true,
            "--second" => args.second = true,
            "--standin" => args.standin = true,
            "--gate" => args.gate = true,
            "--ui-only" => (args.gate, args.ui_only) = (true, true),
            // the gate's exercise is always on; the flag names it
            "--exercise" => args.gate = true,
            "--console-spike" => args.console_spike = true,
            "--auto" => args.auto = true,
            "--seconds" => args.seconds = number().expect("--seconds N"),
            "--cycles" => args.cycles = number().expect("--cycles N") as u32,
            "--since" => args.since = number().map(|v| v as i64),
            other if !other.starts_with("--") && args.data.is_none() => {
                args.data = Some(PathBuf::from(other))
            }
            other => panic!("unknown argument {other}"),
        }
    }
    args
}

/// `--host <data> [--open console]`, the arguments after the exe: the
/// data folder (the launcher gives it), and
/// whether the console opens with it (its -Open console); None for any
/// other run, and for no folder. Anything else after the folder is let be.
fn host_args(mut argv: impl Iterator<Item = String>) -> Option<(String, bool)> {
    if argv.next().as_deref() != Some("--host") {
        return None;
    }
    let data = argv.next().filter(|d| !d.is_empty())?;
    let rest: Vec<String> = argv.collect();
    let open = rest
        .windows(2)
        .any(|w| w[0] == "--open" && w[1].eq_ignore_ascii_case("console"));
    Some((data, open))
}

/// The one Windows exe: the watcher (chatqd's lib.rs) when it is started as
/// chatqd.exe or with one of the watcher's words, before anything of the
/// overlay's runs; the overlay otherwise. A build without the `watcher`
/// feature is the overlay alone.
fn main() -> std::process::ExitCode {
    #[cfg(feature = "watcher")]
    {
        let first = std::env::args().nth(1);
        if chatqd::wants(
            &std::env::current_exe().unwrap_or_default(),
            first.as_deref(),
        ) {
            return chatqd::main();
        }
    }
    overlay();
    std::process::ExitCode::SUCCESS
}

fn overlay() {
    // `chatq-overlay --version`: one line, `chatq-overlay <version>`, and
    // nothing else run - what extension/build.js checks before it stages
    // the exe in the VSIX
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("chatq-overlay {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // `--sums`: the collector's walk of Windows' processes, to look at by hand
    if std::env::args().nth(1).as_deref() == Some("--sums") {
        match chatq_overlay_collect::sys::mem::walk() {
            Ok(list) => {
                for p in list.unwrap_or_default() {
                    let line =
                        serde_json::json!({ "pid": p.pid, "name": p.name, "bytes": p.bytes });
                    println!("{line}");
                }
                return;
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    // `--console-of <pid>`: the look at a chat's console (terminal.rs)
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(terminal::ARG) {
        terminal::look(&std::env::args().nth(2).unwrap_or_default());
        return;
    }
    // `--skin-import`, `--skin-export`, `--skin-list`: skin packs as .zip
    // files, one JSON line and an exit code, no Slint (packcli.rs)
    let argv: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // `setup`, `backup`, `hook`: Maintenance's verbs for programs, on piped
    // stdio, before packcli and any Slint (maint/cli.rs)
    #[cfg(windows)]
    if maint::cli::wants(&argv) {
        std::process::exit(maint::cli::main(&argv));
    }
    if packcli::wants(&argv) {
        std::process::exit(packcli::main(&argv));
    }
    // `--index-sync ...`: the chat index sync (indexcli.rs)
    if indexcli::wants(&argv) {
        std::process::exit(indexcli::main(&argv));
    }
    // `--board-scan ...`: chatqd's phone board (boardscancli.rs)
    if boardscancli::wants(&argv) {
        std::process::exit(boardscancli::main(&argv));
    }
    // `--chat-act ...`: the phone board's archive and delete (chatactcli.rs)
    if chatactcli::wants(&argv) {
        std::process::exit(chatactcli::main(&argv));
    }
    // `--recycle ...`: deleted chats into the bin (recyclecli.rs)
    if recyclecli::wants(&argv) {
        std::process::exit(recyclecli::main(&argv));
    }
    // `--relaunch ...`: the overlay's launcher (launchcli.rs), in every build
    if launchcli::wants(&argv) {
        std::process::exit(launchcli::main(&argv));
    }
    // `--show-it ...`: the extension's Show it, before `host_args` so its
    // `--host-pid` stays away from the panel's own (showcli.rs)
    if showcli::wants(&argv) {
        std::process::exit(showcli::run(&argv));
    }
    // `--open-chat ...`: the phone's open, for chatqd (openchatcli.rs)
    if openchatcli::wants(&argv) {
        std::process::exit(openchatcli::run(&argv));
    }
    // `--host <data>`: the overlay's host, before any Slint as well - its
    // panel is this exe again, on the data folder
    if let Some((data, open)) = host_args(std::env::args().skip(1)) {
        #[cfg(windows)]
        startmenu::ensure(&data);
        std::process::exit(chatq_overlay_collect::host::run(
            &data,
            env!("CARGO_PKG_VERSION"),
            open,
        ));
    }
    // `--device <data>`: the desk device's link, no window, started only by
    // the host, before any Slint (device/mod.rs, docs/desk-device-spec.md
    // 5.1). Its own check of the argv comes first: `parse_args` below panics
    // on a flag it does not know.
    match device::args(std::env::args().skip(1)) {
        device::Argv::Data(d) => std::process::exit(device::main(d)),
        device::Argv::Bad => std::process::exit(64),
        device::Argv::Not => {}
    }
    // `--device-op <data>`: one op on the desk device, JSON in and out, before
    // any Slint as well (device/ops.rs, spec 5.4)
    match device::op_args(std::env::args().skip(1)) {
        device::Argv::Data(d) => std::process::exit(device::ops::main(d)),
        device::Argv::Bad => std::process::exit(64),
        device::Argv::Not => {}
    }
    // `--console <data> --host-pid <pid> --open show|quiet`: the Slint console,
    // a process of its own with its own backend hook (console/mod.rs)
    if let Some(args) = console::args(std::env::args().skip(1)) {
        std::process::exit(console::main(args));
    }
    // `--settings [<page>] [<zip|folder>]`: the Settings window, a process of
    // its own with its own backend hook (settings/mod.rs); there is none off
    // Windows, and it writes nothing there. There is no other spelling of it:
    // `parse_args` below panics on any word it does not know.
    #[cfg(windows)]
    if let Some(args) = settings::args(std::env::args().skip(1)) {
        std::process::exit(settings::main(args));
    }
    #[cfg(not(windows))]
    if std::env::args().nth(1).as_deref() == Some("--settings") {
        std::process::exit(2);
    }
    let args = parse_args();
    #[cfg(not(windows))]
    if args.data.is_none() {
        eprintln!("chatq-overlay: no data folder given");
        std::process::exit(2);
    }
    let mode = if args.data.is_some() {
        "ui"
    } else if args.console_spike {
        "console-spike"
    } else if args.ui_only {
        "ui-only"
    } else if args.gate {
        "gate"
    } else if args.tray {
        "tray"
    } else if args.mouse {
        "mouse"
    } else if args.scale {
        "scale"
    } else if args.glued {
        "glued"
    } else if args.probe {
        "probe"
    } else {
        "floor"
    };
    // --poke, --pretend, --second and --standin named too: a log line says which run it came from
    let flag = |on: bool, name: &str| {
        if on {
            format!(" {name}")
        } else {
            String::new()
        }
    };
    let tests = format!(
        "{}{}{}{}",
        flag(args.poke, "--poke"),
        flag(args.pretend, "--pretend"),
        flag(args.second, "--second"),
        flag(args.standin, "--standin")
    );
    // The panel runs as long as its host: no run time, so the watchdog's is
    // out of reach (100 years). It logs in its host's data folder, as the
    // host's own logs are, a sample a minute: nothing of it goes elsewhere.
    let (log, seconds, every) = match &args.data {
        Some(data) => (
            data.join("logs").join("overlay-panel.log"),
            100 * 365 * 86_400,
            Duration::from_secs(60),
        ),
        None => (
            selflog::data_dir().join("spike.log"),
            args.seconds,
            Duration::from_secs(10),
        ),
    };
    selflog::start(
        log,
        &format!(
            "{mode}{tests} --seconds {} --cycles {}",
            args.seconds, args.cycles
        ),
        seconds,
        every,
    );

    // The console spike is a window the user works in: activated on show
    // (but not in its --auto run, which must not take the keyboard), in the
    // taskbar, a drop target. Every other mode keeps the overlay's three.
    let console = args.console_spike;
    let active = console && !args.auto;
    win32::backend()
        .with_winit_window_attributes_hook(move |attrs| {
            selflog::line(&format!(
                "winit attributes: transparent={} visible={}",
                attrs.transparent, attrs.visible
            ));
            // active=false: winit's set_visible then shows with SW_SHOWNOACTIVATE
            // every time; with the default (true) it uses SW_SHOW, which
            // activates (winit window_state.rs, WindowFlags::apply_diff).
            // No drag and drop: skips winit's OleInitialize and RegisterDragDrop.
            // skip_taskbar: otherwise winit calls ITaskbarList::AddTab on create
            // and again whenever Explorer restarts (TaskbarCreated), whatever
            // the window's styles say (winit window.rs, InitData::on_create).
            win32::window_attributes(attrs.with_active(active), console, console)
        })
        .select()
        .expect("winit backend with the software renderer");

    if let Some(data) = args.data {
        app::run(data, args.since);
    } else {
        #[cfg(windows)]
        spike(&args);
    }
    selflog::finish();
}

/// The runs with no data folder: the M9 spike's modes, Windows only as the
/// Win32 they try out is.
#[cfg(windows)]
fn spike(args: &Args) {
    // Bottom-right of the work area, out of the user's way.
    let work = win32::work_area();
    let (x, y) = (work.right - WIDTH - MARGIN, work.bottom - HEIGHT - MARGIN);

    // Kept alive until the loop ends; dropping a Timer stops it.
    let mut timers = Vec::new();
    if args.console_spike {
        #[cfg(feature = "console-spike")]
        console_spike::run(args.auto, args.seconds);
        #[cfg(not(feature = "console-spike"))]
        panic!("--console-spike: this exe was built without the console-spike feature");
    } else if args.gate {
        gate::run(args.ui_only, args.seconds);
    } else if args.tray {
        tray::run(args.second, args.standin, args.seconds);
    } else if args.mouse {
        mouse::start(work);
        run(args.seconds);
    } else if args.glued || args.scale {
        glue::start(args.scale, args.poke, args.pretend);
        run(args.seconds);
    } else if args.probe {
        han_fallbacks();
        let probe = Probe::new().unwrap();
        probe.set_clock(win32::local_hms().into());
        let weak = probe.as_weak();
        timers.push(repeat(Duration::from_secs(1), move || {
            if let Some(p) = weak.upgrade() {
                p.set_clock(win32::local_hms().into());
            }
        }));
        timers.push(repeat(Duration::from_secs(5), || {
            if let Some(hwnd) = win32::our_hwnd() {
                win32::reassert_topmost(hwnd);
            }
        }));
        let cycles = args.cycles;
        let p = probe.clone_strong();
        show_no_activate(&probe, x, y, move |hwnd| {
            selflog::line(&win32::dwm_evidence(hwnd));
            later(1500, move || alpha_check("start", hwnd));
            later(3000, move || {
                cycle(p, hwnd, 0, cycles, CycleStats::default())
            });
        });
        run(args.seconds);
    } else {
        let floor = Floor::new().unwrap();
        show_no_activate(&floor, x, y, |hwnd| {
            selflog::line(&win32::dwm_evidence(hwnd))
        });
        run(args.seconds);
    }
    drop(timers);
}

/// Left alone, fontique asks DirectWrite for one Han font with no locale and
/// gets Yu Gothic (Japanese), which has no simplified forms: 队 in 聊天队列
/// was drawn as nothing at all, not even a box. A list of our own replaces
/// that pick, since fontique asks the system only for keys it has no list for.
fn han_fallbacks() {
    use slint::fontique_011::fontique::{FallbackKey, Script};
    let mut collection = slint::fontique_011::shared_collection();
    #[cfg(windows)]
    let names = [
        "Malgun Gothic",
        "Microsoft YaHei",
        "Microsoft JhengHei",
        "Yu Gothic",
    ];
    // the same order on a Mac: Hangul's face first, then simplified,
    // traditional, Japanese. Not PingFang: fontique cannot draw it, takes
    // Heiti in its place when it asks the system, and a list of our own
    // stops it asking
    #[cfg(not(windows))]
    let names = [
        "Apple SD Gothic Neo",
        "Heiti SC",
        "Heiti TC",
        "Hiragino Sans",
    ];
    let mut families = Vec::new();
    let mut missing = Vec::new();
    for name in names {
        match collection.family_id(name) {
            Some(id) => families.push(id),
            None => missing.push(name),
        }
    }
    let not_found = if missing.is_empty() {
        String::new()
    } else {
        format!(", not {}", missing.join(", "))
    };
    selflog::line(&format!(
        "han fallbacks: {} of {} families found{not_found}",
        families.len(),
        names.len()
    ));
    collection.set_fallbacks(
        FallbackKey::new(Script::from_bytes(*b"Hani"), None),
        families.into_iter(),
    );
}

/// The speech box's face, Rajdhani (hud::SAY_FACE), built in: Medium,
/// SemiBold and Bold, OFL (fonts/Rajdhani-OFL.txt; THIRD-PARTY-NOTICES.html
/// carries it beside the exe). Registered with this thread's text stack
/// before anything is measured in it.
fn bundled_faces() {
    use slint::fontique_011::fontique::Blob;
    let mut collection = slint::fontique_011::shared_collection();
    let faces: [&'static [u8]; 3] = [
        include_bytes!("../fonts/Rajdhani-Medium.ttf"),
        include_bytes!("../fonts/Rajdhani-SemiBold.ttf"),
        include_bytes!("../fonts/Rajdhani-Bold.ttf"),
    ];
    let n: usize = faces
        .into_iter()
        .map(|b| {
            collection
                .register_fonts(Blob::new(std::sync::Arc::new(b)), None)
                .len()
        })
        .sum();
    selflog::line(&format!("bundled faces: {n} of 3 registered"));
}

#[cfg(windows)]
fn run(seconds: u64) {
    slint::Timer::single_shot(Duration::from_secs(seconds), || {
        let _ = slint::quit_event_loop();
    });
    slint::run_event_loop_until_quit().unwrap();
}

#[cfg(windows)]
fn repeat(interval: Duration, f: impl FnMut() + 'static) -> slint::Timer {
    let timer = slint::Timer::default();
    timer.start(slint::TimerMode::Repeated, interval, f);
    timer
}

#[cfg(windows)]
fn later(ms: u64, f: impl FnOnce() + 'static) {
    slint::Timer::single_shot(Duration::from_millis(ms), f);
}

#[cfg(windows)]
/// Slint creates every window hidden when the event loop starts (it registers
/// each new adapter for creation, winitwindowadapter.rs). Wait for that, give
/// the HWND the overlay's styles while it is still hidden, and only then show.
fn show_no_activate<C: ComponentHandle + 'static>(
    c: &C,
    x: i32,
    y: i32,
    shown: impl FnOnce(HWND) + 'static,
) {
    c.window().set_position(slint::PhysicalPosition::new(x, y));
    let c = c.clone_strong();
    slint::spawn_local(async move {
        let winit_window = c.window().winit_window().await.expect("winit window");
        let hwnd = win32::hwnd_of(&winit_window);
        selflog::line(&format!(
            "created hidden: visible={} exstyle={:#010x}",
            win32::is_visible(hwnd),
            win32::exstyle(hwnd)
        ));
        win32::make_overlay(hwnd);
        let before = win32::foreground();
        c.show().unwrap();
        let after = win32::foreground();
        selflog::line(&format!(
            "shown: exstyle={:#010x} styles_ok={} foreground {:?} -> {:?} (ours: {})",
            win32::exstyle(hwnd),
            win32::styles_ok(win32::exstyle(hwnd)),
            before.0,
            after.0,
            win32::is_ours(after)
        ));
        shown(hwnd);
    })
    .unwrap();
}

#[cfg(windows)]
/// Puts a magenta window right behind the probe, reads screen pixels where
/// the probe should be see-through and where it is filled, saves a picture of
/// the area to data/, then removes the magenta window.
fn alpha_check(label: &'static str, hwnd: HWND) {
    let rect = win32::window_rect(hwnd);
    let magenta = win32::magenta_behind(hwnd, rect);
    later(600, move || {
        selflog::line(&format!(
            "alpha check {label}: {}",
            win32::sample_alpha(hwnd, rect)
        ));
        let path = selflog::data_dir().join(format!("probe-{label}.bmp"));
        win32::save_screen_bmp(rect, &path);
        win32::destroy(magenta);
    });
}

#[cfg(windows)]
#[derive(Default)]
struct CycleStats {
    styles_ok: u32,
    foreground_changed: u32,
    foreground_ours: u32,
}

#[cfg(windows)]
/// One hide/show cycle a second: hide, 400 ms later show again through
/// Slint (winit's SW_SHOWNOACTIVATE, see main), and read back the extended
/// styles and the foreground window around the show.
fn cycle(p: Probe, hwnd: HWND, n: u32, total: u32, mut stats: CycleStats) {
    if n == total {
        if total > 0 {
            selflog::line(&format!(
                "cycles done: {total}; styles intact {}/{total}; foreground changed {}/{total}; foreground ours {}/{total}; winit style rewrites undone so far {}",
                stats.styles_ok,
                stats.foreground_changed,
                stats.foreground_ours,
                win32::style_fixes()
            ));
            later(1000, move || alpha_check("after-cycles", hwnd));
        }
        return;
    }
    p.hide().unwrap();
    later(400, move || {
        let before = win32::foreground();
        p.show().unwrap();
        let ex = win32::exstyle(hwnd);
        let after = win32::foreground();
        let ok = win32::styles_ok(ex);
        stats.styles_ok += ok as u32;
        stats.foreground_changed += (before != after) as u32;
        selflog::line(&format!(
            "cycle {}: exstyle={ex:#010x} ok={ok} foreground {:?} -> {:?}",
            n + 1,
            before.0,
            after.0
        ));
        later(600, move || {
            // Read again just before the next hide, so a late activation counts too.
            stats.foreground_ours +=
                (win32::is_ours(after) || win32::is_ours(win32::foreground())) as u32;
            cycle(p, hwnd, n + 1, total, stats)
        });
    });
}

#[cfg(test)]
mod tests {
    use super::host_args;

    #[test]
    fn the_host_takes_its_data_folder() {
        let host = |a: &[&str]| host_args(a.iter().map(|s| s.to_string()));
        assert_eq!(
            host(&["--host", r"C:\t\data"]),
            Some((r"C:\t\data".into(), false))
        );
        // -Open console, as the launcher hands it on
        assert_eq!(
            host(&["--host", r"C:\t\data", "--open", "console"]),
            Some((r"C:\t\data".into(), true))
        );
        assert_eq!(
            host(&["--host", "d", "--open", "other"]),
            Some(("d".into(), false))
        );
        assert_eq!(host(&["--host", "d", "--open"]), Some(("d".into(), false)));
        assert_eq!(host(&["--host"]), None);
        assert_eq!(host(&["--host", ""]), None);
        // the panel's own run is not the host
        assert_eq!(host(&[r"C:\t\data", "--since", "5"]), None);
    }
}
