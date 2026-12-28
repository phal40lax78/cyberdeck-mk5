//! [ConvertTo-ChatqUriPart](src/phone.ps1): a value of a URL or of a link's
//! fragment, escaped as each PowerShell escapes it.

use crate::time::Flavour;

/// `%XX` for each byte of `c` as UTF-8.
fn push_escaped(out: &mut String, c: char) {
    let mut buf = [0u8; 4];
    for b in c.encode_utf8(&mut buf).bytes() {
        out.push_str(&format!("%{b:02X}"));
    }
}

pub fn is_high(u: u16) -> bool {
    (0xD800..0xDC00).contains(&u)
}

/// pwsh 7's `[Uri]::EscapeDataString`: everything but `A-Za-z0-9-._~` is
/// escaped as UTF-8, and half of a surrogate pair is U+FFFD. It never throws.
fn escape_core(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len());
    for c in char::decode_utf16(units.iter().copied()) {
        let c = c.unwrap_or(char::REPLACEMENT_CHARACTER);
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~') {
            out.push(c);
        } else {
            push_escaped(&mut out, c);
        }
    }
    out
}

/// Windows PowerShell 5.1's `[Uri]::EscapeDataString` (.NET Framework's
/// UriHelper.EscapeString): `A-Za-z0-9-._~!*'()` stay as they are, and each
/// run of characters above U+007F, at most 39, is encoded together. A run
/// that ends in a high half is the one case that throws (None): when it is
/// that half alone or reaches the end of the text. Otherwise the next
/// character joins the run, and is escaped too (`%62` for a `b`), and a
/// half left alone is U+FFFD.
fn escape_desktop(units: &[u16]) -> Option<String> {
    let mut out = String::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if u < 0x80 {
            let c = char::from(u as u8);
            if c.is_ascii_alphanumeric()
                || matches!(c, '-' | '.' | '_' | '~' | '!' | '*' | '\'' | '(' | ')')
            {
                out.push(c);
            } else {
                push_escaped(&mut out, c);
            }
            i += 1;
            continue;
        }
        let most = (units.len() - i).min(39);
        let mut count = 1;
        while count < most && units[i + count] > 0x7F {
            count += 1;
        }
        if is_high(units[i + count - 1]) {
            if count == 1 || count == units.len() - i {
                return None;
            }
            count += 1;
        }
        for c in char::decode_utf16(units[i..i + count].iter().copied()) {
            push_escaped(&mut out, c.unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        i += count;
    }
    Some(out)
}

/// [ConvertTo-ChatqUriPart](src/phone.ps1) over a .NET string's UTF-16 code
/// units: `[Uri]::EscapeDataString`. Half of a surrogate pair (an emoji cut
/// in two by a trim) is what the two editions answer differently, so the
/// port follows the Flavour: pwsh 7 escapes it as U+FFFD; Windows PowerShell
/// 5.1 throws on some (see [escape_desktop]) and the function then makes
/// every lone half a `?` before it escapes again, keeping whole pairs, and
/// writes U+FFFD for the halves that did not throw.
pub fn uri_part_units(units: &[u16], fl: Flavour) -> String {
    match fl {
        Flavour::Core => escape_core(units),
        Flavour::Desktop => escape_desktop(units).unwrap_or_else(|| {
            // `[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]`
            let fixed: Vec<u16> = char::decode_utf16(units.iter().copied())
                .flat_map(|c| match c {
                    Ok(c) => {
                        let mut b = [0u16; 2];
                        c.encode_utf16(&mut b).to_vec()
                    }
                    Err(_) => vec![u16::from(b'?')],
                })
                .collect();
            escape_desktop(&fixed).expect("no half is left to throw on")
        }),
    }
}

/// [uri_part_units] of text that is already UTF-8, so has no lone half and
/// no Flavour to ask.
pub fn uri_part(text: &str) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    escape_core(&units)
}
