//! native/vectors/providers.json: the data of [$script:ChatProviders]
//! (src/providers.ps1) as [chatq_core::provider::PROVIDERS] holds it: the
//! keys in order, and for each key its gauge letters, its CLI's name, the variables that name
//! the CLI and move its home, the mode words with the CLI's argument for
//! each, and the words of a chat held open elsewhere.

mod common;

use chatq_core::provider::{PROVIDERS, provider};
use common::{Report, load};
use serde_json::{Map, Value, json};

#[test]
fn every_providers_data_as_powershell_holds_it() {
    let mut r = Report::new("providers.json");
    for c in load("providers") {
        let got = match c.input["key"].as_str() {
            None => json!(PROVIDERS.iter().map(|p| p.key).collect::<Vec<_>>()),
            Some(k) => {
                let p = provider(k).expect("a provider of the table");
                let modes: Map<String, Value> = p
                    .modes
                    .iter()
                    .map(|(w, a)| (w.to_string(), json!(a)))
                    .collect();
                json!({
                    "letter": p.letter,
                    "exe": p.exe,
                    "exeEnv": p.exe_env,
                    "homeEnv": p.home_env,
                    "modes": modes,
                    "held": p.held.as_ref().map(|h| json!({"why": h.why, "said": h.said, "gaveUp": h.gave_up})),
                })
            }
        };
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}
