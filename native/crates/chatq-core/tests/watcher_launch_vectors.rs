//! native/vectors/watcher-launch.json: the PowerShell watcher's launch as
//! Get-ChatqWatcherLaunch builds it, [ps_watcher_command_sep] with Windows'
//! `\` on every system and [ps_watcher_args] around it. The `outbox` cases
//! are the sender's, as Get-ChatqOutboxLaunch builds it (checked on Windows,
//! whose arguments they are).

mod common;

use chatq_core::launch::{
    encode_command, ps_outbox_args, ps_outbox_command_sep, ps_watcher_args, ps_watcher_command_sep,
};
use chatq_core::time::Flavour;
use common::{Report, load};
use serde_json::json;

#[test]
fn every_launch_as_powershell_builds_it() {
    let mut r = Report::new("watcher-launch.json");
    for c in load("watcher-launch") {
        let i = &c.input;
        let s = |k: &str| {
            i[k].as_str()
                .unwrap_or_else(|| panic!("'{}': no {k}", c.name))
        };
        if i["outbox"] == true {
            if !cfg!(windows) {
                continue;
            }
            let env = |n: &str| i["env"][n].as_str().map(String::from);
            let full = ps_outbox_command_sep(s("script"), s("logDir"), &env, '\\');
            for fl in c.flavours() {
                // only a pwsh host begins it with Windows PowerShell's module
                // path; the host here always does
                let mut cmd = full.as_str();
                if fl == Flavour::Desktop {
                    cmd = &full[full.find("$env:CHATQ_OVERLAY").unwrap()..];
                }
                let mut args = ps_outbox_args(cmd);
                *args.last_mut().unwrap() = encode_command(cmd);
                r.check(
                    &c,
                    fl,
                    &json!({"exe": s("psExe"), "args": args, "command": cmd}),
                );
            }
            continue;
        }
        let cmd = ps_watcher_command_sep(
            s("script"),
            s("logDir"),
            i["claude"].as_str(),
            i["codex"].as_str(),
            i["antigravity"].as_str(),
            i["copilotcli"].as_str(),
            '\\',
        );
        let got = json!({"exe": s("psExe"), "args": ps_watcher_args(&cmd), "command": cmd});
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}
