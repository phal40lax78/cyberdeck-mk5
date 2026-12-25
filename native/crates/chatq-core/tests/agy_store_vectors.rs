//! native/vectors/agy-store.json: the one `brain\<id>` check
//! (`Get-ChatAgyStore`, src/core.ps1) as [chatq_core::runpre::agy_store] and
//! [chatq_core::runpre::app_data_dir] answer it: the home and id of an
//! Antigravity chat from its transcript path, and the `--app_data_dir` its
//! home needs.

mod common;

use chatq_core::runpre::{agy_store, app_data_dir};
use common::{Report, load};
use serde_json::json;

#[test]
fn every_transcript_path_as_powershell_reads_it() {
    let mut r = Report::new("agy-store.json");
    for c in load("agy-store") {
        let got = match agy_store(c.input["path"].as_str().expect("a path")) {
            None => json!({"found": false, "home": null, "id": null, "appDataDir": null}),
            Some(s) => {
                json!({"found": true, "home": s.home, "id": s.id, "appDataDir": app_data_dir(&s)})
            }
        };
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}
