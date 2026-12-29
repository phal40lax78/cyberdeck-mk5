//! The permission guard's path rule on a Mac against
//! native/vectors/permit-path-mac.json, written by hand from PowerShell's
//! non-Windows branches, which are gone. `canon_unix` is plain text work and
//! runs on every target; what goes through the whole guard runs off Windows.

use chatq_core::permit::canon_unix;
use serde_json::Value;

const VECTORS: &str = include_str!("../../../vectors/permit-path-mac.json");

fn cases(kind: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(VECTORS).unwrap();
    let c = v[kind].as_array().unwrap().clone();
    assert!(!c.is_empty(), "{kind}");
    c
}

fn text<'a>(c: &'a Value, key: &str) -> &'a str {
    c[key].as_str().unwrap()
}

#[test]
fn a_mac_path_is_made_full_and_nothing_is_cut_from_its_names() {
    for c in cases("canon") {
        let got = canon_unix(text(&c, "path"), text(&c, "cwd"));
        assert_eq!(got.as_deref(), c["want"].as_str(), "{c}");
    }
    // no folder to make a relative one full against, and a NUL, fail closed
    assert_eq!(canon_unix("x", ""), None);
    assert_eq!(canon_unix("/a\0b", "/"), None);
}

#[cfg(not(windows))]
mod whole {
    use super::*;
    use chatq_core::permit::{Where, command_names_dir_in, path_under_in};
    use chatq_core::permitbridge::State;
    use chatq_core::permitbridge::rule::rule;
    use serde_json::json;

    const HOME: &str = "/Users/me";

    fn fill(c: &Value, key: &str) -> String {
        text(c, key).replace("{home}", HOME)
    }

    fn here(cwd: &str) -> Where {
        Where {
            home: HOME.into(),
            cwd: cwd.into(),
            machine: String::new(),
        }
    }

    #[test]
    fn a_path_is_under_the_data_folder_by_its_mac_form() {
        for c in cases("under") {
            let got = path_under_in(&fill(&c, "path"), &fill(&c, "dir"), &here(text(&c, "cwd")));
            assert_eq!(got, c["want"].as_bool().unwrap(), "{c}");
        }
    }

    #[test]
    fn a_command_names_the_data_folder_by_its_mac_forms() {
        for c in cases("command") {
            let got = command_names_dir_in(
                &fill(&c, "command"),
                &fill(&c, "dir"),
                &here(text(&c, "cwd")),
            );
            assert_eq!(got, c["want"].as_bool().unwrap(), "{c}");
        }
    }

    /// The hole the Windows rule left: cut at the colon, this was `/x`.
    #[test]
    fn the_phone_is_never_asked_to_edit_the_data_folder_by_a_colon_path() {
        let st = State::new(
            "job",
            "run",
            60,
            &chatq_core::permitrun::config(&json!({}), FL),
        );
        let input = json!({"file_path": "/x:/../Users/me/chatq/data/config.json"});
        let said = rule(
            "Edit",
            Some(&input),
            &st,
            "/Users/me/chatq/data",
            &here("/usr"),
        )
        .unwrap();
        assert!(
            said.as_deref()
                .is_some_and(|s| s.contains("chatq's own files")),
            "{said:?}"
        );
    }

    /// Read as a folder `~` under where claude runs, this passed.
    #[test]
    fn the_phone_is_never_asked_to_edit_the_data_folder_by_a_tilde_path() {
        let st = State::new(
            "job",
            "run",
            60,
            &chatq_core::permitrun::config(&json!({}), FL),
        );
        let input = json!({"file_path": "~/chatq/data/config.json"});
        let data = format!("{HOME}/chatq/data");
        let said = rule("Write", Some(&input), &st, &data, &here("/usr")).unwrap();
        assert!(
            said.as_deref()
                .is_some_and(|s| s.contains("chatq's own files")),
            "{said:?}"
        );
    }

    const FL: chatq_core::time::Flavour = chatq_core::time::Flavour::Core;
}
