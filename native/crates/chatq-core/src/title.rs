//! [Format-ChatTitle](src/core.ps1) once, for jobstore, the collector and
//! the overlay alike.

/// White space runs as one space, trimmed, cut at `width` UTF-16 units with
/// `...` (half a pair at the cut is U+FFFD, as it is on its way to disk);
/// `(empty)` for none.
pub fn format_title(text: &str, width: usize) -> String {
    if text.is_empty() {
        return "(empty)".into();
    }
    let mut one = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.chars() {
        if c.is_whitespace() {
            gap = true;
        } else {
            if gap {
                one.push(' ');
                gap = false;
            }
            one.push(c);
        }
    }
    if gap {
        one.push(' ');
    }
    let t = one.trim();
    let units: Vec<u16> = t.encode_utf16().collect();
    if units.len() > width {
        return format!(
            "{}...",
            String::from_utf16_lossy(&units[..width]).trim_end()
        );
    }
    t.to_string()
}
