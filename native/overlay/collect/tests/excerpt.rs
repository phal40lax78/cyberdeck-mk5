//! card::excerpt against native/vectors/permit-excerpt.json, which
//! tests/vectors/permit-excerpt.ps1 makes from Get-ChatqPermitExcerpt.

mod common;

use chatq_core::json::parse_tolerant_in;
use chatq_overlay_collect::card::excerpt::permit_excerpt;
use serde_json::json;

#[test]
fn the_permit_excerpt_vectors_hold() {
    let mut report = common::Report::new("permit-excerpt");
    for case in common::load("permit-excerpt") {
        let text = |k: &str| case.input[k].as_str().expect(k);
        for fl in case.flavours() {
            let input = parse_tolerant_in(text("inputRaw").as_bytes(), fl).value;
            // no drive here is mapped: a UNC path alone is the network's
            let network = |p: &str| p.starts_with(r"\\") || p.starts_with("//");
            let got = permit_excerpt(text("tool"), input.as_ref(), text("cwd"), fl, &network);
            let got = json!({"what": got.what, "detail": got.detail, "hidden": got.hidden});
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}
