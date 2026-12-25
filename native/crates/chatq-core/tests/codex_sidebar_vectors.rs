//! native/vectors/codex-sidebar.json: the process half of the Codex sidebar
//! test (`Test-ChatCodexSidebarProc`, src/codex-appserver.ps1) as
//! [chatq_core::live::procs::codex_sidebar_of] answers it.

mod common;

use chatq_core::live::procs::codex_sidebar_of;
use chatq_core::live::types::Proc;
use common::{Report, load};
use serde_json::json;

#[test]
fn every_process_list_as_powershell_reads_it() {
    let mut r = Report::new("codex-sidebar.json");
    for c in load("codex-sidebar") {
        let list: Vec<Proc> = c.input["processes"]
            .as_array()
            .expect("processes")
            .iter()
            .map(|p| Proc {
                pid: p["pid"].as_u64().expect("pid") as u32,
                parent: p["parent"].as_u64().expect("parent") as u32,
                name: p["name"].as_str().expect("name").to_string(),
                created: None,
            })
            .collect();
        let got = json!({"sidebar": codex_sidebar_of(&list)});
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}
