// A Bluetooth address as text, as device.json's `link.bt` holds it: apart
// from the carrier (ble.rs, mac/ble.rs) so both use the one.

/// An address as device.json's `link.bt` holds it.
pub fn text_of(addr: u64) -> String {
    let b = addr.to_be_bytes();
    let pairs: Vec<String> = b[2..].iter().map(|b| format!("{b:02x}")).collect();
    pairs.join(":")
}

pub fn parse(text: &str) -> Option<u64> {
    let pairs: Vec<&str> = text.split(':').collect();
    if pairs.len() != 6 || pairs.iter().any(|p| p.len() != 2) {
        return None;
    }
    u64::from_str_radix(&pairs.concat(), 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_six_pairs_and_reads_back() {
        assert_eq!(text_of(0x0A0B_0C0D_0E0F), "0a:0b:0c:0d:0e:0f");
        assert_eq!(parse("0a:0b:0c:0d:0e:0f"), Some(0x0A0B_0C0D_0E0F));
        for bad in ["", "aa:bb", "0a0b0c0d0e0f", "0a:0b:0c:0d:0e:zz"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
