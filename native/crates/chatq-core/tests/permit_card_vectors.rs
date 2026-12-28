//! native/vectors/permit-card.json: [permitcard]'s card and push against
//! src/permit.ps1's New-ChatqPermitCardJson and Get-ChatqPermitPushText,
//! under both PowerShells.

mod common;

use chatq_core::culture::Culture;
use chatq_core::permitcard::{Excerpt, card_json, push_text};
use chatq_core::risk::Risk;
use chatq_core::time::{Zone, parse_stamp};
use chrono::FixedOffset;
use common::{Report, load};
use serde_json::json;

#[test]
fn the_card_and_the_push_are_powershells() {
    let mut r = Report::new("permit-card");
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    for case in load("permit-card") {
        let i = &case.input;
        let text = |k: &str| i[k].as_str().unwrap_or_default().to_string();
        let shown = Excerpt {
            what: text("what"),
            detail: text("detail"),
            hidden: i["hidden"].as_bool().unwrap(),
        };
        let job = json!({"title": i["title"], "cwd": i["cwd"], "seq": i["seq"]});
        for fl in case.flavours() {
            let until = parse_stamp(&text("until"), fl).unwrap();
            let digest = "0123456789abcdefghijkl";
            let got = json!({
                // PowerShell sends no labels, so the vector has none
                "card": card_json(&text("tool"), &shown, Risk::default(), &job, digest, until, fl),
                "push": push_text(&text("tool"), &job, until, zone, &Culture::invariant()),
            });
            r.check(&case, fl, &got);
        }
    }
    r.finish();
}
