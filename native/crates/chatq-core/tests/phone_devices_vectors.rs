//! native/vectors/phone-devices.json: what [joindevices](chatq_core::joindevices)
//! makes of a Join `listDevices` body, as ConvertFrom-ChatqJoinDevices does
//! under each PowerShell.

mod common;

use chatq_core::joindevices::parse;
use common::{Case, Report};
use serde_json::{Value, json};

fn run(case: &Case) -> Value {
    match parse(case.input["body"].as_str().unwrap()) {
        Ok(list) => json!({
            "code": null,
            "error": null,
            "rows": list.iter().map(|d| json!({
                "id": d.id, "name": d.name, "model": d.model, "type": d.kind,
            })).collect::<Vec<_>>(),
        }),
        Err(r) => json!({ "code": r.code, "error": r.error, "rows": [] }),
    }
}

#[test]
fn join_s_list_is_read_as_powershell_reads_it() {
    let mut report = Report::new("phone-devices.json");
    for case in common::load("phone-devices") {
        for fl in case.flavours() {
            report.check(&case, fl, &run(&case));
        }
    }
    report.finish();
}
