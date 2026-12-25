//! PowerShell's `-like`, which the bridge asks of each tool name against
//! `permit.tools` ([Get-ChatqPermitRule](src/permit.ps1)): case-blind, `*`,
//! `?`, `[...]` sets with ranges, and the backtick that makes the next
//! character plain. Probed under both PowerShells, where the pattern is
//! read as follows:
//!
//! - in a set, a `]` right after the `[` is a member (`[]a]`), and a
//!   backtick makes the next character a member that is no range dash;
//!   `^`, `!`, `\` and `[` are members too, so there is no negation;
//! - a `-` between two members is a range (`[a-c]`), first or last it is a
//!   member, and a range whose end is before its start is an error, as is a
//!   set that is never closed, which `-like` throws on;
//! - a range holds a character when it holds its lower or upper case.
//!
//! The text and the pattern are read as UTF-16 units, as .NET's regex reads
//! them. Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
//! (the case folding is Rust's, not the invariant culture's).
//! Vector: native/vectors/permit-bridge.json.

enum Tok {
    Lit(u16),
    Any,
    Star,
    Set(Vec<(u16, u16)>),
}

/// `$text -like $pattern`; Err when PowerShell throws on the pattern.
pub fn like(text: &str, pattern: &str) -> Result<bool, String> {
    let toks = parse(pattern)?;
    let t: Vec<u16> = text.encode_utf16().collect();
    Ok(matches(&t, &toks))
}

fn parse(pattern: &str) -> Result<Vec<Tok>, String> {
    let bad = || format!("The specified wildcard character pattern is not valid: {pattern}");
    let p: Vec<u16> = pattern.encode_utf16().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < p.len() {
        let c = p[i];
        match c {
            0x60 => {
                // a trailing backtick is itself
                toks.push(Tok::Lit(p.get(i + 1).copied().unwrap_or(c)));
                i += 2;
            }
            0x2A => {
                toks.push(Tok::Star);
                i += 1;
            }
            0x3F => {
                toks.push(Tok::Any);
                i += 1;
            }
            0x5B => {
                // (member, written with a backtick)
                let mut items: Vec<(u16, bool)> = Vec::new();
                i += 1;
                loop {
                    let c = *p.get(i).ok_or_else(bad)?;
                    if c == 0x5D && !items.is_empty() {
                        i += 1;
                        break;
                    }
                    if c == 0x60 {
                        items.push((*p.get(i + 1).ok_or_else(bad)?, true));
                        i += 2;
                    } else {
                        items.push((c, false));
                        i += 1;
                    }
                }
                let mut set = Vec::new();
                let mut k = 0;
                while k < items.len() {
                    if k + 2 < items.len() && items[k + 1] == (0x2D, false) {
                        if items[k + 2].0 < items[k].0 {
                            return Err(bad());
                        }
                        set.push((items[k].0, items[k + 2].0));
                        k += 3;
                    } else {
                        set.push((items[k].0, items[k].0));
                        k += 1;
                    }
                }
                toks.push(Tok::Set(set));
            }
            c => {
                toks.push(Tok::Lit(c));
                i += 1;
            }
        }
    }
    Ok(toks)
}

fn lower(u: u16) -> u16 {
    fold(u, |c| c.to_lowercase().next(), |c| c.to_lowercase().count())
}

fn upper(u: u16) -> u16 {
    fold(u, |c| c.to_uppercase().next(), |c| c.to_uppercase().count())
}

/// A unit's other case when it has exactly one character for it.
fn fold(u: u16, map: impl Fn(char) -> Option<char>, n: impl Fn(char) -> usize) -> u16 {
    match char::from_u32(u32::from(u)) {
        Some(c) if n(c) == 1 => map(c)
            .and_then(|m| u16::try_from(u32::from(m)).ok())
            .unwrap_or(u),
        _ => u,
    }
}

fn same(a: u16, b: u16) -> bool {
    a == b || lower(a) == lower(b) || upper(a) == upper(b)
}

fn tok_hits(t: &Tok, u: u16) -> bool {
    match t {
        Tok::Lit(c) => same(*c, u),
        Tok::Any => true,
        Tok::Set(s) => {
            let (l, h) = (lower(u), upper(u));
            s.iter()
                .any(|(a, b)| [u, l, h].iter().any(|x| (*a..=*b).contains(x)))
        }
        Tok::Star => false,
    }
}

/// The two-pointer match: the last `*` is widened by one unit on a miss.
fn matches(t: &[u16], p: &[Tok]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut back: Option<(usize, usize)> = None;
    while i < t.len() {
        if j < p.len() && matches!(p[j], Tok::Star) {
            back = Some((i, j));
            j += 1;
        } else if j < p.len() && tok_hits(&p[j], t[i]) {
            i += 1;
            j += 1;
        } else if let Some((bi, bj)) = back {
            back = Some((bi + 1, bj));
            i = bi + 1;
            j = bj + 1;
        } else {
            return false;
        }
    }
    p[j..].iter().all(|t| matches!(t, Tok::Star))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn like_(t: &str, p: &str) -> bool {
        like(t, p).unwrap()
    }

    #[test]
    fn star_question_and_case() {
        assert!(like_("Bash", "ba*"));
        assert!(like_("Bash", "B?sh"));
        assert!(like_("MCP__X__Y", "mcp__x__*"));
        assert!(!like_("a", "a*?"));
        assert!(like_("", "*"));
        assert!(!like_("x", ""));
        assert!(like_("", ""));
        assert!(like_("a\nb", "a*b"));
    }

    #[test]
    fn sets_ranges_and_the_backtick() {
        assert!(like_("Bash", "[A-C]ash"));
        assert!(like_("Bash", "Ba[^s]h"));
        assert!(!like_("b", "[^a]"));
        assert!(like_("^", "[^a]"));
        assert!(like_("a]", "a[]]"));
        assert!(like_("]", "[]a]"));
        assert!(like_("-", "[a-a-b]") && like_("b", "[a-a-b]") && !like_("c", "[a-a-b]"));
        assert!(like_("-", "[A-C-E]") && !like_("D", "[A-C-E]") && like_("E", "[A-C-E]"));
        assert!(like_("0", "[--x]"));
        assert!(like_("-", "[a`-c]") && !like_("b", "[a`-c]"));
        assert!(like_("a*", "a`*") && !like_("ab", "a`*"));
        assert!(like_("a`", "a`") && !like_("a", "a`"));
        assert!(like_("z", "[Y-a]") && like_("[", "[Y-a]"));
        assert!(like_("d", "[\\d]") && like_("\\", "[\\d]") && !like_("5", "[\\d]"));
    }

    #[test]
    fn a_pattern_powershell_throws_on_is_an_error() {
        for p in ["Bash[", "[z-a]ash", "Ba[s", "[]", "a[]", "[a`", "Ba[s-h]h"] {
            assert!(like("Bash", p).is_err(), "{p}");
        }
    }
}
