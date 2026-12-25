//! native/vectors/ask-plugin.json: [chatq_core::askplugin] against
//! src/ask.ps1's Get-ChatqAskHookPsLine, Get-ChatqAskHookCommand,
//! Get-ChatqCheckpointHookCommand, Get-ChatqSaverHookCommand,
//! Get-ChatqPluginWant, Get-ChatqAskPluginVersion and the files
//! Write-ChatqAskPlugin writes, under both PowerShells (native/SPEC.md 5.5.3).
//! The hooks' decision is the case's: native names input.exe, else
//! PowerShell. The version is compared after its `<chatq version>-`.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::askplugin::{self, Site};
use common::{Report, load};
use serde_json::{Value, json};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

#[test]
fn every_plugin_text_as_powershell_writes_it() {
    let cases = load("ask-plugin");
    let mut report = Report::new("ask-plugin.json");
    for case in &cases {
        for fl in case.flavours() {
            let i = &case.input;
            let root = s(&i["root"]);
            let exe = (i["native"] == json!(true)).then(|| s(&i["exe"]));
            let ps = askplugin::windows_ps(s(&i["systemRoot"]));
            let site = Site {
                root,
                data: s(&i["data"]),
                ps: &ps,
                exe,
            };
            let want = askplugin::wanted(&i["config"], i["saver"] == json!(true), fl);
            let v = askplugin::version("9.9.9", want, &site);
            let files = askplugin::plugin_files("9.9.9", want, &site);
            let got = json!({
                "want": {"ask": want.ask, "checkpoint": want.checkpoint, "saver": want.saver},
                "psLine": askplugin::ps_line(&site),
                "askCommand": askplugin::ask_command(&site),
                "checkpointCommand": askplugin::checkpoint_command(&site),
                // the checkpoint's text does not take the binary: the native
                // case's is the PowerShell case's
                "checkpointCommandPs": askplugin::checkpoint_command(&site),
                "saverCommand": askplugin::saver_command(root),
                "manualCommand": askplugin::ps_line(&site),
                "hash": v.strip_prefix("9.9.9-").unwrap_or(&v),
                "files": files.iter().map(|(_, f)| f).collect::<Vec<_>>(),
            });
            report.check(case, fl, &got);
        }
    }
    report.finish();
}
