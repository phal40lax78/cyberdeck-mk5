// What an export never copies (docs/maintenance-spec.md 5.1.6, D13): values
// whose *name* says they are secret, and values that *look like* a secret
// whatever their name. The rules are pure functions over text and trees; the
// export (export.rs) decides which file gets which.
//
// Names: `KEY`, `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD`, `AUTH`,
// `CREDENTIAL`, `COOKIE` or `SESSION` anywhere in a name, case-blind. Applied
// only where a name labels a value (an `env` entry, a header, a flag), never
// to every key: `keybindings` and `author` would match.
//
// Values: the token patterns of [PATTERNS]. In a JSON, JSONC or TOML file the
// string holding a hit becomes [MARK]; the rest of the file stays as it was.
// A JSON tree is rewritten whole ([redact_strings]); JSONC and TOML are edited
// on the raw text, the value replaced in place, so comments and order stay.

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::jsonc::{self, Kind, Node};

/// What a redacted string becomes.
pub const MARK: &str = "<removed by Chat Manager>";

const NAMES: [&str; 9] = [
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "AUTH",
    "CREDENTIAL",
    "COOKIE",
    "SESSION",
];

/// Whether a name labels a value that may be a secret.
pub fn secret_name(name: &str) -> bool {
    let up = name.to_uppercase();
    NAMES.iter().any(|n| up.contains(n))
}

struct Pattern {
    re: Regex,
    kind: &'static str,
    /// the match must hold a digit (a word like `disk-cleanup_scheduler_job`
    /// is not a key)
    digit: bool,
}

fn patterns() -> &'static [Pattern] {
    static P: OnceLock<Vec<Pattern>> = OnceLock::new();
    P.get_or_init(|| {
        let p = |re: &str, kind: &'static str, digit: bool| Pattern {
            re: Regex::new(re).expect("a fixed pattern"),
            kind,
            digit,
        };
        vec![
            p(r"sk-ant-", "an Anthropic key (sk-ant-)", false),
            p(r"sk-proj-", "an OpenAI key (sk-proj-)", false),
            p(r"\bsk-[A-Za-z0-9_-]{20,}", "an API key (sk-)", true),
            p(r"ghp_", "a GitHub token (ghp_)", false),
            p(r"gho_", "a GitHub token (gho_)", false),
            p(r"github_pat_", "a GitHub token (github_pat_)", false),
            p(r"glpat-", "a GitLab token (glpat-)", false),
            p(r"xox[baprs]-", "a Slack token (xox)", false),
            p(r"\bAKIA[0-9A-Z]{16}", "an AWS access key (AKIA)", false),
            p(r"\bAIza[0-9A-Za-z_-]{35}", "a Google API key (AIza)", false),
            p(
                r"://[^\s/:@]+:[^\s/@]+@",
                "a password in a URL (user:password@)",
                false,
            ),
            p(
                r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----",
                "a private key",
                false,
            ),
        ]
    })
}

/// The first hit in `text`: where it starts and what kind it is.
pub fn first_hit(text: &str) -> Option<(usize, &'static str)> {
    patterns()
        .iter()
        .filter_map(|p| {
            p.re.find_iter(text)
                .find(|m| !p.digit || m.as_str().bytes().any(|b| b.is_ascii_digit()))
                .map(|m| (m.start(), p.kind))
        })
        .min_by_key(|h| h.0)
}

/// The first hit with its line number (from 1).
pub fn first_hit_line(text: &str) -> Option<(usize, &'static str)> {
    let (at, kind) = first_hit(text)?;
    Some((text[..at].matches('\n').count() + 1, kind))
}

// ---- a JSON tree ---------------------------------------------------------

/// Every string of the tree that holds a hit becomes [MARK]; `whats` gets
/// the key path of each.
pub fn redact_strings(v: &mut Value, at: &str, whats: &mut Vec<String>) {
    match v {
        Value::String(s) if first_hit(s).is_some() => {
            *s = MARK.to_string();
            whats.push(at.to_string());
        }
        Value::Array(a) => {
            for (i, x) in a.iter_mut().enumerate() {
                redact_strings(x, &format!("{at}[{i}]"), whats);
            }
        }
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                let p = if at.is_empty() {
                    k.clone()
                } else {
                    format!("{at}.{k}")
                };
                redact_strings(x, &p, whats);
            }
        }
        _ => {}
    }
}

/// The entries of `obj` whose name is a secret's, taken out; `whats` gets
/// `<at>.<name>` of each.
pub fn strip_named(obj: &mut Map<String, Value>, at: &str, whats: &mut Vec<String>) {
    let gone: Vec<String> = obj.keys().filter(|k| secret_name(k)).cloned().collect();
    for k in gone {
        obj.shift_remove(&k);
        whats.push(format!("{at}.{k}"));
    }
}

/// One MCP server (`claude-mcp.json`): the secret-named entries of its `env`
/// and `headers`, a flag in `args` named so (`--token=x`, or `--token x`),
/// and a query parameter of its `url` named so, all taken out.
pub fn strip_mcp_server(name: &str, server: &mut Value, whats: &mut Vec<String>) {
    let at = format!("mcpServers.{name}");
    let Some(s) = server.as_object_mut() else {
        return;
    };
    for part in ["env", "headers"] {
        if let Some(o) = s.get_mut(part).and_then(Value::as_object_mut) {
            strip_named(o, &format!("{at}.{part}"), whats);
        }
    }
    if let Some(args) = s.get_mut("args").and_then(Value::as_array_mut) {
        let old = std::mem::take(args);
        let mut it = old.into_iter().peekable();
        while let Some(a) = it.next() {
            let text = a.as_str().unwrap_or("").to_string();
            if let Some(flag) = text.strip_prefix("--").filter(|f| !f.is_empty()) {
                if let Some((n, _)) = flag.split_once('=') {
                    if secret_name(n) {
                        whats.push(format!("{at}.args --{n}"));
                        continue;
                    }
                } else if secret_name(flag) {
                    whats.push(format!("{at}.args --{flag}"));
                    if it
                        .peek()
                        .is_some_and(|v| !v.as_str().unwrap_or("-").starts_with('-'))
                    {
                        it.next();
                    }
                    continue;
                }
            }
            args.push(a);
        }
    }
    if let Some(url) = s.get("url").and_then(Value::as_str).map(str::to_string)
        && let Some((base, query)) = url.split_once('?')
    {
        let (query, frag) = match query.split_once('#') {
            Some((q, f)) => (q, Some(f)),
            None => (query, None),
        };
        let mut kept = Vec::new();
        for pair in query.split('&') {
            let n = pair.split('=').next().unwrap_or("");
            if secret_name(n) {
                whats.push(format!("{at}.url {n}"));
            } else {
                kept.push(pair);
            }
        }
        if kept.len() != query.split('&').count() {
            let mut u = base.to_string();
            if !kept.is_empty() {
                u.push('?');
                u.push_str(&kept.join("&"));
            }
            if let Some(f) = frag {
                u.push('#');
                u.push_str(f);
            }
            s.insert("url".into(), Value::String(u));
        }
    }
}

// ---- JSONC ---------------------------------------------------------------

fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// A JSONC file (VS Code's `settings.json`): the values of
/// `claudeCode.environmentVariables` entries by their `name`, the entries of
/// any `env`-like object by key, and any string holding a hit, replaced in
/// place by [MARK]. None when the text is not JSONC; Some(unchanged text)
/// when nothing is to go.
pub fn redact_jsonc(text: &str, whats: &mut Vec<String>) -> Option<String> {
    let root = jsonc::parse(text)?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut named: Vec<usize> = Vec::new();
    let mark = quoted(MARK);

    fn env_object(
        n: &Node,
        at: &str,
        mark: &str,
        edits: &mut Vec<(usize, usize, String)>,
        named: &mut Vec<usize>,
        whats: &mut Vec<String>,
    ) {
        for m in n.members() {
            if secret_name(&m.key) && matches!(m.value.kind, Kind::Str(_)) {
                edits.push((m.value.start, m.value.end, mark.to_string()));
                named.push(m.value.start);
                whats.push(format!("{at}.{}", m.key));
            }
        }
    }
    fn walk(
        n: &Node,
        at: &str,
        mark: &str,
        edits: &mut Vec<(usize, usize, String)>,
        named: &mut Vec<usize>,
        whats: &mut Vec<String>,
    ) {
        match &n.kind {
            Kind::Obj(members) => {
                for m in members {
                    let p = if at.is_empty() {
                        m.key.clone()
                    } else {
                        format!("{at}.{}", m.key)
                    };
                    if m.key == "claudeCode.environmentVariables"
                        && let Kind::Arr(items) = &m.value.kind
                    {
                        for it in items {
                            if let (Some(name), Some(v)) =
                                (it.get("name").and_then(Node::str), it.get("value"))
                                && secret_name(name)
                                && matches!(v.kind, Kind::Str(_))
                            {
                                edits.push((v.start, v.end, mark.to_string()));
                                named.push(v.start);
                                whats.push(format!("{p}[{name}]"));
                            }
                        }
                    } else if (m.key == "env" || m.key.starts_with("terminal.integrated.env"))
                        && matches!(m.value.kind, Kind::Obj(_))
                    {
                        env_object(&m.value, &p, mark, edits, named, whats);
                    }
                    walk(&m.value, &p, mark, edits, named, whats);
                }
            }
            Kind::Arr(items) => {
                for (i, x) in items.iter().enumerate() {
                    walk(x, &format!("{at}[{i}]"), mark, edits, named, whats);
                }
            }
            Kind::Str(s) => {
                if !named.contains(&n.start) && first_hit(s).is_some() {
                    edits.push((n.start, n.end, mark.to_string()));
                    whats.push(at.to_string());
                }
            }
            Kind::Other => {}
        }
    }
    walk(&root, "", &mark, &mut edits, &mut named, whats);
    Some(jsonc::apply(text, edits))
}

// ---- TOML ----------------------------------------------------------------

/// The length of the value at the start of `s`: a quoted string whole, else
/// up to a space, comma, brace or comment.
fn value_len(s: &str) -> usize {
    let b = s.as_bytes();
    match b.first() {
        Some(&q @ (b'"' | b'\'')) => {
            let mut i = 1;
            while i < b.len() {
                if q == b'"' && b[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if b[i] == q {
                    return i + 1;
                }
                i += 1;
            }
            b.len()
        }
        _ => s
            .find(|c: char| c.is_whitespace() || matches!(c, '#' | ',' | '}'))
            .unwrap_or(s.len()),
    }
}

fn bearer_like(key: &str) -> bool {
    let k = key.to_lowercase();
    ["bearer", "token", "secret", "password", "api_key", "apikey"]
        .iter()
        .any(|n| k.contains(n))
}

/// `home/.codex/config.toml`: the values of the keys of every `env` and
/// `http_headers` table (and inline table) that are secret-named, the value
/// of any `bearer_token`-like key, and any quoted string holding a hit,
/// replaced in place by [MARK]; every line else as it was.
pub fn redact_toml(text: &str, whats: &mut Vec<String>) -> String {
    let mark = quoted(MARK);
    let mut table = String::new();
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let eol = &line[body.len()..];
        let t = body.trim_start();
        if t.starts_with('[') {
            let head = t.split('#').next().unwrap_or("");
            table = head.trim().trim_matches(['[', ']']).trim().to_string();
            out.push_str(&scan_strings(body, &table, "", &mark, whats));
            out.push_str(eol);
            continue;
        }
        let Some(eq) = body.find('=').filter(|_| !t.starts_with('#')) else {
            out.push_str(body);
            out.push_str(eol);
            continue;
        };
        let key = body[..eq].trim().trim_matches(['"', '\'']).to_string();
        let tail_name = table
            .rsplit('.')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(['"', '\'']);
        let in_env = matches!(tail_name, "env" | "http_headers");
        let after = &body[eq + 1..];
        let lead = after.len() - after.trim_start().len();
        let vstart = eq + 1 + lead;
        let value = &body[vstart..];
        let at = if table.is_empty() {
            key.clone()
        } else {
            format!("{table}.{key}")
        };
        if (in_env && secret_name(&key)) || bearer_like(&key) {
            let n = value_len(value);
            out.push_str(&body[..vstart]);
            out.push_str(&mark);
            out.push_str(&value[n..]);
            whats.push(at);
        } else if matches!(key.as_str(), "env" | "http_headers") && value.starts_with('{') {
            out.push_str(&body[..vstart]);
            out.push_str(&inline_table(value, &at, &mark, whats));
        } else {
            out.push_str(&body[..vstart]);
            out.push_str(&scan_strings(value, "", &at, &mark, whats));
        }
        out.push_str(eol);
    }
    out
}

/// `{ A = "x", B = "y" }`: each secret-named pair's value replaced.
fn inline_table(s: &str, at: &str, mark: &str, whats: &mut Vec<String>) -> String {
    let mut out = String::new();
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        // a key, `=`, a value
        let rest = &s[i..];
        if let Some(eq) = rest.find('=')
            && let Some(start) = rest[..eq].rfind(['{', ','])
        {
            let key = rest[start + 1..eq].trim().trim_matches(['"', '\'']);
            let after = &rest[eq + 1..];
            let lead = after.len() - after.trim_start().len();
            let v = &after[lead..];
            let n = value_len(v);
            out.push_str(&rest[..eq + 1 + lead]);
            if secret_name(key) {
                out.push_str(mark);
                whats.push(format!("{at}.{key}"));
            } else {
                out.push_str(&scan_strings(&v[..n], "", at, mark, whats));
            }
            i += eq + 1 + lead + n;
            continue;
        }
        out.push_str(rest);
        break;
    }
    out
}

/// Each quoted string of `s` that holds a hit replaced by `mark`.
fn scan_strings(s: &str, table: &str, key: &str, mark: &str, whats: &mut Vec<String>) -> String {
    static STR: OnceLock<Regex> = OnceLock::new();
    let re = STR.get_or_init(|| Regex::new(r#""(?:[^"\\]|\\.)*"|'[^']*'"#).expect("fixed"));
    let mut out = String::new();
    let mut last = 0;
    for m in re.find_iter(s) {
        if first_hit(m.as_str()).is_some() {
            out.push_str(&s[last..m.start()]);
            out.push_str(mark);
            last = m.end();
            let at = match (table.is_empty(), key.is_empty()) {
                (false, true) => table.to_string(),
                (_, false) => key.to_string(),
                _ => "(a string)".to_string(),
            };
            whats.push(at);
        }
    }
    out.push_str(&s[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_name_is_secret_when_it_holds_one_of_the_words_in_any_case() {
        for n in [
            "ANTHROPIC_API_KEY",
            "githubToken",
            "client_secret",
            "Password",
            "DB_PASSWD",
            "Authorization",
            "AWS_CREDENTIALS",
            "Cookie",
            "SESSION_ID",
        ] {
            assert!(secret_name(n), "{n}");
        }
        for n in ["PATH", "HOME", "LANG", "NODE_OPTIONS"] {
            assert!(!secret_name(n), "{n}");
        }
    }

    #[test]
    fn the_token_patterns_find_each_kind_and_only_a_real_sk() {
        for t in [
            "x sk-ant-api03-abc",
            "sk-proj-abc",
            "key=sk-abcdefghijklmnopqrstuv1",
            "ghp_abc",
            "gho_abc",
            "github_pat_11ABC",
            "glpat-abc",
            "xoxb-123-abc",
            "AKIAABCDEFGHIJKLMNOP",
            "AIzaSyA-1234567890123456789012345678901234",
            "https://user:hunter2@example.com/x",
            "-----BEGIN RSA PRIVATE KEY-----",
        ] {
            assert!(first_hit(t).is_some(), "{t}");
        }
        // a word, no digit; no word boundary before sk; a URL with no password
        for t in [
            "disk-cleanup_scheduler_job",
            "task-manager-without-digits-here",
            "https://example.com/a?b=c",
            "git@github.com:me/x.git",
            "ssh://git@github.com/x",
        ] {
            assert!(first_hit(t).is_none(), "{t}");
        }
        assert_eq!(
            first_hit_line("a\nb\nghp_x\n"),
            Some((3, "a GitHub token (ghp_)"))
        );
    }

    #[test]
    fn a_json_tree_loses_the_hit_strings_and_the_named_entries() {
        let mut v = json!({"env": {"B": "1", "API_KEY": "x", "A": "2"}, "h": ["a", "ghp_x"]});
        let mut whats = Vec::new();
        strip_named(v["env"].as_object_mut().unwrap(), "env", &mut whats);
        redact_strings(&mut v, "", &mut whats);
        assert_eq!(v["env"], json!({"B": "1", "A": "2"}));
        assert_eq!(v["h"][1], MARK);
        assert_eq!(whats, ["env.API_KEY", "h[1]"]);
        // the order of what stays
        let keys: Vec<_> = v["env"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["B", "A"]);
    }

    #[test]
    fn an_mcp_server_loses_env_headers_flags_and_query_values_that_are_named_secrets() {
        let mut s = json!({
            "command": "npx",
            "args": ["-y", "pkg", "--api-key=abc", "--token", "xyz", "--verbose", "--mode", "fast"],
            "env": {"HOME": "h", "GITHUB_TOKEN": "t"},
            "headers": {"Authorization": "Bearer q", "Accept": "x"},
            "url": "https://x.example/mcp?key=1&id=2&sessionId=3#f"
        });
        let mut whats = Vec::new();
        strip_mcp_server("srv", &mut s, &mut whats);
        assert_eq!(
            s["args"],
            json!(["-y", "pkg", "--verbose", "--mode", "fast"])
        );
        assert_eq!(s["env"], json!({"HOME": "h"}));
        assert_eq!(s["headers"], json!({"Accept": "x"}));
        assert_eq!(s["url"], "https://x.example/mcp?id=2#f");
        assert_eq!(whats.len(), 6, "{whats:?}");
    }

    #[test]
    fn jsonc_keeps_comments_and_replaces_named_values_in_place() {
        let t = "{\n  // keep me\n  \"a\": 1,\n  \"claudeCode.environmentVariables\": [\n    {\"name\": \"MY_TOKEN\", \"value\": \"s3\"},\n    {\"name\": \"LANG\", \"value\": \"en\"}\n  ],\n  \"terminal.integrated.env.windows\": {\"X_SECRET\": \"q\", \"Y\": \"z\"},\n  \"h\": \"ghp_abc\", /* c */\n}\n";
        let mut whats = Vec::new();
        let out = redact_jsonc(t, &mut whats).unwrap();
        assert!(out.contains("// keep me") && out.contains("/* c */"));
        assert!(out.contains(r#"{"name": "MY_TOKEN", "value": "<removed by Chat Manager>"}"#));
        assert!(out.contains(r#"{"name": "LANG", "value": "en"}"#));
        assert!(out.contains(r#""X_SECRET": "<removed by Chat Manager>", "Y": "z""#));
        assert!(out.contains(r#""h": "<removed by Chat Manager>","#));
        assert_eq!(whats.len(), 3, "{whats:?}");
        assert!(redact_jsonc("not json", &mut whats).is_none());
        // nothing to remove: the same text
        let mut none = Vec::new();
        assert_eq!(redact_jsonc("{\"a\": 1}", &mut none).unwrap(), "{\"a\": 1}");
    }

    #[test]
    fn toml_edits_the_values_of_env_tables_and_bearer_keys_only() {
        let t = "# c\nmodel = \"x\"\n[mcp_servers.a]\ncommand = \"c\"\nbearer_token = \"abc\"  # keep\n[mcp_servers.a.env]\nAPI_KEY = \"k\"\nREGION = \"eu\"\n[mcp_servers.b]\nenv = { A_TOKEN = \"t\", B = \"b\" }\nurl = \"https://u:p@h/x\"\n";
        let mut whats = Vec::new();
        let out = redact_toml(t, &mut whats);
        assert!(out.contains("# c\nmodel = \"x\"\n"));
        assert!(out.contains("bearer_token = \"<removed by Chat Manager>\"  # keep\n"));
        assert!(out.contains("API_KEY = \"<removed by Chat Manager>\"\nREGION = \"eu\"\n"));
        assert!(out.contains("env = { A_TOKEN = \"<removed by Chat Manager>\", B = \"b\" }"));
        assert!(out.contains("url = \"<removed by Chat Manager>\""));
        assert_eq!(whats.len(), 4, "{whats:?}");
        assert!(whats.contains(&"mcp_servers.a.env.API_KEY".to_string()));
        // CRLF stays
        let mut w = Vec::new();
        assert_eq!(
            redact_toml("a = 1\r\nb = 2\r\n", &mut w),
            "a = 1\r\nb = 2\r\n"
        );
    }
}
