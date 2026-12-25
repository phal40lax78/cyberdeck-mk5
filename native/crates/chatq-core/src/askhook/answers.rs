//! The phone's answer turned into the answers Claude reads:
//! [ConvertTo-ChatqAskAnswers](src/ask.ps1), with
//! [Limit-ChatqText](src/phone-extras.ps1)'s surrogate rule. Vector:
//! native/vectors/ask-hook.json.

use super::questions::Question;
use crate::json::to_ps_string;
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

/// `[\p{Cc}\p{Cf}]`, as .NET Framework (Windows PowerShell 5.1, which runs the
/// hook) sees it: one UTF-16 unit at a time, so a character past the BMP (two
/// surrogates) is neither, and with the format characters its older Unicode
/// tables lack (U+00AD, U+0890, U+0891, U+08E2).
static CONTROL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[[[\p{Cc}\p{Cf}]--[\x{AD}\x{890}-\x{891}\x{8E2}]]&&[\x{0}-\x{FFFF}]]")
        .expect("regex")
});

/// `@($v)`: a list's items, else the one value (null is one value, null).
fn items(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        v => vec![v],
    }
}

/// [Limit-ChatqText](src/phone-extras.ps1): at most `max` UTF-16 units, never
/// between the two halves of an emoji.
fn limit(text: &str, max: usize) -> String {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() <= max {
        return text.to_string();
    }
    let mut n = max;
    if n > 0 && (0xD800..0xDC00).contains(&u[n - 1]) {
        n -= 1;
    }
    String::from_utf16_lossy(&u[..n])
}

/// The Other text of one question: control and format characters made
/// spaces, trimmed, 500 characters at most.
pub fn other_text(o: Option<&Value>) -> String {
    match o {
        Some(v) if !v.is_null() => {
            limit(CONTROL.replace_all(&to_ps_string(Some(v)), " ").trim(), 500)
        }
        _ => String::new(),
    }
}

/// [ConvertTo-ChatqAskAnswers](src/ask.ps1). `a` is one array per question
/// of the options chosen, by index; `o` one Other text per question. They
/// are checked against `questions` and turned into the answers Claude
/// reads, as the VS Code dialog writes them: per question the chosen labels
/// in option order, then the Other text, joined with ", ". The labels are
/// taken from the questions, never from the phone. A single choice takes
/// exactly one option, or none and Other; a multiple choice at least one of
/// either. Ok is the answers in order, question text first; where two
/// questions share a text (the compare is ordinal) the later answer takes
/// the earlier one's place. Err is why not.
///
/// An index outside the 32-bit range is an error here ("option N is not
/// there"); PowerShell's `[int]` throws, which ends its hook as failed. The
/// phone sends no such index.
pub fn convert(
    questions: &[Question],
    a: Option<&Value>,
    o: Option<&Value>,
) -> Result<Vec<(String, String)>, String> {
    if questions.is_empty() {
        return Err("no questions".into());
    }
    let aa = match a {
        None | Some(Value::Null) => return Err("not one answer per question".into()),
        Some(a) => items(a),
    };
    if aa.len() != questions.len() {
        return Err("not one answer per question".into());
    }
    let oo = o.filter(|v| !v.is_null()).map(items);
    if oo.as_ref().is_some_and(|l| l.len() != questions.len()) {
        return Err("not one Other per question".into());
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for (i, q) in questions.iter().enumerate() {
        let n = q.o.len();
        let mut idx: Vec<usize> = Vec::new();
        for x in items(aa[i]) {
            if x.is_null() {
                continue;
            }
            let Some(num) = x.as_i64() else {
                return Err(format!("question {}: an index that is not a number", i + 1));
            };
            let Some(k) = usize::try_from(num).ok().filter(|k| *k < n) else {
                return Err(format!("question {}: option {num} is not there", i + 1));
            };
            if idx.last().is_some_and(|last| k <= *last) {
                return Err(format!(
                    "question {}: options not in order, or twice",
                    i + 1
                ));
            }
            idx.push(k);
        }
        let other = other_text(oo.as_ref().map(|l| l[i]));
        if q.m {
            if idx.is_empty() && other.is_empty() {
                return Err(format!("question {} has no answer", i + 1));
            }
        } else if idx.len() + usize::from(!other.is_empty()) != 1 {
            return Err(format!("question {} takes one answer", i + 1));
        }
        let mut parts: Vec<&str> = idx.iter().map(|k| q.o[*k].0.as_str()).collect();
        if !other.is_empty() {
            parts.push(&other);
        }
        let joined = parts.join(", ");
        match out.iter_mut().find(|(k, _)| *k == q.t) {
            Some(slot) => slot.1 = joined,
            None => out.push((q.t.clone(), joined)),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn q(t: &str, m: bool, labels: &[&str]) -> Question {
        Question {
            t: t.into(),
            h: String::new(),
            m,
            o: labels
                .iter()
                .map(|l| ((*l).into(), String::new()))
                .collect(),
        }
    }

    #[test]
    fn labels_come_from_the_questions_in_option_order_then_other() {
        let qs = [
            q("Pick", true, &["A", "B", "C"]),
            q("One", false, &["x", "y"]),
        ];
        let r = convert(
            &qs,
            Some(&json!([[0, 2], [1]])),
            Some(&json!(["why\u{200b} not", ""])),
        );
        assert_eq!(
            r.unwrap(),
            vec![
                ("Pick".to_string(), "A, C, why  not".to_string()),
                ("One".to_string(), "y".to_string())
            ]
        );
    }

    #[test]
    fn a_wrong_shape_says_why() {
        let qs = [q("Pick", false, &["A", "B"])];
        let why = |a: Value, o: Option<Value>| convert(&qs, Some(&a), o.as_ref()).unwrap_err();
        assert_eq!(why(json!([]), None), "not one answer per question");
        assert_eq!(
            why(json!([[0]]), Some(json!([]))),
            "not one Other per question"
        );
        assert_eq!(
            why(json!([["0"]]), None),
            "question 1: an index that is not a number"
        );
        assert_eq!(why(json!([[2]]), None), "question 1: option 2 is not there");
        assert_eq!(
            why(json!([[-1]]), None),
            "question 1: option -1 is not there"
        );
        assert_eq!(why(json!([[]]), None), "question 1 takes one answer");
        assert_eq!(why(json!([[0, 1]]), None), "question 1 takes one answer");
        assert_eq!(
            why(json!([[1, 0]]), None),
            "question 1: options not in order, or twice"
        );
        assert_eq!(
            why(json!([[0, 0]]), None),
            "question 1: options not in order, or twice"
        );
    }

    #[test]
    fn other_is_cut_between_pairs_never_inside_one() {
        let text = format!("{}\u{1F600}", "a".repeat(499));
        assert_eq!(limit(&text, 500), "a".repeat(499));
        assert_eq!(limit("short", 500), "short");
    }

    #[test]
    fn two_questions_of_one_text_share_a_key() {
        let qs = [q("Same", false, &["A", "B"]), q("Same", false, &["A", "B"])];
        let r = convert(&qs, Some(&json!([[0], [1]])), None).unwrap();
        assert_eq!(r, vec![("Same".to_string(), "B".to_string())]);
    }
}
