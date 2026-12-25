// The chat list's search: `Select-ChatConsoleChats` of the WPF console ported.
// Every word typed must be found, anywhere in the title or the project, in
// any case; no word typed keeps every chat. Case is folded as .NET's
// ToLowerInvariant does, one character to one character: a whole-string
// lowering would turn a capital sigma at the end of a word into a final sigma,
// and the dotted capital I into two characters, where .NET keeps each as it is
// (the vector pins both).

/// A chat as the search reads it: a missing title or project is empty text.
#[derive(Clone, Debug, Default)]
pub struct Chat {
    pub title: String,
    pub project: String,
}

/// ToLowerInvariant: a character that lowers to one character becomes it,
/// any other (the dotted capital I) is kept.
pub(super) fn lower(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) => x,
                _ => c,
            }
        })
        .collect()
}

/// The indexes of the chats kept, in order. A `None` is the null the function
/// skips; `max` of 0 or less is no limit. Words split at any white space,
/// which Rust's `split_whitespace` and .NET's `\s` agree on.
pub fn select_chats(chats: &[Option<Chat>], search: &str, max: i32) -> Vec<usize> {
    let lowered = lower(search);
    let words: Vec<&str> = lowered.split_whitespace().collect();
    let mut out: Vec<usize> = chats
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let c = c.as_ref()?;
            let hay = lower(&format!("{} {}", c.title, c.project));
            words.iter().all(|w| hay.contains(w)).then_some(i)
        })
        .collect();
    if max > 0 {
        out.truncate(max as usize);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    fn text(v: &Value) -> String {
        v.as_str().unwrap_or("").to_string()
    }

    #[test]
    fn every_select_case_says_what_powershell_said() {
        let n = testkit::check("select", |input: &Value| -> Value {
            let list = input["chats"].as_array().unwrap();
            let chats: Vec<Option<Chat>> = list
                .iter()
                .map(|c| {
                    (!c.is_null()).then(|| Chat {
                        title: text(&c["title"]),
                        project: text(&c["project"]),
                    })
                })
                .collect();
            let max = input.get("max").map_or(0, |m| m.as_i64().unwrap() as i32);
            let kept = select_chats(&chats, &text(&input["search"]), max);
            json!(
                kept.iter()
                    .map(|&i| list[i]["id"].clone())
                    .collect::<Vec<_>>()
            )
        });
        assert!(n >= 50, "cases: {n}");
    }
}
