// What a vector test shares (docs/settings-window-spec.md 5.5): a file of
// native/vectors read, its cases of one kind picked, and a runner that hands
// each to the port and compares its answer with what PowerShell said.
// console/testkit.rs and phone/testkit.rs each name their file.

use serde_json::Value;

/// native/vectors/<name>.json, its BOM aside.
pub fn load(name: &str) -> Value {
    let path = format!("{}/../vectors/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(bytes).unwrap()
}

/// Every case of `kind` as (name, input) and the answers PowerShell gave,
/// one per edition where they differ. Fails if the kind has no case, so a
/// kind left out of the file cannot pass by checking nothing.
fn cases<'a>(file: &'a Value, kind: &str) -> Vec<(&'a str, &'a Value, Vec<&'a Value>)> {
    let out: Vec<_> = file["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["input"]["kind"].as_str() == Some(kind))
        .map(|c| {
            let wants = match c.get("expect") {
                Some(w) => vec![w],
                None => c["expectByEdition"].as_object().unwrap().values().collect(),
            };
            (c["name"].as_str().unwrap(), &c["input"], wants)
        })
        .collect();
    assert!(!out.is_empty(), "no case of kind {kind}");
    out
}

/// Runs `port` on each case of `kind` in `file`: its answer must equal
/// PowerShell's (each edition's, where they differ). Returns how many cases
/// ran.
pub fn check(file: &Value, kind: &str, port: impl Fn(&Value) -> Value) -> usize {
    let all = cases(file, kind);
    for (name, input, wants) in &all {
        let got = port(input);
        for want in wants {
            assert_eq!(&got, *want, "{name}");
        }
    }
    all.len()
}
