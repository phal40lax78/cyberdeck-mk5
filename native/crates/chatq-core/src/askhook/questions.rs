//! The questions of an AskUserQuestion call, whole and in order, and their
//! comparison: [ConvertTo-ChatqAskQuestions](src/ask.ps1),
//! [Get-ChatqAskQuestionsOf](src/ask.ps1) and
//! [Test-ChatqAskSame](src/ask.ps1). What an answer is checked against and
//! what the transcript's pending call is compared with both start here,
//! before any cut. Vector: native/vectors/ask-hook.json.

use crate::gates::unroll;
use crate::json::{get, to_ps_string, truthy};
use serde_json::Value;

/// One question: `t` its text, `h` its header, `m` multiSelect, `o` its
/// options as (label, description).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub t: String,
    pub h: String,
    pub m: bool,
    pub o: Vec<(String, String)>,
}

/// `@($v)` of a member that may be missing, one value or a list: its items.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
    }
}

/// `Get-ChatField $o $name` taken as one value (`$x = ...`, `[string](...)`,
/// `[bool](...)`): `return $p.Value` unrolls a list of one (or none) by one
/// level, so `[[{...}]]` is read as `[{...}]`.
fn field<'a>(o: &'a Value, name: &str) -> Option<&'a Value> {
    unroll(get(Some(o), name))
}

/// `[string](Get-ChatField $o $name)`
fn text(o: &Value, name: &str) -> String {
    to_ps_string(field(o, name))
}

/// [ConvertTo-ChatqAskQuestions](src/ask.ps1): the questions of a call's
/// input. An item that is falsy is skipped, as `if (-not $q)` skips it.
pub fn from_input(call_input: &Value) -> Vec<Question> {
    items(field(call_input, "questions"))
        .into_iter()
        .filter(|q| truthy(Some(q)))
        .map(|q| Question {
            t: text(q, "question"),
            h: text(q, "header"),
            m: truthy(field(q, "multiSelect")),
            // `@(Get-ChatField ...)` in the loop head collects the outputs, one
            // per item of the list: no second unroll, unlike `$qs = ...` above
            o: items(get(Some(q), "options"))
                .into_iter()
                .filter(|o| truthy(Some(o)))
                .map(|o| (text(o, "label"), text(o, "description")))
                .collect(),
        })
        .collect()
}

/// [Get-ChatqAskQuestionsOf](src/ask.ps1): the questions of a request's raw
/// JSON, read as a transcript's are. Text that is no JSON, or an empty one,
/// gives none (D3: serde_json is strict where 5.1 is not).
pub fn of_raw(questions_raw: &str) -> Vec<Question> {
    if questions_raw.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(&format!("{{\"questions\":{questions_raw}}}")) {
        Ok(o) => from_input(&o),
        Err(_) => Vec::new(),
    }
}

/// [Test-ChatqAskSame](src/ask.ps1): two sets of questions the same. As
/// many questions, as many options in each, compared place by place and
/// ordinally (case counts): text, header, multiSelect, every label and
/// description. Order counts, since the phone answers by index.
///
/// Known difference: PowerShell's `-cne` is culture-sensitive, so two texts
/// that differ only by an ignorable character (U+00AD, U+200D, NUL) count as
/// the same there and as different here. Porting the collation rules needs
/// ICU; the text comes from Claude's own tool call, which does not carry
/// them. The vector holds no such case; the test below pins the Rust side.
pub fn same(a: &[Question], b: &[Question]) -> bool {
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn q(t: &str, labels: &[&str]) -> Question {
        Question {
            t: t.into(),
            h: String::new(),
            m: false,
            o: labels
                .iter()
                .map(|l| ((*l).into(), String::new()))
                .collect(),
        }
    }

    #[test]
    fn the_questions_of_a_call_in_order_with_what_is_missing_empty() {
        let v = json!({"questions": [
            {"question": "Which?", "header": "H", "multiSelect": true,
             "options": [{"label": "A", "description": "da"}, {"label": "B"}]},
            null, false, {"question": 5}
        ]});
        let qs = from_input(&v);
        assert_eq!(qs.len(), 2);
        assert_eq!(qs[0].t, "Which?");
        assert!(qs[0].m);
        assert_eq!(
            qs[0].o,
            vec![("A".into(), "da".into()), ("B".into(), "".into())]
        );
        assert_eq!(qs[1].t, "5");
        assert!(qs[1].o.is_empty());
        assert!(from_input(&json!({})).is_empty());
    }

    #[test]
    fn raw_questions_that_do_not_parse_are_none() {
        assert!(of_raw("").is_empty());
        assert!(of_raw("[{\"question\":").is_empty());
        assert_eq!(of_raw("[{\"question\":\"a\"}]").len(), 1);
    }

    #[test]
    fn same_compares_place_by_place_and_by_case() {
        assert!(same(&[q("A", &["x"])], &[q("A", &["x"])]));
        assert!(!same(&[q("A", &["x"])], &[q("a", &["x"])]));
        assert!(!same(&[q("A", &["x"])], &[q("A", &["x", "y"])]));
        assert!(!same(&[q("A", &["x", "y"])], &[q("A", &["y", "x"])]));
    }

    #[test]
    fn same_is_ordinal_where_powershell_is_culture_sensitive() {
        // PowerShell says the same for these; see the doc comment of `same`.
        assert!(!same(&[q("a\u{AD}b", &[])], &[q("ab", &[])]));
        assert!(!same(&[q("a\u{200D}b", &[])], &[q("ab", &[])]));
    }
}
