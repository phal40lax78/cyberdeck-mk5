// What every kind's vector test shares: native/vectors/overlay-console.json
// read once, and kit/testkit.rs's runner on it.

use crate::kit::testkit;
use serde_json::Value;
use std::sync::OnceLock;

fn file() -> &'static Value {
    static FILE: OnceLock<Value> = OnceLock::new();
    FILE.get_or_init(|| testkit::load("overlay-console"))
}

/// Runs `port` on each case of `kind`: its answer must equal PowerShell's
/// (each edition's, where they differ). Returns how many cases ran.
pub fn check(kind: &str, port: impl Fn(&Value) -> Value) -> usize {
    testkit::check(file(), kind, port)
}
