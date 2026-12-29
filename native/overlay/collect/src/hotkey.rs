//! The hotkey as config.json writes it, for the panel and for `cyberdeck`.

/// The hotkey text read: RegisterHotKey's modifiers and key; None for none;
/// Err with the words it throws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
    pub text: String,
}

pub fn parse_hotkey(text: &str) -> Result<Option<Hotkey>, String> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let (mut mods, mut vk) = (0u32, None);
    for p in t.split('+').map(str::trim) {
        let l = p.to_ascii_lowercase();
        if l == "ctrl" || l == "control" {
            mods |= 2;
        } else if l == "alt" {
            mods |= 1;
        } else if l == "shift" {
            mods |= 4;
        } else if l == "win" || l == "windows" {
            mods |= 8;
        } else if let Some(k) = l
            .strip_prefix('f')
            .filter(|d| {
                !d.is_empty()
                    && d.len() <= 2
                    && d.bytes().all(|b| b.is_ascii_digit())
                    && !d.starts_with('0')
            })
            .and_then(|d| d.parse::<u32>().ok())
            .filter(|k| (1..=24).contains(k))
        {
            vk = Some(0x6F + k);
        } else if l.len() == 1 && l.as_bytes()[0].is_ascii_lowercase() {
            vk = Some(u32::from(l.as_bytes()[0].to_ascii_uppercase()));
        } else if l.len() == 1 && l.as_bytes()[0].is_ascii_digit() {
            vk = Some(0x30 + u32::from(l.as_bytes()[0] - b'0'));
        } else {
            return Err(format!(
                "cannot read '{p}' in hotkey '{t}' - use e.g. Ctrl+Alt+Shift+O, Ctrl+Win+F9 or none"
            ));
        }
    }
    let Some(vk) = vk else {
        return Err(format!("hotkey '{t}' names no key - e.g. Ctrl+Alt+Shift+O"));
    };
    if mods == 0 {
        return Err(format!(
            "hotkey '{t}' needs Ctrl, Alt, Shift or Win with the key"
        ));
    }
    Ok(Some(Hotkey {
        mods,
        vk,
        text: t.to_string(),
    }))
}
