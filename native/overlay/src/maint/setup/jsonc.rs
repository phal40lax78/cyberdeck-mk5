// JSON with comments and trailing commas (VS Code's settings.json), read as a
// tree whose every node knows its span in the raw text, so a value can be
// replaced in place and the comments, the order and the layout around it stay
// (docs/maintenance-spec.md 5.1.6). Reading only: the edits are the caller's,
// made on the raw text from the spans.

/// A node and where it is in the text (byte offsets, `start..end`).
#[derive(Clone, Debug)]
pub struct Node {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

#[derive(Clone, Debug)]
pub enum Kind {
    /// a string, decoded
    Str(String),
    /// a number, `true`, `false` or `null`
    Other,
    Arr(Vec<Node>),
    Obj(Vec<Member>),
}

#[derive(Clone, Debug)]
pub struct Member {
    pub key: String,
    /// where the key's opening quote is: the member's span is `start..value.end`
    pub start: usize,
    pub value: Node,
}

impl Node {
    pub fn members(&self) -> &[Member] {
        match &self.kind {
            Kind::Obj(m) => m,
            _ => &[],
        }
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        self.members()
            .iter()
            .find(|m| m.key == key)
            .map(|m| &m.value)
    }

    pub fn str(&self) -> Option<&str> {
        match &self.kind {
            Kind::Str(s) => Some(s),
            _ => None,
        }
    }

    /// The node as a plain JSON value, for a reader that wants the data and
    /// not the spans (the setup view, spec 7.2). `text` is the text the tree
    /// was parsed from. A number, `true`, `false` or `null` is read from its
    /// own span; one that is none of them is `null`. A key given twice keeps
    /// its last value, as `JSON.parse` does.
    pub fn to_value(&self, text: &str) -> serde_json::Value {
        use serde_json::Value;
        match &self.kind {
            Kind::Str(s) => Value::String(s.clone()),
            Kind::Other => text
                .get(self.start..self.end)
                .and_then(|t| serde_json::from_str(t).ok())
                .unwrap_or(Value::Null),
            Kind::Arr(items) => Value::Array(items.iter().map(|n| n.to_value(text)).collect()),
            Kind::Obj(members) => Value::Object(
                members
                    .iter()
                    .map(|m| (m.key.clone(), m.value.to_value(text)))
                    .collect(),
            ),
        }
    }
}

/// JSONC text as a plain JSON value; None when it is not JSONC. Read as data,
/// the text must be what a JSON reader would take but for comments and
/// trailing commas: a bare word that is no number, `true`, `false` or `null`,
/// or members and items with no comma between them, are None ([parse] is
/// looser, for spans).
pub fn parse_value(text: &str) -> Option<serde_json::Value> {
    Some(parse_with(text, true)?.to_value(text))
}

struct P<'a> {
    t: &'a [u8],
    at: usize,
    /// a bare word must be a JSON literal, and a comma stands between members
    /// and between items
    strict: bool,
}

impl P<'_> {
    /// Past whitespace and comments.
    fn skip(&mut self) {
        loop {
            match self.t.get(self.at) {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.at += 1,
                Some(b'/') if self.t.get(self.at + 1) == Some(&b'/') => {
                    while self.t.get(self.at).is_some_and(|&c| c != b'\n') {
                        self.at += 1;
                    }
                }
                Some(b'/') if self.t.get(self.at + 1) == Some(&b'*') => {
                    self.at += 2;
                    while self.at < self.t.len()
                        && !(self.t[self.at] == b'*' && self.t.get(self.at + 1) == Some(&b'/'))
                    {
                        self.at += 1;
                    }
                    self.at = (self.at + 2).min(self.t.len());
                }
                _ => return,
            }
        }
    }

    fn string(&mut self) -> Option<Node> {
        let start = self.at;
        self.at += 1;
        while let Some(&c) = self.t.get(self.at) {
            match c {
                b'\\' => self.at += 2,
                b'"' => {
                    self.at += 1;
                    let raw = std::str::from_utf8(self.t.get(start..self.at)?).ok()?;
                    let s: String = serde_json::from_str(raw).ok()?;
                    return Some(Node {
                        start,
                        end: self.at,
                        kind: Kind::Str(s),
                    });
                }
                b'\n' => return None,
                _ => self.at += 1,
            }
        }
        None
    }

    fn value(&mut self, depth: usize) -> Option<Node> {
        if depth > 64 {
            return None;
        }
        self.skip();
        let start = self.at;
        match *self.t.get(self.at)? {
            b'"' => self.string(),
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                let mut after_member = false;
                loop {
                    self.skip();
                    match *self.t.get(self.at)? {
                        b'}' => {
                            self.at += 1;
                            break;
                        }
                        b',' => {
                            if self.strict && !after_member {
                                return None;
                            }
                            after_member = false;
                            self.at += 1;
                        }
                        b'"' => {
                            if self.strict && after_member {
                                return None;
                            }
                            after_member = true;
                            let key_start = self.at;
                            let key = self.string()?;
                            self.skip();
                            if *self.t.get(self.at)? != b':' {
                                return None;
                            }
                            self.at += 1;
                            let value = self.value(depth + 1)?;
                            members.push(Member {
                                key: key.str()?.to_string(),
                                start: key_start,
                                value,
                            });
                        }
                        _ => return None,
                    }
                }
                Some(Node {
                    start,
                    end: self.at,
                    kind: Kind::Obj(members),
                })
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                let mut after_item = false;
                loop {
                    self.skip();
                    match *self.t.get(self.at)? {
                        b']' => {
                            self.at += 1;
                            break;
                        }
                        b',' => {
                            if self.strict && !after_item {
                                return None;
                            }
                            after_item = false;
                            self.at += 1;
                        }
                        _ => {
                            if self.strict && after_item {
                                return None;
                            }
                            after_item = true;
                            items.push(self.value(depth + 1)?);
                        }
                    }
                }
                Some(Node {
                    start,
                    end: self.at,
                    kind: Kind::Arr(items),
                })
            }
            _ => {
                while self.t.get(self.at).is_some_and(|c| {
                    !matches!(c, b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' | b'/')
                }) {
                    self.at += 1;
                }
                if self.strict {
                    let word = std::str::from_utf8(&self.t[start..self.at]).ok()?;
                    serde_json::from_str::<serde_json::Value>(word).ok()?;
                }
                (self.at > start).then_some(Node {
                    start,
                    end: self.at,
                    kind: Kind::Other,
                })
            }
        }
    }
}

/// The text as a tree, or None when it is not JSONC. A leading BOM is
/// skipped (the offsets still count it).
pub fn parse(text: &str) -> Option<Node> {
    parse_with(text, false)
}

fn parse_with(text: &str, strict: bool) -> Option<Node> {
    let mut p = P {
        t: text.as_bytes(),
        at: if text.starts_with('\u{feff}') { 3 } else { 0 },
        strict,
    };
    let v = p.value(0)?;
    p.skip();
    (p.at == text.len()).then_some(v)
}

/// `text` with each `(start, end, new)` edit made; the edits must not
/// overlap.
pub fn apply(text: &str, mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut out = text.to_string();
    for (s, e, new) in edits {
        out.replace_range(s..e, &new);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_comments_trailing_commas_and_spans() {
        let t =
            "// top\n{\n  /* c */ \"a\": \"x\", // note\n  \"b\": [1, true, {\"k\": \"v\"},],\n}\n";
        let n = parse(t).unwrap();
        let a = n.get("a").unwrap();
        assert_eq!(a.str(), Some("x"));
        assert_eq!(&t[a.start..a.end], "\"x\"");
        let Kind::Arr(items) = &n.get("b").unwrap().kind else {
            panic!()
        };
        assert_eq!(items.len(), 3);
        assert_eq!(items[2].get("k").unwrap().str(), Some("v"));
    }

    #[test]
    fn escapes_are_decoded_and_garbage_is_none() {
        let n = parse(r#"{"p": "C:\\x\"y"}"#).unwrap();
        assert_eq!(n.get("p").unwrap().str(), Some("C:\\x\"y"));
        assert!(parse("{\"a\": ").is_none());
        assert!(parse("{\"a\": 1} x").is_none());
        assert!(parse("").is_none());
    }

    #[test]
    fn a_tree_becomes_a_plain_value() {
        let t = "\u{feff}// c\n{\"a\": 1, \"b\": [true, null, 2.5e1, \"x\",], /* k */ \"c\": {\"d\": false}, \"a\": 3,}\n";
        let v = parse_value(t).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"a": 3, "b": [true, null, 25.0, "x"], "c": {"d": false}})
        );
        assert!(parse_value("{\"a\": ").is_none());
    }

    #[test]
    fn a_value_read_as_data_must_be_json_a_tree_for_spans_may_be_loose() {
        for bad in [
            r#"{"x": ture}"#,
            r#"{"a": 1 "b": 2}"#,
            r#"[1 2]"#,
            r#"{"a": nul}"#,
            r#"{"a": 1.}"#,
            r#"{"a": +1}"#,
            r#"{"a" 1}"#,
        ] {
            assert!(parse_value(bad).is_none(), "{bad} read as data");
        }
        // the loose tree still serves the spans of an edit
        assert!(parse(r#"{"x": ture, "k": "v"}"#).is_some());
        // comments between a value and its comma, and a trailing comma, are fine
        assert_eq!(
            parse_value("{\"a\": 1 /* c */, \"b\": [null, -2.5e-3,], // d\n}").unwrap(),
            serde_json::json!({"a": 1, "b": [null, -0.0025]})
        );
    }

    #[test]
    fn apply_replaces_spans_from_the_end() {
        let t = "[\"aa\", \"bb\"]";
        assert_eq!(
            apply(t, vec![(1, 5, "\"X\"".into()), (7, 11, "\"Y\"".into())]),
            "[\"X\", \"Y\"]"
        );
    }
}
